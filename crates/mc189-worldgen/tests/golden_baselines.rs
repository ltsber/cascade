//! Pinned CANDIDATE golden-hash baselines for `mc189-worldgen` (Wave 1, D1 gap G1).
//!
//! ## Candidate baselines, NOT vanilla goldens
//!
//! Every expected value below is a **candidate baseline**: the output of
//! the *current* candidate terrain generator
//! ([`mc189_worldgen::terrain::TerrainGenerator`], which is unverified
//! against vanilla Minecraft 1.8.9 — see `crates/mc189-worldgen/src/lib.rs`
//! and `terrain.rs` module docs) at the time of pinning. These values are
//! NOT vanilla goldens and must never be cited as 1.8.9 behaviour.
//!
//! Their purpose is regression detection only: any later change to
//! generation (intentional or accidental) that alters a chunk's blocks,
//! biome bytes, or heightmap must change at least one of these hashes and
//! fail a test here, bit-for-bit. When Waves 16-25 fit the P0/P1
//! constants against real vanilla goldens, the generator output is
//! *expected* to change; the pinned values in this file must then be
//! updated deliberately (in the same change that incorporates a verified
//! vanilla fit), never silently to make a failing test pass.
//!
//! ## Independent dual implementation (no dependence on the example)
//!
//! This integration test deliberately does **not** shell out to, link, or
//! copy code from `crates/mc189-worldgen/examples/golden_hash.rs`. It
//! recomputes every hash from scratch with its own FNV-1a implementation
//! ([`GoldenHasher`] / [`golden_hash_v1`] below) applied directly to
//! [`mc189_world::Chunk`] values produced by `TerrainGenerator` in this
//! process.
//!
//! The algorithm implemented here was written from the spec-v1
//! documentation in `examples/golden_hash.rs` (module docs, "Hash
//! algorithm (spec v1)"), with which it must agree bit-for-bit:
//!
//! 1. Byte-wise FNV-1a 64: start at the offset basis
//!    `0xcbf29ce484222325`; for each byte `b`, in order,
//!    `h = (h XOR b) * 0x100000001b3 (mod 2^64)` (wrapping multiply).
//! 2. ASCII domain separator `mc189-golden-hash-v1` (20 bytes), then one
//!    `0x00` byte.
//! 3. Blocks: for `y` in `0..256`, then `z` in `0..16`, then `x` in
//!    `0..16`: the block-state id byte, then the meta byte
//!    (`Chunk::get(x, y, z)`; absent section = air `(0, 0)`).
//!    65,536 blocks x 2 bytes = 131,072 bytes.
//! 4. One `0x00` byte, then all 256 raw biome bytes in storage order
//!    `index = z*16 + x` (signed byte preserved bit-exactly).
//! 5. One `0x00` byte, then all 256 heightmap `u16` entries in storage
//!    order `z*16 + x`, each little-endian (low byte then high byte).
//!
//! Total folded bytes per chunk: 131,863.
//!
//! Agreement between this file and the example's claimed values is
//! therefore a genuine cross-check: two separately written
//! implementations of the same spec, applied to independently generated
//! chunks, must produce identical hashes. If a pin below fails, do not
//! adjust the expected value to match silently — the mismatch (computed
//! vs claimed) is the finding, and which implementation is wrong is for
//! the integrator to decide.
//!
//! ## Regeneration
//!
//! ```text
//! cargo run --offline -p mc189-worldgen --example golden_hash -- \
//!     --seeds 3364116392406593341,-4731273322343239275,-3369461037977538742,42 \
//!     --radius 0 --csv
//! cargo run --offline -p mc189-worldgen --example golden_hash -- --empty-hash
//! cargo test --offline -p mc189-worldgen --test golden_baselines
//! ```
//!
//! See also `docs/waves/wave-01-golden-baselines.md`.

use mc189_core::ChunkPos;
use mc189_world::Chunk;
use mc189_worldgen::terrain::TerrainGenerator;

// ---------------------------------------------------------------------------
// Independent FNV-1a 64 implementation (spec v1; see module docs above).
// Written for this test file from the algorithm spec only.
// ---------------------------------------------------------------------------

/// FNV-1a 64 offset basis (published constant).
const FNV_OFFSET_BASIS: u64 = 0xcbf29ce484222325;
/// FNV-1a 64 prime (published constant).
const FNV_PRIME: u64 = 0x00000100000001b3;
/// Spec-v1 domain separator folded before any chunk content.
const HASH_DOMAIN: &[u8] = b"mc189-golden-hash-v1";

/// Minimal streaming FNV-1a hasher owned by this test file.
struct GoldenHasher {
    state: u64,
}

impl GoldenHasher {
    fn new() -> Self {
        Self {
            state: FNV_OFFSET_BASIS,
        }
    }

    fn push_byte(&mut self, byte: u8) {
        self.state = (self.state ^ u64::from(byte)).wrapping_mul(FNV_PRIME);
    }

    fn push_bytes(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.push_byte(byte);
        }
    }

    fn finish(self) -> u64 {
        self.state
    }
}

/// Hash one chunk under spec v1, from scratch, in stream order:
/// domain, `0x00`, blocks `[id, meta]` (y/z/x scan), `0x00`, biome
/// storage bytes, `0x00`, little-endian heightmap entries.
fn golden_hash_v1(chunk: &Chunk) -> u64 {
    let mut hasher = GoldenHasher::new();

    hasher.push_bytes(HASH_DOMAIN);
    hasher.push_byte(0x00);

    // Blocks: y outermost, then z, then x; id byte then meta byte.
    for y in 0..256u16 {
        for z in 0..16u8 {
            for x in 0..16u8 {
                let state = chunk.get(x, y, z);
                hasher.push_byte(state.id().get());
                hasher.push_byte(state.meta());
            }
        }
    }

    // Biomes: storage order z*16 + x; `i8 as u8` preserves the raw bits.
    hasher.push_byte(0x00);
    for raw in chunk.biomes.iter() {
        hasher.push_byte(*raw as u8);
    }

    // Heightmap: storage order z*16 + x; each u16 little-endian.
    hasher.push_byte(0x00);
    for entry in chunk.heightmap.iter() {
        hasher.push_bytes(&entry.to_le_bytes());
    }

    hasher.finish()
}

/// Generate `chunk_pos` for `seed` with a fresh default
/// (`large_biomes = false`) candidate generator and hash it with this
/// file's own implementation.
fn generated_candidate_hash(seed: i64, chunk_x: i32, chunk_z: i32) -> u64 {
    let generator = TerrainGenerator::new(seed, false);
    let chunk = generator.generate_chunk(ChunkPos::new(chunk_x, chunk_z));
    golden_hash_v1(&chunk)
}

// ---------------------------------------------------------------------------
// Pinned candidate baselines (see module docs: NOT vanilla goldens).
// ---------------------------------------------------------------------------

/// Empty chunk at (0, 0): all-air blocks, zero biomes, zero heightmap.
/// (Also pinned as `EMPTY_CHUNK_HASH` in the example; agreement of the
/// dual implementations is asserted by `empty_chunk_candidate_baseline`.)
const EMPTY_CHUNK_HASH: u64 = 0xc00e37e738ae6104;

/// Seed 3364116392406593341, chunk (0, 0), candidate generator.
const SEED_3364116392406593341_CHUNK_0_0: u64 = 0xef51a258a647d7c4;

/// Seed -4731273322343239275, chunk (0, 0), candidate generator.
const SEED_NEG4731273322343239275_CHUNK_0_0: u64 = 0xc7cba07fe43f7660;

/// Seed -3369461037977538742, chunk (0, 0), candidate generator.
const SEED_NEG3369461037977538742_CHUNK_0_0: u64 = 0x3206d932293bdb07;

/// Seed 42, chunk (0, 0), candidate generator.
const SEED_42_CHUNK_0_0: u64 = 0x32b953e6bd8f500e;

/// Seed 42, chunk (-1, -1), candidate generator.
const SEED_42_CHUNK_NEG1_NEG1: u64 = 0xf5546ea364ae9d1e;

fn assert_pin(context: &str, computed: u64, pinned: u64) {
    assert_eq!(
        computed, pinned,
        "{context}: CANDIDATE baseline mismatch \
         (computed=0x{computed:016x} pinned=0x{pinned:016x}); \
         do NOT silently re-pin — report the mismatch (see module docs)"
    );
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[test]
fn fnv1a_core_matches_published_vectors() {
    // Pin this file's own FNV-1a core against the published vectors, so a
    // broken hasher cannot masquerade as agreement with the example.
    let empty = GoldenHasher::new();
    assert_eq!(empty.finish(), 0xcbf29ce484222325);

    let mut a = GoldenHasher::new();
    a.push_bytes(b"a");
    assert_eq!(a.finish(), 0xaf63dc4c8601ec8c);

    let mut foobar = GoldenHasher::new();
    foobar.push_bytes(b"foobar");
    assert_eq!(foobar.finish(), 0x85944171f73967e8);
}

#[test]
fn empty_chunk_candidate_baseline() {
    let empty = Chunk::new(ChunkPos::new(0, 0));
    assert_pin(
        "empty Chunk::new(0, 0)",
        golden_hash_v1(&empty),
        EMPTY_CHUNK_HASH,
    );
}

#[test]
fn seed_3364116392406593341_chunk_0_0_candidate_baseline() {
    assert_pin(
        "seed 3364116392406593341 chunk (0, 0)",
        generated_candidate_hash(3364116392406593341, 0, 0),
        SEED_3364116392406593341_CHUNK_0_0,
    );
}

#[test]
fn seed_neg4731273322343239275_chunk_0_0_candidate_baseline() {
    assert_pin(
        "seed -4731273322343239275 chunk (0, 0)",
        generated_candidate_hash(-4731273322343239275, 0, 0),
        SEED_NEG4731273322343239275_CHUNK_0_0,
    );
}

#[test]
fn seed_neg3369461037977538742_chunk_0_0_candidate_baseline() {
    assert_pin(
        "seed -3369461037977538742 chunk (0, 0)",
        generated_candidate_hash(-3369461037977538742, 0, 0),
        SEED_NEG3369461037977538742_CHUNK_0_0,
    );
}

#[test]
fn seed_42_chunk_0_0_candidate_baseline() {
    assert_pin(
        "seed 42 chunk (0, 0)",
        generated_candidate_hash(42, 0, 0),
        SEED_42_CHUNK_0_0,
    );
}

#[test]
fn seed_42_chunk_neg1_neg1_candidate_baseline() {
    assert_pin(
        "seed 42 chunk (-1, -1)",
        generated_candidate_hash(42, -1, -1),
        SEED_42_CHUNK_NEG1_NEG1,
    );
}
