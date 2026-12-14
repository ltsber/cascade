//! Launcher settings persistence (Agent 9 owns full implementation).
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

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

/// Process-static memoization of `find_checkout_root` results, keyed by
/// start directory, so repeated `load_settings` calls in one process do not
/// re-read up to five `Cargo.toml` files each time. Keying by `start_dir`
/// (rather than a single `OnceLock` value) keeps distinct start directories
/// — e.g. tests using different temp fixtures — independent of each other.
/// A relative start is keyed by its absolute join with the current directory
/// at call time, so a working-directory change cannot alias a stale entry.
/// The number of distinct start directories in a launcher process is tiny,
/// so no eviction is needed.
static CHECKOUT_ROOT_CACHE: OnceLock<Mutex<HashMap<PathBuf, Option<PathBuf>>>> = OnceLock::new();

fn checkout_root_cache() -> &'static Mutex<HashMap<PathBuf, Option<PathBuf>>> {
    CHECKOUT_ROOT_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// `find_checkout_root` with memoization per start directory. The lock is
/// released before any filesystem I/O; a poisoned lock is recovered from
/// (`into_inner`) so caching can never break settings loading.
fn find_checkout_root(start: &Path) -> Option<PathBuf> {
    let cache_key: Option<PathBuf> = if start.is_absolute() {
        Some(start.to_path_buf())
    } else {
        std::env::current_dir().ok().map(|cwd| cwd.join(start))
    };
    if let Some(key) = &cache_key {
        let cache = checkout_root_cache()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(cached) = cache.get(key) {
            return cached.clone();
        }
    }
    let result = find_checkout_root_uncached(start);
    if let Some(key) = cache_key {
        let mut cache = checkout_root_cache()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        cache.insert(key, result.clone());
    }
    result
}

/// Walk up from `start` (itself plus at most 4 parents) looking for a
/// `Cargo.toml` containing "cascade-launcher".
///
/// Two passes over the candidates: prefer one that also declares
/// `[workspace]` (the real workspace root — avoids mistaking a crate's own
/// `Cargo.toml` inside the checkout for the root), otherwise fall back to
/// the nearest manifest mentioning "cascade-launcher".
fn find_checkout_root_uncached(start: &Path) -> Option<PathBuf> {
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
    load_settings_from(&settings_path())
}

/// Load settings from an explicit `path` (extracted from `load_settings`
/// so tests can point it at a temp file instead of the env-based path).
///
/// - Read failure (e.g. missing file): defaults, no backup.
/// - Non-UTF-8 content: copy the raw bytes to `path.bak` (best effort),
///   then defaults. (`read_to_string` alone would silently skip the backup.)
/// - Invalid JSON: copy the text to `path.bak` (best effort), then defaults.
fn load_settings_from(path: &Path) -> LauncherSettings {
    match std::fs::read(path) {
        Err(_) => LauncherSettings::default(),
        Ok(bytes) => match std::str::from_utf8(&bytes) {
            Err(_) => {
                // Non-UTF-8: preserve the raw bytes before falling back.
                let backup = with_appended_suffix(path, ".bak");
                let _ = std::fs::write(&backup, &bytes);
                LauncherSettings::default()
            }
            Ok(text) => match settings_from_json(text) {
                Some(settings) => settings,
                None => {
                    // Corrupt JSON: back up best-effort, then fall back to defaults.
                    let backup = with_appended_suffix(path, ".bak");
                    let _ = std::fs::write(&backup, text);
                    LauncherSettings::default()
                }
            },
        },
    }
}

/// Monotonic counter making each save's temporary file unique within this
/// process (combined with the pid, unique across processes sharing the
/// settings directory), so concurrent saves never truncate each other's
/// tmp file or race on rename.
static SAVE_TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn save_settings(s: &LauncherSettings) -> Result<(), String> {
    save_settings_to(&settings_path(), s)
}

/// Save `s` to an explicit `path` (extracted from `save_settings` so tests
/// can point it at a temp file instead of the env-based path).
///
/// Atomic save: write a per-call unique tmp file
/// (`settings.json.tmp.<pid>.<counter>`) in the same directory, then rename
/// over `path`. On error only this call's own tmp file is removed, never a
/// concurrent caller's.
fn save_settings_to(path: &Path, s: &LauncherSettings) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let text = settings_to_json(s);
    let counter = SAVE_TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_path = with_appended_suffix(path, &format!(".tmp.{}.{}", std::process::id(), counter));
    if let Err(e) = std::fs::write(&tmp_path, text) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(e.to_string());
    }
    if let Err(e) = std::fs::rename(&tmp_path, path) {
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
    fn find_checkout_root_result_is_cached_per_start_dir() {
        let root = make_checkout_fixture("checkout-cache-hit");
        let nested = root.join("crates/cascade-launcher");
        let first = default_dest_from(
            None,
            &nested,
            Some(Path::new("/xdg/data")),
            Some(Path::new("/home/tester")),
        );
        assert_eq!(first, root.join("local-assets/vanilla-1.8.9"));
        // Removing the manifest must not change the memoized result for the
        // same start dir (no re-read of Cargo.toml files), while a different
        // start dir still resolves independently (falls through to XDG).
        std::fs::remove_file(root.join("Cargo.toml")).expect("remove fixture Cargo.toml");
        let second = default_dest_from(
            None,
            &nested,
            Some(Path::new("/xdg/data")),
            Some(Path::new("/home/tester")),
        );
        assert_eq!(second, root.join("local-assets/vanilla-1.8.9"));
        let other = default_dest_from(
            None,
            Path::new("/definitely/not/a/cascade/checkout-cache-other"),
            Some(Path::new("/xdg/data")),
            Some(Path::new("/home/tester")),
        );
        assert_eq!(other, PathBuf::from("/xdg/data/cascade/assets"));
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

    fn make_temp_settings_path(label: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "cascade-launcher-settings-test-{}-{}",
            std::process::id(),
            label
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("create temp settings dir");
        root.join("settings.json")
    }

    #[test]
    fn load_settings_from_non_utf8_creates_bak_with_raw_bytes_and_defaults() {
        let path = make_temp_settings_path("non-utf8");
        // 0xFF/0xFE can never appear in valid UTF-8.
        let raw: [u8; 5] = [0xff, 0xfe, 0x00, b'{', b'}'];
        std::fs::write(&path, raw).expect("write non-UTF8 settings file");

        let loaded = load_settings_from(&path);

        let expected_default = LauncherSettings::default();
        assert_eq!(loaded.dest, expected_default.dest);
        assert_eq!(loaded.install_override, None);
        assert_eq!(loaded.jar_override, None);
        assert_eq!(loaded.patch_source, None);
        assert_eq!(loaded.last_prepared_at, None);
        assert_eq!(loaded.last_prepared_version, None);

        let backup = with_appended_suffix(&path, ".bak");
        let backed_up = std::fs::read(&backup).expect("non-UTF8 load must create .bak");
        assert_eq!(backed_up, raw);

        if let Some(parent) = path.parent() {
            let _ = std::fs::remove_dir_all(parent);
        }
    }

    #[test]
    fn load_settings_from_missing_file_returns_defaults_without_bak() {
        let path = make_temp_settings_path("missing");
        // Parent dir exists (fixture), but the settings file does not.
        let loaded = load_settings_from(&path);

        let expected_default = LauncherSettings::default();
        assert_eq!(loaded.dest, expected_default.dest);
        assert_eq!(loaded.install_override, None);
        assert_eq!(loaded.jar_override, None);

        let backup = with_appended_suffix(&path, ".bak");
        assert!(!backup.exists(), "missing file must not create a .bak");

        if let Some(parent) = path.parent() {
            let _ = std::fs::remove_dir_all(parent);
        }
    }

    #[test]
    fn load_settings_from_invalid_json_creates_bak_and_defaults() {
        let path = make_temp_settings_path("invalid-json");
        std::fs::write(&path, "{ not json").expect("write invalid-JSON settings file");

        let loaded = load_settings_from(&path);

        let expected_default = LauncherSettings::default();
        assert_eq!(loaded.dest, expected_default.dest);
        assert_eq!(loaded.install_override, None);

        let backup = with_appended_suffix(&path, ".bak");
        let backed_up = std::fs::read_to_string(&backup).expect("invalid JSON must create .bak");
        assert_eq!(backed_up, "{ not json");

        if let Some(parent) = path.parent() {
            let _ = std::fs::remove_dir_all(parent);
        }
    }

    #[test]
    fn concurrent_save_settings_to_all_succeed_and_final_parses() {
        use std::sync::{Arc, Barrier};

        let path = make_temp_settings_path("concurrent-save");
        let barrier = Arc::new(Barrier::new(20));
        let mut handles = Vec::new();
        for thread in 0..20usize {
            let barrier = Arc::clone(&barrier);
            let path = path.clone();
            handles.push(std::thread::spawn(move || {
                barrier.wait();
                for iteration in 0..10usize {
                    let marker = format!("{thread}-{iteration}");
                    let settings = LauncherSettings {
                        install_override: None,
                        jar_override: None,
                        dest: PathBuf::from(format!("/data/concurrent/{marker}")),
                        patch_source: None,
                        last_prepared_at: Some(marker.clone()),
                        last_prepared_version: Some(marker),
                    };
                    save_settings_to(&path, &settings)
                        .expect("concurrent save_settings_to must succeed");
                }
            }));
        }
        for handle in handles {
            handle.join().expect("concurrent save thread panicked");
        }

        let text = std::fs::read_to_string(&path).expect("settings file must exist after saves");
        let parsed =
            settings_from_json(&text).expect("final settings file must parse (not torn JSON)");
        // Final file must equal exactly one written value set: dest and the
        // marker fields all came from the same save.
        let marker = parsed
            .dest
            .file_name()
            .and_then(|name| name.to_str())
            .expect("final dest must carry a marker file name")
            .to_owned();
        assert_eq!(
            parsed.last_prepared_version.as_deref(),
            Some(marker.as_str())
        );
        assert_eq!(parsed.last_prepared_at.as_deref(), Some(marker.as_str()));
        let mut parts = marker.split('-');
        let thread: usize = parts
            .next()
            .expect("marker thread")
            .parse()
            .expect("thread id");
        let iteration: usize = parts
            .next()
            .expect("marker iteration")
            .parse()
            .expect("iteration id");
        assert!(
            parts.next().is_none(),
            "marker must be <thread>-<iteration>"
        );
        assert!((0..20).contains(&thread) && (0..10).contains(&iteration));

        // No per-call tmp files may be left behind.
        if let Some(parent) = path.parent() {
            let mut names: Vec<String> = std::fs::read_dir(parent)
                .expect("read settings dir")
                .map(|entry| {
                    entry
                        .expect("dir entry")
                        .file_name()
                        .to_string_lossy()
                        .into_owned()
                })
                .collect();
            names.sort();
            assert_eq!(names, vec!["settings.json".to_string()]);
            let _ = std::fs::remove_dir_all(parent);
        }
    }
}
