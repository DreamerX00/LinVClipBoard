// Release builds on Windows are GUI-subsystem programs: a console-subsystem
// daemon pops up a console window whenever the tray app or the Run key
// starts it, and dies when the user closes that window.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod active_app;
mod clipboard;
mod dbus_service;
mod monitor;
mod server;

use shared::config::AppConfig;
use shared::db::Database;
use std::sync::{Arc, RwLock};
use tokio_util::sync::CancellationToken;
use tracing_subscriber::EnvFilter;

/// The live configuration. The settings UI saves through the daemon, and the
/// monitor and server read the current value on every use, so changes (for
/// example incognito mode) apply immediately instead of after a restart.
pub type SharedConfig = Arc<RwLock<AppConfig>>;

/// The one clipboard connection of the process, shared by the monitor
/// (reads) and the server (pastes).
///
/// It has to be a single handle: the clipboard library keeps one connection
/// per process for as long as *any* handle exists, so after the display
/// server restarts, a second handle would keep the dead connection alive and
/// neither side could ever reconnect.
pub type SharedClipboard = Arc<std::sync::Mutex<clipboard::Handle>>;

pub fn config_snapshot(config: &SharedConfig) -> AppConfig {
    config.read().unwrap_or_else(|e| e.into_inner()).clone()
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let config = AppConfig::load();
    init_logging(&config.daemon.log_level);

    tracing::info!(
        "LinVClipBoard daemon v{} starting{}",
        env!("CARGO_PKG_VERSION"),
        match shared::config::instance_suffix().as_str() {
            "" => String::new(),
            suffix => format!(" (instance '{}')", suffix.trim_start_matches('-')),
        }
    );

    // Bind the IPC endpoint first: it doubles as the single-instance lock.
    let socket_path = AppConfig::socket_path();
    let listener = match shared::ipc::Listener::bind(&socket_path).await {
        Ok(listener) => listener,
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
            tracing::info!("Another clipd is already running ({}); exiting", e);
            return Ok(());
        }
        Err(e) => return Err(anyhow::anyhow!("cannot bind {:?}: {}", socket_path, e)),
    };

    let blob_dir = AppConfig::blob_dir();
    std::fs::create_dir_all(&blob_dir)?;

    let db_path = AppConfig::db_path();
    let db = Arc::new(Database::open(&db_path)?);
    tracing::info!("Database opened at {:?}", db_path);

    let config: SharedConfig = Arc::new(RwLock::new(config));
    let start_time = std::time::Instant::now();
    let cancel = CancellationToken::new();
    let clipboard: SharedClipboard = Arc::new(std::sync::Mutex::new(clipboard::Handle::new()));

    // The monitor does blocking clipboard and image work, so it gets its own
    // OS thread instead of tying up an async worker.
    let monitor_handle = {
        let db = Arc::clone(&db);
        let config = Arc::clone(&config);
        let cancel = cancel.clone();
        let clipboard = Arc::clone(&clipboard);
        std::thread::Builder::new()
            .name("clipboard-monitor".to_string())
            .spawn(move || monitor::run(db, config, clipboard, cancel))?
    };

    let server_handle = tokio::spawn(server::run(
        listener,
        Arc::clone(&db),
        Arc::clone(&config),
        clipboard,
        start_time,
        cancel.clone(),
    ));

    tokio::spawn(watch_config_file(Arc::clone(&config), cancel.clone()));

    let dbus_db = Arc::clone(&db);
    tokio::spawn(async move {
        if let Err(e) = dbus_service::start_dbus_service(dbus_db).await {
            tracing::warn!("D-Bus service unavailable: {}", e);
        }
    });

    tracing::info!("Daemon ready. Listening on {:?}", socket_path);

    wait_for_shutdown(&cancel).await;
    cancel.cancel();

    // Let in-flight requests finish and the listener remove its socket file.
    let _ = tokio::time::timeout(std::time::Duration::from_secs(3), server_handle).await;
    let _ = tokio::task::spawn_blocking(move || monitor_handle.join()).await;

    tracing::info!("Daemon stopped.");
    Ok(())
}

/// Log to stderr, and on Windows also to a file: the release daemon has no
/// console, so without a file there would be nothing to diagnose it with.
fn init_logging(level: &str) {
    // The HTML parser used for previews logs every token at debug level.
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new(format!("{},html5ever=warn,html2text=warn", level)));

    #[cfg(windows)]
    {
        if let Some(file) = open_log_file() {
            tracing_subscriber::fmt()
                .with_env_filter(filter)
                .with_target(false)
                .with_ansi(false)
                .with_writer(std::sync::Mutex::new(file))
                .init();
            return;
        }
    }

    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .compact()
        .init();
}

#[cfg(windows)]
fn open_log_file() -> Option<std::fs::File> {
    let dir = AppConfig::log_dir();
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join("clipd.log");
    // Keep one previous log; start fresh once the file passes 2 MB.
    if std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) > 2 * 1024 * 1024 {
        let _ = std::fs::rename(&path, dir.join("clipd.old.log"));
    }
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .ok()
}

/// Wait for a termination signal or a `Shutdown` request.
async fn wait_for_shutdown(cancel: &CancellationToken) {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        let mut sigterm = match signal(SignalKind::terminate()) {
            Ok(s) => s,
            Err(e) => {
                tracing::error!("Failed to register SIGTERM handler: {}", e);
                cancel.cancelled().await;
                return;
            }
        };
        tokio::select! {
            _ = tokio::signal::ctrl_c() => tracing::info!("SIGINT received, shutting down"),
            _ = sigterm.recv() => tracing::info!("SIGTERM received, shutting down"),
            _ = cancel.cancelled() => tracing::info!("Shutdown requested, stopping"),
        }
    }
    #[cfg(windows)]
    {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => tracing::info!("Ctrl+C received, shutting down"),
            _ = cancel.cancelled() => tracing::info!("Shutdown requested, stopping"),
        }
    }
}

/// Pick up edits made to `config.toml` by hand (or by another process).
///
/// Polls the modification time instead of using inotify: the file is replaced
/// by rename on every save, which silently detaches a file watch.
async fn watch_config_file(config: SharedConfig, cancel: CancellationToken) {
    let path = AppConfig::config_path();
    let modified = |p: &std::path::Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let mut last = modified(&path);
    loop {
        tokio::select! {
            _ = tokio::time::sleep(std::time::Duration::from_secs(2)) => {}
            _ = cancel.cancelled() => return,
        }
        let now = modified(&path);
        if now == last {
            continue;
        }
        last = now;
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        match toml::from_str::<AppConfig>(&text) {
            Ok(new_config) => {
                *config.write().unwrap_or_else(|e| e.into_inner()) = new_config;
                tracing::info!("Configuration reloaded from {:?}", path);
            }
            Err(e) => tracing::warn!("Ignoring invalid config file: {}", e),
        }
    }
}
