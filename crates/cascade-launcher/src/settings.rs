//! Launcher settings persistence (Agent 9 owns full implementation).
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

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

/// Pure JSON serialization helper (no I/O), for tests and `save_settings`.
pub fn settings_to_json(s: &LauncherSettings) -> String {
    serde_json::to_string_pretty(s).unwrap_or_default()
}

/// Pure JSON parsing helper (no I/O), for tests and `load_settings`.
/// Returns `None` on corrupt/invalid JSON. Old JSON missing `jar_override`
/// still parses (serde default).
pub fn settings_from_json(text: &str) -> Option<LauncherSettings> {
    serde_json::from_str(text).ok()
}

pub fn default_dest() -> PathBuf {
    let env_val = std::env::var("CASCADE_ASSETS_DIR").ok();
    let xdg_data_home = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from);
    let home_dir = Some(crate::platform::home());
    let start_dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    default_dest_from(
        env_val.as_deref(),
        &start_dir,
        xdg_data_home.as_deref(),
        home_dir.as_deref(),
    )
}

/// Pure-ish resolution of the default assets destination.
///
/// Precedence:
/// 1. `CASCADE_ASSETS_DIR` when set to an absolute path.
/// 2. Dev-checkout detection: walk up from `start_dir` (the start dir plus
///    at most 4 parents) looking for a `Cargo.toml` containing
///    "cascade-launcher" -> `<root>/local-assets/vanilla-1.8.9`.
/// 3. `XDG_DATA_HOME/cascade/assets` when `xdg_data_home` is absolute.
/// 4. `<home_dir>/.local/share/cascade/assets`.
pub(crate) fn default_dest_from(
    env_val: Option<&str>,
    start_dir: &Path,
    xdg_data_home: Option<&Path>,
    home_dir: Option<&Path>,
) -> PathBuf {
    if let Some(val) = env_val {
        let path = Path::new(val);
        if path.is_absolute() {
            return path.to_path_buf();
        }
    }
    if let Some(root) = find_checkout_root(start_dir) {
        return root.join("local-assets/vanilla-1.8.9");
    }
    if let Some(xdg) = xdg_data_home.filter(|p| p.is_absolute()) {
        return xdg.join("cascade/assets");
    }
    if let Some(home) = home_dir {
        return home.join(".local/share/cascade/assets");
    }
    PathBuf::from(".local/share/cascade/assets")
}

/// Walk up from `start` (itself plus at most 4 parents) looking for a
/// `Cargo.toml` containing "cascade-launcher".
///
/// Two passes over the candidates: prefer one that also declares
/// `[workspace]` (the real workspace root — avoids mistaking a crate's own
/// `Cargo.toml` inside the checkout for the root), otherwise fall back to
/// the nearest manifest mentioning "cascade-launcher".
fn find_checkout_root(start: &Path) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    let mut current: Option<&Path> = Some(start);
    for _ in 0..=4 {
        let Some(dir) = current else { break };
        candidates.push(dir.to_path_buf());
        current = dir.parent();
    }

    let mut hits: Vec<(PathBuf, String)> = Vec::new();
    for dir in &candidates {
        if let Ok(text) = std::fs::read_to_string(dir.join("Cargo.toml")) {
            if text.contains("cascade-launcher") {
                hits.push((dir.clone(), text));
            }
        }
    }
    if let Some((root, _)) = hits.iter().find(|(_, text)| text.contains("[workspace]")) {
        return Some(root.clone());
    }
    hits.into_iter().next().map(|(root, _)| root)
}

pub fn settings_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            let s = crate::platform::home_dir_string();
            if s.is_empty() {
                None
            } else {
                Some(PathBuf::from(s).join(".config"))
            }
        })
        .unwrap_or_else(|| PathBuf::from(".config"));
    base.join("cascade-launcher/settings.json")
}

/// `path` with `suffix` appended to the full file name
/// (e.g. `settings.json` + `.tmp` -> `settings.json.tmp`).
fn with_appended_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut os = path.as_os_str().to_owned();
    os.push(suffix);
    PathBuf::from(os)
}

pub fn load_settings() -> LauncherSettings {
    let path = settings_path();
    match std::fs::read_to_string(&path) {
        Ok(text) => match settings_from_json(&text) {
            Some(settings) => settings,
            None => {
                // Corrupt JSON: back up best-effort, then fall back to defaults.
                let backup = with_appended_suffix(&path, ".bak");
                let _ = std::fs::write(&backup, &text);
                LauncherSettings::default()
            }
        },
        Err(_) => LauncherSettings::default(),
    }
}

pub fn save_settings(s: &LauncherSettings) -> Result<(), String> {
    let path = settings_path();
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let text = settings_to_json(s);
    // Atomic save: write `settings.json.tmp` in the same directory, then rename.
    let tmp_path = with_appended_suffix(&path, ".tmp");
    std::fs::write(&tmp_path, text).map_err(|e| e.to_string())?;
    if let Err(e) = std::fs::rename(&tmp_path, &path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(e.to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_settings() -> LauncherSettings {
        LauncherSettings {
            install_override: Some(PathBuf::from("/opt/minecraft")),
            jar_override: Some(PathBuf::from("/opt/minecraft/versions/1.8.9/1.8.9.jar")),
            dest: PathBuf::from("/data/cascade/assets"),
            patch_source: Some(PathBuf::from("/opt/patches")),
            last_prepared_at: Some("2026-12-13T00:00:00Z".to_string()),
            last_prepared_version: Some("1.8.9".to_string()),
        }
    }

    #[test]
    fn json_roundtrip_preserves_all_fields() {
        let original = sample_settings();
        let json = settings_to_json(&original);
        let parsed = settings_from_json(&json).expect("roundtripped JSON must parse");
        assert_eq!(parsed.install_override, original.install_override);
        assert_eq!(parsed.jar_override, original.jar_override);
        assert_eq!(parsed.dest, original.dest);
        assert_eq!(parsed.patch_source, original.patch_source);
        assert_eq!(parsed.last_prepared_at, original.last_prepared_at);
        assert_eq!(parsed.last_prepared_version, original.last_prepared_version);
    }

    #[test]
    fn json_without_jar_override_parses_with_none() {
        // Old settings files predate `jar_override`; a missing field must
        // still parse (serde default) rather than being treated as corrupt.
        let old_json = r#"{
            "install_override": "/opt/minecraft",
            "dest": "/data/cascade/assets",
            "patch_source": null,
            "last_prepared_at": "2024-01-01T00:00:00Z",
            "last_prepared_version": "1.8.9"
        }"#;
        let parsed =
            settings_from_json(old_json).expect("old JSON without jar_override must parse");
        assert_eq!(parsed.jar_override, None);
        assert_eq!(parsed.dest, PathBuf::from("/data/cascade/assets"));
        assert_eq!(
            parsed.install_override,
            Some(PathBuf::from("/opt/minecraft"))
        );
    }

    #[test]
    fn json_invalid_returns_none() {
        assert!(settings_from_json("{ not json").is_none());
        assert!(settings_from_json("").is_none());
    }

    #[test]
    fn default_dest_from_absolute_env_wins() {
        let dest = default_dest_from(
            Some("/opt/cascade-assets"),
            Path::new("/definitely/not/a/cascade/checkout"),
            Some(Path::new("/xdg/data")),
            Some(Path::new("/home/tester")),
        );
        assert_eq!(dest, PathBuf::from("/opt/cascade-assets"));
    }

    #[test]
    fn default_dest_from_relative_env_is_ignored_and_uses_xdg() {
        let dest = default_dest_from(
            Some("relative/assets"),
            Path::new("/definitely/not/a/cascade/checkout"),
            Some(Path::new("/xdg/data")),
            Some(Path::new("/home/tester")),
        );
        assert_eq!(dest, PathBuf::from("/xdg/data/cascade/assets"));
    }

    #[test]
    fn default_dest_from_home_fallback_when_no_xdg() {
        let dest = default_dest_from(
            None,
            Path::new("/definitely/not/a/cascade/checkout"),
            None,
            Some(Path::new("/home/tester")),
        );
        assert_eq!(
            dest,
            PathBuf::from("/home/tester/.local/share/cascade/assets")
        );
    }

    #[test]
    fn default_dest_from_relative_xdg_is_ignored() {
        let dest = default_dest_from(
            Some(""),
            Path::new("/definitely/not/a/cascade/checkout"),
            Some(Path::new("relative/xdg")),
            Some(Path::new("/home/tester")),
        );
        assert_eq!(
            dest,
            PathBuf::from("/home/tester/.local/share/cascade/assets")
        );
    }

    #[test]
    fn default_dest_from_filesystem_root_falls_back() {
        // Walk-up terminates immediately at `/` (no parent) and falls through.
        let dest = default_dest_from(
            None,
            Path::new("/"),
            Some(Path::new("/xdg/data")),
            Some(Path::new("/home/tester")),
        );
        assert_eq!(dest, PathBuf::from("/xdg/data/cascade/assets"));
    }

    fn make_checkout_fixture(label: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "cascade-launcher-settings-test-{}-{}",
            std::process::id(),
            label
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("create fixture dir");
        std::fs::write(
            root.join("Cargo.toml"),
            "[workspace]\nmembers = [\"crates/cascade-launcher\"]\n",
        )
        .expect("write fixture Cargo.toml");
        root
    }

    #[test]
    fn default_dest_from_detects_checkout_root() {
        let root = make_checkout_fixture("checkout-hit");
        let nested = root.join("crates/cascade-launcher");
        let dest = default_dest_from(
            None,
            &nested,
            Some(Path::new("/xdg/data")),
            Some(Path::new("/home/tester")),
        );
        assert_eq!(dest, root.join("local-assets/vanilla-1.8.9"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn default_dest_from_checkout_beyond_four_parents_is_not_detected() {
        let root = make_checkout_fixture("checkout-miss");
        // Root is 5 parents above the start dir: outside the walk-up bound.
        let nested = root.join("a/b/c/d/e");
        let dest = default_dest_from(
            None,
            &nested,
            Some(Path::new("/xdg/data")),
            Some(Path::new("/home/tester")),
        );
        assert_eq!(dest, PathBuf::from("/xdg/data/cascade/assets"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
