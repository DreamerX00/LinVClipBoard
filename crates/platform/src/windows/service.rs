use crate::error::PlatformError;
use crate::traits::ServiceManager;
use winreg::enums::*;
use winreg::RegKey;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APP_NAME: &str = "LinVClipBoard";

/// Autostart through the per-user `Run` registry key.
///
/// The registered program is the overlay UI (started hidden), not the bare
/// daemon: the UI owns the Win+V hook and the tray icon and starts the daemon
/// itself, so registering only `clipd.exe` left the shortcut dead after login.
pub struct WindowsServiceManager;

impl Default for WindowsServiceManager {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowsServiceManager {
    pub fn new() -> Self {
        Self
    }

    /// The command line stored in the Run key for `app_path`.
    pub fn run_command(app_path: &str) -> String {
        format!("\"{}\" --hidden", app_path.trim_matches('"'))
    }
}

impl ServiceManager for WindowsServiceManager {
    fn register_autostart(&self, app_path: &str) -> Result<(), PlatformError> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (key, _) = hkcu
            .create_subkey(RUN_KEY)
            .map_err(|e| PlatformError::Service(format!("Open run key: {e}")))?;
        key.set_value(APP_NAME, &Self::run_command(app_path))
            .map_err(|e| PlatformError::Service(format!("Set value: {e}")))?;
        Ok(())
    }

    fn unregister_autostart(&self) -> Result<(), PlatformError> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let key = hkcu
            .open_subkey_with_flags(RUN_KEY, KEY_SET_VALUE)
            .map_err(|e| PlatformError::Service(format!("Open run key: {e}")))?;
        match key.delete_value(APP_NAME) {
            Ok(()) => Ok(()),
            // Already absent: turning autostart off twice is not an error.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(PlatformError::Service(format!("Delete value: {e}"))),
        }
    }

    fn is_autostart_enabled(&self) -> Result<bool, PlatformError> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let key = hkcu
            .open_subkey_with_flags(RUN_KEY, KEY_READ)
            .map_err(|e| PlatformError::Service(format!("Open run key: {e}")))?;
        let value: Result<String, _> = key.get_value(APP_NAME);
        Ok(value.is_ok())
    }
}
