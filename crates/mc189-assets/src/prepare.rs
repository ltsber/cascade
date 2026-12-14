//! Asset preparation: merge client-JAR assets + index objects into `dest`.
//!
//! The merged layout mirrors `tools/extract_assets.py`:
//! JAR entries under `assets/` keep their JAR-internal path under `dest`,
//! and index objects are written to `dest/assets/<logical-path>`.
//! Per-area counts use the same keys as the Python tool, e.g.
//! `jar:textures`, `jar:lang`, `index:sounds`.

use super::{AssetError, Installation, PrepareOptions, PrepareProgress, PrepareReport};
use serde::Deserialize;
use sha1::Sha1;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

/// Emit progress roughly every this many processed files (and at the
/// start of the JAR phase and at each phase end).
const PROGRESS_EVERY: usize = 100;

/// Single reused streaming buffer size for every copy/hash pass
/// (64 KiB reads/writes instead of the 8 KiB `std::io::copy` default).
const COPY_BUFFER_SIZE: usize = 64 * 1024;

#[derive(Debug, Deserialize)]
struct AssetIndex {
    objects: BTreeMap<String, IndexObject>,
}

#[derive(Debug, Deserialize)]
struct IndexObject {
    hash: String,
}

fn io_err(context: String, error: std::io::Error) -> AssetError {
    AssetError::Io(format!("{context}: {error}"))
}

fn cancelled() -> AssetError {
    AssetError::Io("cancelled".into())
}

/// Thin wrapper around the caller's progress closure: deduplicates
/// consecutive `(phase, done)` emissions and maps a `false` return
/// from the closure to the agreed cancellation error.
struct Reporter<'a> {
    progress: &'a dyn Fn(PrepareProgress) -> bool,
    last: Option<(String, usize)>,
}

impl<'a> Reporter<'a> {
    fn new(progress: &'a dyn Fn(PrepareProgress) -> bool) -> Self {
        Reporter {
            progress,
            last: None,
        }
    }

    fn emit(
        &mut self,
        phase: &str,
        done: usize,
        total: usize,
        message: String,
    ) -> Result<(), AssetError> {
        let key = (phase.to_owned(), done);
        if self.last.as_ref() == Some(&key) {
            return Ok(());
        }
        self.last = Some(key);
        let report = PrepareProgress {
            phase: phase.to_owned(),
            done,
            total,
            message,
        };
        if (self.progress)(report) {
            Ok(())
        } else {
            Err(cancelled())
        }
    }

    /// Emit only when `done` crosses a [`PROGRESS_EVERY`] boundary.
    /// Takes the message by reference so non-boundary files never
    /// allocate a `String` that is immediately discarded.
    // `%` kept for the workspace MSRV (1.74); `is_multiple_of` is newer.
    #[allow(clippy::manual_is_multiple_of)]
    fn tick(
        &mut self,
        phase: &str,
        done: usize,
        total: usize,
        message: &str,
    ) -> Result<(), AssetError> {
        if done > 0 && done % PROGRESS_EVERY == 0 {
            self.emit(phase, done, total, message.to_owned())
        } else {
            Ok(())
        }
    }
}

/// Area component of a JAR count key (borrowed slice of the entry
/// name, no allocation): the component after `assets/<namespace>/`,
/// with the shallow fallbacks described on `jar_count_key`.
fn jar_area(entry_name: &str) -> &str {
    let relative = entry_name.strip_prefix("assets/").unwrap_or(entry_name);
    let mut parts = relative.split('/').filter(|part| !part.is_empty());
    let first = parts.next().unwrap_or("");
    parts.next().unwrap_or(first)
}

/// Count key for a JAR entry, mirroring the Python tool:
/// `assets/minecraft/textures/blocks/stone.png` -> `jar:textures`,
/// `assets/minecraft/lang/en_US.lang` -> `jar:lang`. Shallow entries
/// fall back to the component after `assets/` (or the file name).
#[cfg(test)]
fn jar_count_key(entry_name: &str) -> String {
    format!("jar:{}", jar_area(entry_name))
}

/// Area component of an index count key (borrowed slice, no
/// allocation): the second path component, or the first for
/// single-component logicals.
fn index_area(logical: &str) -> &str {
    let mut parts = logical.split('/').filter(|part| !part.is_empty());
    let first = parts.next().unwrap_or("");
    parts.next().unwrap_or(first)
}

/// Count key for an index logical path, mirroring the Python tool:
/// `minecraft/sounds/test.ogg` -> `index:sounds`. Single-component
/// logicals fall back to that component.
#[cfg(test)]
fn index_count_key(logical: &str) -> String {
    format!("index:{}", index_area(logical))
}

fn inc_count(counts: &mut BTreeMap<String, usize>, key: String) {
    *counts.entry(key).or_insert(0) += 1;
}

/// Increment `counts["{prefix}{area}"]` without allocating in the
/// common case: the key is assembled in a stack buffer and looked up
/// by `&str` (only the first insertion of a distinct key allocates).
/// Overlong areas fall back to the allocating formatted key.
fn inc_prefixed_count(counts: &mut BTreeMap<String, usize>, prefix: &str, area: &str) {
    let total = prefix.len() + area.len();
    if total <= 128 {
        let mut buf = [0u8; 128];
        buf[..prefix.len()].copy_from_slice(prefix.as_bytes());
        buf[prefix.len()..total].copy_from_slice(area.as_bytes());
        // Both pieces are `&str` slices, so their concatenation is UTF-8.
        if let Ok(key) = std::str::from_utf8(&buf[..total]) {
            if let Some(value) = counts.get_mut(key) {
                *value += 1;
                return;
            }
            counts.insert(key.to_owned(), 1);
            return;
        }
    }
    inc_count(counts, format!("{prefix}{area}"));
}

fn inc_jar_count(counts: &mut BTreeMap<String, usize>, entry_name: &str) {
    inc_prefixed_count(counts, "jar:", jar_area(entry_name));
}

fn inc_index_count(counts: &mut BTreeMap<String, usize>, logical: &str) {
    inc_prefixed_count(counts, "index:", index_area(logical));
}

/// An index object hash is exactly 40 lowercase hex chars (SHA-1).
/// Anything else (traversal such as `../../etc`, uppercase, wrong
/// length) must never be joined onto the objects directory.
fn is_valid_object_hash(hash: &str) -> bool {
    hash.len() == 40
        && hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// `<assets_dir>/objects/<hash[0..2]>/<hash>`, or `None` for a hash
/// that is not exactly 40 lowercase hex chars.
fn object_path(assets_dir: &Path, hash: &str) -> Option<PathBuf> {
    if !is_valid_object_hash(hash) {
        return None;
    }
    let prefix = hash.get(..2)?;
    Some(assets_dir.join("objects").join(prefix).join(hash))
}

/// Defense in depth for the objects store: the resolved object's
/// parent directory, canonicalized, must lie inside the canonical
/// `objects/` directory (a symlinked shard dir escaping the store
/// is rejected). `canonical_objects` is `objects/` canonicalized
/// once by the caller.
fn object_parent_inside_objects(canonical_objects: Option<&Path>, src: &Path) -> bool {
    let Some(canonical_objects) = canonical_objects else {
        return false;
    };
    let Some(parent) = src.parent() else {
        return false;
    };
    match parent.canonicalize() {
        Ok(canon_parent) => canon_parent.starts_with(canonical_objects),
        Err(_) => false,
    }
}

/// A JAR entry is safe to extract only when its raw name contains no
/// `..` component anywhere, its enclosed (normalized) path contains
/// no parent/root component, and that normalized path starts with
/// `assets/`. `enclosed_name()` alone is not sufficient: the zip
/// crate returns the raw path (e.g. `assets/../evil`) as long as the
/// depth never goes negative.
fn jar_entry_is_safe(raw_name: &str, enclosed: &Path) -> bool {
    if Path::new(raw_name)
        .components()
        .any(|component| matches!(component, Component::ParentDir))
        || raw_name.split('/').any(|part| part == "..")
    {
        return false;
    }
    if enclosed.components().any(|component| {
        matches!(
            component,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    }) {
        return false;
    }
    enclosed.starts_with("assets")
}

/// Join `rel` onto `base`, rejecting absolute paths and `..` escapes
/// so a hostile index cannot write outside `base`.
fn safe_join(base: &Path, rel: &str) -> Option<PathBuf> {
    let rel_path = Path::new(rel);
    if rel_path.as_os_str().is_empty() || rel_path.is_absolute() {
        return None;
    }
    for component in rel_path.components() {
        if matches!(
            component,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        ) {
            return None;
        }
    }
    Some(base.join(rel_path))
}

fn load_index(path: &Path) -> Result<BTreeMap<String, IndexObject>, AssetError> {
    if !path.is_file() {
        return Err(AssetError::NotFound(format!(
            "asset index not found: {}",
            path.display()
        )));
    }
    // Read as text first (R6 review): invalid UTF-8 must stay an Io
    // "failed to read" error, not a Corrupt parse error as from_reader
    // would produce. The index is ~78 KB; the copy is immaterial.
    let text = std::fs::read_to_string(path).map_err(|error| {
        io_err(
            format!("failed to read asset index {}", path.display()),
            error,
        )
    })?;
    let parsed: AssetIndex = serde_json::from_str(&text).map_err(|error| {
        AssetError::Corrupt(format!(
            "failed to parse asset index {}: {error}",
            path.display()
        ))
    })?;
    // BTreeMap: iteration below is in sorted logical-path order.
    Ok(parsed.objects)
}

fn open_jar(path: &Path) -> Result<zip::ZipArchive<File>, AssetError> {
    if !path.is_file() {
        return Err(AssetError::NotFound(format!(
            "client jar not found: {}",
            path.display()
        )));
    }
    let file = File::open(path).map_err(|error| {
        io_err(
            format!("failed to open client jar {}", path.display()),
            error,
        )
    })?;
    zip::ZipArchive::new(file).map_err(|error| {
        AssetError::Corrupt(format!("invalid client jar {}: {error}", path.display()))
    })
}

/// Number of copyable JAR asset entries (non-directory entries under
/// `assets/` whose name safely encloses under the destination).
/// Entries rejected by [`jar_entry_is_safe`] are not counted: the JAR
/// loop records them in `missing` instead of copying them.
fn jar_asset_count(archive: &mut zip::ZipArchive<File>) -> Result<usize, AssetError> {
    let mut count = 0;
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(|error| {
            AssetError::Corrupt(format!("corrupt client jar entry {index}: {error}"))
        })?;
        if !entry.is_dir() && entry.name().starts_with("assets/") {
            if let Some(enclosed) = entry.enclosed_name() {
                if jar_entry_is_safe(entry.name(), &enclosed) {
                    count += 1;
                }
            }
        }
    }
    Ok(count)
}

fn sha256_file_with_buf(path: &Path, buffer: &mut [u8]) -> Result<String, AssetError> {
    let mut file = File::open(path).map_err(|error| {
        io_err(
            format!("failed to open {} for sha256", path.display()),
            error,
        )
    })?;
    let mut hasher = Sha256::new();
    loop {
        let read = file
            .read(buffer)
            .map_err(|error| io_err(format!("failed to read {}", path.display()), error))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn sha256_file(path: &Path) -> Result<String, AssetError> {
    let mut buffer = vec![0u8; COPY_BUFFER_SIZE];
    sha256_file_with_buf(path, &mut buffer)
}

/// SHA-1 of `path` in one streaming pass, also returning the byte
/// count read (equal to the file length for a stable file), so
/// callers that need both never stat/open the file twice.
fn sha1_file_with_buf(path: &Path, buffer: &mut [u8]) -> Result<(String, u64), AssetError> {
    let mut file = File::open(path)
        .map_err(|error| io_err(format!("failed to open {} for sha1", path.display()), error))?;
    let mut hasher = Sha1::new();
    let mut total: u64 = 0;
    loop {
        let read = file
            .read(buffer)
            .map_err(|error| io_err(format!("failed to read {}", path.display()), error))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        total += read as u64;
    }
    Ok((format!("{:x}", hasher.finalize()), total))
}

#[cfg(test)]
fn sha1_file(path: &Path) -> Result<String, AssetError> {
    let mut buffer = vec![0u8; COPY_BUFFER_SIZE];
    sha1_file_with_buf(path, &mut buffer).map(|(digest, _)| digest)
}

/// Create `path`'s parent directory unless it is the parent the
/// previous file already created successfully (`last_parent`).
/// Sorted logical paths / grouped JAR entries share parents heavily,
/// so this skips most redundant `create_dir_all` syscalls.
fn ensure_parent_dir(path: &Path, last_parent: &mut Option<PathBuf>) -> Result<(), AssetError> {
    if let Some(parent) = path.parent() {
        if last_parent.as_deref() != Some(parent) {
            std::fs::create_dir_all(parent).map_err(|error| {
                io_err(
                    format!("failed to create directory {}", parent.display()),
                    error,
                )
            })?;
            *last_parent = Some(parent.to_path_buf());
        }
    }
    Ok(())
}

/// Canonicalize `dir` and require it to stay inside `canonical_root`
/// (guards against symlink escapes when writing into dest subdirs).
/// Mirrors `patch.rs::ensure_dir_inside`, except an outside-destination
/// refusal is reported as `AssetError::Io` (per the T4 fix spec) so the
/// run aborts with clear context instead of a corrupt-data error.
fn ensure_dir_inside(canonical_root: &Path, dir: &Path) -> Result<(), AssetError> {
    let canon = dir.canonicalize().map_err(|error| {
        AssetError::Io(format!("cannot canonicalize {}: {error}", dir.display()))
    })?;
    if !canon.starts_with(canonical_root) {
        return Err(AssetError::Io(format!(
            "refusing to access path outside destination: {}",
            dir.display()
        )));
    }
    Ok(())
}

/// Pre-check before [`ensure_parent_dir`]: canonicalize the nearest
/// existing ancestor of `path` and require it inside `canonical_root`.
/// Without this, `create_dir_all` on a path through a symlinked parent
/// would create directories *outside* dest before the full-parent
/// canonical check in [`create_dest_file`] gets a chance to refuse.
fn ensure_existing_prefix_inside(canonical_root: &Path, path: &Path) -> Result<(), AssetError> {
    for ancestor in path.ancestors() {
        if ancestor.as_os_str().is_empty() {
            continue;
        }
        if std::fs::symlink_metadata(ancestor).is_ok() {
            let canon = ancestor.canonicalize().map_err(|error| {
                AssetError::Io(format!(
                    "cannot canonicalize {}: {error}",
                    ancestor.display()
                ))
            })?;
            if !canon.starts_with(canonical_root) {
                return Err(AssetError::Io(format!(
                    "refusing to access path outside destination: {}",
                    path.display()
                )));
            }
            return Ok(());
        }
    }
    Err(AssetError::Io(format!(
        "cannot find existing parent inside destination for {}",
        path.display()
    )))
}

/// If `path` itself is a symlink, unlink the link (never its target)
/// so a later `File::create` cannot follow it outside dest. Regular
/// files and missing paths are left untouched.
fn remove_symlink_file(path: &Path) -> Result<(), AssetError> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            std::fs::remove_file(path).map_err(|error| {
                io_err(
                    format!("failed to remove symlink {}", path.display()),
                    error,
                )
            })
        }
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(io_err(format!("failed to stat {}", path.display()), error)),
    }
}

/// Create/truncate `dst` without ever following a symlink inside
/// dest: refuse a symlinked existing ancestor, create parent
/// directories, canonicalize the parent and require it inside the
/// canonical dest root (canonicalized once by the caller, so a
/// symlinked dest root itself is fine), then unlink `dst` itself
/// if it is a symlink before creating it.
fn create_dest_file(
    canonical_dest: Option<&Path>,
    dst: &Path,
    last_parent: &mut Option<PathBuf>,
) -> Result<File, AssetError> {
    if let Some(canonical_dest) = canonical_dest {
        if let Some(parent) = dst.parent() {
            // Refuse a symlinked existing ancestor *before*
            // create_dir_all can create directories outside dest.
            ensure_existing_prefix_inside(canonical_dest, parent)?;
        }
    }
    ensure_parent_dir(dst, last_parent)?;
    if let Some(canonical_dest) = canonical_dest {
        if let Some(parent) = dst.parent() {
            ensure_dir_inside(canonical_dest, parent)?;
        }
    }
    remove_symlink_file(dst)?;
    File::create(dst).map_err(|error| io_err(format!("failed to create {}", dst.display()), error))
}

/// Stream-copy `src` to `dst` (creating parent directories), hashing
/// with SHA-1 on the way when `verify` is set. Returns the byte count
/// and, when verifying, the lowercase hex SHA-1 of the copied bytes.
/// `buffer` is the caller's reused 64 KiB scratch buffer.
fn copy_index_object(
    src: &Path,
    dst: &Path,
    canonical_dest: Option<&Path>,
    verify: bool,
    buffer: &mut [u8],
    last_parent: &mut Option<PathBuf>,
) -> Result<(u64, Option<String>), AssetError> {
    let mut input = File::open(src)
        .map_err(|error| io_err(format!("failed to open {}", src.display()), error))?;
    let mut output = create_dest_file(canonical_dest, dst, last_parent)?;
    let mut hasher = verify.then(Sha1::new);
    let mut total: u64 = 0;
    loop {
        let read = input
            .read(buffer)
            .map_err(|error| io_err(format!("failed to read {}", src.display()), error))?;
        if read == 0 {
            break;
        }
        output
            .write_all(&buffer[..read])
            .map_err(|error| io_err(format!("failed to write {}", dst.display()), error))?;
        if let Some(hasher) = hasher.as_mut() {
            hasher.update(&buffer[..read]);
        }
        total += read as u64;
    }
    output
        .flush()
        .map_err(|error| io_err(format!("failed to write {}", dst.display()), error))?;
    let digest = hasher.map(|hasher| format!("{:x}", hasher.finalize()));
    Ok((total, digest))
}

fn manifest_text(report: &PrepareReport, index_logical_objects: usize) -> String {
    let mut lines = vec![
        "Cascade local asset copy (from the user's own installation; local-only, do not redistribute)".to_string(),
        format!("source_jar={}", report.source_jar.display()),
        format!("source_jar_sha256={}", report.source_jar_sha256),
        format!("source_index={}", report.source_index.display()),
        format!("index_logical_objects={index_logical_objects}"),
        format!("missing_objects={}", report.missing.len()),
        format!("sha1_mismatches={}", report.hash_mismatches.len()),
        format!("total_extracted_bytes={}", report.total_bytes),
        "counts:".to_string(),
    ];
    for (key, value) in &report.counts {
        lines.push(format!("  {key}={value}"));
    }
    lines.join("\n") + "\n"
}

/// Merge the client-JAR `assets/` entries and the asset-index objects
/// of `install` into `opts.dest`.
///
/// * JAR entries are copied to `dest/<entry>` (directories skipped).
/// * Each index logical path (sorted) is copied from
///   `<assets_dir>/objects/<hash[0..2]>/<hash>` to
///   `dest/assets/<logical>`. Objects absent from the store are
///   recorded in `missing` and skipped.
/// * When `opts.verify_hashes` is set, each present index object's
///   SHA-1 is checked while copying. A mismatching object is *still
///   copied* (mirroring `tools/extract_assets.py`) and recorded in
///   `hash_mismatches` as `"<logical> <expected> <actual>"`.
/// * Progress is reported at the start of the JAR phase, roughly
///   every 100 processed files, and at each phase end, with
///   `total = jar asset entries + index logical objects`. Returning
///   `false` from `progress` aborts immediately with
///   `AssetError::Io("cancelled")`.
/// * Dry run (`opts.dry_run`): nothing is written (no destination
///   directories, no manifest); the report describes what *would* be
///   copied (`files_copied` / `total_bytes`), including the JAR and
///   index SHA-1 verification when enabled.
/// * Unless dry-running, `dest/MANIFEST.txt` is written and returned
///   as `manifest_path`.
pub fn prepare_assets(
    install: &Installation,
    opts: &PrepareOptions,
    progress: &dyn Fn(PrepareProgress) -> bool,
) -> Result<PrepareReport, AssetError> {
    let index = load_index(&install.asset_index)?;
    let source_jar_sha256 = sha256_file(&install.client_jar)?;
    let mut archive = open_jar(&install.client_jar)?;
    let jar_count = jar_asset_count(&mut archive)?;
    let total = jar_count + index.len();

    let mut reporter = Reporter::new(progress);
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut missing: Vec<String> = Vec::new();
    let mut hash_mismatches: Vec<String> = Vec::new();
    let mut files_copied: usize = 0;
    let mut total_bytes: u64 = 0;
    let mut processed: usize = 0;
    // One reused 64 KiB buffer + last-created parent dir for all
    // copy/hash passes below (allocated once, not per file).
    let mut copy_buffer = vec![0u8; COPY_BUFFER_SIZE];
    let mut last_parent: Option<PathBuf> = None;
    let assets_dest = opts.dest.join("assets");

    // Canonical dest root, computed once: every write below is
    // guarded against this root, so symlinks inside dest cannot
    // redirect a write outside it. A symlinked dest root itself is
    // fine (its canonical form is the root). Dry runs write nothing
    // and need no canonical root.
    let canonical_dest: Option<PathBuf> = if opts.dry_run {
        None
    } else {
        std::fs::create_dir_all(&opts.dest).map_err(|error| {
            io_err(
                format!("failed to create destination {}", opts.dest.display()),
                error,
            )
        })?;
        Some(opts.dest.canonicalize().map_err(|error| {
            io_err(
                format!("failed to canonicalize destination {}", opts.dest.display()),
                error,
            )
        })?)
    };

    // --- JAR phase: entries under assets/ -> dest/<entry> -----------
    reporter.emit("jar", 0, total, "starting jar assets".to_string())?;
    for entry_index in 0..archive.len() {
        let mut entry = archive.by_index(entry_index).map_err(|error| {
            AssetError::Corrupt(format!("corrupt client jar entry {entry_index}: {error}"))
        })?;
        if entry.is_dir() || !entry.name().starts_with("assets/") {
            continue;
        }
        let entry_name = entry.name().to_owned();
        let Some(enclosed) = entry.enclosed_name() else {
            missing.push(entry_name);
            continue;
        };
        if !jar_entry_is_safe(&entry_name, &enclosed) {
            // e.g. `assets/../evil`: record and skip, never extract.
            missing.push(entry_name);
            continue;
        }
        let entry_size = entry.size();
        inc_jar_count(&mut counts, &entry_name);
        if opts.dry_run {
            total_bytes += entry_size;
        } else {
            let out_path = opts.dest.join(&enclosed);
            let mut output =
                create_dest_file(canonical_dest.as_deref(), &out_path, &mut last_parent)?;
            // Streaming copy through the reused 64 KiB buffer (one
            // read/write per chunk instead of `io::copy`'s 8 KiB).
            // Both read and write failures keep the historical
            // "failed to copy jar entry {name}" context.
            let mut copied: u64 = 0;
            loop {
                let read = entry.read(&mut copy_buffer).map_err(|error| {
                    io_err(format!("failed to copy jar entry {}", entry.name()), error)
                })?;
                if read == 0 {
                    break;
                }
                output.write_all(&copy_buffer[..read]).map_err(|error| {
                    io_err(format!("failed to copy jar entry {}", entry.name()), error)
                })?;
                copied += read as u64;
            }
            total_bytes += copied;
        }
        files_copied += 1;
        processed += 1;
        reporter.tick("jar", processed, total, entry.name())?;
    }
    reporter.emit("jar", processed, total, "jar complete".to_string())?;

    // --- Index phase: objects store -> dest/assets/<logical> --------
    // Canonical objects root for the source-side defense below,
    // computed once (None when the store does not exist: every
    // object is then simply missing).
    let canonical_objects_dir = install.assets_dir.join("objects").canonicalize().ok();
    for (logical, object) in &index {
        processed += 1;
        // Validate the hash before any path join: a traversal hash
        // must never be resolved outside `objects/`.
        if !is_valid_object_hash(&object.hash) {
            missing.push(logical.clone());
            reporter.tick("index", processed, total, logical)?;
            continue;
        }
        let src = match object_path(&install.assets_dir, &object.hash) {
            Some(path)
                if path.is_file()
                    && object_parent_inside_objects(canonical_objects_dir.as_deref(), &path) =>
            {
                path
            }
            _ => {
                missing.push(logical.clone());
                reporter.tick("index", processed, total, logical)?;
                continue;
            }
        };
        let Some(dest_path) = safe_join(&assets_dest, logical) else {
            missing.push(logical.clone());
            reporter.tick("index", processed, total, logical)?;
            continue;
        };
        inc_index_count(&mut counts, logical);
        if opts.dry_run {
            if opts.verify_hashes {
                // One open+pass yields both the SHA-1 and the size
                // (bytes read == metadata len for a stable file),
                // instead of a stat plus a separate hashing open.
                let (actual, size) = sha1_file_with_buf(&src, &mut copy_buffer)?;
                if !actual.eq_ignore_ascii_case(&object.hash) {
                    hash_mismatches.push(format!("{logical} {} {actual}", object.hash));
                }
                total_bytes += size;
            } else {
                let size = std::fs::metadata(&src)
                    .map_err(|error| io_err(format!("failed to stat {}", src.display()), error))?
                    .len();
                total_bytes += size;
            }
        } else {
            // Copy regardless of a hash mismatch (see doc comment);
            // the mismatch is recorded, not rejected.
            let (copied, actual) = copy_index_object(
                &src,
                &dest_path,
                canonical_dest.as_deref(),
                opts.verify_hashes,
                &mut copy_buffer,
                &mut last_parent,
            )?;
            if let Some(actual) = actual {
                if !actual.eq_ignore_ascii_case(&object.hash) {
                    hash_mismatches.push(format!("{logical} {} {actual}", object.hash));
                }
            }
            total_bytes += copied;
        }
        files_copied += 1;
        reporter.tick("index", processed, total, logical)?;
    }
    reporter.emit("index", processed, total, "index complete".to_string())?;

    let mut report = PrepareReport {
        source_jar: install.client_jar.clone(),
        source_jar_sha256,
        source_index: install.asset_index.clone(),
        dest: opts.dest.clone(),
        files_copied,
        total_bytes,
        missing,
        hash_mismatches,
        counts,
        manifest_path: None,
        dry_run: opts.dry_run,
    };

    if !opts.dry_run {
        let manifest_path = opts.dest.join("MANIFEST.txt");
        // Same symlink discipline as the copied files: the manifest
        // parent is dest itself, and a symlinked MANIFEST.txt must
        // be replaced, not followed.
        if let Some(canonical_dest) = canonical_dest.as_deref() {
            ensure_dir_inside(canonical_dest, &opts.dest)?;
        }
        remove_symlink_file(&manifest_path)?;
        let text = manifest_text(&report, index.len());
        std::fs::write(&manifest_path, text).map_err(|error| {
            io_err(
                format!("failed to write manifest {}", manifest_path.display()),
                error,
            )
        })?;
        report.manifest_path = Some(manifest_path);
    }

    Ok(report)
}

/// Verify a previously prepared tree without writing anything.
///
/// Semantics (this reuses [`PrepareReport`]; nothing is copied):
/// * Expected files are every copyable JAR `assets/` entry and every
///   index logical path, at `dest/<entry>` and `dest/assets/<logical>`
///   respectively. Each expectation is counted separately (the two
///   stores are disjoint in a real 1.8.9 install).
/// * `files_copied` counts expected files *present* in `dest`;
///   `total_bytes` sums the sizes of those present files; `counts`
///   covers present files only.
/// * `missing` lists each absent expected file as its dest-relative
///   POSIX path: the JAR entry name (e.g.
///   `assets/minecraft/textures/blocks/stone.png`) or
///   `assets/<logical>` for index objects.
/// * Present index files are always SHA-1 re-hashed against the
///   index; failures are recorded as `"<logical> <expected> <actual>"`
///   in `hash_mismatches`.
/// * `manifest_path` is always `None` and `dry_run` is `true`: a
///   verify run never writes. The JAR SHA-256 is still computed from
///   the installation.
pub fn verify_prepared(dest: &Path, install: &Installation) -> Result<PrepareReport, AssetError> {
    let index = load_index(&install.asset_index)?;
    let source_jar_sha256 = sha256_file(&install.client_jar)?;
    let mut archive = open_jar(&install.client_jar)?;

    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut missing: Vec<String> = Vec::new();
    let mut hash_mismatches: Vec<String> = Vec::new();
    let mut files_copied: usize = 0;
    let mut total_bytes: u64 = 0;
    // One reused 64 KiB buffer for every re-hash pass below.
    let mut copy_buffer = vec![0u8; COPY_BUFFER_SIZE];
    let assets_dest = dest.join("assets");

    // JAR expectations: dest/<entry>.
    for entry_index in 0..archive.len() {
        let entry = archive.by_index(entry_index).map_err(|error| {
            AssetError::Corrupt(format!("corrupt client jar entry {entry_index}: {error}"))
        })?;
        if entry.is_dir() || !entry.name().starts_with("assets/") {
            continue;
        }
        let name = entry.name().to_owned();
        let Some(enclosed) = entry.enclosed_name() else {
            missing.push(name);
            continue;
        };
        if !jar_entry_is_safe(&name, &enclosed) {
            missing.push(name);
            continue;
        }
        let dest_path = dest.join(&enclosed);
        if dest_path.is_file() {
            let size = std::fs::metadata(&dest_path)
                .map_err(|error| io_err(format!("failed to stat {}", dest_path.display()), error))?
                .len();
            files_copied += 1;
            total_bytes += size;
            inc_jar_count(&mut counts, &name);
        } else {
            missing.push(name);
        }
    }

    // Index expectations: dest/assets/<logical>, SHA-1 re-hashed.
    for (logical, object) in &index {
        let Some(dest_path) = safe_join(&assets_dest, logical) else {
            missing.push(logical.clone());
            continue;
        };
        if dest_path.is_file() {
            // One open+pass yields both the SHA-1 and the size
            // (bytes read == metadata len for a stable file).
            let (actual, size) = sha1_file_with_buf(&dest_path, &mut copy_buffer)?;
            if !actual.eq_ignore_ascii_case(&object.hash) {
                hash_mismatches.push(format!("{logical} {} {actual}", object.hash));
            }
            files_copied += 1;
            total_bytes += size;
            inc_index_count(&mut counts, logical);
        } else {
            missing.push(format!("assets/{logical}"));
        }
    }

    Ok(PrepareReport {
        source_jar: install.client_jar.clone(),
        source_jar_sha256,
        source_index: install.asset_index.clone(),
        dest: dest.to_path_buf(),
        files_copied,
        total_bytes,
        missing,
        hash_mismatches,
        counts,
        manifest_path: None,
        dry_run: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jar_count_key_uses_area_after_minecraft() {
        assert_eq!(
            jar_count_key("assets/minecraft/textures/blocks/stone.png"),
            "jar:textures"
        );
        assert_eq!(
            jar_count_key("assets/minecraft/lang/en_US.lang"),
            "jar:lang"
        );
        assert_eq!(
            jar_count_key("assets/minecraft/models/item.json"),
            "jar:models"
        );
        // Shallow fallback: no area component after the namespace.
        assert_eq!(jar_count_key("assets/icon.png"), "jar:icon.png");
        assert_eq!(jar_count_key("assets/minecraft/textures"), "jar:textures");
    }

    #[test]
    fn index_count_key_uses_second_component_or_first() {
        assert_eq!(index_count_key("minecraft/sounds/test.ogg"), "index:sounds");
        assert_eq!(index_count_key("minecraft/lang/en_US.lang"), "index:lang");
        assert_eq!(index_count_key("test.ogg"), "index:test.ogg");
    }

    #[test]
    fn object_path_uses_two_char_prefix_shard() {
        let path = object_path(
            Path::new("/assets"),
            "1a8b125c23fc18b1d70ba7dbedd89673080dc83b",
        )
        .expect("valid hash should shard");
        assert_eq!(
            path,
            Path::new("/assets/objects/1a/1a8b125c23fc18b1d70ba7dbedd89673080dc83b")
        );
        assert!(object_path(Path::new("/assets"), "x").is_none());
    }

    #[test]
    fn safe_join_rejects_escapes() {
        let base = Path::new("/dest/assets");
        assert_eq!(
            safe_join(base, "minecraft/sounds/test.ogg"),
            Some(Path::new("/dest/assets/minecraft/sounds/test.ogg").to_path_buf())
        );
        assert_eq!(safe_join(base, "../evil.txt"), None);
        assert_eq!(safe_join(base, "minecraft/../../evil.txt"), None);
        assert_eq!(safe_join(base, "/etc/passwd"), None);
        assert_eq!(safe_join(base, ""), None);
    }

    #[test]
    fn hash_helpers_match_known_vectors() {
        let dir =
            std::env::temp_dir().join(format!("mc189-prepare-hash-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("abc.bin");
        std::fs::write(&file, b"abc").unwrap();

        assert_eq!(
            sha256_file(&file).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha1_file(&file).unwrap(),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn manifest_text_has_expected_lines() {
        let mut counts = BTreeMap::new();
        counts.insert("jar:textures".to_string(), 2);
        counts.insert("index:sounds".to_string(), 1);
        let report = PrepareReport {
            source_jar: PathBuf::from("/install/client.jar"),
            source_jar_sha256: "deadbeef".to_string(),
            source_index: PathBuf::from("/install/assets/indexes/1.8.json"),
            dest: PathBuf::from("/out"),
            files_copied: 3,
            total_bytes: 42,
            missing: vec!["minecraft/sounds/gone.ogg".to_string()],
            hash_mismatches: vec!["minecraft/sounds/bad.ogg aaa bbb".to_string()],
            counts,
            manifest_path: None,
            dry_run: false,
        };

        let text = manifest_text(&report, 5);
        assert!(text.contains("source_jar=/install/client.jar\n"));
        assert!(text.contains("source_jar_sha256=deadbeef\n"));
        assert!(text.contains("source_index=/install/assets/indexes/1.8.json\n"));
        assert!(text.contains("index_logical_objects=5\n"));
        assert!(text.contains("missing_objects=1\n"));
        assert!(text.contains("sha1_mismatches=1\n"));
        assert!(text.contains("total_extracted_bytes=42\n"));
        assert!(text.contains("counts:\n"));
        assert!(text.contains("  index:sounds=1\n"));
        assert!(text.contains("  jar:textures=2\n"));
        assert!(text.ends_with("\n"));
    }

    // --- Synthetic-install integration tests (temp dirs only) ---------

    const TEXTURE: &[u8] = b"fake texture\n";
    const LANG: &[u8] = b"fake lang\n";
    const GOOD_OGG: &[u8] = b"good ogg bytes\n";
    const BAD_CONTENT: &[u8] = b"bad object bytes\n";

    fn sha1_hex(data: &[u8]) -> String {
        let mut hasher = Sha1::new();
        hasher.update(data);
        format!("{:x}", hasher.finalize())
    }

    struct SyntheticInstall {
        base: PathBuf,
        install: Installation,
        bad_expected: String,
    }

    impl Drop for SyntheticInstall {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.base);
        }
    }

    /// Build a temp install: a JAR with 2 asset files (+ a directory
    /// entry and a non-asset entry, both skipped) and an index with a
    /// good object, a hash-mismatching object (file present under the
    /// expected hash's shard), and a missing object.
    fn build_synthetic_install(label: &str) -> SyntheticInstall {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let base = std::env::temp_dir().join(format!(
            "mc189-prepare-test-{label}-{}-{nanos}-{n}",
            std::process::id()
        ));
        let install_root = base.join("install");

        let jar = install_root.join("libraries/com/mojang/minecraft/1.8.9/client.jar");
        std::fs::create_dir_all(jar.parent().unwrap()).unwrap();
        {
            let mut writer = zip::ZipWriter::new(File::create(&jar).unwrap());
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            writer
                .start_file("assets/minecraft/textures/", options)
                .unwrap();
            writer
                .start_file("assets/minecraft/textures/a.txt", options)
                .unwrap();
            writer.write_all(TEXTURE).unwrap();
            writer
                .start_file("assets/minecraft/lang/en.lang", options)
                .unwrap();
            writer.write_all(LANG).unwrap();
            writer.start_file("META-INF/MANIFEST.MF", options).unwrap();
            writer.write_all(b"not an asset").unwrap();
            writer.finish().unwrap();
        }

        let good_hash = sha1_hex(GOOD_OGG);
        let bad_expected = sha1_hex(b"expected but different\n");
        let missing_hash = sha1_hex(b"gone\n");
        let assets_dir = install_root.join("assets");

        let good_object = assets_dir.join(format!("objects/{}/{}", &good_hash[..2], good_hash));
        std::fs::create_dir_all(good_object.parent().unwrap()).unwrap();
        std::fs::write(&good_object, GOOD_OGG).unwrap();

        let bad_object =
            assets_dir.join(format!("objects/{}/{}", &bad_expected[..2], bad_expected));
        std::fs::create_dir_all(bad_object.parent().unwrap()).unwrap();
        std::fs::write(&bad_object, BAD_CONTENT).unwrap();

        let index_path = assets_dir.join("indexes/1.8.json");
        std::fs::create_dir_all(index_path.parent().unwrap()).unwrap();
        std::fs::write(
            &index_path,
            format!(
                "{{\"objects\":{{\"minecraft/sounds/bad.ogg\":{{\"hash\":\"{bad_expected}\",\"size\":{}}},\"minecraft/sounds/gone.ogg\":{{\"hash\":\"{missing_hash}\",\"size\":5}},\"minecraft/sounds/good.ogg\":{{\"hash\":\"{good_hash}\",\"size\":{}}}}}}}",
                BAD_CONTENT.len(),
                GOOD_OGG.len()
            ),
        )
        .unwrap();

        SyntheticInstall {
            base,
            install: Installation {
                kind: crate::InstallKind::Custom,
                root: install_root.clone(),
                client_jar: jar,
                asset_index: index_path,
                assets_dir,
            },
            bad_expected,
        }
    }

    fn expected_total() -> u64 {
        (TEXTURE.len() + LANG.len() + GOOD_OGG.len() + BAD_CONTENT.len()) as u64
    }

    #[test]
    fn dry_run_reports_would_copy_and_writes_nothing() {
        let fx = build_synthetic_install("dry");
        let dest = fx.base.join("dry-out");
        let opts = PrepareOptions {
            dest: dest.clone(),
            dry_run: true,
            verify_hashes: true,
        };
        let report = prepare_assets(&fx.install, &opts, &|_| true).unwrap();

        assert!(report.dry_run);
        assert_eq!(report.manifest_path, None);
        assert!(!dest.exists(), "dry run must not create the destination");
        // 2 JAR assets + good & bad index objects; the missing one is skipped.
        assert_eq!(report.files_copied, 4);
        assert_eq!(report.total_bytes, expected_total());
        assert_eq!(report.missing, vec!["minecraft/sounds/gone.ogg"]);
        assert_eq!(
            report.hash_mismatches,
            vec![format!(
                "minecraft/sounds/bad.ogg {} {}",
                fx.bad_expected,
                sha1_hex(BAD_CONTENT)
            )]
        );
        assert_eq!(report.counts.get("jar:textures"), Some(&1));
        assert_eq!(report.counts.get("jar:lang"), Some(&1));
        assert_eq!(report.counts.get("index:sounds"), Some(&2));
        assert_eq!(
            report.source_jar_sha256,
            sha256_file(&fx.install.client_jar).unwrap()
        );
        assert_eq!(report.source_jar_sha256.len(), 64);
    }

    #[test]
    fn prepare_then_verify_roundtrip() {
        let fx = build_synthetic_install("roundtrip");
        let dest = fx.base.join("out");
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen_writer = std::sync::Arc::clone(&seen);
        let opts = PrepareOptions {
            dest: dest.clone(),
            dry_run: false,
            verify_hashes: true,
        };
        let report = prepare_assets(&fx.install, &opts, &move |progress| {
            seen_writer
                .lock()
                .unwrap()
                .push((progress.phase, progress.done, progress.total));
            true
        })
        .unwrap();

        assert_eq!(report.files_copied, 4);
        assert_eq!(report.total_bytes, expected_total());
        assert_eq!(report.missing, vec!["minecraft/sounds/gone.ogg"]);
        assert_eq!(report.hash_mismatches.len(), 1);
        assert_eq!(
            report.manifest_path.as_deref(),
            Some(dest.join("MANIFEST.txt").as_path())
        );
        // Progress: jar start, monotonic done, total = 2 jar + 3 index.
        let seen = seen.lock().unwrap();
        assert_eq!(seen.first().cloned(), Some(("jar".to_string(), 0, 5)));
        assert!(seen.iter().any(|(phase, _, _)| phase == "index"));
        assert_eq!(seen.last().cloned(), Some(("index".to_string(), 5, 5)));
        assert!(seen.windows(2).all(|pair| pair[0].1 <= pair[1].1));
        drop(seen);

        // Mismatching object is copied regardless (Python parity).
        assert_eq!(
            std::fs::read(dest.join("assets/minecraft/textures/a.txt")).unwrap(),
            TEXTURE
        );
        assert_eq!(
            std::fs::read(dest.join("assets/minecraft/sounds/bad.ogg")).unwrap(),
            BAD_CONTENT
        );
        let manifest = std::fs::read_to_string(dest.join("MANIFEST.txt")).unwrap();
        assert!(manifest.contains("missing_objects=1\n"));
        assert!(manifest.contains("sha1_mismatches=1\n"));
        assert!(manifest.contains(&format!("total_extracted_bytes={}\n", expected_total())));
        assert!(manifest.contains("  jar:textures=1\n"));
        assert!(manifest.contains("  index:sounds=2\n"));

        // Verify: re-scan only, nothing written.
        let report = verify_prepared(&dest, &fx.install).unwrap();
        assert!(report.dry_run);
        assert_eq!(report.manifest_path, None);
        assert_eq!(report.files_copied, 4);
        assert_eq!(report.total_bytes, expected_total());
        assert_eq!(report.missing, vec!["assets/minecraft/sounds/gone.ogg"]);
        assert_eq!(report.hash_mismatches.len(), 1);
        assert_eq!(report.counts.get("index:sounds"), Some(&2));

        // Delete a JAR file in dest: it shows up dest-relative in missing.
        std::fs::remove_file(dest.join("assets/minecraft/textures/a.txt")).unwrap();
        let report = verify_prepared(&dest, &fx.install).unwrap();
        assert_eq!(report.files_copied, 3);
        assert_eq!(report.missing.len(), 2);
        assert!(report
            .missing
            .iter()
            .any(|m| m == "assets/minecraft/textures/a.txt"));

        // Tamper with a good index file in dest: SHA-1 re-hash catches it.
        let tampered: &[u8] = b"tampered!\n";
        std::fs::write(dest.join("assets/minecraft/sounds/good.ogg"), tampered).unwrap();
        let report = verify_prepared(&dest, &fx.install).unwrap();
        assert_eq!(report.files_copied, 3);
        assert_eq!(report.hash_mismatches.len(), 2);
        assert!(report.hash_mismatches.iter().any(|m| m
            == &format!(
                "minecraft/sounds/good.ogg {} {}",
                sha1_hex(GOOD_OGG),
                sha1_hex(tampered)
            )));
    }

    #[test]
    fn progress_false_aborts_with_cancelled() {
        let fx = build_synthetic_install("cancel");
        let dest = fx.base.join("out");
        let opts = PrepareOptions {
            dest: dest.clone(),
            dry_run: false,
            verify_hashes: false,
        };
        let result = prepare_assets(&fx.install, &opts, &|_| false);
        assert_eq!(result.unwrap_err(), AssetError::Io("cancelled".to_string()));
        assert!(!dest.join("assets/minecraft/textures/a.txt").exists());
    }

    // --- Security regression tests (T4: symlink / hash / jar traversal) ---

    #[cfg(unix)]
    #[test]
    fn symlink_file_in_dest_is_replaced_not_followed() {
        let fx = build_synthetic_install("symlink-file");
        let dest = fx.base.join("out");

        // Victims outside dest, one per write path (jar file, index
        // file, manifest).
        let jar_victim = fx.base.join("jar-victim.txt");
        std::fs::write(&jar_victim, b"jar victim\n").unwrap();
        let index_victim = fx.base.join("index-victim.ogg");
        std::fs::write(&index_victim, b"index victim\n").unwrap();
        let manifest_victim = fx.base.join("manifest-victim.txt");
        std::fs::write(&manifest_victim, b"manifest victim\n").unwrap();

        let texture_dest = dest.join("assets/minecraft/textures/a.txt");
        std::fs::create_dir_all(texture_dest.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&jar_victim, &texture_dest).unwrap();
        let sound_dest = dest.join("assets/minecraft/sounds/good.ogg");
        std::fs::create_dir_all(sound_dest.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&index_victim, &sound_dest).unwrap();
        std::os::unix::fs::symlink(&manifest_victim, dest.join("MANIFEST.txt")).unwrap();

        let opts = PrepareOptions {
            dest: dest.clone(),
            dry_run: false,
            verify_hashes: true,
        };
        prepare_assets(&fx.install, &opts, &|_| true).unwrap();

        // Victims untouched: no write followed a symlink out of dest.
        assert_eq!(std::fs::read(&jar_victim).unwrap(), b"jar victim\n");
        assert_eq!(std::fs::read(&index_victim).unwrap(), b"index victim\n");
        assert_eq!(
            std::fs::read(&manifest_victim).unwrap(),
            b"manifest victim\n"
        );
        // Links replaced by regular files holding the copied bytes.
        for (path, expected) in [(&texture_dest, TEXTURE), (&sound_dest, GOOD_OGG)] {
            assert!(
                !std::fs::symlink_metadata(path)
                    .unwrap()
                    .file_type()
                    .is_symlink(),
                "{} must not remain a symlink",
                path.display()
            );
            assert_eq!(std::fs::read(path).unwrap(), expected);
        }
        assert!(!std::fs::symlink_metadata(dest.join("MANIFEST.txt"))
            .unwrap()
            .file_type()
            .is_symlink());
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_parent_dir_in_dest_is_rejected() {
        let fx = build_synthetic_install("symlink-parent");
        let dest = fx.base.join("out");
        // Outside dir that the first jar file's parent would resolve
        // into through a symlinked `assets/minecraft` component.
        let outside_textures = fx.base.join("outside/minecraft/textures");
        std::fs::create_dir_all(&outside_textures).unwrap();
        std::fs::create_dir_all(dest.join("assets")).unwrap();
        std::os::unix::fs::symlink(
            fx.base.join("outside/minecraft"),
            dest.join("assets/minecraft"),
        )
        .unwrap();

        let opts = PrepareOptions {
            dest: dest.clone(),
            dry_run: false,
            verify_hashes: false,
        };
        match prepare_assets(&fx.install, &opts, &|_| true) {
            Err(AssetError::Io(message)) => {
                assert!(
                    message.contains("outside destination"),
                    "unexpected io message: {message}"
                );
            }
            other => panic!("symlinked parent must be rejected, got {other:?}"),
        }
        assert!(
            !outside_textures.join("a.txt").exists(),
            "no file may be written outside dest through the symlink"
        );
    }

    #[test]
    fn hash_traversal_is_not_read_and_reported_missing() {
        // Unit-level: only exactly 40 lowercase hex chars are valid.
        assert!(!is_valid_object_hash("../../etc"));
        assert!(!is_valid_object_hash("../../outside"));
        assert!(!is_valid_object_hash(""));
        assert!(!is_valid_object_hash("A".repeat(40).as_str()));
        assert!(!is_valid_object_hash("a".repeat(39).as_str()));
        assert!(is_valid_object_hash(&"a".repeat(40)));
        assert!(object_path(Path::new("/assets"), "../../etc").is_none());
        assert!(object_path(Path::new("/assets"), "../../outside").is_none());

        let fx = build_synthetic_install("hash-traversal");
        // Secret that the legacy join would resolve to for hash
        // "../../outside": objects/.. -> assets/, then ../../outside
        // lands on `<base>/outside`.
        let secret: &[u8] = b"secret outside objects\n";
        let secret_path = fx.base.join("outside");
        std::fs::write(&secret_path, secret).unwrap();
        std::fs::write(
            &fx.install.asset_index,
            format!(
                "{{\"objects\":{{\"minecraft/sounds/evil.ogg\":{{\"hash\":\"../../outside\",\"size\":{}}}}}}}",
                secret.len()
            ),
        )
        .unwrap();

        let dest = fx.base.join("out");
        let opts = PrepareOptions {
            dest: dest.clone(),
            dry_run: false,
            verify_hashes: true,
        };
        let report = prepare_assets(&fx.install, &opts, &|_| true).unwrap();

        assert!(
            report
                .missing
                .iter()
                .any(|m| m == "minecraft/sounds/evil.ogg"),
            "traversal hash must be reported missing by logical path: {:?}",
            report.missing
        );
        assert!(!dest.join("assets/minecraft/sounds/evil.ogg").exists());
        assert_eq!(std::fs::read(&secret_path).unwrap(), secret);
        // Only the two jar assets were copied.
        assert_eq!(report.files_copied, 2);
    }

    #[test]
    fn jar_entry_with_parent_dir_is_skipped_and_reported() {
        // Unit-level: any `..` in the raw name is rejected, whatever
        // the enclosed path normalizes to; clean assets paths pass.
        assert!(!jar_entry_is_safe(
            "assets/../evil.txt",
            Path::new("assets/../evil.txt")
        ));
        assert!(!jar_entry_is_safe(
            "assets/../evil.txt",
            Path::new("evil.txt")
        ));
        assert!(!jar_entry_is_safe(
            "assets/minecraft/../../evil.txt",
            Path::new("evil.txt")
        ));
        assert!(jar_entry_is_safe(
            "assets/minecraft/textures/a.txt",
            Path::new("assets/minecraft/textures/a.txt")
        ));

        let fx = build_synthetic_install("jar-traversal");
        // Rebuild the jar with a traversal entry plus one good entry.
        {
            let mut writer = zip::ZipWriter::new(File::create(&fx.install.client_jar).unwrap());
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            writer.start_file("assets/../evil.txt", options).unwrap();
            writer.write_all(b"evil jar entry\n").unwrap();
            writer
                .start_file("assets/minecraft/textures/a.txt", options)
                .unwrap();
            writer.write_all(TEXTURE).unwrap();
            writer.finish().unwrap();
        }

        let dest = fx.base.join("out");
        let opts = PrepareOptions {
            dest: dest.clone(),
            dry_run: false,
            verify_hashes: false,
        };
        let report = prepare_assets(&fx.install, &opts, &|_| true).unwrap();

        assert!(
            report.missing.iter().any(|m| m == "assets/../evil.txt"),
            "traversal jar entry must be reported in missing: {:?}",
            report.missing
        );
        // `assets/../evil.txt` under dest would land at dest/evil.txt.
        assert!(!dest.join("evil.txt").exists());
        assert!(!fx.base.join("evil.txt").exists());
        // The good entry is still extracted.
        assert_eq!(
            std::fs::read(dest.join("assets/minecraft/textures/a.txt")).unwrap(),
            TEXTURE
        );
    }
}
