//! Patch bundles: versioned file sets applied over the prepared assets
//! (or a future game build). Implemented by Agent 2 (launcher build batch).
//!
//! A patch is a directory (downloaded elsewhere / later via HTTP) containing
//! a `patch.json` manifest (`version` plus `files` with path/sha256/size)
//! and a `files/` payload subtree at repo-relative paths.
//! Applying verifies SHA-256 per file, backs up replaced files under
//! `.patch-backup/<version>/`, and never touches files outside dest.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PatchFile {
    pub path: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PatchManifest {
    pub version: String,
    pub files: Vec<PatchFile>,
}

#[derive(Debug, Clone)]
pub struct PatchPlan {
    pub manifest: PatchManifest,
    /// Files missing or hash-different in dest (would be written).
    pub to_write: Vec<PatchFile>,
    /// Files already byte-identical.
    pub up_to_date: Vec<PatchFile>,
}

pub fn load_manifest(patch_dir: &std::path::Path) -> Result<PatchManifest, super::AssetError> {
    let _ = patch_dir;
    Err(super::AssetError::NotImplemented("load_manifest (Agent 2)"))
}

pub fn plan_patch(
    dest: &std::path::Path,
    manifest: &PatchManifest,
) -> Result<PatchPlan, super::AssetError> {
    let _ = (dest, manifest);
    Err(super::AssetError::NotImplemented("plan_patch (Agent 2)"))
}

pub fn apply_local_patch(
    patch_dir: &std::path::Path,
    dest: &std::path::Path,
    plan: &PatchPlan,
) -> Result<usize, super::AssetError> {
    let _ = (patch_dir, dest, plan);
    let _: Option<PathBuf> = None;
    Err(super::AssetError::NotImplemented(
        "apply_local_patch (Agent 2)",
    ))
}
