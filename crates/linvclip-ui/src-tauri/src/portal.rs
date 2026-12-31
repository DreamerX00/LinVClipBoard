//! The global shortcut through the XDG desktop portal
//! (`org.freedesktop.portal.GlobalShortcuts`).
//!
//! Wayland does not let applications grab keys themselves. The portal is the
//! standard way to ask the desktop for a system-wide shortcut: the app
//! proposes a trigger, the desktop asks the user to confirm (or pick another
//! one) and from then on reports each press with an `Activated` signal. It is
//! implemented by GNOME 48+, KDE Plasma 5.27+, Hyprland and others, which
//! makes it the one mechanism that works across compositors.
//!
//! The session lives as long as the D-Bus connection: dropping
//! [`PortalShortcut`] stops the listener and the desktop releases the key.

use std::collections::HashMap;
use std::time::Duration;

use futures_util::StreamExt;
use platform::shortcut::Shortcut;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};
use zbus::Connection;

/// Our only shortcut in the portal session.
const SHORTCUT_ID: &str = "toggle-overlay";
/// How long the user gets to answer the desktop's confirmation dialog.
const DIALOG_TIMEOUT: Duration = Duration::from_secs(120);

#[zbus::proxy(
    interface = "org.freedesktop.portal.GlobalShortcuts",
    default_service = "org.freedesktop.portal.Desktop",
    default_path = "/org/freedesktop/portal/desktop"
)]
trait GlobalShortcuts {
    fn create_session(&self, options: HashMap<&str, Value<'_>>) -> zbus::Result<OwnedObjectPath>;

    fn bind_shortcuts(
        &self,
        session_handle: &ObjectPath<'_>,
        shortcuts: &[(&str, HashMap<&str, Value<'_>>)],
        parent_window: &str,
        options: HashMap<&str, Value<'_>>,
    ) -> zbus::Result<OwnedObjectPath>;

    #[zbus(signal)]
    fn activated(
        &self,
        session_handle: ObjectPath<'_>,
        shortcut_id: &str,
        timestamp: u64,
        options: HashMap<&str, OwnedValue>,
    ) -> zbus::Result<()>;

    #[zbus(property)]
    fn version(&self) -> zbus::Result<u32>;
}

#[zbus::proxy(
    interface = "org.freedesktop.portal.Request",
    default_service = "org.freedesktop.portal.Desktop"
)]
trait Request {
    #[zbus(signal)]
    fn response(&self, response: u32, results: HashMap<&str, OwnedValue>) -> zbus::Result<()>;
}

#[zbus::proxy(
    interface = "org.freedesktop.host.portal.Registry",
    default_service = "org.freedesktop.portal.Desktop",
    default_path = "/org/freedesktop/portal/desktop"
)]
trait Registry {
    fn register(&self, app_id: &str, options: HashMap<&str, Value<'_>>) -> zbus::Result<()>;
}

/// The app id the portal knows us by. It has to be the name of an installed
/// `.desktop` file — the portal refuses to register an id it has no desktop
/// entry for ("App info not found") and refuses a session without an id
/// ("An app id is required"). The packages install `linvclipboard.desktop`.
/// Named test instances get their own id, so their shortcut never replaces
/// the real one.
pub fn app_id() -> String {
    format!("linvclipboard{}", shared::config::instance_suffix())
}

/// Directories searched for `.desktop` files, most specific first.
fn application_dirs() -> Vec<std::path::PathBuf> {
    let mut dirs = vec![dirs::data_dir().unwrap_or_default().join("applications")];
    let system = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_string());
    dirs.extend(
        system
            .split(':')
            .filter(|d| !d.is_empty())
            .map(|d| std::path::Path::new(d).join("applications")),
    );
    dirs
}

/// Make sure a desktop entry named after `id` exists, writing a hidden one
/// to `~/.local/share/applications` when none does (a development build, a
/// named instance, a tarball run in place). Without it the portal will not
/// accept the app.
fn ensure_desktop_entry(id: &str) -> Result<(), String> {
    let file = format!("{id}.desktop");
    if application_dirs()
        .iter()
        .any(|dir| dir.join(&file).is_file())
    {
        return Ok(());
    }
    let dir = application_dirs().remove(0);
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut exec = exe
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    if exec.contains(char::is_whitespace) {
        exec = format!("\"{exec}\"");
    }
    let instance = shared::config::instance_suffix();
    let env = if instance.is_empty() {
        String::new()
    } else {
        format!(
            "env {}={} ",
            shared::config::INSTANCE_ENV,
            instance.trim_start_matches('-')
        )
    };
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName=LinVClipBoard{instance}\n\
         Comment=Clipboard history\nExec={env}{exec}\nIcon=linvclipboard\n\
         Terminal=false\nNoDisplay=true\n"
    );
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(&file), entry).map_err(|e| e.to_string())
}

/// Object path on which the portal answers the request with `token`
/// (`/org/freedesktop/portal/desktop/request/<sender>/<token>`).
fn request_path(unique_name: &str, token: &str) -> String {
    let sender = unique_name.trim_start_matches(':').replace('.', "_");
    format!("/org/freedesktop/portal/desktop/request/{sender}/{token}")
}

fn token(kind: &str) -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    format!(
        "linvclip_{kind}_{}_{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

/// Call a portal method that answers through a `Request` object and wait for
/// its `Response`. Subscribes *before* calling, so the answer cannot be missed.
async fn request<F, Fut>(
    connection: &Connection,
    kind: &str,
    timeout: Duration,
    call: F,
) -> Result<HashMap<String, OwnedValue>, String>
where
    F: FnOnce(String) -> Fut,
    Fut: std::future::Future<Output = zbus::Result<OwnedObjectPath>>,
{
    let handle_token = token(kind);
    let unique = connection
        .unique_name()
        .ok_or("no D-Bus unique name")?
        .to_string();
    let path = request_path(&unique, &handle_token);
    let proxy = RequestProxy::builder(connection)
        .path(path)
        .map_err(|e| e.to_string())?
        .build()
        .await
        .map_err(|e| e.to_string())?;
    let mut responses = proxy.receive_response().await.map_err(|e| e.to_string())?;

    call(handle_token).await.map_err(|e| e.to_string())?;

    let response = tokio::time::timeout(timeout, responses.next())
        .await
        .map_err(|_| format!("the desktop did not answer the {kind} request"))?
        .ok_or("the portal closed the request")?;
    let args = response.args().map_err(|e| e.to_string())?;
    match args.response {
        0 => Ok(args
            .results
            .iter()
            .map(|(k, v)| {
                (
                    k.to_string(),
                    v.try_clone().unwrap_or_else(|_| OwnedValue::from(0u32)),
                )
            })
            .collect()),
        1 => Err("the shortcut was not confirmed".to_string()),
        _ => Err(format!("the desktop refused the {kind} request")),
    }
}

/// A shortcut bound through the portal. Dropping it releases the shortcut.
pub struct PortalShortcut {
    listener: tauri::async_runtime::JoinHandle<()>,
}

impl Drop for PortalShortcut {
    fn drop(&mut self) {
        // The task owns the connection; ending it closes the session.
        self.listener.abort();
    }
}

/// Ask the desktop to bind `shortcut`; `on_press` runs for every press.
/// Resolves once the desktop has answered (the user may first have to
/// confirm the shortcut in a dialog). Returns the trigger the desktop
/// actually assigned, which may differ from the proposed one.
pub async fn bind<F>(shortcut: &Shortcut, on_press: F) -> Result<(PortalShortcut, String), String>
where
    F: Fn() + Send + Sync + 'static,
{
    let connection = Connection::session()
        .await
        .map_err(|e| format!("no D-Bus session: {e}"))?;

    // Host (non-Flatpak) apps have to say who they are before using portals
    // that are tied to an app: GNOME refuses the session otherwise. Portals
    // older than the registry identify host apps by other means, so a
    // missing registry is not fatal; a refused registration is reported.
    let id = app_id();
    if let Err(e) = ensure_desktop_entry(&id) {
        return Err(format!(
            "could not create the desktop entry {id}.desktop: {e}"
        ));
    }
    if let Ok(registry) = RegistryProxy::new(&connection).await {
        // A desktop entry written a moment ago is only noticed once the
        // portal's file monitor fires ("App info not found" until then).
        let mut attempt = 0;
        loop {
            let Err(e) = registry.register(&id, HashMap::new()).await else {
                break;
            };
            let missing = matches!(
                &e,
                zbus::Error::MethodError(name, _, _)
                    if name.as_str() == "org.freedesktop.DBus.Error.UnknownMethod"
                        || name.as_str() == "org.freedesktop.DBus.Error.UnknownInterface"
            );
            if missing {
                break;
            }
            attempt += 1;
            if attempt < 8 && e.to_string().contains("App info not found") {
                tokio::time::sleep(Duration::from_millis(500)).await;
                continue;
            }
            return Err(format!("the desktop did not accept the app id {id}: {e}"));
        }
    }

    let portal = GlobalShortcutsProxy::new(&connection)
        .await
        .map_err(|e| e.to_string())?;

    let session_token = token("session");
    let created = request(
        &connection,
        "session",
        Duration::from_secs(10),
        |handle_token| {
            let portal = portal.clone();
            let session_token = session_token.clone();
            async move {
                let options = HashMap::from([
                    ("handle_token", Value::from(handle_token)),
                    ("session_handle_token", Value::from(session_token)),
                ]);
                portal.create_session(options).await
            }
        },
    )
    .await?;
    let session: OwnedObjectPath = created
        .get("session_handle")
        .and_then(|v| {
            // Specified as an object path; some portals send a string.
            OwnedObjectPath::try_from(v.try_clone().ok()?)
                .ok()
                .or_else(|| {
                    let text: String = v.try_clone().ok()?.try_into().ok()?;
                    OwnedObjectPath::try_from(text).ok()
                })
        })
        .ok_or("the portal did not create a session")?;

    // Listen before binding: a press right after the dialog closes counts.
    let mut presses = portal
        .receive_activated()
        .await
        .map_err(|e| e.to_string())?;

    let trigger = shortcut.portal_trigger();
    let bound = request(&connection, "bind", DIALOG_TIMEOUT, |handle_token| {
        let portal = portal.clone();
        let session = session.clone();
        let trigger = trigger.clone();
        async move {
            let details = HashMap::from([
                ("description", Value::from("Open LinVClipBoard")),
                ("preferred_trigger", Value::from(trigger)),
            ]);
            let options = HashMap::from([("handle_token", Value::from(handle_token))]);
            portal
                .bind_shortcuts(&session, &[(SHORTCUT_ID, details)], "", options)
                .await
        }
    })
    .await?;
    let assigned = assigned_trigger(&bound).unwrap_or(trigger);

    let listener = tauri::async_runtime::spawn(async move {
        // Keeps the connection (and with it the session) alive.
        let _connection = connection;
        let _portal = portal.clone();
        while let Some(signal) = presses.next().await {
            let Ok(args) = signal.args() else { continue };
            if args.shortcut_id == SHORTCUT_ID && args.session_handle.as_str() == session.as_str() {
                on_press();
            }
        }
    });
    Ok((PortalShortcut { listener }, assigned))
}

/// The `trigger_description` of our shortcut in a BindShortcuts result.
fn assigned_trigger(results: &HashMap<String, OwnedValue>) -> Option<String> {
    type Bound = Vec<(String, HashMap<String, OwnedValue>)>;
    let shortcuts: Bound = results
        .get("shortcuts")?
        .try_clone()
        .ok()?
        .try_into()
        .ok()?;
    let (_, details) = shortcuts.into_iter().find(|(id, _)| id == SHORTCUT_ID)?;
    let text: String = details
        .get("trigger_description")?
        .try_clone()
        .ok()?
        .try_into()
        .ok()?;
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_paths_follow_the_portal_convention() {
        assert_eq!(
            request_path(":1.234", "tok"),
            "/org/freedesktop/portal/desktop/request/1_234/tok"
        );
    }

    #[test]
    fn tokens_are_unique_and_valid_path_elements() {
        let a = token("bind");
        let b = token("bind");
        assert_ne!(a, b);
        assert!(a.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
    }
}
