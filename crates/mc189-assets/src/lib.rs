#![allow(dead_code)] // skeleton API surface; implemented by launcher agents
//! Local asset preparation for Cascade.
//!
//! Legal model: this crate copies files from an installation the user
//! already owns into a local, git-ignored destination. It never bundles
//! or redistributes Mojang assets, and never executes Java/Mojang code.
//! The merged layout mirrors the 1.8.9 reality: most assets live in the
//! client JAR, sounds/languages/icons in the hash-object store.

pub mod detect;
pub mod patch;
pub mod prepare;

use std::fmt;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallKind {
    Flatpak,
    Native,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installation {
    pub kind: InstallKind,
    pub root: PathBuf,
    pub client_jar: PathBuf,
    pub asset_index: PathBuf,
    pub assets_dir: PathBuf,
}

impl Installation {
    pub fn display_name(&self) -> String {
        match self.kind {
            InstallKind::Flatpak => "PineconeMC / ElyPrismLauncher (Flatpak)".to_string(),
            InstallKind::Native => "ElyPrismLauncher (native)".to_string(),
            InstallKind::Custom => format!("Custom ({})", self.root.display()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssetError {
    NotFound(String),
    Corrupt(String),
    HashMismatch {
        path: String,
        expected: String,
        actual: String,
    },
    Io(String),
    NotImplemented(&'static str),
}

impl fmt::Display for AssetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AssetError::NotFound(m) => write!(f, "not found: {m}"),
            AssetError::Corrupt(m) => write!(f, "corrupt: {m}"),
            AssetError::HashMismatch {
                path,
                expected,
                actual,
            } => {
                write!(
                    f,
                    "hash mismatch for {path}: expected {expected}, got {actual}"
                )
            }
            AssetError::Io(m) => write!(f, "io error: {m}"),
            AssetError::NotImplemented(what) => write!(f, "not implemented yet: {what}"),
        }
    }
}
impl std::error::Error for AssetError {}

/// Detect candidate installations (Flatpak primary, native secondary,
/// $MC189_GAME_DIR / ~/.minecraft custom layouts). Never panics.
pub fn detect_installations() -> Vec<Installation> {
    detect::detect_installations()
}

/// Detect with manual overrides: `jar_override` (a chosen client JAR file)
/// wins, then `override_root` (a chosen install folder), then auto-detect.
pub fn detect_with_overrides(
    override_root: Option<&std::path::Path>,
    jar_override: Option<&std::path::Path>,
) -> Vec<Installation> {
    detect::detect_with_overrides(override_root, jar_override)
}

/// Build an installation from a manually chosen client JAR file.
pub fn installation_from_jar(jar: &std::path::Path) -> Option<Installation> {
    detect::from_jar_path(jar)
}

#[derive(Debug, Clone)]
pub struct PrepareOptions {
    pub dest: PathBuf,
    pub dry_run: bool,
    /// Verify SHA-1 of every index object while copying.
    pub verify_hashes: bool,
}

#[derive(Debug, Clone)]
pub struct PrepareProgress {
    pub phase: String,
    pub done: usize,
    pub total: usize,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct PrepareReport {
    pub source_jar: PathBuf,
    pub source_jar_sha256: String,
    pub source_index: PathBuf,
    pub dest: PathBuf,
    pub files_copied: usize,
    pub total_bytes: u64,
    pub missing: Vec<String>,
    pub hash_mismatches: Vec<String>,
    pub counts: std::collections::BTreeMap<String, usize>,
    pub manifest_path: Option<PathBuf>,
    pub dry_run: bool,
}

pub fn prepare_assets(
    install: &Installation,
    opts: &PrepareOptions,
    progress: &dyn Fn(PrepareProgress) -> bool,
) -> Result<PrepareReport, AssetError> {
    prepare::prepare_assets(install, opts, progress)
}
