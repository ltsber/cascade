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
    validate_version(&manifest.version)?;
    for file in &manifest.files {
        validate_rel_path(&file.path)?;
        validate_sha256(&file.path, &file.sha256)?;
    }
    Ok(())
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

fn hash_file(path: &Path) -> Result<String, AssetError> {
    let mut file = std::fs::File::open(path)
        .map_err(|e| AssetError::Io(format!("cannot open {}: {e}", path.display())))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| AssetError::Io(format!("cannot read {}: {e}", path.display())))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex_lower(&hasher.finalize()))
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
    validate_manifest(manifest)?;
    let mut to_write = Vec::new();
    let mut up_to_date = Vec::new();
    for file in &manifest.files {
        let rel = validate_rel_path(&file.path)?;
        let dest_path = dest.join(rel);
        let identical = match std::fs::metadata(&dest_path) {
            Ok(meta) if meta.is_file() && meta.len() == file.size => {
                hash_file(&dest_path)? == file.sha256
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

    // Destination must exist to be canonicalized; create it if needed.
    std::fs::create_dir_all(dest)
        .map_err(|e| AssetError::Io(format!("cannot create dest {}: {e}", dest.display())))?;
    let dest_canonical = dest
        .canonicalize()
        .map_err(|e| AssetError::Io(format!("cannot canonicalize dest {}: {e}", dest.display())))?;

    let files_root = patch_dir.join("files");

    // Pre-verify every payload BEFORE writing anything: a missing or
    // hash-mismatched file aborts the whole apply with dest untouched.
    let mut prepared: Vec<(PathBuf, PathBuf)> = Vec::with_capacity(plan.to_write.len());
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
        let actual = hash_file(&src)?;
        if actual != file.sha256 {
            return Err(AssetError::HashMismatch {
                path: file.path.clone(),
                expected: file.sha256.clone(),
                actual,
            });
        }
        prepared.push((rel, src));
    }

    let backup_root = dest.join(".patch-backup").join(&version_dir);
    let mut written = 0usize;

    for (rel, src) in &prepared {
        let dest_path = dest.join(rel);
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
            std::fs::copy(&dest_path, &backup_path).map_err(|e| {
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
        if let Err(e) = std::fs::rename(&tmp, &dest_path) {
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
}
