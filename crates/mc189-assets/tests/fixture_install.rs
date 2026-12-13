//! Integration tests against a fully synthetic 1.8.9 install fixture.
//!
//! Everything lives under a unique temp dir (removed on drop): no real
//! launcher install and no `local-assets/` tree is ever touched, and no
//! Mojang bytes are involved -- jar entries and index objects are fake
//! text/byte blobs invented here.
//!
//! Integration tests cannot use `mc189-assets`' own dependencies (there is
//! no dev-dependency section and `Cargo.toml` must not be edited), so this
//! file hand-rolls the two primitives it needs:
//!   * a minimal STORED (method 0) zip writer + CRC32 for the fake client
//!     JAR (validated against the `zip` crate by the prepare test once
//!     Agent 1 lands, and structurally parsed here), and
//!   * precomputed SHA-1/SHA-256 hex constants for the fixed fixture
//!     byte strings (recompute with `sha1sum`/`sha256sum` if edited).
//!
//! Gating, checked against the sources on disk: `detect.rs`,
//! `prepare.rs` (Agent 1) and `patch.rs` (Agent 2) are all implemented,
//! so every test in this file runs. (This file was first drafted while
//! prepare/patch were still `NotImplemented` stubs; their tests were
//! `#[ignore]`d then and un-ignored once the implementations landed.)

use mc189_assets::patch::{apply_local_patch, load_manifest, plan_patch};
use mc189_assets::{detect_with_overrides, installation_from_jar, InstallKind, PrepareOptions};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

// --- Fixture payloads (fake bytes, invented for these tests only) ----------

const FAKE_TEXTURE: &[u8] = b"fake stone texture bytes\n";
const FAKE_LANG: &[u8] = b"tile.stone.name=Stone\n";
const FAKE_OGG: &[u8] = b"FAKEOGG\x00\x01\x02payload-for-fixture";
/// SHA-1 of exactly `FAKE_OGG` above (29 bytes). If the bytes change,
/// recompute (`printf`/`sha1sum`) and update this constant.
const OGG_SHA1: &str = "1a8b125c23fc18b1d70ba7dbedd89673080dc83b";

const JAR_TEXTURE_PATH: &str = "assets/minecraft/textures/blocks/stone.txt";
const JAR_LANG_PATH: &str = "assets/minecraft/lang/en_US.lang";
const INDEX_OGG_KEY: &str = "minecraft/sounds/test.ogg";

const PATCH_A: &[u8] = b"hello cascade patch\n";
/// SHA-256 of exactly `PATCH_A` above (20 bytes).
const PATCH_A_SHA256: &str = "a6bed4e5f9b0d0586ed79365403495504b43e8c0dcdb2c24b397f0baeca38d06";

// --- Unique temp dir, removed on drop (even on panic) ----------------------

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!(
            "mc189-assets-fixture-{label}-{}-{nanos}-{n}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("create temp dir");
        TempDir { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

// [[zip-writer-begin]]
// --- Hand-rolled minimal STORED zip writer + CRC32 (no external crates) ----

fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, slot) in table.iter_mut().enumerate() {
        let mut c = i as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
        }
        *slot = c;
    }
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc = table[((crc ^ u32::from(b)) & 0xFF) as usize] ^ (crc >> 8);
    }
    crc ^ 0xFFFF_FFFF
}

fn push_u16le(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn push_u32le(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

/// Build a STORED-only (compression method 0) zip archive in memory:
/// local file headers + central directory + end-of-central-directory.
fn stored_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    const DOS_DATE: u16 = ((2024 - 1980) << 9) | (1 << 5) | 1;
    struct Central<'a> {
        name: &'a str,
        crc: u32,
        size: u32,
        offset: u32,
    }

    let mut out: Vec<u8> = Vec::new();
    let mut centrals: Vec<Central<'_>> = Vec::new();

    for &(name, data) in entries {
        assert!(name.len() <= u16::MAX as usize, "entry name too long");
        assert!(data.len() <= u32::MAX as usize, "entry too large");
        let crc = crc32(data);
        let size = data.len() as u32;
        let offset = out.len() as u32;

        // Local file header.
        push_u32le(&mut out, 0x0403_4B50); // PK\x03\x04
        push_u16le(&mut out, 20); // version needed
        push_u16le(&mut out, 0); // flags
        push_u16le(&mut out, 0); // method = STORED
        push_u16le(&mut out, 0); // mod time
        push_u16le(&mut out, DOS_DATE); // mod date
        push_u32le(&mut out, crc);
        push_u32le(&mut out, size); // compressed size
        push_u32le(&mut out, size); // uncompressed size
        push_u16le(&mut out, name.len() as u16);
        push_u16le(&mut out, 0); // extra length
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(data);

        centrals.push(Central {
            name,
            crc,
            size,
            offset,
        });
    }

    let cd_offset = out.len() as u32;
    for c in &centrals {
        // Central directory header.
        push_u32le(&mut out, 0x0201_4B50); // PK\x01\x02
        push_u16le(&mut out, 20); // version made by
        push_u16le(&mut out, 20); // version needed
        push_u16le(&mut out, 0); // flags
        push_u16le(&mut out, 0); // method = STORED
        push_u16le(&mut out, 0); // mod time
        push_u16le(&mut out, DOS_DATE); // mod date
        push_u32le(&mut out, c.crc);
        push_u32le(&mut out, c.size); // compressed
        push_u32le(&mut out, c.size); // uncompressed
        push_u16le(&mut out, c.name.len() as u16);
        push_u16le(&mut out, 0); // extra
        push_u16le(&mut out, 0); // comment
        push_u16le(&mut out, 0); // disk number start
        push_u16le(&mut out, 0); // internal attrs
        push_u32le(&mut out, 0); // external attrs
        push_u32le(&mut out, c.offset); // local header offset
        out.extend_from_slice(c.name.as_bytes());
    }
    let cd_size = out.len() as u32 - cd_offset;

    // End of central directory (no comment).
    push_u32le(&mut out, 0x0605_4B50); // PK\x05\x06
    push_u16le(&mut out, 0); // disk number
    push_u16le(&mut out, 0); // disk with CD start
    push_u16le(&mut out, centrals.len() as u16);
    push_u16le(&mut out, centrals.len() as u16);
    push_u32le(&mut out, cd_size);
    push_u32le(&mut out, cd_offset);
    push_u16le(&mut out, 0); // comment length

    out
}

/// Minimal structural reader for archives produced by `stored_zip`:
/// walks the central directory from the EOCD and returns entry names,
/// asserting every entry is STORED. This is std-only self-validation;
/// acceptance by the real `zip` crate is exercised via `zip::ZipArchive`
/// in `prepare_assets` (Agent 1), and was additionally cross-checked
/// out-of-tree against zip 2.6.1 when this test was written.
fn stored_zip_central_names(zip: &[u8]) -> Vec<String> {
    assert!(zip.len() >= 22, "zip too small");
    let eocd = &zip[zip.len() - 22..];
    let u16_at = |b: &[u8], off: usize| u16::from_le_bytes([b[off], b[off + 1]]);
    let u32_at =
        |b: &[u8], off: usize| u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]]);
    assert_eq!(u32_at(eocd, 0), 0x0605_4B50, "missing EOCD signature");
    assert_eq!(u16_at(eocd, 20), 0, "unexpected zip comment");
    let count = u16_at(eocd, 10) as usize;
    let mut off = u32_at(eocd, 16) as usize;

    let mut names = Vec::new();
    for _ in 0..count {
        assert_eq!(u32_at(zip, off), 0x0201_4B50, "missing central sig");
        assert_eq!(u16_at(zip, off + 10), 0, "entry must be STORED");
        let name_len = u16_at(zip, off + 28) as usize;
        let extra_len = u16_at(zip, off + 30) as usize;
        let comment_len = u16_at(zip, off + 32) as usize;
        let name_start = off + 46;
        let name = std::str::from_utf8(&zip[name_start..name_start + name_len])
            .expect("entry name utf8")
            .to_string();
        names.push(name);
        off = name_start + name_len + extra_len + comment_len;
    }
    names
}
// [[zip-writer-end]]

// --- Synthetic install fixture ----------------------------------------------

struct Fixture {
    _dir: TempDir,
    root: PathBuf,
    jar: PathBuf,
    index: PathBuf,
    object: PathBuf,
}

/// Layout (ElyPrism-shaped, under a unique temp root):
///   libraries/com/mojang/minecraft/1.8.9/minecraft-1.8.9-client.jar
///     (stored zip: JAR_TEXTURE_PATH + JAR_LANG_PATH)
///   assets/indexes/1.8.json        (one object: INDEX_OGG_KEY)
///   assets/objects/<sha1[0..2]>/<sha1>   (FAKE_OGG bytes)
fn build_fixture(label: &str) -> Fixture {
    assert_eq!(FAKE_OGG.len(), 29, "OGG_SHA1 was computed for 29 bytes");
    let dir = TempDir::new(label);
    let root = dir.path().to_path_buf();

    let jar = root.join("libraries/com/mojang/minecraft/1.8.9/minecraft-1.8.9-client.jar");
    let jar_bytes = stored_zip(&[(JAR_TEXTURE_PATH, FAKE_TEXTURE), (JAR_LANG_PATH, FAKE_LANG)]);
    std::fs::create_dir_all(jar.parent().unwrap()).unwrap();
    std::fs::write(&jar, &jar_bytes).unwrap();

    let index = root.join("assets/indexes/1.8.json");
    std::fs::create_dir_all(index.parent().unwrap()).unwrap();
    let index_json = format!(
        "{{\"virtual\":true,\"objects\":{{\"{INDEX_OGG_KEY}\":{{\"hash\":\"{OGG_SHA1}\",\"size\":{}}}}}}}",
        FAKE_OGG.len()
    );
    std::fs::write(&index, index_json).unwrap();

    let object = root.join(format!("assets/objects/{}/{OGG_SHA1}", &OGG_SHA1[..2]));
    std::fs::create_dir_all(object.parent().unwrap()).unwrap();
    std::fs::write(&object, FAKE_OGG).unwrap();

    Fixture {
        _dir: dir,
        root,
        jar,
        index,
        object,
    }
}

// --- Tests that run today (detect.rs is implemented) -------------------------

#[test]
fn crc32_matches_standard_check_vector() {
    // Canonical CRC-32 check value for ASCII "123456789".
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    assert_eq!(crc32(b""), 0);
}

#[test]
fn hand_rolled_jar_is_stored_zip_with_expected_entries() {
    let fx = build_fixture("zipshape");
    let jar_bytes = std::fs::read(&fx.jar).unwrap();
    assert!(jar_bytes.starts_with(b"PK\x03\x04"), "local header sig");
    let n = jar_bytes.len();
    assert_eq!(
        &jar_bytes[n - 22..n - 18],
        b"PK\x05\x06",
        "EOCD sig 22 bytes from end (no comment)"
    );
    assert_eq!(
        stored_zip_central_names(&jar_bytes),
        vec![JAR_TEXTURE_PATH.to_string(), JAR_LANG_PATH.to_string()]
    );
    assert!(fx.object.exists(), "hash object file present");
    assert_eq!(std::fs::read(&fx.object).unwrap(), FAKE_OGG);
}

#[test]
fn detect_finds_custom_install_from_root_and_jar() {
    let fx = build_fixture("detect");

    // From an explicit JAR: walks up to the root holding the index.
    let from_jar = installation_from_jar(&fx.jar).expect("jar should resolve to an install");
    assert_eq!(from_jar.kind, InstallKind::Custom);
    assert_eq!(from_jar.root, fx.root);
    assert_eq!(from_jar.client_jar, fx.jar);
    assert_eq!(from_jar.asset_index, fx.index);
    assert_eq!(from_jar.assets_dir, fx.root.join("assets"));

    // From an override root.
    let by_root = detect_with_overrides(Some(&fx.root), None);
    let inst = by_root
        .iter()
        .find(|i| i.root == fx.root)
        .expect("override root should be detected");
    assert_eq!(inst.kind, InstallKind::Custom);
    assert_eq!(inst.client_jar, fx.jar);
    assert_eq!(inst.asset_index, fx.index);
    assert!(inst.asset_index.exists());
    assert!(inst.client_jar.exists());

    // Explicit JAR override wins position 0 (documented in lib.rs).
    let by_jar = detect_with_overrides(None, Some(&fx.jar));
    assert_eq!(
        by_jar.first().map(|i| i.client_jar.clone()),
        Some(fx.jar.clone())
    );
    assert_eq!(by_jar.first().unwrap().kind, InstallKind::Custom);
}

// --- Agent 1: prepare_assets (implemented; jar + index merge) --------------

#[test]
fn prepare_merges_jar_and_index_objects_and_writes_manifest() {
    let fx = build_fixture("prepare");
    let install = installation_from_jar(&fx.jar).expect("fixture install should resolve");
    let dest = fx.root.join("prepared-out");

    let opts = PrepareOptions {
        dest: dest.clone(),
        dry_run: false,
        verify_hashes: true,
    };
    let report = mc189_assets::prepare_assets(&install, &opts, &|_| true)
        .expect("prepare over synthetic fixture should succeed");

    assert!(!report.dry_run);
    assert_eq!(report.dest, dest);
    assert_eq!(report.source_jar, fx.jar);
    assert_eq!(report.source_index, fx.index);
    assert!(
        !report.source_jar_sha256.is_empty(),
        "jar sha256 should be recorded"
    );
    assert!(report.missing.is_empty(), "missing: {:?}", report.missing);
    assert!(
        report.hash_mismatches.is_empty(),
        "hash mismatches: {:?}",
        report.hash_mismatches
    );
    // 2 files out of the client JAR + 1 index object (the ogg).
    assert_eq!(report.files_copied, 3);
    assert_eq!(
        report.total_bytes,
        (FAKE_TEXTURE.len() + FAKE_LANG.len() + FAKE_OGG.len()) as u64
    );
    // Per-area counts use the `jar:<area>` / `index:<area>` keys.
    assert_eq!(report.counts.get("jar:textures"), Some(&1));
    assert_eq!(report.counts.get("jar:lang"), Some(&1));
    assert_eq!(report.counts.get("index:sounds"), Some(&1));
    assert_eq!(report.counts.len(), 3);

    // Merged layout: JAR-internal path for jar entries, assets/<key>
    // for index objects.
    let texture = dest.join(JAR_TEXTURE_PATH);
    let lang = dest.join(JAR_LANG_PATH);
    let ogg = dest.join("assets").join(INDEX_OGG_KEY);
    assert_eq!(std::fs::read(&texture).unwrap(), FAKE_TEXTURE);
    assert_eq!(std::fs::read(&lang).unwrap(), FAKE_LANG);
    assert_eq!(std::fs::read(&ogg).unwrap(), FAKE_OGG);

    let manifest = dest.join("MANIFEST.txt");
    assert!(
        manifest.exists(),
        "MANIFEST.txt should exist at {manifest:?}"
    );
    assert_eq!(report.manifest_path.as_deref(), Some(manifest.as_path()));
}

// --- Agent 2: patch plan/apply (implemented; manifest + files/ payload) ----

#[test]
fn patch_plan_apply_then_up_to_date() {
    assert_eq!(
        PATCH_A.len(),
        20,
        "PATCH_A_SHA256 was computed for 20 bytes"
    );
    let dir = TempDir::new("patch");
    let patch_dir = dir.path().join("patch");
    let payload = patch_dir.join("files/a.txt");
    std::fs::create_dir_all(payload.parent().unwrap()).unwrap();
    std::fs::write(&payload, PATCH_A).unwrap();
    let patch_json = format!(
        "{{\"version\":\"test-1\",\"files\":[{{\"path\":\"a.txt\",\"sha256\":\"{PATCH_A_SHA256}\",\"size\":{}}}]}}\n",
        PATCH_A.len()
    );
    std::fs::write(patch_dir.join("patch.json"), patch_json).unwrap();

    let dest = dir.path().join("dest");
    std::fs::create_dir_all(&dest).unwrap();

    let manifest = load_manifest(&patch_dir).expect("load patch.json");
    assert_eq!(manifest.version, "test-1");
    assert_eq!(manifest.files.len(), 1);
    assert_eq!(manifest.files[0].path, "a.txt");
    assert_eq!(manifest.files[0].sha256, PATCH_A_SHA256);
    assert_eq!(manifest.files[0].size, PATCH_A.len() as u64);

    // Empty dest: the single file needs writing.
    let plan = plan_patch(&dest, &manifest).expect("plan against empty dest");
    assert_eq!(plan.to_write.len(), 1);
    assert!(plan.up_to_date.is_empty());

    let written = apply_local_patch(&patch_dir, &dest, &plan).expect("apply patch");
    assert_eq!(written, 1);
    // Byte-identical payload implies the recorded SHA-256 now matches.
    assert_eq!(std::fs::read(dest.join("a.txt")).unwrap(), PATCH_A);

    // Second plan: everything already up to date.
    let plan2 = plan_patch(&dest, &manifest).expect("re-plan after apply");
    assert!(plan2.to_write.is_empty());
    assert_eq!(plan2.up_to_date.len(), 1);
}
