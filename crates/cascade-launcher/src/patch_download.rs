//! Synchronous HTTP download of a Cascade patch bundle.
//!
//! A bundle at `base` is `patch.json` plus a `files/` payload tree
//! (see `mc189_assets::patch`). [`download_patch_bundle`] fetches the
//! manifest into a temp staging dir, parses it with
//! `mc189_assets::patch::load_manifest` (which validates versions, paths
//! and hashes), downloads every payload file while streaming a SHA-256
//! over it, and only once every file matches the manifest publishes the
//! verified tree as `dest_dir/<version>/`.
//!
//! This is deliberately blocking/synchronous: callers (the Patches
//! screen wiring, a central follow-up) should run it on a worker thread.
//! On any error the staging dir is deleted and `dest_dir` is left
//! untouched (a previously downloaded bundle of the same version is
//! only replaced after a complete, verified re-download).

#![allow(dead_code)] // not yet wired into the Patches screen (central follow-up)

use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Socket connect timeout (ureq `timeout_connect`).
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Per-read inactivity timeout (ureq `timeout_read`): a read that stalls
/// longer than this fails the request. This is not a wall-clock cap on
/// the whole body (that would be ureq's `timeout()`), so slow-but-alive
/// downloads of large files are not aborted.
const READ_TIMEOUT: Duration = Duration::from_secs(30);
/// Streaming buffer reused for every download (payloads are never
/// materialized whole in memory).
const STREAM_BUF_SIZE: usize = 64 * 1024;

static STAGING_SEQ: AtomicU64 = AtomicU64::new(0);

fn unique_tag() -> String {
    let seq = STAGING_SEQ.fetch_add(1, Ordering::SeqCst);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{}-{nanos}-{seq}", std::process::id())
}

/// Join `base` and `rel` with exactly one `/`.
///
/// Trailing slashes are trimmed from `base` and leading slashes from
/// `rel`, so `patch_url("https://h/p/", "/patch.json")` and
/// `patch_url("https://h/p", "patch.json")` both give
/// `https://h/p/patch.json`. An empty `rel` returns the trimmed `base`;
/// an empty `base` returns the trimmed `rel`.
pub fn patch_url(base: &str, rel: &str) -> String {
    let base = base.trim_end_matches('/');
    let rel = rel.trim_start_matches('/');
    if rel.is_empty() {
        base.to_string()
    } else if base.is_empty() {
        rel.to_string()
    } else {
        format!("{base}/{rel}")
    }
}

/// Validate `base_url` before any network or filesystem work: it must be
/// non-empty and use http/https (https works with ureq's `tls` feature).
/// Returns the whitespace-trimmed URL.
fn validate_base_url(base_url: &str) -> Result<&str, String> {
    let base = base_url.trim();
    if base.is_empty() {
        return Err("empty patch base URL".to_string());
    }
    let lower = base.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return Err(format!(
            "unsupported patch base URL (need http:// or https://): {base_url:?}"
        ));
    }
    Ok(base)
}

fn http_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(CONNECT_TIMEOUT)
        .timeout_read(READ_TIMEOUT)
        .build()
}

/// GET `url`, mapping any non-200 outcome to an error naming the status.
fn get_ok(agent: &ureq::Agent, url: &str) -> Result<ureq::Response, String> {
    match agent.get(url).call() {
        Ok(resp) if resp.status() == 200 => Ok(resp),
        Ok(resp) => Err(format!(
            "GET {url}: unexpected HTTP status {}",
            resp.status()
        )),
        Err(ureq::Error::Status(code, _resp)) => Err(format!("GET {url}: HTTP {code}")),
        Err(e) => Err(format!("GET {url}: {e}")),
    }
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

/// Stream a response body to `dest` (creating parent dirs), hashing as
/// bytes pass through. Returns `(bytes_written, sha256_hex)`.
fn stream_to_file(resp: ureq::Response, dest: &Path) -> Result<(u64, String), String> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    let mut out = std::fs::File::create(dest)
        .map_err(|e| format!("cannot create {}: {e}", dest.display()))?;
    let mut reader = resp.into_reader();
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; STREAM_BUF_SIZE];
    let mut total: u64 = 0;
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("cannot read response body for {}: {e}", dest.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        out.write_all(&buf[..n])
            .map_err(|e| format!("cannot write {}: {e}", dest.display()))?;
        total += n as u64;
    }
    out.flush()
        .map_err(|e| format!("cannot flush {}: {e}", dest.display()))?;
    Ok((total, hex_lower(&hasher.finalize())))
}

/// Re-validate a manifest file path and return it as a `PathBuf` built
/// only from normal components. `load_manifest` already enforced this;
/// the duplication is defense in depth before joining under staging.
fn safe_rel_path(path: &str) -> Result<PathBuf, String> {
    let bad = |why: &str| format!("unsafe patch file path {path:?}: {why}");
    if path.is_empty() {
        return Err(bad("path is empty"));
    }
    if path.contains('\\') {
        return Err(bad("path must not contain backslashes"));
    }
    if path.contains('\0') {
        return Err(bad("path must not contain NUL"));
    }
    let p = Path::new(path);
    if p.is_absolute() {
        return Err(bad("path must be relative"));
    }
    let mut out = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(bad("path escapes its root"));
            }
        }
    }
    if out.as_os_str().is_empty() {
        return Err(bad("path has no file component"));
    }
    Ok(out)
}

fn create_staging_dir() -> Result<PathBuf, String> {
    for _ in 0..64 {
        let candidate =
            std::env::temp_dir().join(format!("cascade-patch-download-{}", unique_tag()));
        match std::fs::create_dir(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(format!(
                    "cannot create staging dir {}: {e}",
                    candidate.display()
                ))
            }
        }
    }
    Err("cannot create a unique staging dir under the temp dir".to_string())
}

/// Download one payload file and verify size + SHA-256 against the manifest.
fn download_payload(
    agent: &ureq::Agent,
    url: &str,
    dest: &Path,
    expected_path: &str,
    expected_size: u64,
    expected_sha256: &str,
) -> Result<(), String> {
    let resp = get_ok(agent, url)?;
    let (bytes, sha256_hex) = stream_to_file(resp, dest)?;
    if bytes != expected_size {
        return Err(format!(
            "size mismatch for {expected_path}: manifest says {expected_size} bytes, downloaded {bytes} bytes"
        ));
    }
    if sha256_hex != expected_sha256 {
        return Err(format!(
            "sha256 mismatch for {expected_path}: expected {expected_sha256}, got {sha256_hex}"
        ));
    }
    Ok(())
}

fn copy_dir_all(src: &Path, dst: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dst).map_err(|e| format!("cannot create {}: {e}", dst.display()))?;
    let entries =
        std::fs::read_dir(src).map_err(|e| format!("cannot read {}: {e}", src.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("cannot read {}: {e}", src.display()))?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        let kind = entry
            .file_type()
            .map_err(|e| format!("cannot stat {}: {e}", from.display()))?;
        if kind.is_dir() {
            copy_dir_all(&from, &to)?;
        } else if kind.is_file() {
            std::fs::copy(&from, &to)
                .map_err(|e| format!("cannot copy {} to {}: {e}", from.display(), to.display()))?;
        } else {
            return Err(format!(
                "unsupported file type in staging: {}",
                from.display()
            ));
        }
    }
    Ok(())
}

fn remove_any(path: &Path) {
    if path.is_dir() {
        let _ = std::fs::remove_dir_all(path);
    } else if path.exists() {
        let _ = std::fs::remove_file(path);
    }
}

/// Publish a verified staging tree as `dest_dir/<version>/`.
///
/// Copies staging to a temp sibling inside `dest_dir` first (same
/// filesystem, and cross-device safe vs. renaming out of the temp dir),
/// then replaces any existing bundle of that version and renames the
/// copy into place. On error the temp sibling is removed and any
/// existing bundle is left intact unless the final swap already began.
fn publish_bundle(staging: &Path, dest_dir: &Path, version: &str) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dest_dir)
        .map_err(|e| format!("cannot create {}: {e}", dest_dir.display()))?;
    let tmp = dest_dir.join(format!(".{version}.download-tmp-{}", unique_tag()));
    remove_any(&tmp);
    if let Err(e) = copy_dir_all(staging, &tmp) {
        remove_any(&tmp);
        return Err(e);
    }
    let final_dir = dest_dir.join(version);
    if final_dir.exists() || final_dir.is_symlink() {
        let removed = if final_dir.is_dir() && !final_dir.is_symlink() {
            std::fs::remove_dir_all(&final_dir)
        } else {
            std::fs::remove_file(&final_dir)
        };
        if let Err(e) = removed {
            remove_any(&tmp);
            return Err(format!(
                "cannot replace existing patch bundle {}: {e}",
                final_dir.display()
            ));
        }
    }
    if let Err(e) = std::fs::rename(&tmp, &final_dir) {
        remove_any(&tmp);
        return Err(format!(
            "cannot install patch bundle {} (rename from {}): {e}",
            final_dir.display(),
            tmp.display()
        ));
    }
    Ok(final_dir)
}

/// Download the manifest + payloads under `staging`; on success returns
/// the (already validated) manifest.
fn download_into_staging(
    agent: &ureq::Agent,
    base: &str,
    staging: &Path,
    progress: &dyn Fn(&str),
) -> Result<mc189_assets::patch::PatchManifest, String> {
    let manifest_url = patch_url(base, "patch.json");
    progress(&format!("Fetching patch manifest from {manifest_url}"));
    let resp = get_ok(agent, &manifest_url)?;
    stream_to_file(resp, &staging.join("patch.json"))?;

    // load_manifest also validates version/paths/sha256 formats.
    let manifest = mc189_assets::patch::load_manifest(staging)
        .map_err(|e| format!("invalid patch manifest from {manifest_url}: {e}"))?;
    progress(&format!(
        "Patch v{}: downloading {} file(s)",
        manifest.version,
        manifest.files.len()
    ));

    let files_root = staging.join("files");
    let total = manifest.files.len();
    for (idx, file) in manifest.files.iter().enumerate() {
        let rel = safe_rel_path(&file.path)?;
        // POSIX-style relative URL built from the validated components.
        let rel_url = rel
            .iter()
            .map(|c| c.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        let url = patch_url(base, &format!("files/{rel_url}"));
        progress(&format!(
            "Downloading {} ({}/{})",
            file.path,
            idx + 1,
            total
        ));
        let dest = files_root.join(&rel);
        download_payload(agent, &url, &dest, &file.path, file.size, &file.sha256)?;
        progress(&format!("Verified {}", file.path));
    }
    Ok(manifest)
}

/// Download the patch bundle served at `base_url` into
/// `dest_dir/<version>/` and return that directory.
///
/// Fetches `{base}/patch.json`, then each manifest file from
/// `{base}/files/<path>`, verifying SHA-256 (and size) of every payload
/// while streaming it to a temp staging dir. Only a fully verified
/// bundle is published; on any error (non-200 HTTP status, transport
/// failure, invalid manifest, hash/size mismatch, I/O) the staging dir
/// is deleted and `dest_dir` is untouched.
///
/// `manifest.version` is a single validated path component, so the
/// returned bundle root is always directly under `dest_dir`. A bundle
/// from an earlier download of the same version is replaced only after
/// the new one verifies completely.
///
/// Synchronous and blocking: run this on a worker thread from the UI.
/// `progress` receives human-readable status lines.
pub fn download_patch_bundle(
    base_url: &str,
    dest_dir: &Path,
    progress: &dyn Fn(&str),
) -> Result<PathBuf, String> {
    let base = validate_base_url(base_url)?;
    let agent = http_agent();
    let staging = create_staging_dir()?;

    let manifest = match download_into_staging(&agent, base, &staging, progress) {
        Ok(manifest) => manifest,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(e);
        }
    };

    match publish_bundle(&staging, dest_dir, &manifest.version) {
        Ok(final_dir) => {
            let _ = std::fs::remove_dir_all(&staging);
            progress(&format!("Patch bundle ready: {}", final_dir.display()));
            Ok(final_dir)
        }
        Err(e) => {
            let _ = std::fs::remove_dir_all(&staging);
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patch_url_joins_with_exactly_one_slash() {
        let want = "https://example.com/patches/patch.json";
        assert_eq!(patch_url("https://example.com/patches", "patch.json"), want);
        assert_eq!(
            patch_url("https://example.com/patches/", "patch.json"),
            want
        );
        assert_eq!(
            patch_url("https://example.com/patches///", "patch.json"),
            want
        );
        assert_eq!(
            patch_url("https://example.com/patches", "/patch.json"),
            want
        );
        assert_eq!(
            patch_url("https://example.com/patches/", "/patch.json"),
            want
        );
        assert_eq!(
            patch_url("https://example.com/patches", "//patch.json"),
            want
        );
    }

    #[test]
    fn patch_url_handles_root_base_nested_rel_and_empties() {
        assert_eq!(
            patch_url("https://example.com/", "patch.json"),
            "https://example.com/patch.json"
        );
        assert_eq!(
            patch_url("https://example.com/patches/", "files/sub/a.txt"),
            "https://example.com/patches/files/sub/a.txt"
        );
        assert_eq!(
            patch_url("http://127.0.0.1:8000/p", "files/a.txt"),
            "http://127.0.0.1:8000/p/files/a.txt"
        );
        // Empty rel returns the trimmed base; empty base returns trimmed rel.
        assert_eq!(
            patch_url("https://example.com/patches/", ""),
            "https://example.com/patches"
        );
        assert_eq!(patch_url("", "patch.json"), "patch.json");
        assert_eq!(patch_url("", ""), "");
    }

    #[test]
    fn rejects_unsafe_manifest_paths() {
        for bad in [
            "../evil.txt",
            "a/../../evil.txt",
            "/abs/evil.txt",
            "a\\b.txt",
            "",
            ".",
        ] {
            assert!(safe_rel_path(bad).is_err(), "{bad:?} should be rejected");
        }
        assert_eq!(
            safe_rel_path("sub/a.txt").unwrap(),
            PathBuf::from("sub/a.txt")
        );
        assert_eq!(
            safe_rel_path("sub/./a.txt").unwrap(),
            PathBuf::from("sub/a.txt")
        );
    }

    #[test]
    fn rejects_empty_and_non_http_base_urls_without_touching_dest() {
        let dest =
            std::env::temp_dir().join(format!("cascade-patch-download-test-dest-{}", unique_tag()));
        let _ = std::fs::remove_dir_all(&dest);

        let err = download_patch_bundle("", &dest, &|_| {}).unwrap_err();
        assert!(err.contains("empty"), "unexpected error: {err}");

        let err = download_patch_bundle("file:///tmp/patch", &dest, &|_| {}).unwrap_err();
        assert!(err.contains("http"), "unexpected error: {err}");

        assert!(
            !dest.exists(),
            "dest must not be created on validation failure"
        );
    }

    /// Needs a reachable patch server; run manually with e.g.
    /// `CASCADE_TEST_PATCH_URL=http://127.0.0.1:8000 cargo test -p cascade-launcher -- --ignored`
    #[test]
    #[ignore = "needs a reachable patch server (CASCADE_TEST_PATCH_URL)"]
    fn downloads_bundle_from_a_local_server() {
        let Ok(base) = std::env::var("CASCADE_TEST_PATCH_URL") else {
            return;
        };
        if base.trim().is_empty() {
            return;
        }
        let dest = std::env::temp_dir().join(format!("cascade-patch-download-it-{}", unique_tag()));
        let bundle = download_patch_bundle(&base, &dest, &|msg| eprintln!("{msg}"))
            .expect("download patch bundle");
        assert!(bundle.join("patch.json").is_file());
        assert!(mc189_assets::patch::load_manifest(&bundle).is_ok());
        let _ = std::fs::remove_dir_all(&dest);
    }
}
