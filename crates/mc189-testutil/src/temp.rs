//! Unique temp-directory guard: creates a fresh directory under
//! `std::env::temp_dir()` and removes it recursively on drop.
//!
//! The uniqueness token combines prefix + pid + wall-clock nanos +
//! a process-wide atomic counter, and creation retries on
//! `AlreadyExists`, so parallel tests in one process (and leaf tests
//! in sibling processes) never share a path. Worked-on copies of
//! originals belong under a guard like this — never pass an original
//! save/world path to code under test (TESTING.md oracle safety).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// RAII guard for a unique temporary directory. Drop removes the whole
/// tree (best-effort: removal errors are ignored so drop never panics).
#[derive(Debug)]
pub struct TempDirGuard {
    path: PathBuf,
}

/// Alias matching the shorter name many callers reach for.
pub type TempDir = TempDirGuard;

impl TempDirGuard {
    /// Create a unique directory under `std::env::temp_dir()` with the
    /// default `mc189-testutil` prefix.
    pub fn new() -> io::Result<Self> {
        Self::with_prefix("mc189-testutil")
    }

    /// Create a unique directory under `std::env::temp_dir()`. The
    /// prefix is sanitised to `[A-Za-z0-9._-]` (other chars become `-`,
    /// leading `-`/`.` trimmed, max 32 chars) so it can never escape
    /// the temp dir or inject path separators.
    pub fn with_prefix(prefix: &str) -> io::Result<Self> {
        let prefix = sanitize_prefix(prefix);
        let pid = std::process::id();
        for _ in 0..1000 {
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let candidate = std::env::temp_dir().join(format!("{prefix}-{pid}-{nanos}-{n}"));
            match fs::create_dir(&candidate) {
                Ok(()) => return Ok(Self { path: candidate }),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "could not create a unique temp directory after 1000 attempts",
        ))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Disarm the guard: the directory is kept and its path returned
    /// (caller takes over cleanup). Use only for fixtures that must
    /// outlive the guard.
    pub fn keep(self) -> PathBuf {
        let path = self.path.clone();
        std::mem::forget(self);
        path
    }
}

impl AsRef<Path> for TempDirGuard {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn sanitize_prefix(prefix: &str) -> String {
    let cleaned: String = prefix
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .take(32)
        .collect();
    let trimmed = cleaned.trim_matches(|c| c == '-' || c == '.');
    if trimmed.is_empty() {
        "mc189-testutil".to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_under_temp_dir_and_cleans_up_on_drop() {
        let path;
        {
            let dir = TempDirGuard::new().unwrap();
            path = dir.path().to_path_buf();
            assert!(path.is_dir());
            assert_eq!(path.parent(), Some(std::env::temp_dir().as_path()));
            std::fs::write(path.join("marker.txt"), b"x").unwrap();
            assert!(path.join("marker.txt").exists());
        }
        assert!(!path.exists(), "directory (and contents) removed on drop");
    }

    #[test]
    fn guards_are_unique() {
        let a = TempDirGuard::new().unwrap();
        let b = TempDir::new().unwrap();
        assert_ne!(a.path(), b.path());
        assert!(a.path().is_dir() && b.path().is_dir());
    }

    #[test]
    fn prefix_is_sanitised_and_cannot_escape() {
        let dir = TempDirGuard::with_prefix("../../evil//prefix").unwrap();
        assert_eq!(dir.path().parent(), Some(std::env::temp_dir().as_path()));
        let name = dir
            .path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        assert!(!name.contains('/'), "no separators in dir name: {name}");
        assert!(name.starts_with("evil"), "sanitised prefix: {name}");

        let fallback = TempDirGuard::with_prefix("///").unwrap();
        let name = fallback
            .path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        assert!(
            name.starts_with("mc189-testutil"),
            "fallback prefix: {name}"
        );
    }

    #[test]
    fn keep_disarms_cleanup() {
        let path = TempDirGuard::new().unwrap().keep();
        assert!(path.is_dir());
        let _ = fs::remove_dir_all(&path); // manual cleanup, test is the owner now
        assert!(!path.exists());
    }
}
