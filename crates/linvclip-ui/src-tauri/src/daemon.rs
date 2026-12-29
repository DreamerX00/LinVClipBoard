//! Keeping the clipboard daemon (`clipd`) running.
//!
//! On Linux the packaged daemon is a systemd user service; on Windows (and
//! for tarball / development runs) the UI starts it itself.

use serde::Serialize;
use shared::config::AppConfig;
use shared::ipc::send_request;
use shared::models::{IpcRequest, IpcResponse};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone, Serialize)]
pub struct DaemonStatus {
    pub running: bool,
    pub message: Option<String>,
}

/// True when the daemon answers a status request.
pub async fn is_running() -> bool {
    let socket = AppConfig::socket_path();
    matches!(
        tokio::time::timeout(
            Duration::from_millis(1500),
            send_request(&socket, &IpcRequest::Status)
        )
        .await,
        Ok(Ok(IpcResponse::Status { .. }))
    )
}

/// `clipd` next to this executable (how every package installs it), falling
/// back to whatever `clipd` is on `PATH`.
pub fn clipd_path() -> PathBuf {
    let name = if cfg!(windows) { "clipd.exe" } else { "clipd" };
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(name)))
        .filter(|p| p.exists())
        .unwrap_or_else(|| PathBuf::from(name))
}

fn spawn_clipd() -> Result<(), String> {
    let path = clipd_path();
    let mut command = std::process::Command::new(&path);
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window, and not part of our console/job: the daemon
        // must outlive a crashing UI.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        command.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Own process group: a Ctrl+C aimed at the UI in a terminal must not
        // take the daemon down with it.
        command.process_group(0);
    }

    command
        .spawn()
        .map(|_child| ())
        .map_err(|e| format!("could not start {}: {}", path.display(), e))
}

/// Start the daemon if it is not running and wait until it answers.
pub async fn ensure_running() -> DaemonStatus {
    if is_running().await {
        return DaemonStatus {
            running: true,
            message: None,
        };
    }

    let mut problem = None;

    // The packaged service, for the default instance only: a named test
    // instance must never start (or talk to) the user's real daemon.
    #[cfg(unix)]
    let started_service = shared::config::instance_suffix().is_empty()
        && tokio::process::Command::new("systemctl")
            .args(["--user", "start", "clipd.service"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .await
            .map(|s| s.success())
            .unwrap_or(false);
    #[cfg(not(unix))]
    let started_service = false;

    if !started_service {
        if let Err(e) = spawn_clipd() {
            problem = Some(e);
        }
    }

    for _ in 0..25 {
        if is_running().await {
            return DaemonStatus {
                running: true,
                message: None,
            };
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    DaemonStatus {
        running: false,
        message: Some(
            problem.unwrap_or_else(|| "the clipboard daemon (clipd) did not start".to_string()),
        ),
    }
}

/// Ask the daemon to exit.
pub async fn shutdown() {
    let socket = AppConfig::socket_path();
    let _ = tokio::time::timeout(
        Duration::from_millis(1500),
        send_request(&socket, &IpcRequest::Shutdown),
    )
    .await;
}
