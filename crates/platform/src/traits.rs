use crate::error::PlatformError;

/// Keyboard input simulation for pasting into the focused application.
pub trait InputSimulator: Send + Sync {
    /// Type `text` as if it were entered on the keyboard.
    fn type_text(&self, text: &str) -> Result<(), PlatformError>;
    /// Send the paste shortcut (Ctrl+V) to the focused window.
    fn simulate_paste_shortcut(&self) -> Result<(), PlatformError>;
}

/// Autostart management.
pub trait ServiceManager: Send + Sync {
    fn register_autostart(&self, app_path: &str) -> Result<(), PlatformError>;
    fn unregister_autostart(&self) -> Result<(), PlatformError>;
    fn is_autostart_enabled(&self) -> Result<bool, PlatformError>;
}
