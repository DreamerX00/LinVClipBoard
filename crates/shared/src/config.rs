use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Application configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub daemon: DaemonConfig,
    pub security: SecurityConfig,
    pub ui: UiConfig,
    pub storage: StorageConfig,
    #[serde(default)]
    pub features: FeaturesConfig,
    #[serde(default)]
    pub gif: GifConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaemonConfig {
    /// Clipboard poll interval in milliseconds.
    pub poll_interval_ms: u64,
    /// Log level: "trace", "debug", "info", "warn", "error".
    #[serde(default = "default_log_level")]
    pub log_level: String,
}

fn default_log_level() -> String {
    "info".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecurityConfig {
    /// Apps whose clipboard content should never be stored.
    pub blacklisted_apps: Vec<String>,
    /// If true, don't store any clipboard content.
    pub incognito: bool,
    /// Auto-delete sensitive items after N minutes (0 = disabled).
    #[serde(default)]
    pub sensitive_expiry_minutes: u32,
    /// Clear clipboard after first paste.
    #[serde(default)]
    pub clear_after_paste: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeaturesConfig {
    /// Auto-OCR images on clipboard capture (off by default — resource intensive).
    #[serde(default)]
    pub auto_ocr: bool,
    /// Show smart paste detection badges.
    #[serde(default = "default_true")]
    pub smart_paste: bool,
    /// Auto-detect and redact sensitive content.
    #[serde(default = "default_true")]
    pub redact_sensitive: bool,
}

fn default_true() -> bool {
    true
}

impl Default for FeaturesConfig {
    fn default() -> Self {
        Self {
            auto_ocr: false,
            smart_paste: true,
            redact_sensitive: true,
        }
    }
}

/// GIF search overrides. Everything here is optional: by default the app
/// downloads the project's `gif-provider.json` at runtime (see
/// `linvclip-ui/src-tauri/src/gif.rs`), so a rotated KLIPY key never needs a
/// new release. Set `api_key` to use your own KLIPY app key instead.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GifConfig {
    /// Your own KLIPY app key. When set, `gif-provider.json` is not consulted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    /// API base URL, e.g. `https://api.klipy.com/api/v1` (a proxy works too).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    /// Where to download `gif-provider.json` from (forks point this at their
    /// own copy).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiConfig {
    /// Theme: "auto", "dark", or "light".
    pub theme: String,
    pub window_width: u32,
    pub window_height: u32,
    /// Global shortcut to toggle the overlay (e.g. "Ctrl+/").
    #[serde(default = "default_shortcut")]
    pub shortcut: String,
    /// How the shortcut is registered on Linux desktops where applications
    /// cannot grab keys themselves (Wayland, and GNOME in general):
    /// `"auto"` — a GNOME custom keybinding on GNOME, the desktop portal
    /// elsewhere; `"desktop"` — always the desktop's own keybinding;
    /// `"portal"` — always the XDG GlobalShortcuts portal.
    #[serde(default = "default_shortcut_backend")]
    pub shortcut_backend: String,
    /// UI language code: "en", "pt", etc.
    #[serde(default = "default_language")]
    pub language: String,
    /// Zoom level as a percentage (50–200). Default 100.
    #[serde(default = "default_zoom")]
    pub zoom: u32,
    /// Window positioning mode: "fixed" or "mouse".
    #[serde(default = "default_window_position")]
    pub window_position: String,
    /// Accent color override: "auto" (use theme default) or a hex string like "#818cf8".
    #[serde(default = "default_accent_color")]
    pub accent_color: String,
    /// Surface style ("morphism") applied on top of the colour theme:
    /// "none" (the classic look), "glass", "clay", "neu", … See
    /// `crates/linvclip-ui/src/styles/morphism.css` for the full list.
    #[serde(default = "default_morphism")]
    pub morphism: String,
    /// Number of recent items to show in the system tray menu (3–15).
    #[serde(default = "default_tray_items")]
    pub tray_items: u32,
    /// Hide the overlay when it loses focus (like the Windows Win+V panel).
    #[serde(default = "default_true")]
    pub hide_on_blur: bool,
    /// After picking an item, paste it straight into the previously focused
    /// app (Ctrl+V is simulated). When false the item is only copied.
    #[serde(default = "default_true")]
    pub auto_paste: bool,
    /// Bumped by one-time config migrations (see `AppConfig::migrate`).
    #[serde(default)]
    pub config_version: u32,
}

/// Current `ui.config_version`.
pub const CONFIG_VERSION: u32 = 1;

/// The shortcut that opens the overlay on a fresh install: `Super+V` on
/// Windows (replacing the built-in Win+V clipboard panel), `Ctrl+/` elsewhere
/// (GNOME and KDE bind Super+V themselves).
pub fn default_shortcut() -> String {
    if cfg!(windows) {
        "Super+V".to_string()
    } else {
        "Ctrl+/".to_string()
    }
}

fn default_language() -> String {
    "en".to_string()
}

fn default_zoom() -> u32 {
    100
}

/// `ui.shortcut_backend` values.
pub const SHORTCUT_BACKENDS: &[&str] = &["auto", "desktop", "portal"];

fn default_shortcut_backend() -> String {
    "auto".to_string()
}

fn default_window_position() -> String {
    "mouse".to_string()
}

fn default_accent_color() -> String {
    "auto".to_string()
}

fn default_morphism() -> String {
    "none".to_string()
}

fn default_tray_items() -> u32 {
    5
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageConfig {
    /// Maximum number of items to keep.
    pub max_items: u64,
    /// Maximum size of a single item in bytes.
    pub max_item_size_bytes: u64,
    /// Days after which non-pinned items expire.
    pub expiry_days: u32,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            daemon: DaemonConfig {
                poll_interval_ms: 250,
                log_level: "info".to_string(),
            },
            security: SecurityConfig {
                blacklisted_apps: vec![
                    "keepassxc".to_string(),
                    "1password".to_string(),
                    "bitwarden".to_string(),
                ],
                incognito: false,
                sensitive_expiry_minutes: 0,
                clear_after_paste: false,
            },
            ui: UiConfig {
                theme: "auto".to_string(),
                window_width: 420,
                window_height: 520,
                shortcut: default_shortcut(),
                shortcut_backend: default_shortcut_backend(),
                language: "en".to_string(),
                zoom: 100,
                window_position: "mouse".to_string(),
                accent_color: "auto".to_string(),
                morphism: default_morphism(),
                tray_items: 5,
                hide_on_blur: true,
                auto_paste: true,
                config_version: CONFIG_VERSION,
            },
            features: FeaturesConfig::default(),
            gif: GifConfig::default(),
            storage: StorageConfig {
                max_items: 10_000,
                max_item_size_bytes: 50 * 1024 * 1024, // 50MB
                expiry_days: 30,
            },
        }
    }
}

/// Name of the environment variable that selects a separate instance.
///
/// `LINVCLIP_INSTANCE=dev` makes the daemon, CLI and UI use their own config
/// directory, data directory and IPC endpoint (`linvclip-dev`), so a
/// development build can run next to an installed copy without sharing its
/// history or fighting over its socket.
pub const INSTANCE_ENV: &str = "LINVCLIP_INSTANCE";

/// `""` for the default instance, `"-<name>"` when `LINVCLIP_INSTANCE` is set.
/// Only `[A-Za-z0-9_-]` survives, so the value is safe in file and pipe names.
pub fn instance_suffix() -> String {
    let raw = std::env::var(INSTANCE_ENV).unwrap_or_default();
    let clean: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(32)
        .collect();
    if clean.is_empty() {
        String::new()
    } else {
        format!("-{}", clean)
    }
}

impl AppConfig {
    fn dir_name() -> String {
        let base = if cfg!(windows) {
            "LinVClipBoard"
        } else {
            "linvclip"
        };
        format!("{}{}", base, instance_suffix())
    }

    /// Path to the config file.
    pub fn config_path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(Self::dir_name())
            .join("config.toml")
    }

    /// Path to the data directory.
    pub fn data_dir() -> PathBuf {
        dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(Self::dir_name())
    }

    /// Path to the blob storage directory.
    pub fn blob_dir() -> PathBuf {
        Self::data_dir().join("blobs")
    }

    /// Path to the database file.
    pub fn db_path() -> PathBuf {
        Self::data_dir().join("clipboard.db")
    }

    /// Directory for log files (the Windows daemon has no console).
    pub fn log_dir() -> PathBuf {
        Self::data_dir().join("logs")
    }

    /// Path to the IPC transport endpoint.
    /// Unix: Unix domain socket at `/run/user/<uid>/linvclip.sock` or `/tmp/linvclip-<uid>.sock`.
    /// Windows: Named pipe at `\\.\pipe\LinVClipBoard`.
    pub fn socket_path() -> PathBuf {
        Self::endpoint("")
    }

    /// Endpoint the running UI listens on, so a second `linvclip-ui` launch
    /// (or `linvclip-ui --toggle` from a desktop keybinding) can reach it.
    pub fn ui_socket_path() -> PathBuf {
        Self::endpoint("-ui")
    }

    fn endpoint(kind: &str) -> PathBuf {
        let suffix = instance_suffix();
        #[cfg(unix)]
        {
            let uid = unsafe { libc::getuid() };
            // $XDG_RUNTIME_DIR when the session defines it (it is
            // /run/user/<uid> on systemd systems), so daemon, CLI and UI
            // agree even where the runtime dir lives somewhere else.
            let run_dir = std::env::var_os("XDG_RUNTIME_DIR")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute() && p.is_dir())
                .unwrap_or_else(|| PathBuf::from(format!("/run/user/{}", uid)));
            if run_dir.is_dir() {
                run_dir.join(format!("linvclip{}{}.sock", kind, suffix))
            } else {
                PathBuf::from(format!("/tmp/linvclip{}{}-{}.sock", kind, suffix, uid))
            }
        }
        #[cfg(windows)]
        {
            PathBuf::from(format!(r"\\.\pipe\LinVClipBoard{}{}", kind, suffix))
        }
    }

    /// Load config from file, or create with defaults if missing.
    pub fn load() -> Self {
        let path = Self::config_path();
        if !path.exists() {
            let config = AppConfig::default();
            match config.save() {
                Ok(()) => tracing::info!("Created default config at {:?}", path),
                Err(e) => tracing::warn!("Failed to write default config: {}", e),
            }
            return config;
        }
        match std::fs::read_to_string(&path) {
            Ok(content) => match toml::from_str::<AppConfig>(&content) {
                Ok(mut config) => {
                    if config.migrate() {
                        if let Err(e) = config.save() {
                            tracing::warn!("Failed to save migrated config: {}", e);
                        }
                    }
                    config
                }
                Err(e) => {
                    tracing::warn!("Failed to parse config: {}, using defaults", e);
                    AppConfig::default()
                }
            },
            Err(e) => {
                tracing::warn!("Failed to read config: {}, using defaults", e);
                AppConfig::default()
            }
        }
    }

    /// Apply one-time migrations. Returns true when anything changed.
    ///
    /// v0 → v1: configs written before v3.4 stored the old cross-platform
    /// default `Ctrl+/` explicitly. On Windows the default is now `Super+V`,
    /// so an untouched old default is upgraded once; any other value is a
    /// deliberate choice and is kept.
    pub fn migrate(&mut self) -> bool {
        if self.ui.config_version >= CONFIG_VERSION {
            return false;
        }
        if cfg!(windows) && self.ui.shortcut == "Ctrl+/" {
            self.ui.shortcut = default_shortcut();
        }
        self.ui.config_version = CONFIG_VERSION;
        true
    }

    /// Write the config to disk atomically (temp file + rename), so a reader
    /// never sees a half-written file.
    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let content = toml::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, content)?;
        std::fs::rename(&tmp, &path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINIMAL: &str = r#"
[daemon]
poll_interval_ms = 250
[security]
blacklisted_apps = []
incognito = false
[ui]
theme = "auto"
window_width = 420
window_height = 520
[storage]
max_items = 100
max_item_size_bytes = 1024
expiry_days = 30
"#;

    #[test]
    fn gif_section_is_optional() {
        let cfg: AppConfig = toml::from_str(MINIMAL).unwrap();
        assert_eq!(cfg.ui.shortcut_backend, "auto");
        assert_eq!(cfg.gif, GifConfig::default());
        assert_eq!(cfg.gif.api_key, None);
    }

    #[test]
    fn gif_section_is_read_when_present() {
        let text = format!(
            "{}\n[gif]\napi_key = \"my-key\"\nbase_url = \"https://proxy.example/v1\"\n",
            MINIMAL
        );
        let cfg: AppConfig = toml::from_str(&text).unwrap();
        assert_eq!(cfg.gif.api_key.as_deref(), Some("my-key"));
        assert_eq!(
            cfg.gif.base_url.as_deref(),
            Some("https://proxy.example/v1")
        );
        assert_eq!(cfg.gif.provider_url, None);
    }

    #[test]
    fn default_config_round_trips_through_toml_and_json() {
        let cfg = AppConfig::default();
        let toml_text = toml::to_string_pretty(&cfg).unwrap();
        let back: AppConfig = toml::from_str(&toml_text).unwrap();
        assert_eq!(back.gif, GifConfig::default());
        // The GUI round-trips the config as JSON over IPC; unset overrides must
        // survive that too.
        let json = serde_json::to_string(&cfg).unwrap();
        let back: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back.gif, GifConfig::default());
    }

    #[test]
    fn new_ui_fields_default_when_missing() {
        let cfg: AppConfig = toml::from_str(MINIMAL).unwrap();
        assert!(cfg.ui.hide_on_blur);
        assert!(cfg.ui.auto_paste);
        assert_eq!(cfg.ui.config_version, 0);
        assert_eq!(cfg.ui.shortcut, default_shortcut());
    }

    #[test]
    fn morphism_defaults_to_none_when_missing() {
        // Config files written before the style setting existed must load.
        let cfg: AppConfig = toml::from_str(MINIMAL).unwrap();
        assert_eq!(cfg.ui.morphism, "none");
        assert_eq!(AppConfig::default().ui.morphism, "none");

        let text = MINIMAL.replace("theme = \"auto\"", "theme = \"auto\"\nmorphism = \"glass\"");
        let cfg: AppConfig = toml::from_str(&text).unwrap();
        assert_eq!(cfg.ui.morphism, "glass");
        let back: AppConfig = toml::from_str(&toml::to_string_pretty(&cfg).unwrap()).unwrap();
        assert_eq!(back.ui.morphism, "glass");
    }

    #[test]
    fn migration_runs_once_and_keeps_custom_shortcuts() {
        let mut cfg: AppConfig = toml::from_str(MINIMAL).unwrap();
        cfg.ui.shortcut = "Alt+C".to_string();
        assert!(cfg.migrate());
        assert_eq!(cfg.ui.shortcut, "Alt+C");
        assert_eq!(cfg.ui.config_version, CONFIG_VERSION);
        assert!(!cfg.migrate());

        let mut old: AppConfig = toml::from_str(MINIMAL).unwrap();
        old.ui.shortcut = "Ctrl+/".to_string();
        old.migrate();
        let expected = if cfg!(windows) { "Super+V" } else { "Ctrl+/" };
        assert_eq!(old.ui.shortcut, expected);
    }
}
