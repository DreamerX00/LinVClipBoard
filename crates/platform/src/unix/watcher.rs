//! Clipboard change notification on X11 (including XWayland) via XFixes.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use x11rb::connection::Connection;
use x11rb::protocol::xfixes::{ConnectionExt as _, SelectionEventMask};
use x11rb::protocol::xproto::{ConnectionExt as _, CreateWindowAux, WindowClass};
use x11rb::protocol::Event;

/// Tells the clipboard monitor *when* the clipboard changed, so it does not
/// have to read (and for images: decode and hash) the whole clipboard several
/// times a second just to find out that nothing happened.
///
/// On X11 the X server reports every change of the CLIPBOARD selection owner.
/// That is only trustworthy when the clipboard backend itself goes through
/// X11: a plain X11 session, or GNOME on Wayland (no data-control protocol,
/// so clipboard access runs through XWayland and Mutter mirrors every Wayland
/// copy into the X selection). On wlroots/KDE Wayland the X selection is only
/// synced while an X11 window has focus, so there [`generation`] returns
/// `None` and the monitor keeps polling.
///
/// [`generation`]: ClipboardWatcher::generation
pub struct ClipboardWatcher {
    state: Option<Arc<State>>,
}

struct State {
    generation: AtomicU64,
    alive: AtomicBool,
    /// Number of times a connection to the display server was established.
    connections: AtomicU64,
}

impl Default for ClipboardWatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl ClipboardWatcher {
    pub fn new() -> Self {
        if !x11_notifications_are_reliable() {
            tracing::info!("Clipboard change notifications unavailable; polling");
            return Self { state: None };
        }

        let state = Arc::new(State {
            // Start at 1 so the very first poll captures the current clipboard.
            generation: AtomicU64::new(1),
            alive: AtomicBool::new(false),
            connections: AtomicU64::new(0),
        });
        let thread_state = Arc::clone(&state);
        let spawned = std::thread::Builder::new()
            .name("clipboard-watcher".to_string())
            .spawn(move || loop {
                match watch(&thread_state) {
                    Ok(()) => {}
                    Err(e) => tracing::debug!("X11 clipboard watcher: {}", e),
                }
                // Connection lost or never made (X server not up yet): make
                // the monitor fall back to polling and retry later.
                thread_state.alive.store(false, Ordering::SeqCst);
                std::thread::sleep(Duration::from_secs(5));
            });
        match spawned {
            Ok(_) => Self { state: Some(state) },
            Err(e) => {
                tracing::warn!("Could not start clipboard watcher thread: {}", e);
                Self { state: None }
            }
        }
    }

    /// A counter that increases whenever the clipboard changes, or `None`
    /// when changes cannot be observed (the caller must then poll contents).
    pub fn generation(&self) -> Option<u64> {
        let state = self.state.as_ref()?;
        state
            .alive
            .load(Ordering::SeqCst)
            .then(|| state.generation.load(Ordering::SeqCst))
    }
}

impl ClipboardWatcher {
    /// How many times the watcher has connected to the display server. A
    /// value that grows means the display server went away and came back —
    /// connections made before that are dead for good.
    pub fn connection_epoch(&self) -> u64 {
        self.state
            .as_ref()
            .map_or(0, |state| state.connections.load(Ordering::SeqCst))
    }
}

fn x11_notifications_are_reliable() -> bool {
    if std::env::var_os("DISPLAY").is_none() {
        return false;
    }
    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return true; // real X11 session
    }
    // Wayland session: only compositors without data-control mirror every
    // copy into XWayland. That is GNOME Shell (Mutter) and its derivatives.
    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_ascii_lowercase();
    desktop
        .split(':')
        .any(|d| d == "gnome" || d == "unity" || d == "budgie")
}

fn watch(state: &State) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let (conn, screen_num) = x11rb::connect(None)?;
    conn.xfixes_query_version(5, 0)?.reply()?;

    let root = conn.setup().roots[screen_num].root;
    let window = conn.generate_id()?;
    conn.create_window(
        x11rb::COPY_DEPTH_FROM_PARENT,
        window,
        root,
        0,
        0,
        1,
        1,
        0,
        WindowClass::INPUT_ONLY,
        x11rb::COPY_FROM_PARENT,
        &CreateWindowAux::new(),
    )?;
    let clipboard = conn.intern_atom(false, b"CLIPBOARD")?.reply()?.atom;
    conn.xfixes_select_selection_input(
        window,
        clipboard,
        SelectionEventMask::SET_SELECTION_OWNER
            | SelectionEventMask::SELECTION_WINDOW_DESTROY
            | SelectionEventMask::SELECTION_CLIENT_CLOSE,
    )?;
    conn.flush()?;

    // Anything copied while we were disconnected counts as a change.
    state.generation.fetch_add(1, Ordering::SeqCst);
    state.connections.fetch_add(1, Ordering::SeqCst);
    state.alive.store(true, Ordering::SeqCst);
    tracing::info!("Clipboard change notifications active (X11 XFixes)");

    loop {
        if let Event::XfixesSelectionNotify(_) = conn.wait_for_event()? {
            state.generation.fetch_add(1, Ordering::SeqCst);
        }
    }
}
