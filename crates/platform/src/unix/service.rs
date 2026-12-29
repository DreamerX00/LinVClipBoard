use crate::error::PlatformError;
use crate::traits::ServiceManager;
use std::path::PathBuf;

/// Autostart of the overlay UI through an XDG autostart entry
/// (`~/.config/autostart/linvclipboard.desktop`).
///
/// The clipboard daemon itself is a systemd user service installed by the
/// package; this only controls whether the tray/overlay app starts at login.
pub struct UnixServiceManager;

impl Default for UnixServiceManager {
    fn default() -> Self {
        Self::new()
    }
}

const ENTRY_NAME: &str = "linvclipboard.desktop";

impl UnixServiceManager {
    pub fn new() -> Self {
        Self
    }

    fn user_entry() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("autostart")
            .join(ENTRY_NAME)
    }

    fn system_entry() -> PathBuf {
        PathBuf::from("/etc/xdg/autostart").join(ENTRY_NAME)
    }

    fn is_hidden(path: &std::path::Path) -> bool {
        std::fs::read_to_string(path)
            .map(|c| {
                c.lines().any(|l| {
                    let l = l.trim();
                    l.eq_ignore_ascii_case("Hidden=true")
                        || l.eq_ignore_ascii_case("X-GNOME-Autostart-enabled=false")
                })
            })
            .unwrap_or(false)
    }
}

impl ServiceManager for UnixServiceManager {
    fn register_autostart(&self, app_path: &str) -> Result<(), PlatformError> {
        let entry = format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=LinVClipBoard\n\
             Comment=Clipboard history overlay\n\
             Exec={} --hidden\n\
             Icon=linvclipboard\n\
             StartupNotify=false\n\
             NoDisplay=true\n\
             X-GNOME-Autostart-enabled=true\n",
            app_path
        );
        let path = Self::user_entry();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&path, entry)?;
        Ok(())
    }

    fn unregister_autostart(&self) -> Result<(), PlatformError> {
        let path = Self::user_entry();
        if Self::system_entry().exists() {
            // A system-wide entry can only be switched off by shadowing it.
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(
                &path,
                "[Desktop Entry]\nType=Application\nName=LinVClipBoard\nHidden=true\n",
            )?;
        } else if path.exists() {
            std::fs::remove_file(&path)?;
        }
        Ok(())
    }

    fn is_autostart_enabled(&self) -> Result<bool, PlatformError> {
        let user = Self::user_entry();
        if user.exists() {
            return Ok(!Self::is_hidden(&user));
        }
        let system = Self::system_entry();
        Ok(system.exists() && !Self::is_hidden(&system))
    }
}
