//! The global shortcut that opens the overlay.
//!
//! No single mechanism works everywhere, so the strategy depends on where
//! the app runs:
//!
//! * **Windows, shortcut contains the Win key** (the default `Super+V`): a
//!   low-level keyboard hook, because Windows reserves Win+V and refuses a
//!   normal hotkey registration for it.
//! * **Windows, other shortcuts** and **X11 desktops**: an ordinary global
//!   hotkey through the Tauri global-shortcut plugin.
//! * **GNOME** (X11 or Wayland): a GNOME custom keybinding that runs
//!   `linvclip-ui --toggle`. Wayland does not let applications grab keys, so
//!   the desktop has to own the binding.
//! * **Other Wayland compositors** (KDE, Hyprland, …): the XDG desktop
//!   portal's GlobalShortcuts interface — the desktop asks the user to
//!   confirm the shortcut once and then reports every press. Without the
//!   portal, the status tells the user to bind `linvclip-ui --toggle`.
//!
//! `ui.shortcut_backend` overrides the Linux choice: `"desktop"` always uses
//! the desktop's own keybinding, `"portal"` always the portal (on GNOME too).

use crate::overlay;
use platform::shortcut::Shortcut;
use serde::Serialize;
use std::sync::Mutex;
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

#[derive(Debug, Clone, Serialize)]
pub struct ShortcutStatus {
    /// Canonical spelling of the configured shortcut.
    pub shortcut: String,
    /// Whether pressing it will open the overlay.
    pub registered: bool,
    /// `"hook"`, `"hotkey"`, `"gnome"`, `"portal"` or `"manual"`.
    pub method: String,
    /// What went wrong, or what the user has to do, when not registered.
    pub message: Option<String>,
}

enum Active {
    /// Accelerator registered with the global-shortcut plugin.
    Hotkey(String),
    #[cfg(windows)]
    Hook(#[allow(dead_code)] platform::windows::hotkey::HookHotkey),
    /// Owned by the desktop environment; nothing to undo in this process.
    #[cfg(unix)]
    Desktop,
    /// Bound through the desktop portal; dropping it releases the binding.
    #[cfg(target_os = "linux")]
    Portal(#[allow(dead_code)] crate::portal::PortalShortcut),
}

#[derive(Default)]
pub struct ShortcutManager {
    active: Mutex<Option<Active>>,
    status: Mutex<Option<ShortcutStatus>>,
    /// Bumped by every `apply`, so a portal answer that arrives after the
    /// shortcut was changed again is discarded.
    generation: std::sync::atomic::AtomicU64,
}

impl ShortcutManager {
    pub fn status(&self) -> Option<ShortcutStatus> {
        self.status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

/// Register `text` as the global shortcut, replacing the previous one.
/// `Err` means the text is not a valid shortcut; a valid shortcut that could
/// not be registered is reported through `ShortcutStatus::registered`.
pub fn apply(app: &AppHandle, text: &str) -> Result<ShortcutStatus, String> {
    let shortcut = Shortcut::parse(text).map_err(|e| e.to_string())?;
    let manager = app.state::<ShortcutManager>();

    // Release the previous registration first.
    let previous = manager
        .active
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
    if let Some(Active::Hotkey(accelerator)) = &previous {
        let _ = app.global_shortcut().unregister(accelerator.as_str());
    }
    drop(previous); // dropping a hook uninstalls it
    let generation = manager
        .generation
        .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        + 1;

    let (active, registered, method, message) = register(app, &shortcut, generation);

    let status = ShortcutStatus {
        shortcut: shortcut.canonical(),
        registered,
        method: method.to_string(),
        message,
    };
    *manager.active.lock().unwrap_or_else(|e| e.into_inner()) = active;
    *manager.status.lock().unwrap_or_else(|e| e.into_inner()) = Some(status.clone());
    // Settings shows the status; a re-registration triggered by saving the
    // config (not by `set_shortcut`) must reach it too.
    let _ = tauri::Emitter::emit(app, "shortcut-status", status.clone());
    Ok(status)
}

type Registration = (Option<Active>, bool, &'static str, Option<String>);

fn register_hotkey(app: &AppHandle, shortcut: &Shortcut) -> Result<Active, String> {
    let accelerator = shortcut.accelerator();
    app.global_shortcut()
        .on_shortcut(accelerator.as_str(), |app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                overlay::toggle(app);
            }
        })
        .map(|()| Active::Hotkey(accelerator))
        .map_err(|e| e.to_string())
}

#[cfg(windows)]
fn register(app: &AppHandle, shortcut: &Shortcut, _generation: u64) -> Registration {
    use platform::windows::hotkey::HookHotkey;

    let install_hook = |app: &AppHandle| {
        let handle = app.clone();
        HookHotkey::install(shortcut, move || {
            // The hook procedure must return immediately; do the window
            // work on the async runtime.
            let handle = handle.clone();
            tauri::async_runtime::spawn(async move { overlay::toggle(&handle) });
        })
    };

    if shortcut.superkey {
        return match install_hook(app) {
            Ok(hook) => (Some(Active::Hook(hook)), true, "hook", None),
            Err(e) => (None, false, "hook", Some(e.to_string())),
        };
    }

    match register_hotkey(app, shortcut) {
        Ok(active) => (Some(active), true, "hotkey", None),
        // Another program owns the combination: take it with the hook.
        Err(hotkey_error) => match install_hook(app) {
            Ok(hook) => (Some(Active::Hook(hook)), true, "hook", None),
            Err(_) => (None, false, "hotkey", Some(hotkey_error)),
        },
    }
}

#[cfg(unix)]
fn register(app: &AppHandle, shortcut: &Shortcut, generation: u64) -> Registration {
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
    let backend = app.state::<overlay::OverlayState>().ui().shortcut_backend;
    let use_portal = match backend.as_str() {
        "portal" => true,
        "desktop" => false,
        // GNOME's own keybinding is proven and needs no confirmation dialog.
        _ => wayland && !gnome::is_gnome(),
    };

    #[cfg(target_os = "linux")]
    if use_portal {
        return register_portal(app, shortcut, generation);
    }
    #[cfg(not(target_os = "linux"))]
    let _ = (use_portal, generation);

    register_desktop(app, shortcut)
}

/// The desktop's own keybinding (GNOME), an X11 hotkey, or instructions.
#[cfg(unix)]
fn register_desktop(app: &AppHandle, shortcut: &Shortcut) -> Registration {
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();

    if gnome::is_gnome() {
        return match gnome::bind(
            &gnome::Gsettings,
            shortcut,
            &toggle_command(),
            &gnome::binding_id(),
            &gnome::TrayClaim::current(),
        ) {
            Ok(()) => (Some(Active::Desktop), true, "gnome", None),
            Err(e) => (
                None,
                false,
                "gnome",
                Some(format!(
                    "Could not create the GNOME keyboard shortcut ({e}). Add one in Settings → Keyboard → Custom Shortcuts with the command: {}",
                    toggle_command()
                )),
            ),
        };
    }

    if wayland {
        // Best effort: reaches us only while an XWayland window has focus.
        let active = register_hotkey(app, shortcut).ok();
        return (
            active,
            false,
            "manual",
            Some(format!(
                "Wayland does not let applications register global shortcuts. Bind {} to this command in your compositor or desktop keyboard settings: {}",
                shortcut.canonical(),
                toggle_command()
            )),
        );
    }

    match register_hotkey(app, shortcut) {
        Ok(active) => (Some(active), true, "hotkey", None),
        Err(e) => (
            None,
            false,
            "hotkey",
            Some(format!(
                "{} is already used by another program ({e}). Choose a different shortcut.",
                shortcut.canonical()
            )),
        ),
    }
}

/// Bind the shortcut through the desktop portal. The desktop may first ask
/// the user to confirm it, so the answer arrives later: until then the status
/// says so, and when it comes the status is updated and announced with a
/// `shortcut-status` event. If the portal fails, falls back to
/// [`register_desktop`].
#[cfg(target_os = "linux")]
fn register_portal(app: &AppHandle, shortcut: &Shortcut, generation: u64) -> Registration {
    // A GNOME keybinding left from the other method would toggle the
    // overlay a second time on every press — open, then close at once.
    if gnome::is_gnome() {
        let _ = gnome::unbind(&gnome::Gsettings, &gnome::binding_id());
        // GNOME Shell's own Super+V would still win over the portal's.
        let _ = gnome::adjust_message_tray(
            &gnome::Gsettings,
            &shortcut.gtk_accelerator(),
            &gnome::TrayClaim::current(),
        );
    }

    let app = app.clone();
    let requested = shortcut.clone();
    tauri::async_runtime::spawn(async move {
        let handle = app.clone();
        let result = crate::portal::bind(&requested, move || {
            let handle = handle.clone();
            // Signals arrive on the D-Bus task; do window work elsewhere.
            tauri::async_runtime::spawn(async move { overlay::toggle(&handle) });
        })
        .await;

        let manager = app.state::<ShortcutManager>();
        if manager.generation.load(std::sync::atomic::Ordering::SeqCst) != generation {
            return; // the shortcut was changed meanwhile; drop this binding
        }
        let (active, registered, method, message) = match result {
            Ok((binding, assigned)) => {
                let message = (!assigned.eq_ignore_ascii_case(&requested.portal_trigger()))
                    .then(|| format!("Your desktop assigned the shortcut: {assigned}"));
                (Some(Active::Portal(binding)), true, "portal", message)
            }
            Err(e) => {
                let (active, registered, method, fallback) = register_desktop(&app, &requested);
                let message = match fallback {
                    Some(m) => Some(format!("Desktop portal: {e}. {m}")),
                    None if registered => None,
                    None => Some(format!("Desktop portal: {e}")),
                };
                (active, registered, method, message)
            }
        };
        let status = ShortcutStatus {
            shortcut: requested.canonical(),
            registered,
            method: method.to_string(),
            message,
        };
        *manager.active.lock().unwrap_or_else(|e| e.into_inner()) = active;
        *manager.status.lock().unwrap_or_else(|e| e.into_inner()) = Some(status.clone());
        let _ = tauri::Emitter::emit(&app, "shortcut-status", status);
    });

    (
        None,
        false,
        "portal",
        Some("Confirm the shortcut in the dialog your desktop shows.".to_string()),
    )
}

/// The command a desktop keybinding has to run to toggle the overlay.
#[cfg(unix)]
pub fn toggle_command() -> String {
    let exe = std::env::current_exe()
        .ok()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| "linvclip-ui".to_string());
    let exe = if exe.contains(|c: char| c.is_whitespace() || c == '\'') {
        format!("'{}'", exe.replace('\'', r"'\''"))
    } else {
        exe
    };
    let instance = shared::config::instance_suffix();
    if instance.is_empty() {
        format!("{} --toggle", exe)
    } else {
        format!(
            "env {}={} {} --toggle",
            shared::config::INSTANCE_ENV,
            instance.trim_start_matches('-'),
            exe
        )
    }
}

/// GNOME custom keybindings, written through the `gsettings` tool.
#[cfg(unix)]
pub mod gnome {
    use platform::shortcut::Shortcut;

    const MEDIA_KEYS: &str = "org.gnome.settings-daemon.plugins.media-keys";
    const CUSTOM_BINDING: &str = "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding";
    const CUSTOM_ROOT: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings";
    const SHELL_KEYS: &str = "org.gnome.shell.keybindings";
    /// GNOME Shell binds Super+V (and Super+M) to the notification list.
    const MESSAGE_TRAY: &str = "toggle-message-tray";

    /// Something that can run `gsettings <args>` and return its output.
    pub trait Runner {
        fn run(&self, args: &[&str]) -> Result<String, String>;
    }

    pub struct Gsettings;

    impl Runner for Gsettings {
        fn run(&self, args: &[&str]) -> Result<String, String> {
            let out = std::process::Command::new("gsettings")
                .args(args)
                .stdin(std::process::Stdio::null())
                .output()
                .map_err(|e| format!("gsettings: {e}"))?;
            if out.status.success() {
                Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
            } else {
                Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
            }
        }
    }

    /// True on GNOME Shell and the desktops that share its settings daemon.
    pub fn is_gnome() -> bool {
        std::env::var("XDG_CURRENT_DESKTOP")
            .unwrap_or_default()
            .to_ascii_lowercase()
            .split(':')
            .any(|d| matches!(d, "gnome" | "unity" | "budgie"))
    }

    /// Name of our entry under the custom-keybindings root. A named test
    /// instance gets its own entry so it never replaces the real one.
    pub fn binding_id() -> String {
        format!("linvclipboard{}", shared::config::instance_suffix())
    }

    /// Parse a GVariant string array as printed by gsettings
    /// (`['a', 'b']`, `@as []`).
    pub fn parse_strv(text: &str) -> Vec<String> {
        let mut items = Vec::new();
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            if c != '\'' && c != '"' {
                continue;
            }
            let quote = c;
            let mut item = String::new();
            while let Some(c) = chars.next() {
                match c {
                    '\\' => {
                        if let Some(escaped) = chars.next() {
                            item.push(escaped);
                        }
                    }
                    c if c == quote => break,
                    c => item.push(c),
                }
            }
            items.push(item);
        }
        items
    }

    /// Quote `s` as a GVariant string literal.
    pub fn quote(s: &str) -> String {
        format!("'{}'", s.replace('\\', r"\\").replace('\'', r"\'"))
    }

    pub fn format_strv(items: &[String]) -> String {
        if items.is_empty() {
            "@as []".to_string()
        } else {
            format!(
                "[{}]",
                items
                    .iter()
                    .map(|i| quote(i))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }
    }

    /// Remembers whether this instance took Super+V away from GNOME Shell's
    /// notification list, so that only that instance ever gives it back.
    ///
    /// Without it, *any* LinVClipBoard process bound to another shortcut —
    /// a second test instance, an old build — restored the shell default
    /// and so handed Super+V back to the notification list while the real
    /// instance was still bound to it: pressing Super+V then opened the
    /// notification list (showing e.g. "LinVClipBoard is ready") instead of
    /// the clipboard.
    pub struct TrayClaim {
        /// Present while this instance holds Super+V.
        pub marker: std::path::PathBuf,
        /// Versions before the marker existed took the key without leaving
        /// one; the default instance may still give such a key back.
        pub legacy: bool,
    }

    impl TrayClaim {
        /// The claim of the running instance, kept in its config directory.
        pub fn current() -> Self {
            let marker =
                shared::config::AppConfig::config_path().with_file_name("gnome-super-v-claimed");
            Self {
                marker,
                legacy: shared::config::instance_suffix().is_empty(),
            }
        }

        fn claimed(&self) -> bool {
            self.marker.exists()
        }

        fn set_claimed(&self, claimed: bool) {
            if claimed {
                if let Some(dir) = self.marker.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let _ = std::fs::write(&self.marker, b"");
            } else {
                let _ = std::fs::remove_file(&self.marker);
            }
        }
    }

    /// Create or update the custom keybinding `id` so that `shortcut` runs
    /// `command`.
    pub fn bind(
        runner: &dyn Runner,
        shortcut: &Shortcut,
        command: &str,
        id: &str,
        claim: &TrayClaim,
    ) -> Result<(), String> {
        let path = format!("{CUSTOM_ROOT}/{id}/");
        let accelerator = shortcut.gtk_accelerator();
        adjust_message_tray(runner, &accelerator, claim)?;

        let schema = format!("{CUSTOM_BINDING}:{path}");
        runner.run(&["set", &schema, "name", &quote("LinVClipBoard")])?;
        runner.run(&["set", &schema, "command", &quote(command)])?;
        runner.run(&["set", &schema, "binding", &quote(&accelerator)])?;

        // Register the entry in the list last, once it is fully defined.
        let mut list = parse_strv(&runner.run(&["get", MEDIA_KEYS, "custom-keybindings"])?);
        if !list.contains(&path) {
            list.push(path);
            runner.run(&["set", MEDIA_KEYS, "custom-keybindings", &format_strv(&list)])?;
        }
        Ok(())
    }

    /// Remove the custom keybinding `id`, if it exists.
    pub fn unbind(runner: &dyn Runner, id: &str) -> Result<(), String> {
        let path = format!("{CUSTOM_ROOT}/{id}/");
        let list = parse_strv(&runner.run(&["get", MEDIA_KEYS, "custom-keybindings"])?);
        if !list.contains(&path) {
            return Ok(());
        }
        let kept: Vec<String> = list.into_iter().filter(|p| *p != path).collect();
        runner.run(&["set", MEDIA_KEYS, "custom-keybindings", &format_strv(&kept)])?;
        let schema = format!("{CUSTOM_BINDING}:{path}");
        for key in ["name", "command", "binding"] {
            let _ = runner.run(&["reset", &schema, key]);
        }
        Ok(())
    }

    /// Take Super+V from GNOME Shell's notification list when `accelerator`
    /// is Super+V; give it back when this instance took it earlier and the
    /// shortcut is now something else.
    pub fn adjust_message_tray(
        runner: &dyn Runner,
        accelerator: &str,
        claim: &TrayClaim,
    ) -> Result<(), String> {
        // GNOME Shell's own Super+V binding wins over a custom one, so it
        // has to give the key up; Super+M keeps opening the notification list.
        if accelerator.eq_ignore_ascii_case("<Super>v") {
            let current = parse_strv(&runner.run(&["get", SHELL_KEYS, MESSAGE_TRAY])?);
            let kept: Vec<String> = current
                .iter()
                .filter(|b| !b.eq_ignore_ascii_case("<Super>v"))
                .cloned()
                .collect();
            if kept.len() != current.len() {
                runner.run(&["set", SHELL_KEYS, MESSAGE_TRAY, &format_strv(&kept)])?;
            }
            claim.set_claimed(true);
        } else if claim.claimed() || claim.legacy {
            // Moving away from Super+V: give the key back if we took it
            // (only Super+M left means the default lost exactly Super+V).
            if let Ok(current) = runner.run(&["get", SHELL_KEYS, MESSAGE_TRAY]) {
                let current = parse_strv(&current);
                if current.len() == 1 && current[0].eq_ignore_ascii_case("<Super>m") {
                    let _ = runner.run(&["reset", SHELL_KEYS, MESSAGE_TRAY]);
                }
            }
            claim.set_claimed(false);
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::cell::RefCell;
        use std::collections::HashMap;

        /// An in-memory stand-in for the gsettings database.
        #[derive(Default)]
        struct Fake {
            values: RefCell<HashMap<String, String>>,
            log: RefCell<Vec<String>>,
        }

        impl Runner for Fake {
            fn run(&self, args: &[&str]) -> Result<String, String> {
                self.log.borrow_mut().push(args.join(" "));
                let key = format!("{} {}", args[1], args[2]);
                match args[0] {
                    "get" => Ok(self
                        .values
                        .borrow()
                        .get(&key)
                        .cloned()
                        .unwrap_or_else(|| "@as []".into())),
                    "set" => {
                        self.values.borrow_mut().insert(key, args[3].to_string());
                        Ok(String::new())
                    }
                    "reset" => {
                        self.values.borrow_mut().remove(&key);
                        Ok(String::new())
                    }
                    other => Err(format!("unexpected {other}")),
                }
            }
        }

        /// A claim marker in a fresh temporary directory.
        fn claim_in(name: &str, legacy: bool) -> TrayClaim {
            let dir = std::env::temp_dir().join(format!(
                "linvclip-claim-{}-{}",
                std::process::id(),
                name
            ));
            let _ = std::fs::remove_dir_all(&dir);
            TrayClaim {
                marker: dir.join("claimed"),
                legacy,
            }
        }

        const LIST_KEY: &str = "org.gnome.settings-daemon.plugins.media-keys custom-keybindings";
        const TRAY_KEY: &str = "org.gnome.shell.keybindings toggle-message-tray";

        #[test]
        fn strv_round_trips() {
            assert!(parse_strv("@as []").is_empty());
            assert_eq!(parse_strv("['/a/', '/b c/']"), vec!["/a/", "/b c/"]);
            assert_eq!(parse_strv(r"['it\'s']"), vec!["it's"]);
            let items = vec!["/x/".to_string(), "it's".to_string()];
            assert_eq!(parse_strv(&format_strv(&items)), items);
            assert_eq!(format_strv(&[]), "@as []");
        }

        #[test]
        fn bind_adds_entry_once_and_keeps_existing_bindings() {
            let claim = claim_in("entry", true);
            let fake = Fake::default();
            fake.values
                .borrow_mut()
                .insert(LIST_KEY.into(), "['/other/custom0/']".into());
            let shortcut = Shortcut::parse("Ctrl+/").unwrap();

            bind(
                &fake,
                &shortcut,
                "/usr/bin/linvclip-ui --toggle",
                "linvclipboard",
                &claim,
            )
            .unwrap();
            bind(
                &fake,
                &shortcut,
                "/usr/bin/linvclip-ui --toggle",
                "linvclipboard",
                &claim,
            )
            .unwrap();

            let ours = format!("{CUSTOM_ROOT}/linvclipboard/");
            let list = parse_strv(&fake.values.borrow()[LIST_KEY]);
            assert_eq!(list, vec!["/other/custom0/".to_string(), ours.clone()]);

            let schema = format!("{CUSTOM_BINDING}:{ours}");
            let values = fake.values.borrow();
            assert_eq!(values[&format!("{schema} binding")], "'<Control>slash'");
            assert_eq!(
                values[&format!("{schema} command")],
                "'/usr/bin/linvclip-ui --toggle'"
            );
            assert_eq!(values[&format!("{schema} name")], "'LinVClipBoard'");
        }

        #[test]
        fn super_v_is_taken_from_the_shell_and_given_back() {
            let claim = claim_in("give-back", false);
            let fake = Fake::default();
            fake.values
                .borrow_mut()
                .insert(TRAY_KEY.into(), "['<Super>v', '<Super>m']".into());

            bind(
                &fake,
                &Shortcut::parse("Super+V").unwrap(),
                "x --toggle",
                "linvclipboard",
                &claim,
            )
            .unwrap();
            assert_eq!(fake.values.borrow()[TRAY_KEY], "['<Super>m']");

            // Switching to another shortcut restores the shell default.
            bind(
                &fake,
                &Shortcut::parse("Ctrl+/").unwrap(),
                "x --toggle",
                "linvclipboard",
                &claim,
            )
            .unwrap();
            assert!(!fake.values.borrow().contains_key(TRAY_KEY));
            assert!(!claim.marker.exists());
        }

        #[test]
        fn unbind_removes_only_our_entry() {
            let claim = claim_in("unbind", false);
            let fake = Fake::default();
            fake.values
                .borrow_mut()
                .insert(LIST_KEY.into(), "['/other/custom0/']".into());
            let shortcut = Shortcut::parse("Ctrl+/").unwrap();
            bind(&fake, &shortcut, "x --toggle", "linvclipboard", &claim).unwrap();

            unbind(&fake, "linvclipboard").unwrap();
            assert_eq!(
                parse_strv(&fake.values.borrow()[LIST_KEY]),
                vec!["/other/custom0/".to_string()]
            );
            // Nothing to do the second time.
            unbind(&fake, "linvclipboard").unwrap();
        }

        #[test]
        fn an_instance_that_never_took_super_v_does_not_give_it_back() {
            // The real instance holds Super+V; a second (test) instance bound
            // to another key must not hand Super+V back to the shell.
            let holder = claim_in("holder", true);
            let other = claim_in("other", false);
            let fake = Fake::default();
            fake.values
                .borrow_mut()
                .insert(TRAY_KEY.into(), "['<Super>v', '<Super>m']".into());

            let super_v = Shortcut::parse("Super+V").unwrap();
            bind(&fake, &super_v, "a --toggle", "linvclipboard", &holder).unwrap();
            let ctrl_slash = Shortcut::parse("Ctrl+/").unwrap();
            bind(
                &fake,
                &ctrl_slash,
                "b --toggle",
                "linvclipboard-test",
                &other,
            )
            .unwrap();

            assert_eq!(fake.values.borrow()[TRAY_KEY], "['<Super>m']");
            assert!(holder.marker.exists());
            assert!(!fake.log.borrow().iter().any(|l| l.starts_with("reset")));
        }

        #[test]
        fn a_user_customised_tray_binding_is_left_alone() {
            let claim = claim_in("customised", true);
            let fake = Fake::default();
            fake.values
                .borrow_mut()
                .insert(TRAY_KEY.into(), "['<Super>n']".into());
            bind(
                &fake,
                &Shortcut::parse("Ctrl+/").unwrap(),
                "x --toggle",
                "linvclipboard",
                &claim,
            )
            .unwrap();
            assert_eq!(fake.values.borrow()[TRAY_KEY], "['<Super>n']");
            assert!(!fake.log.borrow().iter().any(|l| l.starts_with("reset")));
        }
    }
}
