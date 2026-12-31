//! Showing, hiding and focusing the overlay window, and pasting into the app
//! the user came from.

use shared::config::{AppConfig, UiConfig};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

/// A blur that arrives this soon after showing is the window manager
/// settling focus, not the user clicking elsewhere.
const BLUR_GRACE: Duration = Duration::from_millis(300);
/// A toggle this soon after a blur-hide was caused by the same click (tray
/// icon, shortcut pressed while another window was being focused): the
/// overlay just closed, so it must not be reopened.
const TOGGLE_DEBOUNCE: Duration = Duration::from_millis(350);

/// Print overlay decisions to stderr when `LINVCLIP_DEBUG` is set — the
/// quickest way to see why the overlay did or did not show, hide or paste.
fn trace(message: impl FnOnce() -> String) {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *ENABLED.get_or_init(|| std::env::var_os("LINVCLIP_DEBUG").is_some()) {
        eprintln!("linvclip-ui[overlay]: {}", message());
    }
}

/// A press on the title bar only counts as the start of a move if the
/// focus loss follows this quickly.
const DRAG_ARM_WINDOW: Duration = Duration::from_millis(1500);

#[derive(Clone, Copy)]
enum Drag {
    None,
    /// Title bar pressed; the compositor has not taken focus yet.
    Armed(Instant),
    /// The compositor is moving the window and holds the focus.
    Moving,
}

pub struct OverlayState {
    /// While true the overlay stays open when it loses focus (a dialog that
    /// must survive the user switching windows is open).
    pinned: AtomicBool,
    /// Tracks a title-bar drag. On Wayland the compositor takes the keyboard
    /// focus away for the duration of the move, which must not be mistaken
    /// for the user leaving the overlay.
    drag: Mutex<Drag>,
    shown_at: Mutex<Option<Instant>>,
    blur_hidden_at: Mutex<Option<Instant>>,
    ui: Mutex<UiConfig>,
    /// The window that had focus before the overlay opened.
    #[cfg(windows)]
    previous: Mutex<Option<platform::windows::focus::WindowHandle>>,
    /// The overlay was opened over the taskbar or a shell pop-up (Start,
    /// Search…). That pop-up closes when the overlay takes over, so there is
    /// nothing to paste back into: picks are only copied.
    #[cfg(windows)]
    opened_over_shell: AtomicBool,
    /// Set while the overlay is shown over a shell pop-up without taking
    /// the keyboard focus (see [`show_over_shell_popup`]).
    #[cfg(windows)]
    passive: Mutex<Option<Passive>>,
    /// Bumped every time passive mode starts, so the watcher of an earlier
    /// session knows it is obsolete.
    #[cfg(windows)]
    passive_session: std::sync::atomic::AtomicU64,
}

/// The overlay is shown next to a shell pop-up (taskbar Search, Start)
/// without focus, and gets its clicks and navigation keys through hooks.
#[cfg(windows)]
pub struct Passive {
    /// Dropping it removes the hooks.
    _input: platform::windows::passive::PassiveInput,
    /// The pop-up whose search box keeps the keyboard focus.
    popup: platform::windows::focus::WindowHandle,
}

impl OverlayState {
    pub fn new(ui: UiConfig) -> Self {
        Self {
            pinned: AtomicBool::new(false),
            drag: Mutex::new(Drag::None),
            shown_at: Mutex::new(None),
            blur_hidden_at: Mutex::new(None),
            ui: Mutex::new(ui),
            #[cfg(windows)]
            previous: Mutex::new(None),
            #[cfg(windows)]
            opened_over_shell: AtomicBool::new(false),
            #[cfg(windows)]
            passive: Mutex::new(None),
            #[cfg(windows)]
            passive_session: std::sync::atomic::AtomicU64::new(0),
        }
    }

    /// Restart the grace period in which a focus loss does not close the
    /// overlay (it is still settling into the foreground).
    fn mark_shown(&self) {
        *self.shown_at.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
    }

    pub fn ui(&self) -> UiConfig {
        self.ui.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn set_ui(&self, ui: UiConfig) {
        *self.ui.lock().unwrap_or_else(|e| e.into_inner()) = ui;
    }

    pub fn set_pinned(&self, pinned: bool) {
        self.pinned.store(pinned, Ordering::SeqCst);
    }

    /// The title bar was pressed: a move may be about to start.
    pub fn arm_drag(&self) {
        trace(|| "title bar pressed".to_string());
        *self.drag.lock().unwrap_or_else(|e| e.into_inner()) = Drag::Armed(Instant::now());
    }

    /// Focus was lost. Returns true when that is the start (or part) of a
    /// title-bar drag and therefore not a reason to close.
    fn blur_is_drag(&self) -> bool {
        let mut drag = self.drag.lock().unwrap_or_else(|e| e.into_inner());
        match *drag {
            Drag::Armed(at) if at.elapsed() < DRAG_ARM_WINDOW => {
                *drag = Drag::Moving;
                true
            }
            Drag::Moving => true,
            _ => {
                *drag = Drag::None;
                false
            }
        }
    }

    /// Focus came back: a move that was in progress is over. A focus event
    /// that arrives before the move took focus away is not the end of it.
    fn focus_returned(&self) {
        let mut drag = self.drag.lock().unwrap_or_else(|e| e.into_inner());
        if matches!(*drag, Drag::Moving) {
            trace(|| "drag finished".to_string());
            *drag = Drag::None;
        }
    }
}

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("main")
}

fn state(app: &AppHandle) -> tauri::State<'_, OverlayState> {
    app.state::<OverlayState>()
}

pub fn is_visible(app: &AppHandle) -> bool {
    window(app)
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false)
}

/// Show the overlay, give it keyboard focus and tell the UI to reset itself.
pub fn show(app: &AppHandle) {
    let Some(win) = window(app) else { return };
    trace(|| "show".to_string());
    let st = state(app);

    // Remember who had focus, so a pick can be pasted back there. Skipped
    // when the overlay itself is already in front.
    #[cfg(windows)]
    {
        use platform::windows::focus;
        let ours = win
            .hwnd()
            .ok()
            .map(|h| focus::WindowHandle::from_raw(h.0 as isize));
        let current = focus::foreground_window();
        // Over Search / Start: open beside the pop-up without taking the
        // focus, so the search box stays open and can be pasted into.
        if let Some(popup) = current.filter(|w| Some(*w) != ours && focus::is_shell_popup(*w)) {
            if show_over_shell_popup(app, &win, popup) {
                st.mark_shown();
                let _ = app.emit("overlay-shown", ShownPayload { passive: true });
                return;
            }
            trace(|| "passive mode unavailable; taking the foreground".to_string());
        }
        if current.is_some() && current != ours {
            let over_shell = current.is_some_and(focus::is_shell_surface);
            trace(|| format!("opened over the shell: {over_shell}"));
            st.opened_over_shell.store(over_shell, Ordering::SeqCst);
            // A shell pop-up closes once the overlay is in front; giving it
            // focus back later would reopen nothing.
            *st.previous.lock().unwrap_or_else(|e| e.into_inner()) =
                if over_shell { None } else { current };
        }
    }

    // A window left non-focusable by passive mode must take focus again.
    #[cfg(windows)]
    let _ = win.set_focusable(true);
    #[cfg(target_os = "linux")]
    remap_if_stranded(&win);
    position_window(&win, &st.ui());
    // Re-assert on every show: a window raised "always on top" after ours
    // would otherwise stay above the overlay.
    let _ = win.set_always_on_top(true);
    let _ = win.show();
    let _ = win.unminimize();
    #[cfg(windows)]
    raise_windows(app, &win);
    #[cfg(not(windows))]
    let _ = win.set_focus();
    // On GTK the focus request is dropped while the window is not mapped
    // yet, and mapping happens on the next main-loop turn — ask again once
    // the window is up.
    #[cfg(unix)]
    {
        let win = win.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(60)).await;
            if win.is_visible().unwrap_or(false) {
                let _ = win.set_focus();
            }
        });
    }
    #[cfg(target_os = "linux")]
    leave_gnome_overview(app, &win);
    st.mark_shown();
    let _ = app.emit("overlay-shown", ShownPayload { passive: false });
}

/// Payload of the `overlay-shown` event.
#[derive(Clone, Copy, serde::Serialize)]
struct ShownPayload {
    /// The overlay does not have the keyboard focus: typing goes to the
    /// window underneath; clicks and navigation keys arrive as
    /// `overlay-remote-input` events.
    passive: bool,
}

/// Input for a passive overlay, forwarded to the UI as `overlay-remote-input`.
#[cfg(windows)]
#[derive(Clone, serde::Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum RemoteInput {
    /// Physical pixels from the top-left corner of the web view.
    Click {
        x: i32,
        y: i32,
    },
    ContextMenu {
        x: i32,
        y: i32,
    },
    /// A DOM `KeyboardEvent.key` value.
    Key {
        key: &'static str,
    },
}

/// Show the overlay next to the shell pop-up `popup` (taskbar Search,
/// Start…) *without* taking the foreground. Returns false when that is not
/// possible and the overlay has to be shown normally.
///
/// Those pop-ups sit in a z-order band above every application window — no
/// "always on top" gets the overlay over them — and they close the moment
/// they lose the foreground. Taking the foreground used to close Search
/// together with the search box the user wanted to paste into. Instead:
///
/// * the overlay is placed beside the pop-up, where nothing covers it;
/// * it is shown non-activating and non-focusable, so the search box keeps
///   the keyboard focus;
/// * clicks on it and the navigation keys are taken by low-level hooks and
///   replayed in the UI (`overlay-remote-input`), because a real click would
///   activate it and close the pop-up;
/// * a pick is pasted straight into the search box, which still has focus.
#[cfg(windows)]
fn show_over_shell_popup(
    app: &AppHandle,
    win: &WebviewWindow,
    popup: platform::windows::focus::WindowHandle,
) -> bool {
    use platform::windows::{focus, passive::PassiveInput};

    let (Some(popup_rect), Ok(hwnd), Ok(size)) =
        (focus::window_rect(popup), win.hwnd(), win.outer_size())
    else {
        return false;
    };
    let Some(work) = focus::work_area(popup_rect) else {
        return false;
    };
    let ((x, y), covered) =
        platform::placement::place_beside(popup_rect, work, size.width as i32, size.height as i32);
    trace(|| {
        format!("shell pop-up at {popup_rect:?}; overlay at ({x}, {y}), {covered:.2} covered")
    });
    // Mostly hidden behind the pop-up it would be useless; better to close
    // the pop-up and show the overlay in front, as before.
    if covered > 0.25 {
        return false;
    }

    let handle = focus::WindowHandle::from_raw(hwnd.0 as isize);
    let events = app.clone();
    let input = match PassiveInput::install(handle, move |event| {
        // Runs on the hook thread, which must not be held up.
        let app = events.clone();
        tauri::async_runtime::spawn(async move { on_passive_input(&app, event) });
    }) {
        Ok(input) => input,
        Err(e) => {
            trace(|| format!("input hooks unavailable: {e}"));
            return false;
        }
    };

    let st = state(app);
    *st.passive.lock().unwrap_or_else(|e| e.into_inner()) = Some(Passive {
        _input: input,
        popup,
    });
    // The pop-up keeps the focus, so a pick is pasted into it directly.
    st.opened_over_shell.store(false, Ordering::SeqCst);
    *st.previous.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let session = st.passive_session.fetch_add(1, Ordering::SeqCst) + 1;

    let shown = win.clone();
    let _ = win.run_on_main_thread(move || {
        // In this order, on the UI thread: WS_EX_NOACTIVATE first; then shown
        // without activation; then Tauri's own `show`, which only records the
        // window as visible — ShowWindow on a window that is already visible
        // does nothing, so it does not activate it either.
        let _ = shown.set_focusable(false);
        let _ = shown.set_position(tauri::Position::Physical(tauri::PhysicalPosition { x, y }));
        let raised = focus::show_without_activating(handle);
        let _ = shown.show();
        trace(|| format!("shown without focus: {raised}"));
    });

    // Close along with the pop-up: if the user dismisses Search some other
    // way, the overlay must not stay behind on its own.
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_millis(200)).await;
            let st = state(&app);
            if st.passive_session.load(Ordering::SeqCst) != session {
                return;
            }
            let popup = match st
                .passive
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .as_ref()
            {
                Some(passive) => passive.popup,
                None => return,
            };
            let still_open = focus::foreground_window()
                .is_some_and(|w| w == popup || w == handle || focus::is_shell_popup(w));
            if !still_open {
                trace(|| "the shell pop-up closed; closing the overlay".to_string());
                hide(&app, false);
                return;
            }
        }
    });
    true
}

#[cfg(windows)]
fn on_passive_input(app: &AppHandle, event: platform::windows::passive::PassiveEvent) {
    use platform::windows::passive::PassiveEvent;
    let input = match event {
        PassiveEvent::OutsideClick => {
            trace(|| "click outside the passive overlay".to_string());
            // A click on the tray icon must not reopen what it just closed.
            *state(app)
                .blur_hidden_at
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
            hide(app, false);
            return;
        }
        PassiveEvent::Click { x, y } => RemoteInput::Click { x, y },
        PassiveEvent::ContextMenu { x, y } => RemoteInput::ContextMenu { x, y },
        PassiveEvent::Key(key) => RemoteInput::Key { key },
    };
    let _ = app.emit("overlay-remote-input", input);
}

/// True while the overlay is shown over a shell pop-up without focus.
#[cfg(windows)]
fn is_passive(app: &AppHandle) -> bool {
    state(app)
        .passive
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_some()
}

/// Bring the overlay to the very front on Windows.
///
/// Start, Search and the other shell pop-ups sit in a z-order band above
/// every application window — no "always on top" flag gets the overlay
/// over them, which is why it used to open behind the taskbar search panel
/// where it could not be clicked. Taking the foreground makes such a pop-up
/// close itself; if it does not, it is closed with Escape once the user has
/// let go of the Windows key.
#[cfg(windows)]
fn raise_windows(app: &AppHandle, win: &WebviewWindow) {
    use platform::windows::focus;
    let Ok(hwnd) = win.hwnd() else {
        let _ = win.set_focus();
        return;
    };
    let handle = focus::WindowHandle::from_raw(hwnd.0 as isize);
    // Queued behind `show` on the UI thread, which owns the window.
    let _ = win.run_on_main_thread(move || {
        let raised = focus::bring_to_front(handle);
        trace(|| format!("brought to front: {raised}"));
    });

    let app = app.clone();
    let win = win.clone();
    tauri::async_runtime::spawn(async move {
        // Escape while Win is held would be Win+Esc, a different shortcut.
        for _ in 0..40 {
            if !focus::win_key_down() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
        tokio::time::sleep(Duration::from_millis(40)).await;
        if !win.is_visible().unwrap_or(false) || !focus::dismiss_shell_popup() {
            return;
        }
        trace(|| "closed a shell pop-up that stayed above the overlay".to_string());
        tokio::time::sleep(Duration::from_millis(80)).await;
        state(&app).mark_shown();
        let _ = win.run_on_main_thread(move || {
            focus::bring_to_front(handle);
        });
    });
}

/// On Wayland, unmap an overlay that is still mapped but not focused, so the
/// `show` that follows maps a brand-new toplevel.
///
/// Wayland compositors only let a client raise an *existing* window with an
/// activation token, and a desktop keybinding (`linvclip-ui --toggle`, run
/// by gsd-media-keys on GNOME) does not hand one over. Re-presenting the
/// still-mapped window was therefore refused: GNOME showed a "LinVClipBoard
/// is ready" notification and left the window where it was — typically on
/// the workspace the user had just left, since `visibleOnAllWorkspaces`
/// is X11-only. A freshly mapped window, on the other hand, is placed on
/// the current workspace and given the focus.
#[cfg(target_os = "linux")]
fn remap_if_stranded(win: &WebviewWindow) {
    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return;
    }
    let visible = win.is_visible().unwrap_or(false);
    let focused = win.is_focused().unwrap_or(false);
    if visible && !focused {
        trace(|| "mapped but unfocused on Wayland: remapping".to_string());
        let _ = win.hide();
    }
}

/// GNOME's Activities overview (the window/workspace canvas and its search)
/// is drawn by the shell above every window, so an overlay opened while it
/// is up maps behind it and cannot be used. Close the overview, like the
/// shell does itself when a window is activated from it, then take focus.
#[cfg(target_os = "linux")]
fn leave_gnome_overview(app: &AppHandle, win: &WebviewWindow) {
    if !crate::shortcut::gnome::is_gnome() {
        return;
    }
    let app = app.clone();
    let win = win.clone();
    tauri::async_runtime::spawn(async move {
        if !gnome_overview::close().await {
            return;
        }
        trace(|| "closed the GNOME overview".to_string());
        // Let the closing animation finish; the focus shuffle it causes must
        // not count as the user leaving the overlay.
        state(&app).mark_shown();
        tokio::time::sleep(Duration::from_millis(250)).await;
        if win.is_visible().unwrap_or(false) {
            state(&app).mark_shown();
            let _ = win.set_focus();
        }
    });
}

/// The `OverviewActive` property of GNOME Shell, through the `gdbus` tool
/// (part of GLib, so present wherever GNOME is).
#[cfg(target_os = "linux")]
mod gnome_overview {
    use std::time::Duration;

    const PROPERTY: [&str; 10] = [
        "call",
        "--session",
        "--dest",
        "org.gnome.Shell",
        "--object-path",
        "/org/gnome/Shell",
        "--method",
        "",
        "org.gnome.Shell",
        "OverviewActive",
    ];

    async fn gdbus(method: &str, value: Option<&str>) -> Option<String> {
        let mut args = PROPERTY.to_vec();
        args[7] = method;
        args.extend(value);
        let run = tokio::process::Command::new("gdbus")
            .args(&args)
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true)
            .output();
        match tokio::time::timeout(Duration::from_millis(800), run).await {
            Ok(Ok(out)) if out.status.success() => {
                Some(String::from_utf8_lossy(&out.stdout).into_owned())
            }
            _ => None,
        }
    }

    /// `gdbus` prints the property as `(<true>,)`.
    pub(super) fn is_active(output: &str) -> bool {
        output.contains("<true>")
    }

    /// Close the overview if it is open. Returns true when it was open.
    pub(super) async fn close() -> bool {
        let open = gdbus("org.freedesktop.DBus.Properties.Get", None)
            .await
            .is_some_and(|out| is_active(&out));
        open && gdbus("org.freedesktop.DBus.Properties.Set", Some("<false>"))
            .await
            .is_some()
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn parses_gdbus_output() {
            assert!(super::is_active("(<true>,)\n"));
            assert!(!super::is_active("(<false>,)\n"));
            assert!(!super::is_active(""));
        }
    }
}

/// Whether a pick can be pasted (or typed) into the window the overlay was
/// opened from. False on Windows when that was a shell pop-up, which is
/// gone by now — the keystroke would land in whatever window is behind.
pub fn has_paste_target(app: &AppHandle) -> bool {
    #[cfg(windows)]
    {
        !state(app).opened_over_shell.load(Ordering::SeqCst)
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        true
    }
}

/// Hide the overlay. With `restore_focus` the previously focused window gets
/// keyboard focus back (Windows does not reliably do that on its own for a
/// window that is hidden rather than closed).
pub fn hide(app: &AppHandle, restore_focus: bool) {
    let Some(win) = window(app) else { return };
    trace(|| format!("hide (restore_focus = {restore_focus})"));
    #[cfg(windows)]
    {
        let passive = state(app)
            .passive
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        if passive.is_some() {
            drop(passive); // removes the input hooks
            let _ = win.hide();
            let _ = win.set_focusable(true);
            // Focus never left the pop-up: there is nothing to give back.
            return;
        }
    }
    let _ = win.hide();
    #[cfg(windows)]
    if restore_focus {
        let previous = *state(app)
            .previous
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(previous) = previous {
            platform::windows::focus::restore_foreground(previous);
        }
    }
    #[cfg(not(windows))]
    let _ = restore_focus;
}

/// Show the overlay if it is hidden, hide it if it is visible.
pub fn toggle(app: &AppHandle) {
    if is_visible(app) {
        // Visible but behind another window (possible with `hide_on_blur`
        // off): bring it to the front instead of making it disappear. A
        // passive overlay never has the focus, yet it is in front.
        #[cfg(windows)]
        let in_front = is_passive(app);
        #[cfg(not(windows))]
        let in_front = false;
        let focused = in_front
            || window(app)
                .and_then(|w| w.is_focused().ok())
                .unwrap_or(true);
        if focused {
            hide(app, true);
        } else {
            show(app);
        }
        return;
    }
    let just_closed = state(app)
        .blur_hidden_at
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_some_and(|t| t.elapsed() < TOGGLE_DEBOUNCE);
    if !just_closed {
        show(app);
    }
}

/// How long a focus loss has to last before the overlay closes. Shorter
/// losses are the window system shuffling focus (a drag starting, a popup
/// of our own mapping), not the user going elsewhere.
const BLUR_CONFIRM: Duration = Duration::from_millis(140);

/// The overlay lost focus: close it like a popup, unless told to stay.
pub fn on_blur(app: &AppHandle) {
    if state(app).blur_is_drag() {
        trace(|| "focus lost: window is being dragged".to_string());
        return;
    }
    if !should_close_on_blur(app) {
        trace(|| "focus lost: ignored (pinned, settling or disabled)".to_string());
        return;
    }
    trace(|| "focus lost: will close unless focus returns".to_string());
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(BLUR_CONFIRM).await;
        let refocused = window(&app)
            .and_then(|w| w.is_focused().ok())
            .unwrap_or(false);
        let st = state(&app);
        let dragging = matches!(
            *st.drag.lock().unwrap_or_else(|e| e.into_inner()),
            Drag::Moving
        );
        if refocused || dragging || !should_close_on_blur(&app) {
            trace(|| format!("focus loss cancelled (refocused = {refocused})"));
            return;
        }
        *st.blur_hidden_at.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
        // The user already focused something else; do not pull focus back.
        hide(&app, false);
    });
}

fn should_close_on_blur(app: &AppHandle) -> bool {
    let st = state(app);
    if !st.ui().hide_on_blur || st.pinned.load(Ordering::SeqCst) || !is_visible(app) {
        return false;
    }
    let settling = st
        .shown_at
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_some_and(|t| t.elapsed() < BLUR_GRACE);
    !settling
}

/// The overlay has focus (again): a title-bar drag, if any, is over.
pub fn on_focus(app: &AppHandle) {
    trace(|| "focus gained".to_string());
    state(app).focus_returned();
}

/// Close the overlay after an item was put on the clipboard and paste it
/// into the app the user came from. Returns `"pasted"` when the paste
/// keystroke was sent, `"copied"` when the item is only on the clipboard.
pub async fn finish_paste(app: &AppHandle) -> &'static str {
    let auto_paste = state(app).ui().auto_paste && has_paste_target(app);
    hide(app, true);
    if !auto_paste {
        return "copied";
    }

    // Give the window manager time to hand focus to the previous window;
    // a keystroke sent earlier lands in the closing overlay.
    tokio::time::sleep(Duration::from_millis(if cfg!(windows) { 90 } else { 150 })).await;

    let sent = tokio::task::spawn_blocking(|| {
        use platform::InputSimulator;
        #[cfg(windows)]
        let simulator = platform::WindowsInputSimulator::new();
        #[cfg(unix)]
        let simulator = platform::UnixInputSimulator::new();
        simulator.simulate_paste_shortcut().is_ok()
    })
    .await
    .unwrap_or(false);

    if sent {
        "pasted"
    } else {
        "copied"
    }
}

/// Place the window according to `ui.window_position`:
/// `"mouse"` → just below the cursor, `"fixed"` → centred on the monitor
/// that holds the cursor. Always clamped to that monitor.
///
/// Wayland compositors do not let clients position their windows, so there
/// this is a no-op and the compositor decides.
fn position_window(window: &WebviewWindow, ui: &UiConfig) {
    let Ok(size) = window.outer_size() else {
        let _ = window.center();
        return;
    };
    let (w, h) = (size.width as i32, size.height as i32);

    let (Ok(cursor), Ok(monitors)) = (window.cursor_position(), window.available_monitors()) else {
        let _ = window.center();
        return;
    };
    let (cx, cy) = (cursor.x as i32, cursor.y as i32);

    let on_monitor = monitors.into_iter().find(|m| {
        let (p, s) = (m.position(), m.size());
        cx >= p.x && cx < p.x + s.width as i32 && cy >= p.y && cy < p.y + s.height as i32
    });
    let Some(monitor) = on_monitor else {
        let _ = window.center();
        return;
    };

    let (p, s) = (monitor.position(), monitor.size());
    let (right, bottom) = (p.x + s.width as i32, p.y + s.height as i32);
    let margin = 8;
    let (x, y) = if ui.window_position == "mouse" {
        // Below the cursor; above it when there is no room below.
        let below = cy + 20;
        let y = if below + h + margin > bottom {
            cy - h - 20
        } else {
            below
        };
        (cx - w / 2, y)
    } else {
        (
            p.x + (s.width as i32 - w) / 2,
            p.y + (s.height as i32 - h) / 2,
        )
    };
    // `max` last, so a window larger than the monitor stays anchored to its
    // top-left corner instead of being pushed off-screen.
    let x = x.min(right - w - margin).max(p.x + margin);
    let y = y.min(bottom - h - margin).max(p.y + margin);

    let _ = window.set_position(tauri::Position::Physical(tauri::PhysicalPosition { x, y }));
}

/// Load the UI section of the config for a fresh [`OverlayState`].
pub fn initial_ui() -> UiConfig {
    AppConfig::load().ui
}
