//! Launcher settings persistence (Agent 9 owns full implementation).
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LauncherSettings {
    pub install_override: Option<PathBuf>,
    /// Manually chosen client JAR file (takes precedence over auto-detect).
    #[serde(default)]
    pub jar_override: Option<PathBuf>,
    pub dest: PathBuf,
    pub patch_source: Option<PathBuf>,
    pub last_prepared_at: Option<String>,
    pub last_prepared_version: Option<String>,
}

impl Default for LauncherSettings {
    fn default() -> Self {
        Self {
            install_override: None,
            jar_override: None,
            dest: default_dest(),
            patch_source: None,
            last_prepared_at: None,
            last_prepared_version: None,
        }
    }
}

pub fn default_dest() -> PathBuf {
    // Repo-local default when run from a checkout; Agent 9 refines to an
    // XDG data path with a checkout-relative fallback.
    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("local-assets/vanilla-1.8.9")
}

pub fn settings_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::home_dir().map(|h| h.join(".config")))
        .unwrap_or_else(|| PathBuf::from(".config"));
    base.join("cascade-launcher/settings.json")
}

pub fn load_settings() -> LauncherSettings {
    let path = settings_path();
    match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
        Err(_) => LauncherSettings::default(),
    }
}

pub fn save_settings(s: &LauncherSettings) -> Result<(), String> {
    let path = settings_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| e.to_string())
}
