use base64::Engine;
use serde::{Deserialize, Serialize};
use shared::config::AppConfig;
use shared::ipc::send_request;
use shared::models::{ClipboardItem, IpcRequest, IpcResponse, Snippet};
use tauri::Emitter;
use tauri::Manager;
use tauri_plugin_updater::UpdaterExt;

mod control;
mod daemon;
mod gif;
mod overlay;
#[cfg(target_os = "linux")]
mod portal;
mod shortcut;

#[derive(Serialize, Deserialize)]
pub struct ItemsResult {
    pub items: Vec<ClipboardItem>,
    pub total: u64,
}

#[derive(Serialize, Deserialize)]
pub struct StatusResult {
    pub uptime_secs: u64,
    pub total_items: u64,
    pub db_size_bytes: u64,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct UpdateInfo {
    pub has_update: bool,
    pub current_version: String,
    pub latest_version: String,
    pub release_url: String,
    pub release_notes: String,
    pub download_url: String,
    /// URL of the release's SHA256SUMS asset; `download_update` verifies the
    /// downloaded package against it. Empty when the release has none.
    #[serde(default)]
    pub checksum_url: String,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct DownloadProgress {
    pub downloaded: u64,
    pub total: u64,
    pub percent: f64,
}

/// Get clipboard items from the daemon.
#[tauri::command]
async fn get_items(offset: u32, limit: u32) -> Result<ItemsResult, String> {
    let socket = AppConfig::socket_path();
    let request = IpcRequest::List { offset, limit };

    match send_request(&socket, &request).await {
        Ok(IpcResponse::Items { items, total }) => Ok(ItemsResult { items, total }),
        Ok(IpcResponse::Error { message }) => Err(message),
        Err(e) => Err(format!("Connection failed: {}. Is clipd running?", e)),
        _ => Err("Unexpected response".to_string()),
    }
}

/// Search clipboard items.
#[tauri::command]
async fn search_items(query: String, limit: u32, offset: u32) -> Result<ItemsResult, String> {
    let socket = AppConfig::socket_path();
    let request = IpcRequest::Search {
        query,
        limit,
        offset,
    };

    match send_request(&socket, &request).await {
        Ok(IpcResponse::Items { items, total }) => Ok(ItemsResult { items, total }),
        Ok(IpcResponse::Error { message }) => Err(message),
        Err(e) => Err(format!("Connection failed: {}", e)),
        _ => Err("Unexpected response".to_string()),
    }
}

/// Search clipboard items using regex.
#[tauri::command]
async fn search_items_regex(
    pattern: String,
    limit: u32,
    offset: u32,
) -> Result<ItemsResult, String> {
    let socket = AppConfig::socket_path();
    let request = IpcRequest::SearchRegex {
        pattern,
        limit,
        offset,
    };

    match send_request(&socket, &request).await {
        Ok(IpcResponse::Items { items, total }) => Ok(ItemsResult { items, total }),
        Ok(IpcResponse::Error { message }) => Err(message),
        Err(e) => Err(format!("Connection failed: {}", e)),
        _ => Err("Unexpected response".to_string()),
    }
}

/// Paste an item back to clipboard.
#[tauri::command]
async fn paste_item(id: String) -> Result<String, String> {
    let socket = AppConfig::socket_path();
    let request = IpcRequest::Paste { id };

    match send_request(&socket, &request).await {
        Ok(IpcResponse::Ok { message }) => Ok(message),
        Ok(IpcResponse::Error { message }) => Err(message),
        Err(e) => Err(format!("Connection failed: {}", e)),
        _ => Err("Unexpected response".to_string()),
    }
}

/// Put `text` on the clipboard through the daemon.
///
/// The daemon is the long-lived clipboard owner: on X11 and Wayland content
/// set by a short-lived handle disappears as soon as that handle is dropped,
/// which is why copied emoji used to vanish. Falls back to setting it from
/// this process when the daemon cannot be reached.
pub(crate) async fn set_clipboard_text(text: String) -> Result<(), String> {
    let socket = AppConfig::socket_path();
    let request = IpcRequest::SetText { text: text.clone() };
    match send_request(&socket, &request).await {
        Ok(IpcResponse::Ok { .. }) => Ok(()),
        Ok(IpcResponse::Error { message }) => Err(message),
        _ => tokio::task::spawn_blocking(move || {
            arboard::Clipboard::new()
                .and_then(|mut clipboard| clipboard.set_text(text))
                .map_err(|e| format!("Clipboard error: {}", e))
        })
        .await
        .map_err(|e| e.to_string())?,
    }
}

/// Write arbitrary text (emoji/symbol) to the system clipboard.
#[tauri::command]
async fn paste_raw_text(text: String) -> Result<String, String> {
    set_clipboard_text(text).await?;
    Ok("ok".to_string())
}

/// Type text into the previously focused application.
///
/// 1. Hides the overlay and gives focus back to the previous app.
/// 2. Types the text with platform input simulation (SendInput on Windows,
///    wtype/xdotool/ydotool on Linux).
/// 3. If typing is unavailable, copies the text and tries the paste shortcut.
///
/// Returns `"typed"` when the text reached the app, `"copied"` when it is
/// only on the clipboard.
#[tauri::command]
async fn type_text(text: String, app: tauri::AppHandle) -> Result<String, String> {
    if !overlay::has_paste_target(&app) {
        // Opened over a shell pop-up that has closed since: typing would
        // land in whatever window is behind it.
        set_clipboard_text(text).await?;
        overlay::hide(&app, true);
        return Ok("copied".to_string());
    }
    overlay::hide(&app, true);
    tokio::time::sleep(std::time::Duration::from_millis(120)).await;

    let typed = {
        let text = text.clone();
        tokio::task::spawn_blocking(move || input_simulator().type_text(&text).is_ok())
            .await
            .unwrap_or(false)
    };
    if typed {
        return Ok("typed".to_string());
    }

    set_clipboard_text(text).await?;
    let pasted =
        tokio::task::spawn_blocking(|| input_simulator().simulate_paste_shortcut().is_ok())
            .await
            .unwrap_or(false);
    Ok(if pasted { "typed" } else { "copied" }.to_string())
}

fn input_simulator() -> Box<dyn platform::InputSimulator> {
    #[cfg(windows)]
    {
        Box::new(platform::WindowsInputSimulator::new())
    }
    #[cfg(unix)]
    {
        Box::new(platform::UnixInputSimulator::new())
    }
}

/// Close the overlay after `paste_item` and paste into the previous app.
/// Returns `"pasted"` or `"copied"` (clipboard set, no keystroke sent).
#[tauri::command]
async fn finish_paste(app: tauri::AppHandle) -> String {
    overlay::finish_paste(&app).await.to_string()
}

/// Hide the overlay and return focus to the previous app.
#[tauri::command]
fn hide_overlay(app: tauri::AppHandle) {
    overlay::hide(&app, true);
}

/// Keep the overlay open while it is unfocused (a dialog is open).
#[tauri::command]
fn set_overlay_pinned(pinned: bool, state: tauri::State<'_, overlay::OverlayState>) {
    state.set_pinned(pinned);
}

/// The user started dragging the window by its title bar; the focus loss
/// that follows on Wayland must not close the overlay.
#[tauri::command]
fn overlay_drag_started(state: tauri::State<'_, overlay::OverlayState>) {
    state.arm_drag();
}

/// Whether the clipboard daemon is reachable.
#[tauri::command]
async fn daemon_status() -> daemon::DaemonStatus {
    daemon::DaemonStatus {
        running: daemon::is_running().await,
        message: None,
    }
}

/// Start the clipboard daemon if needed and wait for it to answer.
#[tauri::command]
async fn start_daemon() -> daemon::DaemonStatus {
    daemon::ensure_running().await
}

#[derive(Serialize)]
pub struct PlatformInfo {
    pub os: &'static str,
    pub session: &'static str,
    pub default_shortcut: String,
}

#[tauri::command]
fn get_platform_info() -> PlatformInfo {
    let os = if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    };
    let session = if cfg!(windows) {
        ""
    } else if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        "wayland"
    } else if std::env::var_os("DISPLAY").is_some() {
        "x11"
    } else {
        ""
    };
    PlatformInfo {
        os,
        session,
        default_shortcut: shared::config::default_shortcut(),
    }
}

/// The global shortcut and whether it is active.
#[tauri::command]
fn get_shortcut_status(
    manager: tauri::State<'_, shortcut::ShortcutManager>,
    overlay: tauri::State<'_, overlay::OverlayState>,
) -> shortcut::ShortcutStatus {
    manager
        .status()
        .unwrap_or_else(|| shortcut::ShortcutStatus {
            shortcut: overlay.ui().shortcut,
            registered: false,
            method: "manual".to_string(),
            message: None,
        })
}

/// Change the global shortcut: registers it right away and saves it.
#[tauri::command]
async fn set_shortcut(
    shortcut: String,
    app: tauri::AppHandle,
) -> Result<shortcut::ShortcutStatus, String> {
    let status = shortcut::apply(&app, &shortcut)?;

    // Persist through the daemon (it owns the config file); fall back to
    // writing the file directly when it is not running.
    let mut config = get_config().await.unwrap_or_else(|_| AppConfig::load());
    config.ui.shortcut = status.shortcut.clone();
    app.state::<overlay::OverlayState>()
        .set_ui(config.ui.clone());
    if save_config_to_daemon(config.clone()).await.is_err() {
        config
            .save()
            .map_err(|e| format!("Could not save the shortcut: {}", e))?;
    }
    Ok(status)
}

/// Toggle pin on an item.
#[tauri::command]
async fn pin_item(id: String) -> Result<ClipboardItem, String> {
    let socket = AppConfig::socket_path();
    let request = IpcRequest::TogglePin { id };

    match send_request(&socket, &request).await {
        Ok(IpcResponse::Item(item)) => Ok(item),
        Ok(IpcResponse::Error { message }) => Err(message),
        Err(e) => Err(format!("Connection failed: {}", e)),
        _ => Err("Unexpected response".to_string()),
    }
}

/// Bulk delete items.
#[tauri::command]
async fn bulk_delete(ids: Vec<String>) -> Result<String, String> {
    let socket = AppConfig::socket_path();
    let request = IpcRequest::BulkDelete { ids };

    match send_request(&socket, &request).await {
        Ok(IpcResponse::Ok { message }) => Ok(message),
        Ok(IpcResponse::Error { message }) => Err(message),
        Err(e) => Err(format!("Connection failed: {}", e)),
        _ => Err("Unexpected response".to_string()),
    }
}

/// Bulk pin/unpin items.
#[tauri::command]
async fn bulk_pin(ids: Vec<String>, pinned: bool) -> Result<String, String> {
    let socket = AppConfig::socket_path();
    let request = IpcRequest::BulkPin { ids, pinned };

    match send_request(&socket, &request).await {
        Ok(IpcResponse::Ok { message }) => Ok(message),
        Ok(IpcResponse::Error { message }) => Err(message),
        Err(e) => Err(format!("Connection failed: {}", e)),
        _ => Err("Unexpected response".to_string()),
    }
}

/// Paste an HTML item as plain text only.
#[tauri::command]
async fn paste_as_plain_text(id: String) -> Result<String, String> {
    let socket = AppConfig::socket_path();
    // First get the item to extract plain text from HTML
    let get_req = IpcRequest::Get { id };
    match send_request(&socket, &get_req).await {
        Ok(IpcResponse::Item(item)) => {
            let plain = if item.content_type == shared::models::ContentType::Html {
                // A huge width: the default wraps the text at 200 columns,
                // inserting line breaks the original never had.
                html2text::from_read(item.content.as_bytes(), usize::MAX / 4).unwrap_or_default()
            } else {
                item.content
            };
            set_clipboard_text(plain.trim_end().to_string()).await?;
            Ok("Pasted as plain text".to_string())
        }
        Ok(IpcResponse::Error { message }) => Err(message),
        Err(e) => Err(format!("Connection failed: {}", e)),
        _ => Err("Unexpected response".to_string()),
    }
}

// ─── Snippet Commands ────────────────────────────────────────────────────────

#[tauri::command]
async fn list_snippets(folder: Option<String>) -> Result<Vec<Snippet>, String> {
    let socket = AppConfig::socket_path();
    let request = IpcRequest::ListSnippets { folder };
    match send_request(&socket, &request).await {
        Ok(IpcResponse::Snippets(snippets)) => Ok(snippets),
        Ok(IpcResponse::Error { message }) => Err(message),
        Err(e) => Err(format!("Connection failed: {}", e)),
        _ => Err("Unexpected response".to_string()),
    }
}

#[tauri::command]
async fn search_snippets(query: String) -> Result<Vec<Snippet>, String> {
    let socket = AppConfig::socket_path();
    let request = IpcRequest::SearchSnippets { query };
    match send_request(&socket, &request).await {
        Ok(IpcResponse::Snippets(snippets)) => Ok(snippets),
        Ok(IpcResponse::Error { message }) => Err(message),
        Err(e) => Err(format!("Connection failed: {}", e)),
        _ => Err("Unexpected response".to_string()),
    }
}

#[tauri::command]
async fn create_snippet(
    name: String,
    content: String,
    folder: String,
    abbreviation: String,
    variables: String,
) -> Result<Snippet, String> {
    let socket = AppConfig::socket_path();
    let request = IpcRequest::CreateSnippet {
        name,
        content,
        folder,
        abbreviation,
        variables,
    };
    match send_request(&socket, &request).await {
        Ok(IpcResponse::Snippet(s)) => Ok(s),
        Ok(IpcResponse::Error { message }) => Err(message),
        Err(e) => Err(format!("Connection failed: {}", e)),
        _ => Err("Unexpected response".to_string()),
    }
}

#[tauri::command]
async fn update_snippet(
    id: String,
    name: String,
    content: String,
    folder: String,
    abbreviation: String,
    variables: String,
) -> Result<Snippet, String> {
    let socket = AppConfig::socket_path();
    let request = IpcRequest::UpdateSnippet {
        id,
        name,
        content,
        folder,
        abbreviation,
        variables,
    };
    match send_request(&socket, &request).await {
        Ok(IpcResponse::Snippet(s)) => Ok(s),
        Ok(IpcResponse::Error { message }) => Err(message),
        Err(e) => Err(format!("Connection failed: {}", e)),
        _ => Err("Unexpected response".to_string()),
    }
}

#[tauri::command]
async fn delete_snippet(id: String) -> Result<String, String> {
    let socket = AppConfig::socket_path();
    let request = IpcRequest::DeleteSnippet { id };
    match send_request(&socket, &request).await {
        Ok(IpcResponse::Ok { message }) => Ok(message),
        Ok(IpcResponse::Error { message }) => Err(message),
        Err(e) => Err(format!("Connection failed: {}", e)),
        _ => Err("Unexpected response".to_string()),
    }
}

#[tauri::command]
async fn use_snippet(
    id: String,
    variables: std::collections::HashMap<String, String>,
) -> Result<String, String> {
    let socket = AppConfig::socket_path();
    let request = IpcRequest::UseSnippet { id, variables };
    match send_request(&socket, &request).await {
        Ok(IpcResponse::Ok { message }) => Ok(message),
        Ok(IpcResponse::Error { message }) => Err(message),
        Err(e) => Err(format!("Connection failed: {}", e)),
        _ => Err("Unexpected response".to_string()),
    }
}

/// Delete an item.
#[tauri::command]
async fn delete_item(id: String) -> Result<String, String> {
    let socket = AppConfig::socket_path();
    let request = IpcRequest::Delete { id };

    match send_request(&socket, &request).await {
        Ok(IpcResponse::Ok { message }) => Ok(message),
        Ok(IpcResponse::Error { message }) => Err(message),
        Err(e) => Err(format!("Connection failed: {}", e)),
        _ => Err("Unexpected response".to_string()),
    }
}

/// Get daemon status.
#[tauri::command]
async fn get_status() -> Result<StatusResult, String> {
    let socket = AppConfig::socket_path();
    let request = IpcRequest::Status;

    match send_request(&socket, &request).await {
        Ok(IpcResponse::Status {
            uptime_secs,
            total_items,
            db_size_bytes,
            ..
        }) => Ok(StatusResult {
            uptime_secs,
            total_items,
            db_size_bytes,
        }),
        Ok(IpcResponse::Error { message }) => Err(message),
        Err(e) => Err(format!("Connection failed: {}", e)),
        _ => Err("Unexpected response".to_string()),
    }
}

/// Clear all non-pinned items.
#[tauri::command]
async fn clear_all() -> Result<String, String> {
    let socket = AppConfig::socket_path();
    let request = IpcRequest::Clear;

    let result = match send_request(&socket, &request).await {
        Ok(IpcResponse::Ok { message }) => Ok(message),
        Ok(IpcResponse::Error { message }) => Err(message),
        Err(e) => Err(format!("Connection failed: {}", e)),
        _ => Err("Unexpected response".to_string()),
    };

    // Also purge the GIF cache
    if let Ok(dir) = gif::gif_cache_dir() {
        if dir.exists() {
            let _ = std::fs::remove_dir_all(&dir);
            let _ = std::fs::create_dir_all(&dir);
        }
    }

    result
}

/// Get the current configuration.
#[tauri::command]
async fn get_config() -> Result<AppConfig, String> {
    let socket = AppConfig::socket_path();
    let request = IpcRequest::GetConfig;

    match send_request(&socket, &request).await {
        Ok(IpcResponse::Config(config)) => Ok(config),
        Ok(IpcResponse::Error { message }) => Err(message),
        // Fallback: load directly from file when daemon doesn't support GetConfig
        Err(_) => Ok(AppConfig::load()),
        _ => Ok(AppConfig::load()),
    }
}

async fn save_config_to_daemon(config: AppConfig) -> Result<String, String> {
    let socket = AppConfig::socket_path();
    let request = IpcRequest::SaveConfig {
        config: Box::new(config),
    };

    match send_request(&socket, &request).await {
        Ok(IpcResponse::Ok { message }) => Ok(message),
        Ok(IpcResponse::Error { message }) => Err(message),
        Err(e) => Err(format!("Connection failed: {}", e)),
        _ => Err("Unexpected response".to_string()),
    }
}

/// Save configuration and apply the parts this process owns right away
/// (overlay behaviour, global shortcut).
#[tauri::command]
async fn save_config(config: AppConfig, app: tauri::AppHandle) -> Result<String, String> {
    let ui = config.ui.clone();
    let message = match save_config_to_daemon(config.clone()).await {
        Ok(message) => message,
        // Daemon down: still keep the user's settings.
        Err(_) => config
            .save()
            .map(|()| "Config saved".to_string())
            .map_err(|e| format!("Failed to write config: {}", e))?,
    };

    let state = app.state::<overlay::OverlayState>();
    let previous = state.ui();
    let shortcut_changed =
        previous.shortcut != ui.shortcut || previous.shortcut_backend != ui.shortcut_backend;
    state.set_ui(ui.clone());
    if shortcut_changed {
        // An invalid shortcut is reported by `set_shortcut`; here the rest
        // of the settings must still save.
        let _ = shortcut::apply(&app, &ui.shortcut);
    }
    Ok(message)
}

/// Only files inside the daemon's blob directory may be read by the
/// webview; item contents are attacker-influenced (anything can be copied).
fn checked_blob_path(path: &str) -> Result<std::path::PathBuf, String> {
    let blob_dir = AppConfig::blob_dir()
        .canonicalize()
        .map_err(|_| "Image file not found".to_string())?;
    let file = std::path::Path::new(path)
        .canonicalize()
        .map_err(|_| "Image file not found".to_string())?;
    if file.starts_with(&blob_dir) && file.is_file() {
        Ok(file)
    } else {
        Err("Image file not found".to_string())
    }
}

/// Get a clipboard image as a `data:` URL. With `max_size` the image is
/// scaled down so its longest edge is at most that many pixels — list rows
/// only need a thumbnail, not a 4K screenshot each.
#[tauri::command]
async fn get_image_base64(path: String, max_size: Option<u32>) -> Result<String, String> {
    let file = checked_blob_path(&path)?;
    tokio::task::spawn_blocking(move || {
        let bytes = match max_size {
            Some(max) if max > 0 => thumbnail_png(&file, max.clamp(16, 4096))?,
            _ => std::fs::read(&file).map_err(|e| format!("Read failed: {}", e))?,
        };
        let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
        Ok(format!("data:image/png;base64,{}", encoded))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// PNG bytes of `file` scaled to fit `max` × `max` (never enlarged).
fn thumbnail_png(file: &std::path::Path, max: u32) -> Result<Vec<u8>, String> {
    let image = image::open(file).map_err(|e| format!("Image read failed: {}", e))?;
    if image.width() <= max && image.height() <= max {
        return std::fs::read(file).map_err(|e| format!("Read failed: {}", e));
    }
    // `thumbnail` is a fast box filter that leaves small text in screenshots
    // smeared; Catmull-Rom keeps edges crisp at a negligible cost here.
    let small = image.resize(max, max, image::imageops::FilterType::CatmullRom);
    let mut out = Vec::new();
    small
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .map_err(|e| format!("PNG encode failed: {}", e))?;
    Ok(out)
}

/// Extract text from an image using Tesseract OCR (CLI).
/// Gracefully returns a helpful error if tesseract is not installed.
#[tauri::command]
async fn extract_text_from_image(
    image_path: String,
    lang: Option<String>,
) -> Result<String, String> {
    let path = checked_blob_path(&image_path)?;

    #[cfg(unix)]
    {
        // Language codes are passed to a command line: letters, digits,
        // `_` and `+` (to combine languages) only.
        let language = lang
            .filter(|l| {
                !l.is_empty()
                    && l.chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '+')
            })
            .unwrap_or_else(|| "eng".to_string());
        let output = tokio::process::Command::new("tesseract")
            .arg(&path)
            .args(["stdout", "-l", &language])
            .output()
            .await
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::NotFound {
                    "Tesseract OCR is not installed. Install it with: sudo apt install tesseract-ocr tesseract-ocr-eng".to_string()
                } else {
                    format!("OCR failed: {}", e)
                }
            })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("OCR failed: {}", stderr.trim()));
        }

        let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if text.is_empty() {
            return Err("No text found in image".to_string());
        }

        Ok(text)
    }

    #[cfg(windows)]
    {
        let _ = (lang, path);
        Err("OCR via Tesseract is not available on Windows. Use the Windows Snipping Tool or a third-party OCR application.".to_string())
    }
}

/// Update the preview_text of an item via the daemon (makes OCR text searchable).
#[tauri::command]
async fn update_preview_text(id: String, preview_text: String) -> Result<ClipboardItem, String> {
    let socket = AppConfig::socket_path();
    let request = IpcRequest::UpdatePreviewText { id, preview_text };

    match send_request(&socket, &request).await {
        Ok(IpcResponse::Item(item)) => Ok(item),
        Ok(IpcResponse::Error { message }) => Err(message),
        Err(e) => Err(format!("Connection failed: {}", e)),
        _ => Err("Unexpected response".to_string()),
    }
}

/// Return the compile-time application version.
#[tauri::command]
fn get_app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

fn autostart_manager() -> Box<dyn platform::ServiceManager> {
    #[cfg(windows)]
    {
        Box::new(platform::WindowsServiceManager::new())
    }
    #[cfg(unix)]
    {
        Box::new(platform::UnixServiceManager::new())
    }
}

/// Set whether LinVClipBoard starts (hidden, in the tray) at login.
#[tauri::command]
async fn set_launch_at_startup(enabled: bool) -> Result<(), String> {
    let manager = autostart_manager();
    if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        manager.register_autostart(&exe.to_string_lossy())
    } else {
        manager.unregister_autostart()
    }
    .map_err(|e| e.to_string())
}

/// Check whether LinVClipBoard starts at login.
#[tauri::command]
async fn is_launch_at_startup_enabled() -> Result<bool, String> {
    autostart_manager()
        .is_autostart_enabled()
        .map_err(|e| e.to_string())
}

/// Timeout for the GitHub release lookup. A stalled connection would
/// otherwise leave the "Checking…" state up forever.
const UPDATE_CHECK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

/// HTTP client for update downloads: bounded connect and per-read timeouts
/// instead of a total timeout, so a slow but live download is never cut off.
fn update_download_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(15))
        .read_timeout(std::time::Duration::from_secs(30))
        .user_agent("LinVClipBoard")
        .build()
        .map_err(|e| format!("HTTP client error: {}", e))
}

/// Parse "X.Y.Z[-pre]" into a comparable form. Pre-release versions sort
/// below the corresponding release (`3.3.0-beta.1 < 3.3.0`), matching
/// semver — the plain `Vec<u32>` compare treated them as equal.
fn parse_version(s: &str) -> (Vec<u32>, bool) {
    let (core, pre) = match s.split_once('-') {
        Some((c, _)) => (c, true),
        None => (s, false),
    };
    let parts = core.split('.').filter_map(|p| p.parse().ok()).collect();
    (parts, !pre)
}

/// Check GitHub releases for a newer version.
///
/// This is the update source on Linux and the fallback on Windows when the
/// updater plugin cannot verify (`check_for_updates_via_plugin`).
///
/// Sources, in order:
/// 1. the release's update manifest (`update-windows-x86_64.json`, written
///    by the CI release job) served from `releases/latest/download/` — a
///    plain file on GitHub's CDN, so no API rate limit applies;
/// 2. the GitHub REST API. Unauthenticated calls share a 60/hour limit per
///    source IP, so users behind a shared NAT can get 403 from it — which is
///    why it is the fallback and not the primary source.
#[tauri::command]
async fn check_for_updates() -> Result<UpdateInfo, String> {
    let current = env!("CARGO_PKG_VERSION");

    let client = reqwest::Client::builder()
        .timeout(UPDATE_CHECK_TIMEOUT)
        .user_agent("LinVClipBoard")
        .build()
        .map_err(|e| format!("HTTP client error: {}", e))?;

    let mut info = match check_via_manifest(&client).await {
        Ok(info) => info,
        Err(manifest_err) => check_via_github_api(&client)
            .await
            .map_err(|api_err| format!("{} (update manifest: {})", api_err, manifest_err))?,
    };

    // The package this build can install: the .deb on Linux (only where dpkg
    // exists — tarball/RPM/Arch users get "Visit GitHub" instead of a failed
    // install), the NSIS installer on Windows.
    if cfg!(unix) {
        let has_dpkg = ["/usr/bin/dpkg", "/bin/dpkg"]
            .iter()
            .any(|p| std::path::Path::new(p).exists());
        if !has_dpkg {
            info.download_url.clear();
        }
    }

    info.current_version = current.to_string();
    info.has_update = parse_version(&info.latest_version) > parse_version(current);
    Ok(info)
}

const RELEASES_URL: &str = "https://github.com/DreamerX00/LinVClipBoard/releases";

/// Update source 1: the signed update manifest of the latest release.
async fn check_via_manifest(client: &reqwest::Client) -> Result<UpdateInfo, String> {
    let body: serde_json::Value = client
        .get(format!(
            "{}/latest/download/update-windows-x86_64.json",
            RELEASES_URL
        ))
        .send()
        .await
        .map_err(|e| format!("Network error: {}", e))?
        .error_for_status()
        .map_err(|e| format!("HTTP error: {}", e))?
        .json()
        .await
        .map_err(|e| format!("Parse error: {}", e))?;

    let latest = body["version"]
        .as_str()
        .ok_or("No version in update manifest")?
        .trim_start_matches('v')
        .to_string();
    let platform = if cfg!(unix) {
        "linux-x86_64"
    } else {
        "windows-x86_64"
    };
    let download_url = body["platforms"][platform]["url"]
        .as_str()
        .unwrap_or_default()
        .to_string();

    Ok(UpdateInfo {
        has_update: false,
        current_version: String::new(),
        latest_version: latest.clone(),
        release_url: format!("{}/tag/v{}", RELEASES_URL, latest),
        release_notes: body["notes"].as_str().unwrap_or_default().to_string(),
        download_url,
        checksum_url: format!("{}/download/v{}/SHA256SUMS", RELEASES_URL, latest),
    })
}

/// Update source 2: the GitHub REST API (also covers releases that predate
/// the manifest).
async fn check_via_github_api(client: &reqwest::Client) -> Result<UpdateInfo, String> {
    let resp = client
        .get("https://api.github.com/repos/DreamerX00/LinVClipBoard/releases/latest")
        .send()
        .await
        .map_err(|e| format!("Network error: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("GitHub API error: {}", resp.status()));
    }

    let body: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("Parse error: {}", e))?;

    let tag = body["tag_name"].as_str().ok_or("No tag_name in response")?;
    let latest = tag.trim_start_matches('v');
    let html_url = body["html_url"].as_str().unwrap_or(RELEASES_URL);

    let asset_url = |pred: &dyn Fn(&str) -> bool| -> String {
        body["assets"]
            .as_array()
            .and_then(|assets| {
                assets.iter().find_map(|a| {
                    let name = a["name"].as_str().unwrap_or("");
                    if pred(name) {
                        a["browser_download_url"].as_str().map(|s| s.to_string())
                    } else {
                        None
                    }
                })
            })
            .unwrap_or_default()
    };
    let download_url = if cfg!(unix) {
        asset_url(&|n| n.ends_with(".deb"))
    } else {
        asset_url(&|n| n.ends_with("-setup.exe"))
    };

    Ok(UpdateInfo {
        has_update: false,
        current_version: String::new(),
        latest_version: latest.to_string(),
        release_url: html_url.to_string(),
        release_notes: body["body"].as_str().unwrap_or("").to_string(),
        download_url,
        checksum_url: asset_url(&|n| n == "SHA256SUMS"),
    })
}

/// Fetch a release's SHA256SUMS and return the expected digest for `asset`.
async fn fetch_expected_sha256(
    client: &reqwest::Client,
    checksum_url: &str,
    asset: &str,
) -> Result<String, String> {
    let text = client
        .get(checksum_url)
        .send()
        .await
        .map_err(|e| format!("Checksum download failed: {}", e))?
        .error_for_status()
        .map_err(|e| format!("Checksum download failed: {}", e))?
        .text()
        .await
        .map_err(|e| format!("Checksum download failed: {}", e))?;
    find_sha256_entry(&text, asset).ok_or_else(|| format!("SHA256SUMS has no entry for {}", asset))
}

/// Look up `asset` in `sha256sum` output ("<hex>  <name>", or "*<name>" in
/// binary mode) and return its lowercase hex digest.
fn find_sha256_entry(sums: &str, asset: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let mut it = line.split_whitespace();
        let hash = it.next()?;
        let name = it.next()?.trim_start_matches('*');
        (name == asset && hash.len() == 64).then(|| hash.to_ascii_lowercase())
    })
}

/// Download an update package (.deb on Linux, NSIS .exe on Windows) from
/// GitHub releases, emitting `download-progress` events, and verify it
/// against the release's SHA256SUMS before handing it to the installer.
/// The file is saved to ~/Downloads/linvclipboard_<version>_x86_64.<ext>.
#[tauri::command]
async fn download_update(
    url: String,
    version: String,
    checksum_url: Option<String>,
    app: tauri::AppHandle,
) -> Result<String, String> {
    let download_dir = dirs::download_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join("Downloads")))
        .ok_or("Cannot determine Downloads directory")?;
    std::fs::create_dir_all(&download_dir)
        .map_err(|e| format!("Cannot create download dir: {}", e))?;

    let ext = if cfg!(unix) { "deb" } else { "exe" };
    let filename = format!("linvclipboard_{}_x86_64.{}", version, ext);
    let dest = download_dir.join(&filename);
    // SHA256SUMS lists the asset under its release name, not our local one.
    let asset_name = url.rsplit('/').next().unwrap_or_default().to_string();

    let client = update_download_client()?;

    // Fetch the expected digest first so a missing entry fails before the
    // (much larger) package download starts.
    let expected = match checksum_url.as_deref().filter(|u| !u.is_empty()) {
        Some(cu) => Some(fetch_expected_sha256(&client, cu, &asset_name).await?),
        None => None,
    };

    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Download failed: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("Download error: HTTP {}", resp.status()));
    }

    let total = resp.content_length().unwrap_or(0);
    let mut downloaded: u64 = 0;

    let mut file =
        std::fs::File::create(&dest).map_err(|e| format!("Cannot create file: {}", e))?;

    use sha2::Digest;
    use std::io::Write;
    let mut hasher = sha2::Sha256::new();
    let mut stream = resp.bytes_stream();
    use tokio_stream::StreamExt;

    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("Download stream error: {}", e))?;
        file.write_all(&chunk)
            .map_err(|e| format!("Write error: {}", e))?;
        hasher.update(&chunk);
        downloaded += chunk.len() as u64;

        let percent = if total > 0 {
            (downloaded as f64 / total as f64) * 100.0
        } else {
            0.0
        };

        let _ = app.emit(
            "download-progress",
            DownloadProgress {
                downloaded,
                total,
                percent,
            },
        );
    }
    file.flush().map_err(|e| format!("Write error: {}", e))?;
    drop(file);

    if let Some(expected) = expected {
        let actual = format!("{:x}", hasher.finalize());
        if actual != expected {
            let _ = std::fs::remove_file(&dest);
            return Err(format!(
                "Checksum mismatch for {} — the download was discarded. Please try again.",
                asset_name
            ));
        }
    }

    Ok(dest.to_string_lossy().to_string())
}

/// Install a downloaded update.
///
/// On Linux, uses pkexec + dpkg to install a .deb.
/// On Windows, returns an info message (handled by the Tauri updater plugin).
#[tauri::command]
async fn install_update(path: String) -> Result<String, String> {
    install_update_impl(&path).await
}

#[cfg(unix)]
async fn install_update_impl(path: &str) -> Result<String, String> {
    let p = std::path::Path::new(&path);
    if !p.exists() {
        return Err("File not found".to_string());
    }
    if !path.ends_with(".deb") {
        return Err("Not a .deb file".to_string());
    }

    // Capture current user environment for the restart script.
    let username = std::env::var("USER").unwrap_or_default();
    let display = std::env::var("DISPLAY").unwrap_or_default();
    let wayland = std::env::var("WAYLAND_DISPLAY").unwrap_or_default();
    let xdg_runtime = std::env::var("XDG_RUNTIME_DIR").unwrap_or_default();
    let home = std::env::var("HOME").unwrap_or_default();
    let dbus_addr = std::env::var("DBUS_SESSION_BUS_ADDRESS").unwrap_or_default();
    let xauthority = std::env::var("XAUTHORITY").unwrap_or_default();
    let pid = std::process::id();

    // Sentinel file: the install script touches this after dpkg finishes so
    // the restart script knows it is safe to proceed.
    let sentinel = format!("/tmp/linvclip-dpkg-done-{pid}");

    // ── restart script (runs as the original user, detached) ──────────
    // Launched by the install script *before* dpkg.  It waits for the
    // sentinel, then brings up the new version of the app.
    let restart_script_path = format!("/tmp/linvclip-restart-{pid}.sh");
    let restart_script = format!(
        r#"#!/bin/bash
trap '' PIPE
exec >> /tmp/linvclip-restart.log 2>&1
echo "=== restart script started at $(date) ==="

export DBUS_SESSION_BUS_ADDRESS="{dbus_addr}"
export XDG_RUNTIME_DIR="{xdg_runtime}"
export HOME="{home}"
export DISPLAY="{display}"
export WAYLAND_DISPLAY="{wayland}"
export XAUTHORITY="{xauthority}"

# Wait for the install script to signal that dpkg is done (up to 120 s).
SENTINEL="{sentinel}"
echo "waiting for sentinel $SENTINEL ..."
for _i in $(seq 1 120); do
    [ -f "$SENTINEL" ] && break
    sleep 1
done
rm -f "$SENTINEL"
echo "sentinel received (or timeout) — continuing"

# Belt-and-suspenders: also wait for the dpkg lock to be released.
for _i in $(seq 1 30); do
    if ! fuser /var/lib/dpkg/lock-frontend >/dev/null 2>&1 && \
       ! fuser /var/lib/dpkg/lock >/dev/null 2>&1; then
        break
    fi
    sleep 1
done
sleep 1

# Sync user-local binaries (manual install.sh puts them in ~/.local/bin)
LOCAL_BIN="{home}/.local/bin"
if [ -d "$LOCAL_BIN" ]; then
    for bin in clipd clipctl linvclip-ui; do
        [ -f "/usr/bin/$bin" ] && cp "/usr/bin/$bin" "$LOCAL_BIN/" 2>/dev/null || true
    done
    echo "synced local binaries"
fi

# Reload and restart the daemon
systemctl --user daemon-reload 2>/dev/null || true
systemctl --user enable clipd.service 2>/dev/null || true
systemctl --user restart clipd.service 2>/dev/null || true
echo "clipd restarted"
sleep 1

# Kill any stale UI and launch the new one
pkill -x linvclip-ui 2>/dev/null || true
sleep 0.5

UI_BIN="/usr/bin/linvclip-ui"
[ -f "{home}/.local/bin/linvclip-ui" ] && UI_BIN="{home}/.local/bin/linvclip-ui"
echo "launching $UI_BIN"
nohup setsid "$UI_BIN" >/dev/null 2>&1 &

echo "=== restart script finished at $(date) ==="
rm -f "{restart_script_path}"
"#
    );
    std::fs::write(&restart_script_path, &restart_script).map_err(|e| e.to_string())?;

    // ── install script (runs as root via pkexec) ──────────────────────
    //
    // CRITICAL: the very first action is `exec > logfile 2>&1` which
    // redirects stdout/stderr to a file.  Without this, dpkg inherits
    // pkexec's pipes that point back to the Tauri UI process.  When the
    // old prerm kills the UI (`pkill -x linvclip-ui`), those pipes
    // break and any subsequent write delivers SIGPIPE — silently killing
    // dpkg mid-install, leaving a half-installed package and no restart.
    //
    // The restart script is launched *before* dpkg so that even if
    // something unexpected kills the install script, the restart process
    // is already running and will bring the app back up after a timeout.
    let install_script = format!(
        r#"#!/bin/bash
trap '' PIPE
exec > /tmp/linvclip-update.log 2>&1

echo "=== install script started at $(date) ==="
echo "package: {path}"

# 1. Launch the restart script as the original user in a fully detached
#    process (setsid = new session, nohup = ignore SIGHUP).  It will
#    sleep until the sentinel file appears.
su "{username}" -c "nohup setsid bash '{restart_script_path}' >/dev/null 2>&1 &"
echo "restart script launched"

# 2. Remove the old Tauri-generated package if it conflicts.
if dpkg -s lin-v-clip-board >/dev/null 2>&1; then
    echo "removing old lin-v-clip-board package..."
    dpkg --remove --force-depends lin-v-clip-board || true
fi

# 3. Install the new .deb.  dpkg's prerm may kill the UI — that is fine
#    because we already redirected output away from the pipes.
echo "running dpkg ..."
DEBIAN_FRONTEND=noninteractive dpkg -i --force-overwrite "{path}" || true

# 3. Fix any unmet dependencies that dpkg could not resolve alone.
DEBIAN_FRONTEND=noninteractive apt-get install -f -y 2>&1 || true

# 4. Kill any UI that the postinst may have launched (we restart cleanly
#    via the restart script).
pkill -x linvclip-ui 2>/dev/null || true

# 5. Signal the restart script that dpkg is done.
touch "{sentinel}"
echo "sentinel touched — restart script will proceed"

echo "=== install script finished at $(date) ==="
exit 0
"#
    );
    let install_script_path = format!("/tmp/linvclip-update-{pid}.sh");
    std::fs::write(&install_script_path, &install_script).map_err(|e| e.to_string())?;

    // Run the install script as root.  If the old prerm kills the UI,
    // this .output() future will be abandoned (the process is dead) — but
    // that is fine: the restart script is already running inside a
    // detached session and will bring the new version up.
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(120),
        tokio::process::Command::new("pkexec")
            .args(["bash", &install_script_path])
            .output(),
    )
    .await;

    let _ = std::fs::remove_file(&install_script_path);

    match result {
        Ok(Ok(output)) if output.status.success() => {
            // pkexec returned 0 and the UI is still alive (new prerm
            // doesn't kill the UI on upgrade).  Exit gracefully — the
            // restart script is already running and will bring up the
            // new version.
            std::process::exit(0);
        }
        Ok(Ok(output)) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            if stderr.contains("dismissed")
                || stderr.contains("Not authorized")
                || output.status.code() == Some(126)
            {
                // User cancelled the auth dialog — kill the restart
                // script (it was never launched because the install
                // script didn't run) and clean up files.
                let _ = std::fs::remove_file(&restart_script_path);
                let _ = std::fs::remove_file(&sentinel);
                Err("auth_cancelled".to_string())
            } else {
                Err(format!("Install failed: {}", stderr.trim()))
            }
        }
        Ok(Err(_)) | Err(_) => {
            // Process died (old prerm killed us) or timeout.
            // The restart script is already running and will handle it.
            Ok("installed".to_string())
        }
    }
}

/// Windows fallback when the signed updater path is unavailable: run the
/// (checksum-verified) NSIS installer downloaded by `download_update` and
/// exit so it can replace our files. Passive mode shows only a progress bar;
/// `/R` relaunches the app afterwards, `/UPDATE` tells the installer hooks to
/// keep autostart and user data.
#[cfg(windows)]
async fn install_update_impl(path: &str) -> Result<String, String> {
    let p = std::path::Path::new(path);
    if !p.exists() {
        return Err("File not found".to_string());
    }
    if !path.to_ascii_lowercase().ends_with(".exe") {
        return Err("Not an installer .exe".to_string());
    }
    std::process::Command::new(p)
        .args(["/P", "/UPDATE", "/R"])
        .spawn()
        .map_err(|e| format!("Could not start the installer: {}", e))?;
    // Give the installer a moment to start before our process (which it
    // needs to replace) goes away.
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    std::process::exit(0);
}

/// Check for updates using the Tauri updater plugin (Windows only).
#[tauri::command]
async fn check_for_updates_via_plugin(app: tauri::AppHandle) -> Result<UpdateInfo, String> {
    let checked = match app.updater() {
        Ok(updater) => updater.check().await.map_err(|e| e.to_string()),
        Err(e) => Err(e.to_string()),
    };
    let update = match checked {
        Ok(u) => u,
        // ponytail: no update manifest published yet (or plugin misconfigured) —
        // fall back to the GitHub API check so Windows users still learn of updates
        Err(_) => return check_for_updates().await,
    };

    let current = env!("CARGO_PKG_VERSION").to_string();
    let mut info = UpdateInfo {
        has_update: false,
        current_version: current.clone(),
        latest_version: current,
        release_url: "https://github.com/DreamerX00/LinVClipBoard/releases/latest".to_string(),
        release_notes: String::new(),
        download_url: String::new(),
        checksum_url: String::new(),
    };
    if let Some(up) = update {
        info.has_update = true;
        info.latest_version = up.version;
        info.release_notes = up.body.unwrap_or_default();
        // Best effort: the GitHub release gives the modal a real release page
        // and the installer + SHA256SUMS URLs it needs for the fallback path
        // (`download_update` → `install_update`) if the plugin install fails.
        if let Ok(gh) = check_for_updates().await {
            if gh.latest_version == info.latest_version {
                info.release_url = gh.release_url;
                info.download_url = gh.download_url;
                info.checksum_url = gh.checksum_url;
                if info.release_notes.trim().is_empty() {
                    info.release_notes = gh.release_notes;
                }
            }
        }
    }
    Ok(info)
}

/// Install update using the Tauri updater plugin (Windows only).
#[tauri::command]
async fn install_update_via_plugin(app: tauri::AppHandle) -> Result<String, String> {
    if !cfg!(windows) {
        // Guard: on a Linux .deb install the plugin would fall through to its
        // AppImage path and try to overwrite the running executable.
        return Err("Updater plugin install is Windows-only".to_string());
    }

    // Errors are prefixed so UpdateModal can tell "signed updater unavailable"
    // (→ fall back to the checksum-verified installer download) from a failure
    // mid-install.
    let updater = app
        .updater()
        .map_err(|e| format!("updater_unavailable: {}", e))?;
    let update = updater
        .check()
        .await
        .map_err(|e| format!("updater_unavailable: {}", e))?
        .ok_or("updater_unavailable: no update in the signed manifest".to_string())?;

    // Reuse the existing download-progress event so UpdateModal shows a live bar.
    let progress_app = app.clone();
    let mut downloaded: u64 = 0;
    update
        .download_and_install(
            move |chunk, total| {
                downloaded += chunk as u64;
                let total = total.unwrap_or(0);
                let percent = if total > 0 {
                    downloaded as f64 / total as f64 * 100.0
                } else {
                    0.0
                };
                let _ = progress_app.emit(
                    "download-progress",
                    DownloadProgress {
                        downloaded,
                        total,
                        percent,
                    },
                );
            },
            || {},
        )
        .await
        .map_err(|e| e.to_string())?;

    // Note: on success the plugin exits the app to run the installer, so this
    // return is normally only reached on the error path above.
    Ok("installed".to_string())
}

/// Add a tag to an item.
#[tauri::command]
async fn add_tag(id: String, tag: String) -> Result<ClipboardItem, String> {
    let socket = AppConfig::socket_path();
    let request = IpcRequest::AddTag { id, tag };

    match send_request(&socket, &request).await {
        Ok(IpcResponse::Item(item)) => Ok(item),
        Ok(IpcResponse::Error { message }) => Err(message),
        Err(e) => Err(format!("Connection failed: {}", e)),
        _ => Err("Unexpected response".to_string()),
    }
}

/// Remove a tag from an item.
#[tauri::command]
async fn remove_tag(id: String, tag: String) -> Result<ClipboardItem, String> {
    let socket = AppConfig::socket_path();
    let request = IpcRequest::RemoveTag { id, tag };

    match send_request(&socket, &request).await {
        Ok(IpcResponse::Item(item)) => Ok(item),
        Ok(IpcResponse::Error { message }) => Err(message),
        Err(e) => Err(format!("Connection failed: {}", e)),
        _ => Err("Unexpected response".to_string()),
    }
}

/// Generate a QR code PNG for the given text, returned as a base64 data-URL.
#[tauri::command]
fn generate_qr_code(text: String) -> Result<String, String> {
    use image::Luma;
    use qrcode::QrCode;
    use std::io::Cursor;

    let code = QrCode::new(text.as_bytes()).map_err(|e| format!("QR encode error: {e}"))?;
    let img = code.render::<Luma<u8>>().quiet_zone(true).build();

    let mut buf: Vec<u8> = Vec::new();
    img.write_to(&mut Cursor::new(&mut buf), image::ImageFormat::Png)
        .map_err(|e| format!("PNG encode error: {e}"))?;

    let b64 = base64::engine::general_purpose::STANDARD.encode(&buf);
    Ok(format!("data:image/png;base64,{b64}"))
}

/// Convert JSON string to YAML.
#[tauri::command]
fn convert_json_to_yaml(json_text: String) -> Result<String, String> {
    let value: serde_json::Value =
        serde_json::from_str(&json_text).map_err(|e| format!("Invalid JSON: {}", e))?;
    yaml_serde::to_string(&value).map_err(|e| e.to_string())
}

/// Convert YAML string to JSON.
#[tauri::command]
fn convert_yaml_to_json(yaml_text: String) -> Result<String, String> {
    let value: yaml_serde::Value =
        yaml_serde::from_str(&yaml_text).map_err(|e| format!("Invalid YAML: {}", e))?;
    serde_json::to_string_pretty(&value).map_err(|e| e.to_string())
}

/// Convert JSON string to TOML.
#[tauri::command]
fn convert_json_to_toml(json_text: String) -> Result<String, String> {
    let value: serde_json::Value =
        serde_json::from_str(&json_text).map_err(|e| format!("Invalid JSON: {}", e))?;
    toml::to_string(&value).map_err(|e| e.to_string())
}

/// Convert TOML string to JSON.
#[tauri::command]
fn convert_toml_to_json(toml_text: String) -> Result<String, String> {
    let value: toml::Value =
        toml::from_str(&toml_text).map_err(|e| format!("Invalid TOML: {}", e))?;
    serde_json::to_string_pretty(&value).map_err(|e| e.to_string())
}

/// Syntax-highlight a code string, returning HTML with inline styles.
#[tauri::command]
fn highlight_code(code: String, language: Option<String>) -> Result<String, String> {
    use syntect::easy::HighlightLines;
    use syntect::highlighting::{Color, ThemeSet};
    use syntect::parsing::SyntaxSet;
    use syntect::util::LinesWithEndings;

    let ss = SyntaxSet::load_defaults_newlines();
    let ts = ThemeSet::load_defaults();
    let theme = &ts.themes["base16-ocean.dark"];

    // Find syntax by name or try to guess from first line
    let syntax = language
        .as_deref()
        .and_then(|lang| ss.find_syntax_by_token(lang))
        .or_else(|| ss.find_syntax_by_first_line(&code))
        .unwrap_or_else(|| ss.find_syntax_plain_text());

    let mut hl = HighlightLines::new(syntax, theme);
    let mut html = String::with_capacity(code.len() * 2);
    html.push_str("<pre class=\"sh-code\">");

    for line in LinesWithEndings::from(&code) {
        let ranges = hl.highlight_line(line, &ss).map_err(|e| e.to_string())?;
        for (style, text) in ranges {
            let Color { r, g, b, .. } = style.foreground;
            let escaped = text
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            html.push_str(&format!(
                "<span style=\"color:rgb({r},{g},{b})\">{escaped}</span>"
            ));
        }
    }
    html.push_str("</pre>");
    Ok(html)
}

/// Detect the likely programming language for a code snippet.
#[tauri::command]
fn detect_language(code: String) -> String {
    use syntect::parsing::SyntaxSet;
    let ss = SyntaxSet::load_defaults_newlines();
    ss.find_syntax_by_first_line(&code)
        .map(|s| s.name.clone())
        .unwrap_or_else(|| "Plain Text".to_string())
}

/// Fetch Open-Graph / meta-tag preview data for a URL.
#[derive(Serialize, Deserialize, Clone)]
pub struct LinkPreview {
    pub title: Option<String>,
    pub description: Option<String>,
    pub image: Option<String>,
    pub site_name: Option<String>,
    pub favicon: Option<String>,
}

#[tauri::command]
async fn fetch_link_preview(url: String) -> Result<LinkPreview, String> {
    use scraper::{Html, Selector};

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .get(&url)
        .header("User-Agent", "LinVClipBoard/1.9 link-preview")
        .send()
        .await
        .map_err(|e| format!("Fetch failed: {e}"))?;

    // Only read up to 1MB of HTML
    let body = resp.text().await.map_err(|e| format!("Read body: {e}"))?;
    let body = if body.len() > 1_048_576 {
        body[..1_048_576].to_string()
    } else {
        body
    };

    let doc = Html::parse_document(&body);

    let og = |prop: &str| -> Option<String> {
        let sel = Selector::parse(&format!("meta[property=\"og:{prop}\"]")).ok()?;
        doc.select(&sel)
            .next()?
            .value()
            .attr("content")
            .map(|s| s.to_string())
    };

    let meta_name = |name: &str| -> Option<String> {
        let sel = Selector::parse(&format!("meta[name=\"{name}\"]")).ok()?;
        doc.select(&sel)
            .next()?
            .value()
            .attr("content")
            .map(|s| s.to_string())
    };

    let title = og("title").or_else(|| {
        let sel = Selector::parse("title").ok()?;
        doc.select(&sel)
            .next()
            .map(|el| el.text().collect::<String>())
    });

    let description = og("description").or_else(|| meta_name("description"));
    let image = og("image");
    let site_name = og("site_name");

    let favicon = {
        let sel = Selector::parse("link[rel~=\"icon\"]").ok();
        sel.and_then(|s| {
            let href = doc.select(&s).next()?.value().attr("href")?;
            if href.starts_with("http") {
                Some(href.to_string())
            } else if href.starts_with("//") {
                Some(format!("https:{href}"))
            } else {
                // Build origin from the URL
                let origin = url.split('/').take(3).collect::<Vec<_>>().join("/");
                let sep = if href.starts_with('/') { "" } else { "/" };
                Some(format!("{origin}{sep}{href}"))
            }
        })
    };

    Ok(LinkPreview {
        title,
        description,
        image,
        site_name,
        favicon,
    })
}

/// Refresh the tray menu with the latest clipboard items (count from config).
async fn refresh_tray_menu(app: &tauri::AppHandle) {
    use shared::models::IpcResponse;
    use tauri::menu::{MenuBuilder, MenuItemBuilder};

    let tray_limit = app
        .state::<overlay::OverlayState>()
        .ui()
        .tray_items
        .clamp(3, 15);
    let socket = AppConfig::socket_path();
    let request = IpcRequest::List {
        offset: 0,
        limit: tray_limit,
    };

    let items = match send_request(&socket, &request).await {
        Ok(IpcResponse::Items { items, .. }) => items,
        _ => return,
    };

    // Build the menu
    let Ok(show_item) = MenuItemBuilder::with_id("toggle", "Show / Hide").build(app) else {
        return;
    };
    let Ok(quit_item) = MenuItemBuilder::with_id("quit", "Quit").build(app) else {
        return;
    };

    let mut builder = MenuBuilder::new(app).item(&show_item).separator();

    for item in &items {
        let type_icon = match item.content_type.as_str() {
            "plain_text" => "📝",
            "html" => "🌐",
            "image" => "🖼️",
            "files" => "📁",
            "uri" => "🔗",
            _ => "📋",
        };

        // Truncate preview for menu
        let preview: String = item
            .preview_text
            .replace('\n', " ↵ ")
            .chars()
            .take(45)
            .collect();
        let label = format!("{} {}", type_icon, preview.trim());
        let menu_id = format!("paste_{}", item.id);

        if let Ok(mi) = MenuItemBuilder::with_id(menu_id, label).build(app) {
            builder = builder.item(&mi);
        }
    }

    let Ok(menu) = builder.separator().item(&quit_item).build() else {
        return;
    };

    if let Some(tray) = app.tray_by_id("main-tray") {
        let _ = tray.set_menu(Some(menu));
    }
}

/// Exit the app. On Windows the daemon goes with it: there it has no
/// service manager and no visible presence of its own, so leaving it running
/// after "Quit" would keep recording the clipboard with nothing on screen.
pub(crate) fn quit(app: &tauri::AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if cfg!(windows) {
            daemon::shutdown().await;
        }
        // `exit` does not unwind the control server task, so its socket
        // file would be left behind.
        #[cfg(unix)]
        let _ = std::fs::remove_file(AppConfig::ui_socket_path());
        app.exit(0);
    });
}

/// Rebuild the tray menu and notify the UI whenever the history changes.
/// Also restarts the daemon if it disappears.
async fn watch_history(app: tauri::AppHandle) {
    let mut last_revision: Option<String> = None;
    let mut misses = 0u32;
    loop {
        let socket = AppConfig::socket_path();
        match send_request(&socket, &IpcRequest::Status).await {
            Ok(IpcResponse::Status {
                total_items,
                revision,
                ..
            }) => {
                misses = 0;
                // Daemons older than 3.4 send no revision; fall back to the count.
                let revision = if revision.is_empty() {
                    total_items.to_string()
                } else {
                    revision
                };
                if last_revision.as_deref() != Some(revision.as_str()) {
                    last_revision = Some(revision);
                    let _ = app.emit("clipboard-updated", total_items);
                    refresh_tray_menu(&app).await;
                }
            }
            _ => {
                misses += 1;
                // Unreachable for ~5 s: it crashed or was never started.
                if misses == 3 {
                    let status = daemon::ensure_running().await;
                    if let Some(message) = status.message {
                        eprintln!("linvclip-ui: {message}");
                    }
                    last_revision = None;
                }
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    use control::{Launch, UiCommand};

    let launch = control::parse_args(std::env::args());
    match launch {
        Launch::Help => {
            println!("{}", control::USAGE);
            return;
        }
        Launch::Version => {
            println!("linvclip-ui {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        _ => {}
    }

    // Single instance: if the app is already running, pass the request on.
    let forwarded = match launch {
        Launch::Command(command) => control::forward(command),
        // A plain second launch toggles: desktop shortcuts created by hand
        // for earlier versions run the bare command and expect exactly that.
        Launch::Visible => control::forward(UiCommand::Toggle),
        Launch::Hidden => control::forward(UiCommand::Ping),
        Launch::Help | Launch::Version => unreachable!("handled above"),
    };
    if forwarded {
        return;
    }
    // Nothing is running: "hide" and "quit" have nothing to do.
    if matches!(
        launch,
        Launch::Command(UiCommand::Hide) | Launch::Command(UiCommand::Quit)
    ) {
        return;
    }
    let start_hidden = launch == Launch::Hidden;

    // WebKitGTK's DMA-BUF renderer shows a blank or flickering window with
    // the proprietary NVIDIA driver; this is the workaround WebKit documents.
    #[cfg(target_os = "linux")]
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none()
        && std::path::Path::new("/proc/driver/nvidia/version").exists()
    {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(overlay::OverlayState::new(overlay::initial_ui()))
        .manage(shortcut::ShortcutManager::default())
        .invoke_handler(tauri::generate_handler![
            get_items,
            search_items,
            search_items_regex,
            paste_item,
            paste_as_plain_text,
            paste_raw_text,
            type_text,
            finish_paste,
            hide_overlay,
            set_overlay_pinned,
            overlay_drag_started,
            daemon_status,
            start_daemon,
            get_platform_info,
            get_shortcut_status,
            set_shortcut,
            pin_item,
            delete_item,
            bulk_delete,
            bulk_pin,
            list_snippets,
            search_snippets,
            create_snippet,
            update_snippet,
            delete_snippet,
            use_snippet,
            get_status,
            clear_all,
            get_config,
            save_config,
            get_image_base64,
            add_tag,
            remove_tag,
            gif::fetch_gifs,
            gif::fetch_gif_categories,
            gif::register_gif_share,
            gif::copy_gif,
            gif::clear_gif_cache,
            get_app_version,
            check_for_updates,
            check_for_updates_via_plugin,
            install_update_via_plugin,
            download_update,
            install_update,
            generate_qr_code,
            convert_json_to_yaml,
            convert_yaml_to_json,
            convert_json_to_toml,
            convert_toml_to_json,
            highlight_code,
            detect_language,
            fetch_link_preview,
            extract_text_from_image,
            update_preview_text,
            set_launch_at_startup,
            is_launch_at_startup_enabled,
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            let window = app
                .get_webview_window("main")
                .ok_or("main window missing from tauri.conf.json")?;

            // Clean up expired GIF cache files on startup
            std::thread::spawn(gif::cleanup_expired_gif_cache);

            // Answer `linvclip-ui --toggle` and second launches.
            control::serve(handle.clone());

            // --- System Tray ---
            // NOTE: On Linux with AppIndicator, a menu is REQUIRED for the icon to appear.
            use tauri::menu::{MenuBuilder, MenuItemBuilder};
            use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

            let show_item = MenuItemBuilder::with_id("toggle", "Show / Hide").build(app)?;
            let quit_item = MenuItemBuilder::with_id("quit", "Quit").build(app)?;
            let tray_menu = MenuBuilder::new(app)
                .item(&show_item)
                .separator()
                .item(&quit_item)
                .build()?;

            let icon = match app.default_window_icon().cloned() {
                Some(icon) => icon,
                None => tauri::image::Image::from_bytes(include_bytes!("../icons/icon.png"))?,
            };

            TrayIconBuilder::with_id("main-tray")
                .icon(icon)
                .menu(&tray_menu)
                .tooltip("LinVClipBoard")
                // Windows convention: left click opens the app, right click
                // the menu. AppIndicator (Linux) only ever shows the menu.
                .show_menu_on_left_click(!cfg!(windows))
                .on_menu_event(|app, event| {
                    let id = event.id().as_ref();
                    match id {
                        "toggle" => overlay::toggle(app),
                        "quit" => quit(app),
                        _ => {
                            if let Some(item_id) = id.strip_prefix("paste_") {
                                // Copy the item; the user pastes it where
                                // they want. No window flashes up.
                                let request = IpcRequest::Paste {
                                    id: item_id.to_string(),
                                };
                                tauri::async_runtime::spawn(async move {
                                    let _ = send_request(&AppConfig::socket_path(), &request).await;
                                });
                            }
                        }
                    }
                })
                .on_tray_icon_event(|tray, event| {
                    // One toggle per click: the event fires for both press
                    // and release.
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        overlay::toggle(tray.app_handle());
                    }
                })
                .build(app)?;

            // --- Window behaviour: closing hides to the tray, losing focus
            // dismisses the overlay like a popup. ---
            let event_handle = handle.clone();
            window.on_window_event(move |event| match event {
                tauri::WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    overlay::hide(&event_handle, true);
                }
                tauri::WindowEvent::Focused(false) => overlay::on_blur(&event_handle),
                tauri::WindowEvent::Focused(true) => overlay::on_focus(&event_handle),
                _ => {}
            });

            // --- Global shortcut ---
            let configured = app.state::<overlay::OverlayState>().ui().shortcut;
            let status = shortcut::apply(&handle, &configured).or_else(|e| {
                eprintln!("linvclip-ui: invalid shortcut in config ({e}); using the default");
                shortcut::apply(&handle, &shared::config::default_shortcut())
            });
            match status {
                Ok(status) if !status.registered => eprintln!(
                    "linvclip-ui: shortcut {} is not active: {}",
                    status.shortcut,
                    status.message.unwrap_or_default()
                ),
                Err(e) => eprintln!("linvclip-ui: no global shortcut: {e}"),
                Ok(_) => {}
            }

            // --- Daemon: start it if needed, then follow the history. ---
            let watch_handle = handle.clone();
            tauri::async_runtime::spawn(async move {
                let status = daemon::ensure_running().await;
                if let Some(message) = status.message {
                    eprintln!("linvclip-ui: {message}");
                }
                watch_history(watch_handle).await;
            });

            if !start_hidden {
                overlay::show(&handle);
            }

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running LinVClipBoard");
}

#[cfg(test)]
mod image_tests {
    use super::thumbnail_png;

    #[test]
    fn thumbnails_shrink_large_images_and_keep_small_ones() {
        let dir = tempfile::tempdir().unwrap();
        let big = dir.path().join("big.png");
        image::RgbaImage::from_pixel(400, 200, image::Rgba([10, 20, 30, 255]))
            .save(&big)
            .unwrap();

        let thumb = image::load_from_memory(&thumbnail_png(&big, 100).unwrap()).unwrap();
        // Longest edge capped, aspect ratio kept.
        assert_eq!((thumb.width(), thumb.height()), (100, 50));

        // An image already within the limit is passed through untouched.
        let original = std::fs::read(&big).unwrap();
        assert_eq!(thumbnail_png(&big, 400).unwrap(), original);

        assert!(thumbnail_png(&dir.path().join("missing.png"), 100).is_err());
    }
}

#[cfg(test)]
mod update_tests {
    use super::{find_sha256_entry, parse_version};

    #[test]
    fn version_compare_is_numeric_and_prerelease_aware() {
        assert!(parse_version("3.3.0") > parse_version("3.2.1"));
        assert!(parse_version("3.10.0") > parse_version("3.9.9"));
        assert!(parse_version("3.3.0") > parse_version("3.3.0-beta.1"));
        assert!(parse_version("3.3.0-beta.1") > parse_version("3.2.1"));
        assert_eq!(parse_version("3.3.0"), parse_version("3.3.0"));
        assert!(parse_version("3.2.1") < parse_version("3.3.0"));
    }

    #[test]
    fn sha256sums_lookup() {
        let sums = "\
1c44242cd293aa690313433fd1fc801e36f3dc808e3dec6e47e00857b48177c2  LinVClipBoard_3.3.0_x64-setup.exe
3935B3B32F11B141B3C49F12AE9A333DCA95AA30C15C8A2F4C8100F4E9E169A9 *linvclipboard_3.3.0-1_amd64.deb
garbage line
";
        assert_eq!(
            find_sha256_entry(sums, "LinVClipBoard_3.3.0_x64-setup.exe").as_deref(),
            Some("1c44242cd293aa690313433fd1fc801e36f3dc808e3dec6e47e00857b48177c2")
        );
        assert_eq!(
            find_sha256_entry(sums, "linvclipboard_3.3.0-1_amd64.deb").as_deref(),
            Some("3935b3b32f11b141b3c49f12ae9a333dca95aa30c15c8a2f4c8100f4e9e169a9")
        );
        assert_eq!(find_sha256_entry(sums, "SHA256SUMS"), None);
        assert_eq!(find_sha256_entry(sums, "setup.exe"), None);
    }
}
