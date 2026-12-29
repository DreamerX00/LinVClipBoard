//! The UI's own control endpoint.
//!
//! It makes `linvclip-ui` single-instance and scriptable: a second launch
//! (or `linvclip-ui --toggle`, which is what desktop keybindings run on
//! Wayland, where applications cannot grab global shortcuts) connects here,
//! hands its command to the running instance and exits.

use crate::overlay;
use serde::{Deserialize, Serialize};
use shared::config::AppConfig;
use shared::ipc::{recv_message, send_message, send_request_to, Listener};
use tauri::AppHandle;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiCommand {
    Toggle,
    Show,
    Hide,
    Quit,
    /// Only checks that an instance is running.
    Ping,
}

#[derive(Debug, Serialize, Deserialize)]
struct Ack {
    ok: bool,
}

/// What the command line asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Launch {
    /// Start (or raise) the app with the overlay visible.
    Visible,
    /// Start in the tray without showing the overlay (autostart).
    Hidden,
    /// Send a command to the running instance.
    Command(UiCommand),
    Help,
    Version,
}

pub const USAGE: &str = "\
Usage: linvclip-ui [OPTION]

  (no option)   start LinVClipBoard; if it is running, same as --toggle
  --toggle      show the overlay, or hide it if it is visible
  --show        show the overlay
  --hide        hide the overlay
  --hidden      start in the tray without showing the overlay
  --quit        close the running instance
  --version     print the version
  --help        print this help

Bind `linvclip-ui --toggle` to a key in your desktop's keyboard settings to
open the clipboard history from anywhere.";

pub fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Launch {
    let mut launch = Launch::Visible;
    for arg in args.into_iter().skip(1) {
        launch = match arg.as_str() {
            "--toggle" | "toggle" => Launch::Command(UiCommand::Toggle),
            "--show" | "show" => Launch::Command(UiCommand::Show),
            "--hide" | "hide" => Launch::Command(UiCommand::Hide),
            "--quit" | "quit" => Launch::Command(UiCommand::Quit),
            "--hidden" | "--minimized" => Launch::Hidden,
            "--help" | "-h" => return Launch::Help,
            "--version" | "-V" => return Launch::Version,
            // Unknown arguments (e.g. ones injected by the desktop launcher)
            // are ignored rather than fatal.
            _ => launch,
        };
    }
    launch
}

/// Hand `command` to an already running instance. Returns false when there
/// is none.
pub fn forward(command: UiCommand) -> bool {
    let endpoint = AppConfig::ui_socket_path();
    tauri::async_runtime::block_on(async {
        send_request_to::<_, Ack>(&endpoint, &command)
            .await
            .map(|ack| ack.ok)
            .unwrap_or(false)
    })
}

/// Serve control commands for the lifetime of the app.
pub fn serve(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let endpoint = AppConfig::ui_socket_path();
        let mut listener = match Listener::bind(&endpoint).await {
            Ok(listener) => listener,
            Err(e) => {
                eprintln!("linvclip-ui: control endpoint unavailable: {e}");
                return;
            }
        };
        loop {
            let mut stream = match listener.accept().await {
                Ok(stream) => stream,
                Err(e) => {
                    eprintln!("linvclip-ui: control accept failed: {e}");
                    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                    continue;
                }
            };
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let Ok(command) = recv_message::<_, UiCommand>(&mut stream).await else {
                    return;
                };
                // Acknowledge first: `Quit` tears the process down.
                if send_message(&mut stream, &Ack { ok: true }).await.is_ok() {
                    shared::ipc::linger(&mut stream).await;
                }
                drop(stream);
                execute(&app, command);
            });
        }
    });
}

pub fn execute(app: &AppHandle, command: UiCommand) {
    match command {
        UiCommand::Toggle => overlay::toggle(app),
        UiCommand::Show => overlay::show(app),
        UiCommand::Hide => overlay::hide(app, true),
        UiCommand::Quit => crate::quit(app),
        UiCommand::Ping => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Launch {
        parse_args(
            std::iter::once("linvclip-ui")
                .chain(args.iter().copied())
                .map(String::from),
        )
    }

    #[test]
    fn command_line_is_parsed() {
        assert_eq!(parse(&[]), Launch::Visible);
        assert_eq!(parse(&["--toggle"]), Launch::Command(UiCommand::Toggle));
        assert_eq!(parse(&["--show"]), Launch::Command(UiCommand::Show));
        assert_eq!(parse(&["--hide"]), Launch::Command(UiCommand::Hide));
        assert_eq!(parse(&["--quit"]), Launch::Command(UiCommand::Quit));
        assert_eq!(parse(&["--hidden"]), Launch::Hidden);
        assert_eq!(parse(&["--help"]), Launch::Help);
        assert_eq!(parse(&["--toggle", "--version"]), Launch::Version);
        // Launcher-injected junk does not change the outcome.
        assert_eq!(
            parse(&["%U", "--toggle"]),
            Launch::Command(UiCommand::Toggle)
        );
        assert_eq!(parse(&["--unknown"]), Launch::Visible);
    }

    #[test]
    fn commands_use_a_stable_wire_format() {
        assert_eq!(
            serde_json::to_string(&UiCommand::Toggle).unwrap(),
            "\"toggle\""
        );
        let back: UiCommand = serde_json::from_str("\"quit\"").unwrap();
        assert_eq!(back, UiCommand::Quit);
    }
}
