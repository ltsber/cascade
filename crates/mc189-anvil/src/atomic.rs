//! Atomic replacement of save files via a temporary sibling plus rename.
//!
//! Every write goes to a uniquely named file in the target's directory,
//! is flushed and fsynced, then atomically renamed over the target; the
//! parent directory is fsynced so the rename survives a crash. A
//! failure before commit leaves the previous file byte-for-byte intact
//! and removes the temporary file.

use crate::AnvilError;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn err_io(e: io::Error) -> AnvilError {
    AnvilError::Io(e.to_string())
}

fn parent_dir(path: &Path) -> PathBuf {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// A unique temporary path in the same directory as `target`, so
/// `std::fs::rename` is an atomic same-filesystem replace.
pub(crate) fn temp_sibling(target: &Path) -> PathBuf {
    let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "save".to_string());
    parent_dir(target).join(format!(
        ".{name}.cascade-tmp-{}-{nanos}-{n}",
        std::process::id()
    ))
}

/// Fsync a parent directory so the preceding rename is durable where
/// the platform supports directory fsync.
pub(crate) fn sync_dir(dir: &Path) -> Result<(), AnvilError> {
    #[cfg(unix)]
    {
        match File::open(dir).and_then(|f| f.sync_all()) {
            Ok(()) => Ok(()),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::InvalidInput | io::ErrorKind::Unsupported
                ) =>
            {
                Ok(())
            }
            Err(e) => Err(err_io(e)),
        }
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
        Ok(())
    }
}

/// A staged replacement file. Dropping it without [`TempFile::commit`]
/// removes the temporary file, leaving the target untouched.
pub(crate) struct TempFile {
    path: PathBuf,
    file: Option<File>,
    committed: bool,
}

impl TempFile {
    pub(crate) fn create(target: &Path) -> Result<Self, AnvilError> {
        let path = temp_sibling(target);
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(err_io)?;
        Ok(Self {
            path,
            file: Some(file),
            committed: false,
        })
    }

    pub(crate) fn file(&mut self) -> &mut File {
        self.file.as_mut().expect("temp file alive before commit")
    }

    #[cfg(test)]
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Flush and fsync the staged file, atomically replace `target`
    /// with it, and fsync the parent directory.
    pub(crate) fn commit(mut self, target: &Path) -> Result<(), AnvilError> {
        let mut file = self.file.take().expect("temp file alive before commit");
        file.flush().map_err(err_io)?;
        file.sync_all().map_err(err_io)?;
        drop(file);
        std::fs::rename(&self.path, target).map_err(err_io)?;
        self.committed = true;
        sync_dir(&parent_dir(target))
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        self.file.take();
        if !self.committed {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Atomically replace `path` with `bytes`: temp sibling in the same
/// directory, fsync file, rename, fsync parent directory. Creates parent
/// directories as needed. On any error the prior file is untouched.
pub fn write_file_atomic(path: &Path, bytes: &[u8]) -> Result<(), AnvilError> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(err_io)?;
    }
    let mut temp = TempFile::create(path)?;
    temp.file().write_all(bytes).map_err(err_io)?;
    temp.commit(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_ID: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(label: &str) -> PathBuf {
        let n = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "mc189-anvil-atomic-{label}-{}-{nanos}-{n}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn leftovers(dir: &Path) -> Vec<String> {
        std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(".cascade-tmp-"))
            .collect()
    }

    #[test]
    fn crash_mid_write_keeps_previous_bytes_until_rename() {
        let dir = temp_dir("crash");
        let path = dir.join("level.dat");
        let previous = b"previous complete save bytes".to_vec();
        std::fs::write(&path, &previous).unwrap();

        // Simulate a crash after partial writes to the staged file:
        // dropping the guard without committing must leave the target
        // byte-identical and clean up the staging file.
        let mut staged = TempFile::create(&path).unwrap();
        staged.file().write_all(b"partial").unwrap();
        staged.file().flush().unwrap();
        assert_ne!(staged.path(), path);
        assert_eq!(std::fs::read(&path).unwrap(), previous);
        drop(staged);
        assert_eq!(std::fs::read(&path).unwrap(), previous);
        assert!(leftovers(&dir).is_empty());

        // A completed commit replaces the target atomically.
        let next = b"new complete save bytes, longer than the old one".to_vec();
        write_file_atomic(&path, &next).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), next);
        assert!(leftovers(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stale_temp_sibling_does_not_affect_atomic_write() {
        let dir = temp_dir("stale");
        let path = dir.join("cascade-player.json");
        std::fs::write(&path, b"{\"format\":1}").unwrap();
        std::fs::write(dir.join(".cascade-player.json.cascade-tmp-old"), b"garbage").unwrap();

        write_file_atomic(&path, b"{\"format\":2}").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"{\"format\":2}");
        assert!(dir.join(".cascade-player.json.cascade-tmp-old").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
