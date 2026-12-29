use crate::error::PlatformError;
use crate::traits::InputSimulator;
use std::process::Command;

/// Input simulation through whichever helper the session provides:
/// `wtype` (wlroots Wayland), `xdotool` (X11 / XWayland windows) or `ydotool`
/// (uinput, needs `ydotoold`). GNOME and KDE Wayland offer no unprivileged
/// way to inject keys, so every method can fail there — callers fall back to
/// "copied, press Ctrl+V".
pub struct UnixInputSimulator;

impl Default for UnixInputSimulator {
    fn default() -> Self {
        Self::new()
    }
}

impl UnixInputSimulator {
    pub fn new() -> Self {
        Self
    }

    fn run_silent(program: &str, args: &[&str]) -> bool {
        Command::new(program)
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    fn is_wayland() -> bool {
        std::env::var_os("WAYLAND_DISPLAY").is_some()
    }
}

impl InputSimulator for UnixInputSimulator {
    fn type_text(&self, text: &str) -> Result<(), PlatformError> {
        if Self::is_wayland() && Self::run_silent("wtype", &["--", text]) {
            return Ok(());
        }
        // On a Wayland session xdotool only reaches XWayland windows and
        // "succeeds" even when a native window has focus, so it is only
        // trusted on a real X11 session.
        if !Self::is_wayland()
            && Self::run_silent("xdotool", &["type", "--clearmodifiers", "--", text])
        {
            return Ok(());
        }
        if Self::run_silent("ydotool", &["type", "--", text]) {
            return Ok(());
        }
        Err(PlatformError::Input(
            "no usable typing tool (tried wtype, xdotool, ydotool)".to_string(),
        ))
    }

    fn simulate_paste_shortcut(&self) -> Result<(), PlatformError> {
        if Self::is_wayland() && Self::run_silent("wtype", &["-M", "ctrl", "-k", "v", "-m", "ctrl"])
        {
            return Ok(());
        }
        if !Self::is_wayland()
            && Self::run_silent("xdotool", &["key", "--clearmodifiers", "ctrl+v"])
        {
            return Ok(());
        }
        // Linux input event codes: 29 = KEY_LEFTCTRL, 47 = KEY_V.
        if Self::run_silent("ydotool", &["key", "29:1", "47:1", "47:0", "29:0"]) {
            return Ok(());
        }
        Err(PlatformError::Input(
            "no usable paste tool (tried wtype, xdotool, ydotool)".to_string(),
        ))
    }
}
