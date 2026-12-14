//! Patch bundles: versioned file sets applied over the prepared assets
//! (or a future game build). Implemented by Agent 2 (launcher build batch).
//!
//! A patch is a directory (downloaded elsewhere / later via HTTP) containing
//! a `patch.json` manifest (`version` plus `files` with path/sha256/size)
//! and a `files/` payload subtree at repo-relative paths.
//! Applying verifies SHA-256 per file, backs up replaced files under
//! `.patch-backup/<version>/`, and never touches files outside dest.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use super::AssetError;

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

/// Validate a manifest-relative path and return it normalized to a
/// `PathBuf` built only from `Normal` components.
///
/// Rejects: empty paths, backslashes, absolute paths, `..` components,
/// and paths with no normal component at all (e.g. `"."`).
fn validate_rel_path(path: &str) -> Result<PathBuf, AssetError> {
    if path.is_empty() {
        return Err(AssetError::Corrupt("patch file path is empty".to_string()));
    }
    if path.contains('\\') {
        return Err(AssetError::Corrupt(format!(
            "patch file path must not contain backslashes: {path:?}"
        )));
    }
    if path.contains('\0') {
        return Err(AssetError::Corrupt(format!(
            "patch file path must not contain NUL: {path:?}"
        )));
    }
    let p = Path::new(path);
    if p.is_absolute() {
        return Err(AssetError::Corrupt(format!(
            "patch file path must be relative: {path:?}"
        )));
    }
    let mut out = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(AssetError::Corrupt(format!(
                    "patch file path escapes its root: {path:?}"
                )));
            }
        }
    }
    if out.as_os_str().is_empty() {
        return Err(AssetError::Corrupt(format!(
            "patch file path has no file component: {path:?}"
        )));
    }
    Ok(out)
}

fn validate_sha256(path: &str, sha256: &str) -> Result<(), AssetError> {
    let ok = sha256.len() == 64
        && sha256
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if !ok {
        return Err(AssetError::Corrupt(format!(
            "invalid sha256 for {path:?}: expected 64 lowercase hex chars, got {sha256:?}"
        )));
    }
    Ok(())
}

/// The manifest `version` becomes a single directory component under
/// `.patch-backup/`, so it must be one non-empty normal component.
fn validate_version(version: &str) -> Result<PathBuf, AssetError> {
    if version.trim().is_empty()
        || version.contains('/')
        || version.contains('\\')
        || version.contains('\0')
        || version == "."
        || version == ".."
        || Path::new(version).is_absolute()
    {
        return Err(AssetError::Corrupt(format!(
            "invalid patch version: {version:?}"
        )));
    }
    let mut comps = Path::new(version).components();
    match (comps.next(), comps.next()) {
        (Some(Component::Normal(_)), None) => Ok(PathBuf::from(version)),
        _ => Err(AssetError::Corrupt(format!(
            "invalid patch version: {version:?}"
        ))),
    }
}

fn validate_manifest(manifest: &PatchManifest) -> Result<(), AssetError> {
    validate_manifest_paths(manifest).map(|_| ())
}

/// Like [`validate_manifest`], but also returns the validated relative
/// paths (in manifest order) so callers do not re-validate/rebuild them.
fn validate_manifest_paths(manifest: &PatchManifest) -> Result<Vec<PathBuf>, AssetError> {
    validate_version(&manifest.version)?;
    let mut rel_paths = Vec::with_capacity(manifest.files.len());
    for file in &manifest.files {
        rel_paths.push(validate_rel_path(&file.path)?);
        validate_sha256(&file.path, &file.sha256)?;
    }
    Ok(rel_paths)
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

/// Size of the single streaming buffer reused across every hash in one
/// plan/apply call (never materializes a whole file in memory).
const HASH_BUF_SIZE: usize = 64 * 1024;

/// Stream-hash `path` with SHA-256 into `buf` (reused across files),
/// returning the raw digest. Bytes are hashed as they pass through and
/// discarded; nothing is stored.
fn hash_file(path: &Path, buf: &mut [u8]) -> Result<[u8; 32], AssetError> {
    debug_assert!(!buf.is_empty(), "hash buffer must be non-empty");
    let mut file = std::fs::File::open(path)
        .map_err(|e| AssetError::Io(format!("cannot open {}: {e}", path.display())))?;
    let mut hasher = Sha256::new();
    loop {
        let n = file
            .read(buf)
            .map_err(|e| AssetError::Io(format!("cannot read {}: {e}", path.display())))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let mut digest = [0u8; 32];
    digest.copy_from_slice(&hasher.finalize());
    Ok(digest)
}

/// Compare a raw digest against a lowercase hex string without allocating
/// (in particular, no hex `String` is built on the matching path).
/// Malformed expected values simply never match, exactly as a string
/// comparison against the canonical hex form would behave.
fn digest_matches_hex(digest: &[u8; 32], expected: &str) -> bool {
    fn nibble(c: u8) -> Option<u8> {
        match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            _ => None,
        }
    }
    let exp = expected.as_bytes();
    if exp.len() != digest.len() * 2 {
        return false;
    }
    for (i, &byte) in digest.iter().enumerate() {
        let (Some(hi), Some(lo)) = (nibble(exp[i * 2]), nibble(exp[i * 2 + 1])) else {
            return false;
        };
        if (hi << 4) | lo != byte {
            return false;
        }
    }
    true
}

/// Canonicalize `dir` and require it to stay inside `canonical_root`
/// (guards against symlink escapes when writing into dest subdirs).
fn ensure_dir_inside(canonical_root: &Path, dir: &Path) -> Result<(), AssetError> {
    let canon = dir
        .canonicalize()
        .map_err(|e| AssetError::Io(format!("cannot canonicalize {}: {e}", dir.display())))?;
    if !canon.starts_with(canonical_root) {
        return Err(AssetError::Corrupt(format!(
            "refusing to access path outside destination: {}",
            dir.display()
        )));
    }
    Ok(())
}

/// Split `path` at its longest existing prefix (walking ancestors from
/// `path` itself upward; `symlink_metadata` also sees dangling links),
/// returning `(canonical_prefix, remaining_components)`. The remainder
/// is non-existent by construction, so it cannot contain symlinks; any
/// symlinks in the existing chain are resolved by canonicalization.
fn existing_prefix(path: &Path) -> Result<(PathBuf, PathBuf), AssetError> {
    for ancestor in path.ancestors() {
        if ancestor.as_os_str().is_empty() {
            // Relative path with no existing named ancestor: the cwd is
            // the existing prefix.
            let cwd = std::env::current_dir()
                .map_err(|e| AssetError::Io(format!("cannot get current directory: {e}")))?;
            let canon = cwd.canonicalize().map_err(|e| {
                AssetError::Io(format!("cannot canonicalize {}: {e}", cwd.display()))
            })?;
            let remainder = path.strip_prefix(ancestor).unwrap_or(path);
            return Ok((canon, remainder.to_path_buf()));
        }
        if std::fs::symlink_metadata(ancestor).is_ok() {
            let canon = ancestor.canonicalize().map_err(|e| {
                AssetError::Io(format!("cannot canonicalize {}: {e}", ancestor.display()))
            })?;
            let remainder = path.strip_prefix(ancestor).unwrap_or(path);
            return Ok((canon, remainder.to_path_buf()));
        }
    }
    Err(AssetError::Io(format!(
        "cannot resolve path: {}",
        path.display()
    )))
}

/// Canonical form of `path` even if it (or its parent chain) does not
/// exist yet: canonical existing prefix plus the remaining components.
/// Used for the dest root before dest is created.
fn canonical_logical_path(path: &Path) -> Result<PathBuf, AssetError> {
    let (canon_prefix, remainder) = existing_prefix(path)?;
    Ok(canon_prefix.join(remainder))
}

/// Validate that `dest.join(rel)` stays inside `dest`, whether or not
/// dest (or the file's parent dirs) exist yet, and return the
/// canonical-ish destination path: canonical existing prefix of the
/// parent plus the remaining components plus the file name.
///
/// The canonical dest root is computed without creating dest
/// ([`canonical_logical_path`]). The parent chain is split at its
/// longest existing prefix (`existing_prefix`): that prefix is
/// canonicalized (resolving any symlinks in it, so a symlinked parent
/// escaping dest is detected even when the target subdir does not
/// exist yet), and the remainder is non-existent by construction, so
/// it contains no symlink components. The resulting logical parent
/// must start with the canonical dest root.
fn validate_dest_path(dest: &Path, rel: &Path) -> Result<PathBuf, AssetError> {
    let dest_root_canonical = canonical_logical_path(dest)?;
    let dest_path = dest.join(rel);
    let parent = dest_path.parent().unwrap_or(dest_path.as_path());
    let (canon_prefix, remainder) = existing_prefix(parent)?;
    let logical_parent = canon_prefix.join(&remainder);
    if !logical_parent.starts_with(&dest_root_canonical) {
        return Err(AssetError::Corrupt(format!(
            "refusing to access path outside destination: {}",
            parent.display()
        )));
    }
    // The existing prefix must be a directory for the parent chain to be
    // creatable at all; a file (or a link to one) can never be a parent.
    let is_dir = std::fs::metadata(&canon_prefix)
        .map(|m| m.is_dir())
        .map_err(|e| AssetError::Io(format!("cannot stat {}: {e}", canon_prefix.display())))?;
    if !is_dir {
        return Err(AssetError::Io(format!(
            "destination parent is not a directory: {}",
            parent.display()
        )));
    }
    Ok(match dest_path.file_name() {
        Some(name) => logical_parent.join(name),
        None => logical_parent,
    })
}

pub fn load_manifest(patch_dir: &std::path::Path) -> Result<PatchManifest, super::AssetError> {
    let manifest_path = patch_dir.join("patch.json");
    let text = match std::fs::read_to_string(&manifest_path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(AssetError::NotFound(format!(
                "patch manifest not found: {}",
                manifest_path.display()
            )));
        }
        Err(e) => {
            return Err(AssetError::Io(format!(
                "cannot read {}: {e}",
                manifest_path.display()
            )));
        }
    };
    let manifest: PatchManifest = serde_json::from_str(&text).map_err(|e| {
        AssetError::Corrupt(format!(
            "invalid patch.json {}: {e}",
            manifest_path.display()
        ))
    })?;
    validate_manifest(&manifest)?;
    Ok(manifest)
}

pub fn plan_patch(
    dest: &std::path::Path,
    manifest: &PatchManifest,
) -> Result<PatchPlan, super::AssetError> {
    let rel_paths = validate_manifest_paths(manifest)?;
    let mut to_write = Vec::new();
    let mut up_to_date = Vec::new();
    // One 64 KiB buffer reused for every file hashed by this plan.
    let mut buf = vec![0u8; HASH_BUF_SIZE];
    for (file, rel) in manifest.files.iter().zip(&rel_paths) {
        let dest_path = dest.join(rel);
        // Size (or type/existence) mismatch short-circuits before any
        // hashing: only same-size regular files are ever read.
        let identical = match std::fs::metadata(&dest_path) {
            Ok(meta) if meta.is_file() && meta.len() == file.size => {
                let digest = hash_file(&dest_path, &mut buf)?;
                digest_matches_hex(&digest, &file.sha256)
            }
            Ok(_) => false,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(e) => {
                return Err(AssetError::Io(format!(
                    "cannot stat {}: {e}",
                    dest_path.display()
                )));
            }
        };
        if identical {
            up_to_date.push(file.clone());
        } else {
            to_write.push(file.clone());
        }
    }
    Ok(PatchPlan {
        manifest: manifest.clone(),
        to_write,
        up_to_date,
    })
}

pub fn apply_local_patch(
    patch_dir: &std::path::Path,
    dest: &std::path::Path,
    plan: &PatchPlan,
) -> Result<usize, super::AssetError> {
    validate_manifest(&plan.manifest)?;
    let version_dir = validate_version(&plan.manifest.version)?;
    if plan.to_write.is_empty() {
        return Ok(0);
    }

    let files_root = patch_dir.join("files");

    // Pre-verify every payload AND every destination parent BEFORE
    // writing or backing up anything (and before creating dest: a
    // failed pre-verify must leave an absent dest absent, B5b): a
    // missing or hash-mismatched payload, or a dest parent escaping
    // dest via symlink, aborts the whole apply with dest untouched.
    // Containment for ALL files is validated here, against the
    // canonical existing prefix of each parent (see
    // `validate_dest_path`), so a bad parent on a later file cannot
    // leave earlier files already written (B6b).
    // This is a streaming first pass (one reused 64 KiB buffer, bytes are
    // hashed and discarded — never stored); the write pass below copies
    // each payload a second time. Keeping the passes separate is what
    // preserves the abort-before-any-write semantics.
    let mut prepared: Vec<(PathBuf, PathBuf, PathBuf)> = Vec::with_capacity(plan.to_write.len());
    let mut buf = vec![0u8; HASH_BUF_SIZE];
    for file in &plan.to_write {
        let rel = validate_rel_path(&file.path)?;
        let src = files_root.join(&rel);
        if !src.is_file() {
            if src.exists() {
                return Err(AssetError::Io(format!(
                    "patch payload is not a file: {}",
                    src.display()
                )));
            }
            return Err(AssetError::NotFound(format!(
                "patch payload missing: {}",
                src.display()
            )));
        }
        let digest = hash_file(&src, &mut buf)?;
        if !digest_matches_hex(&digest, &file.sha256) {
            return Err(AssetError::HashMismatch {
                path: file.path.clone(),
                expected: file.sha256.clone(),
                // Hex is materialized only on the mismatch/error path.
                actual: hex_lower(&digest),
            });
        }
        let validated_dest_path = validate_dest_path(dest, &rel)?;
        prepared.push((rel, src, validated_dest_path));
    }

    // All payloads verified and all dest parents contained: only now
    // create dest (a failed pre-verify above created nothing).
    std::fs::create_dir_all(dest)
        .map_err(|e| AssetError::Io(format!("cannot create dest {}: {e}", dest.display())))?;
    let dest_canonical = dest
        .canonicalize()
        .map_err(|e| AssetError::Io(format!("cannot canonicalize dest {}: {e}", dest.display())))?;
    // Re-validate (dest now exists, so its canonical form is real)
    // before any write or backup (defense in depth alongside the
    // per-file guard below).
    for (rel, _src, _validated) in &prepared {
        validate_dest_path(dest, rel)?;
    }

    let backup_root = dest.join(".patch-backup").join(&version_dir);
    let mut written = 0usize;

    for (rel, src, validated_dest_path) in &prepared {
        // Defense in depth: the per-file guard below re-checks the
        // (possibly just-created) parent against the canonical dest
        // root before anything is written through it.
        let dest_path = validated_dest_path.as_path();
        let parent = dest_path.parent().unwrap_or(dest);
        std::fs::create_dir_all(parent)
            .map_err(|e| AssetError::Io(format!("cannot create {}: {e}", parent.display())))?;
        ensure_dir_inside(&dest_canonical, parent)?;

        // Back up the file being replaced, if any.
        if dest_path.is_file() {
            let backup_path = backup_root.join(rel);
            if let Some(bparent) = backup_path.parent() {
                std::fs::create_dir_all(bparent).map_err(|e| {
                    AssetError::Io(format!("cannot create {}: {e}", bparent.display()))
                })?;
                ensure_dir_inside(&dest_canonical, bparent)?;
            }
            std::fs::copy(dest_path, &backup_path).map_err(|e| {
                AssetError::Io(format!(
                    "cannot back up {} to {}: {e}",
                    dest_path.display(),
                    backup_path.display()
                ))
            })?;
        } else if dest_path.exists() {
            return Err(AssetError::Io(format!(
                "dest path exists and is not a file: {}",
                dest_path.display()
            )));
        }
        // Write via a temp sibling in the same directory, then rename.
        let file_name = dest_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "file".to_string());
        let tmp = parent.join(format!(".{file_name}.patch-tmp-{}", std::process::id()));
        if let Err(e) = std::fs::copy(src, &tmp) {
            let _ = std::fs::remove_file(&tmp);
            return Err(AssetError::Io(format!(
                "cannot write {} (via {}): {e}",
                dest_path.display(),
                tmp.display()
            )));
        }
        if let Err(e) = std::fs::rename(&tmp, dest_path) {
            let _ = std::fs::remove_file(&tmp);
            return Err(AssetError::Io(format!(
                "cannot install {} (rename from {}): {e}",
                dest_path.display(),
                tmp.display()
            )));
        }
        written += 1;
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

    struct TestDir {
        path: PathBuf,
    }

    impl TestDir {
        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn test_dir(tag: &str) -> TestDir {
        let n = NEXT_ID.fetch_add(1, Ordering::SeqCst);
        let path =
            std::env::temp_dir().join(format!("mc189-patch-test-{tag}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("create temp test dir");
        TestDir { path }
    }

    fn sha256_hex(bytes: &[u8]) -> String {
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        hex_lower(&hasher.finalize())
    }

    fn write_file(path: &Path, bytes: &[u8]) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create parent dirs");
        }
        std::fs::write(path, bytes).expect("write file");
    }

    fn read_file(path: &Path) -> Vec<u8> {
        std::fs::read(path).expect("read file")
    }

    /// Write payload files + patch.json under `patch_dir`; returns manifest.
    fn make_patch(patch_dir: &Path, version: &str, files: &[(&str, &[u8])]) -> PatchManifest {
        let manifest = PatchManifest {
            version: version.to_string(),
            files: files
                .iter()
                .map(|(p, b)| PatchFile {
                    path: (*p).to_string(),
                    sha256: sha256_hex(b),
                    size: u64::try_from(b.len()).expect("len fits u64"),
                })
                .collect(),
        };
        for (p, b) in files {
            write_file(&patch_dir.join("files").join(p), b);
        }
        write_file(
            &patch_dir.join("patch.json"),
            serde_json::to_string_pretty(&manifest)
                .expect("serialize manifest")
                .as_bytes(),
        );
        manifest
    }

    fn write_manifest_only(dir: &Path, manifest: &PatchManifest) {
        std::fs::create_dir_all(dir).expect("create patch dir");
        std::fs::write(
            dir.join("patch.json"),
            serde_json::to_string(manifest).expect("serialize manifest"),
        )
        .expect("write patch.json");
    }

    fn paths(files: &[PatchFile]) -> Vec<&str> {
        files.iter().map(|f| f.path.as_str()).collect()
    }

    #[test]
    fn load_manifest_accepts_valid_and_rejects_traversal_and_bad_fields() {
        let patch = test_dir("load");
        let valid_hash = "a".repeat(64);

        // Valid manifest loads.
        let good = PatchManifest {
            version: "v1".to_string(),
            files: vec![PatchFile {
                path: "sub/a.txt".to_string(),
                sha256: valid_hash.clone(),
                size: 3,
            }],
        };
        write_manifest_only(patch.path(), &good);
        let loaded = load_manifest(patch.path()).expect("valid manifest should load");
        assert_eq!(loaded, good);

        // Traversal / absolute / backslash / empty paths are Corrupt.
        let bad_paths = [
            "../evil.txt",
            "a/../../evil.txt",
            "/abs/evil.txt",
            "a\\b.txt",
            "..\\evil.txt",
            "",
            ".",
        ];
        for bad in bad_paths {
            let m = PatchManifest {
                version: "v1".to_string(),
                files: vec![PatchFile {
                    path: bad.to_string(),
                    sha256: valid_hash.clone(),
                    size: 1,
                }],
            };
            write_manifest_only(patch.path(), &m);
            match load_manifest(patch.path()) {
                Err(AssetError::Corrupt(_)) => {}
                other => panic!("path {bad:?} should be Corrupt, got {other:?}"),
            }
        }

        // Empty version and malformed sha256 (uppercase / short / non-hex).
        let bad_manifests = [
            PatchManifest {
                version: String::new(),
                files: vec![],
            },
            PatchManifest {
                version: "v1".to_string(),
                files: vec![PatchFile {
                    path: "a.txt".to_string(),
                    sha256: "A".repeat(64),
                    size: 1,
                }],
            },
            PatchManifest {
                version: "v1".to_string(),
                files: vec![PatchFile {
                    path: "a.txt".to_string(),
                    sha256: "abc".to_string(),
                    size: 1,
                }],
            },
            PatchManifest {
                version: "v1".to_string(),
                files: vec![PatchFile {
                    path: "a.txt".to_string(),
                    sha256: "g".repeat(64),
                    size: 1,
                }],
            },
            PatchManifest {
                version: "../v1".to_string(),
                files: vec![],
            },
        ];
        for m in &bad_manifests {
            write_manifest_only(patch.path(), m);
            match load_manifest(patch.path()) {
                Err(AssetError::Corrupt(_)) => {}
                other => panic!("manifest {m:?} should be Corrupt, got {other:?}"),
            }
        }

        // Missing manifest is NotFound; malformed JSON is Corrupt.
        let empty = test_dir("load-empty");
        assert!(matches!(
            load_manifest(empty.path()),
            Err(AssetError::NotFound(_))
        ));
        write_file(&patch.path().join("patch.json"), b"{not json");
        assert!(matches!(
            load_manifest(patch.path()),
            Err(AssetError::Corrupt(_))
        ));
    }

    #[test]
    fn plan_separates_up_to_date_from_stale_and_missing() {
        let patch = test_dir("plan-patch");
        let dest = test_dir("plan-dest");
        make_patch(
            patch.path(),
            "v1",
            &[
                ("a.txt", b"hello"),
                ("sub/b.txt", b"world!"),
                ("c.txt", b"brand new"),
            ],
        );
        write_file(&dest.path().join("a.txt"), b"hello"); // identical
        write_file(&dest.path().join("sub/b.txt"), b"stale"); // stale
                                                              // c.txt missing in dest.

        let manifest = load_manifest(patch.path()).expect("load manifest");
        let plan = plan_patch(dest.path(), &manifest).expect("plan patch");
        assert_eq!(paths(&plan.up_to_date), vec!["a.txt"]);
        assert_eq!(paths(&plan.to_write), vec!["sub/b.txt", "c.txt"]);
    }

    #[test]
    fn apply_writes_files_and_backs_up_replaced_ones() {
        let patch = test_dir("apply-patch");
        let dest = test_dir("apply-dest");
        make_patch(
            patch.path(),
            "v2",
            &[
                ("a.txt", b"new-a"),
                ("sub/b.txt", b"new-b"),
                ("new.txt", b"fresh"),
                ("keep.txt", b"same"),
            ],
        );
        write_file(&dest.path().join("a.txt"), b"old-a");
        write_file(&dest.path().join("sub/b.txt"), b"old-b");
        write_file(&dest.path().join("keep.txt"), b"same");

        let manifest = load_manifest(patch.path()).expect("load manifest");
        let plan = plan_patch(dest.path(), &manifest).expect("plan patch");
        assert_eq!(plan.to_write.len(), 3);
        assert_eq!(paths(&plan.up_to_date), vec!["keep.txt"]);

        let written = apply_local_patch(patch.path(), dest.path(), &plan).expect("apply patch");
        assert_eq!(written, 3);

        assert_eq!(read_file(&dest.path().join("a.txt")), b"new-a");
        assert_eq!(read_file(&dest.path().join("sub/b.txt")), b"new-b");
        assert_eq!(read_file(&dest.path().join("new.txt")), b"fresh");
        assert_eq!(read_file(&dest.path().join("keep.txt")), b"same");

        // Replaced files were backed up under .patch-backup/<version>/.
        let backup = dest.path().join(".patch-backup/v2");
        assert_eq!(read_file(&backup.join("a.txt")), b"old-a");
        assert_eq!(read_file(&backup.join("sub/b.txt")), b"old-b");
        // New files have no backup; untouched files neither.
        assert!(!backup.join("new.txt").exists());
        assert!(!backup.join("keep.txt").exists());

        // Re-planning after apply: everything up to date, nothing to write.
        let plan2 = plan_patch(dest.path(), &manifest).expect("re-plan");
        assert_eq!(plan2.to_write.len(), 0);
        assert_eq!(plan2.up_to_date.len(), 4);
        assert_eq!(
            apply_local_patch(patch.path(), dest.path(), &plan2).expect("apply no-op"),
            0
        );
    }

    #[test]
    fn apply_hash_mismatch_aborts_before_writing_anything() {
        let patch = test_dir("mismatch-patch");
        let dest = test_dir("mismatch-dest");
        make_patch(
            patch.path(),
            "v1",
            &[("good.txt", b"good"), ("bad.txt", b"intended")],
        );
        // Tamper with the payload after the manifest was written.
        write_file(&patch.path().join("files/bad.txt"), b"tampered");
        write_file(&dest.path().join("bad.txt"), b"old-bad");

        let manifest = load_manifest(patch.path()).expect("load manifest");
        let plan = plan_patch(dest.path(), &manifest).expect("plan patch");
        assert_eq!(paths(&plan.to_write), vec!["good.txt", "bad.txt"]);

        match apply_local_patch(patch.path(), dest.path(), &plan) {
            Err(AssetError::HashMismatch {
                path,
                expected,
                actual,
            }) => {
                assert_eq!(path, "bad.txt");
                assert_eq!(expected, sha256_hex(b"intended"));
                assert_eq!(actual, sha256_hex(b"tampered"));
            }
            other => panic!("expected HashMismatch, got {other:?}"),
        }

        // Nothing was written or backed up: dest is untouched.
        assert!(!dest.path().join("good.txt").exists());
        assert_eq!(read_file(&dest.path().join("bad.txt")), b"old-bad");
        assert!(!dest.path().join(".patch-backup/v1/bad.txt").exists());
    }

    #[test]
    fn apply_missing_payload_is_not_found_and_writes_nothing() {
        let patch = test_dir("missing-patch");
        let dest = test_dir("missing-dest");
        make_patch(patch.path(), "v1", &[("a.txt", b"data")]);
        std::fs::remove_file(patch.path().join("files/a.txt")).expect("remove payload");

        let manifest = load_manifest(patch.path()).expect("load manifest");
        let plan = plan_patch(dest.path(), &manifest).expect("plan patch");
        assert!(matches!(
            apply_local_patch(patch.path(), dest.path(), &plan),
            Err(AssetError::NotFound(_))
        ));
        assert!(!dest.path().join("a.txt").exists());
    }

    #[test]
    fn plan_and_apply_reject_traversal_even_if_manifest_bypasses_load() {
        let patch = test_dir("trav-patch");
        let dest = test_dir("trav-dest");
        let manifest = PatchManifest {
            version: "v1".to_string(),
            files: vec![PatchFile {
                path: "../evil.txt".to_string(),
                sha256: sha256_hex(b"evil"),
                size: 4,
            }],
        };
        assert!(matches!(
            plan_patch(dest.path(), &manifest),
            Err(AssetError::Corrupt(_))
        ));

        let plan = PatchPlan {
            manifest: manifest.clone(),
            to_write: manifest.files.clone(),
            up_to_date: vec![],
        };
        assert!(matches!(
            apply_local_patch(patch.path(), dest.path(), &plan),
            Err(AssetError::Corrupt(_))
        ));
        assert!(!dest.path().join("../evil.txt").exists());
        assert!(!dest
            .path()
            .parent()
            .expect("dest parent")
            .join("evil.txt")
            .exists());
    }

    #[test]
    fn apply_missing_payload_does_not_create_absent_dest() {
        let patch = test_dir("missing-absent-patch");
        let base = test_dir("missing-absent-base");
        // Dest does not exist at all; a missing second payload must not
        // cause it to be created (create_dir_all is deferred until all
        // pre-verification passes).
        let dest = base.path().join("new-dest");
        assert!(!dest.exists());
        make_patch(
            patch.path(),
            "v1",
            &[("a.txt", b"data"), ("b.txt", b"more")],
        );
        std::fs::remove_file(patch.path().join("files/b.txt")).expect("remove payload");

        let manifest = load_manifest(patch.path()).expect("load manifest");
        let plan = plan_patch(&dest, &manifest).expect("plan patch");
        assert_eq!(paths(&plan.to_write), vec!["a.txt", "b.txt"]);

        assert!(matches!(
            apply_local_patch(patch.path(), &dest, &plan),
            Err(AssetError::NotFound(_))
        ));
        assert!(!dest.exists(), "failed apply must not create dest");
    }

    #[cfg(unix)]
    #[test]
    fn apply_symlinked_second_parent_aborts_before_writing_first() {
        fn snapshot(root: &Path) -> Vec<String> {
            fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
                let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
                    .expect("read dir")
                    .map(|e| e.expect("dir entry").path())
                    .collect();
                entries.sort();
                for entry in entries {
                    let rel = entry
                        .strip_prefix(root)
                        .expect("entry under root")
                        .to_string_lossy()
                        .into_owned();
                    let meta = std::fs::symlink_metadata(&entry).expect("stat entry");
                    let ft = meta.file_type();
                    if ft.is_symlink() {
                        let target = std::fs::read_link(&entry).expect("read link");
                        out.push(format!("{rel} -> {}", target.display()));
                    } else if ft.is_dir() {
                        out.push(format!("{rel}/"));
                        walk(root, &entry, out);
                    } else {
                        let bytes = std::fs::read(&entry).expect("read entry");
                        out.push(format!("{rel}={}", String::from_utf8_lossy(&bytes)));
                    }
                }
            }
            let mut out = Vec::new();
            walk(root, root, &mut out);
            out
        }

        let patch = test_dir("symlink-patch");
        let dest = test_dir("symlink-dest");
        let outside = test_dir("symlink-outside");
        make_patch(
            patch.path(),
            "v1",
            &[("good.txt", b"new-good"), ("link/evil.txt", b"evil")],
        );
        write_file(&dest.path().join("good.txt"), b"old-good");
        write_file(&dest.path().join("keep.txt"), b"keep");
        std::os::unix::fs::symlink(outside.path(), dest.path().join("link"))
            .expect("create escaping symlink");

        let before = snapshot(dest.path());

        let manifest = load_manifest(patch.path()).expect("load manifest");
        let plan = plan_patch(dest.path(), &manifest).expect("plan patch");
        // The escaping file is SECOND: a per-file containment check during
        // the write loop would already have written good.txt.
        assert_eq!(paths(&plan.to_write), vec!["good.txt", "link/evil.txt"]);

        match apply_local_patch(patch.path(), dest.path(), &plan) {
            Err(AssetError::Corrupt(_)) => {}
            other => panic!("expected Corrupt (symlink escape), got {other:?}"),
        }

        // Dest snapshot unchanged: first file unwritten, nothing backed up,
        // and nothing written through the symlink into `outside`.
        assert_eq!(snapshot(dest.path()), before);
        assert_eq!(read_file(&dest.path().join("good.txt")), b"old-good");
        assert!(!outside.path().join("evil.txt").exists());
    }
}
