//! Golden-chunk-hash harness for `mc189-worldgen` regression baselines.
//!
//! Example binary only: this file changes no library behaviour and needs
//! no `Cargo.toml` edit (Cargo auto-discovers `examples/*.rs`).
//!
//! ## Candidate baselines, NOT vanilla goldens
//!
//! The terrain generator this harness hashes is a CANDIDATE (unverified
//! vs vanilla 1.8.9; see `WORLDGEN.md` P0 and `terrain.rs` module docs).
//! Every hash printed here therefore records a **candidate baseline**:
//! the current output of the current candidate generator, frozen so that
//! ANY later change to generation is detected bit-for-bit. These values
//! are NOT vanilla goldens and must never be cited as 1.8.9 behaviour
//! until a differential harness compares Rust chunks against
//! original-generated chunks. Waves 16-25 fit P0/P1 constants against
//! real vanilla goldens; this tool supplies the regression half of that
//! loop (before/after hashes must change only where a fit intends).
//!
//! ## CLI
//!
//! ```text
//! golden_hash [--seeds LIST] [--seed I64]... [SEED_LIST ...]
//!             [--radius N] [--center X,Z | --chunks X,Z | --range X0,Z0,X1,Z1]
//!             [--csv] [--large-biomes] [--self-check]
//! golden_hash --self-check        (standalone, no seeds)
//! golden_hash --empty-hash        (standalone utility)
//! golden_hash --help
//! ```
//!
//! * Seeds are `i64` (negative values parse and work; a token such as
//!   `-4731273322343239275` is a seed, never a flag). Comma-separated
//!   lists are accepted for positional args, `--seeds`, and `--seed`;
//!   all three sources merge in the order given. `--seeds=LIST`
//!   (`=` form) is also accepted for every value flag. Duplicate seeds
//!   are preserved (and re-generated) in the order supplied.
//! * Chunk selection (default: centre `(0,0)`, radius `1`):
//!   `--radius N` selects chunks `-N..=N` around the centre on both
//!   axes; `--center X,Z` moves that centre; `--chunks X,Z` is a
//!   single-chunk shortcut (centre `X,Z`, radius forced to 0);
//!   `--range X0,Z0,X1,Z1` selects an inclusive rectangle (corners are
//!   normalised per axis). `--radius`/`--center`/`--chunks`/`--range`
//!   conflict rules: `--range` cannot combine with any of the other
//!   three, and `--chunks` cannot combine with `--radius`/`--center`.
//!   Output order is: seeds in supplied order, then `chunk_z`
//!   ascending, then `chunk_x` ascending.
//! * `--csv`: stdout is `seed,chunk_x,chunk_z,hash` plus one row per
//!   chunk. Without it, stdout is an aligned human table with the same
//!   columns. `hash` is `0x` followed by 16 lowercase hex digits.
//! * `--large-biomes`: pass `true` instead of the default `false` to
//!   `TerrainGenerator::new(seed, large_biomes)`.
//! * Timings (per-chunk generation+hashing wall-clock, plus per-seed
//!   generator construction) go to **stderr only**, keeping stdout
//!   machine-clean for diffing/redirection.
//! * `--self-check` with seeds runs the checks first (report on
//!   stderr, abort on failure, stdout stays pure); without seeds it
//!   runs standalone (report on stdout) and generates nothing else.
//! * `--empty-hash`: print only the hash of an all-air `Chunk::new`
//!   chunk (the value pinned as [`EMPTY_CHUNK_HASH`]) and exit.
//!   Cannot combine with seeds or `--self-check`.
//! * `--` ends flag parsing; everything after it is positional seeds.
//! * Exit codes: `0` success (incl. `--help`), `1` self-check failure,
//!   `2` CLI usage error. Guardrails: `--radius` must be in
//!   `0..=256` ([`MAX_RADIUS`]) and a run may select at most
//!   [`MAX_TOTAL_CHUNKS`] chunks — split large sweeps into several runs.
//!
//! Examples:
//!
//! ```text
//! cargo run --offline -p mc189-worldgen --example golden_hash -- --seeds 42 --radius 1
//! cargo run --offline -p mc189-worldgen --example golden_hash -- --seeds 42,3364116392406593341,-4731273322343239275 --radius 0 --csv
//! cargo run --offline -p mc189-worldgen --example golden_hash -- --chunks 0,0 42
//! cargo run --offline -p mc189-worldgen --example golden_hash -- --self-check
//! cargo test --offline -p mc189-worldgen --example golden_hash
//! ```
//!
//! Note: plain `cargo test -p mc189-worldgen` compiles this example but
//! does not run its unit tests; the `--example golden_hash` form above
//! (or `--examples`) is required for those.
//!
//! ## Hash algorithm (spec v1) — format `H1`
//!
//! Byte-wise FNV-1a 64 (hand-rolled here; no `DefaultHasher`/SipHash,
//! whose stream is not a stable format contract): start from the FNV
//! offset basis `0xcbf29ce484222325`; for each byte `b`, in order,
//! `h = (h XOR b) * 0x100000001b3 (mod 2^64)`. The folded byte stream
//! for a chunk is exactly, in order:
//!
//! 1. ASCII domain separator `mc189-golden-hash-v1` (20 bytes), then
//!    one `0x00` byte. (If this spec ever changes, bump the version in
//!    the domain string AND re-pin [`EMPTY_CHUNK_HASH`]; hashes from
//!    different spec versions are incomparable.)
//! 2. Blocks: for `y` in `0..256`, then `z` in `0..16`, then `x` in
//!    `0..16`: the block-state id byte, then the meta byte
//!    (`Chunk::get(x, y, z)`, absent section = air `(0, 0)`).
//!    65,536 blocks × 2 bytes = 131,072 bytes.
//! 3. One `0x00` byte, then biomes: all 256 raw biome bytes in storage
//!    order `index = z*16 + x` (signed byte preserved bit-exactly, so
//!    mutated-biome byte `0x81` hashes as `0x81`, never reinterpreted).
//! 4. One `0x00` byte, then the heightmap: all 256 `u16` entries in
//!    storage order `z*16 + x`, each as low byte then high byte.
//!
//! Total folded bytes per chunk: 131,863. The encoding is fixed-length,
//! so section boundaries can never shift ambiguously.
//!
//! Deliberately NOT hashed (content-only hash): `ChunkPos`
//! (the output line already carries seed + chunk coordinates; the same
//! content at a different position hashes equally — see the
//! position-independence self-check), sparse-section allocation,
//! light nibbles, `terrain_populated`/`light_populated`, timestamps,
//! and `extra_nbt`. None of those are terrain-generator output today.
//!
//! `TerrainGenerator` is constructed once per seed and reused across
//! chunks (it is immutable with no cross-chunk state; the self-check
//! verifies fresh-vs-reused generators agree). Chunk timing excludes
//! that one-time construction, which is timed separately on stderr.

use std::env;
use std::io::{self, Write};
use std::time::Instant;

use mc189_core::{BiomeId, BlockId, BlockState, ChunkPos};
use mc189_world::Chunk;
use mc189_worldgen::terrain::TerrainGenerator;

/// FNV-1a 64 offset basis.
pub const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
/// FNV-1a 64 prime (`2^40 + 2^8 + 0xb3`).
pub const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;
/// Domain separator folded first (spec v1; see module docs).
pub const HASH_DOMAIN: &[u8] = b"mc189-golden-hash-v1";

/// Pinned hash of an empty chunk (`Chunk::new(ChunkPos::new(0, 0))`:
/// all-air blocks, zero biomes, zero heightmap) under spec v1.
/// Obtained by running `--empty-hash` (and cross-checked with an
/// independent Python reimplementation of the folded byte stream);
/// `--self-check` and the unit tests assert against this pin so any
/// accidental change to the hash stream fails loudly instead of
/// silently re-baselining every golden.
pub const EMPTY_CHUNK_HASH: u64 = 0xc00e_37e7_38ae_6104;

/// Maximum accepted `--radius` (guardrail, not a format limit).
pub const MAX_RADIUS: i32 = 256;
/// Maximum chunks selected by one run (guardrail; split larger sweeps).
pub const MAX_TOTAL_CHUNKS: u64 = 250_000;

/// Fold one byte into a running FNV-1a 64 state.
#[inline]
pub fn fnv1a_update(hash: u64, byte: u8) -> u64 {
    (hash ^ u64::from(byte)).wrapping_mul(FNV_PRIME)
}

/// Fold a byte slice into a running FNV-1a 64 state, in order.
#[inline]
pub fn hash_bytes(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash = fnv1a_update(hash, b);
    }
    hash
}

/// Deterministic content hash of a chunk: spec v1 in the module docs.
/// Every block state `(id, meta)` in `y` (0..256), `z` (0..16),
/// `x` (0..16) scan order, then all biome bytes, then all heightmap
/// entries. See [`EMPTY_CHUNK_HASH`] for the empty-chunk pin.
pub fn hash_chunk(chunk: &Chunk) -> u64 {
    let mut hash = hash_bytes(FNV_OFFSET_BASIS, HASH_DOMAIN);
    hash = fnv1a_update(hash, 0x00);

    // Blocks: y outer, then z, then x; id byte then meta byte.
    for y in 0..256u16 {
        for z in 0..16u8 {
            for x in 0..16u8 {
                let state = chunk.get(x, y, z);
                hash = fnv1a_update(hash, state.id().get());
                hash = fnv1a_update(hash, state.meta());
            }
        }
    }

    // Biomes: storage order index = z*16 + x, raw bytes preserved.
    hash = fnv1a_update(hash, 0x00);
    for &raw in &chunk.biomes {
        hash = fnv1a_update(hash, raw as u8);
    }

    // Heightmap: storage order z*16 + x, low byte then high byte.
    hash = fnv1a_update(hash, 0x00);
    for &h in &chunk.heightmap {
        hash = fnv1a_update(hash, (h & 0xFF) as u8);
        hash = fnv1a_update(hash, (h >> 8) as u8);
    }

    hash
}

// ---------------------------------------------------------------------------
// CLI parsing (hand-rolled; no extra dependencies, works offline).
// ---------------------------------------------------------------------------

pub const USAGE: &str = "\
golden_hash — candidate-baseline chunk hash harness for mc189-worldgen

NOTE: hashes are CANDIDATE baselines of the current (unverified vs
vanilla) generator, NOT vanilla goldens. See the module docs in
crates/mc189-worldgen/examples/golden_hash.rs for the hash spec (v1).

USAGE:
  golden_hash [--seeds LIST] [--seed I64]... [SEED_LIST ...]
              [--radius N] [--center X,Z | --chunks X,Z | --range X0,Z0,X1,Z1]
              [--csv] [--large-biomes] [--self-check]
  golden_hash --self-check     standalone determinism checks (no seeds)
  golden_hash --empty-hash     print the pinned empty-chunk hash only
  golden_hash --help

ARGS:
  SEED_LIST / --seeds LIST / --seed I64
      Comma-separated i64 world seeds (negatives allowed). Repeatable;
      sources merge in order. e.g. --seeds 42,-1,3364116392406593341
  --radius N            Chunks -N..=N around the centre on both axes
                        (default 1, range 0..=256).
  --center X,Z          Centre chunk for --radius (default 0,0).
  --chunks X,Z          Single chunk (radius forced to 0).
  --range X0,Z0,X1,Z1   Inclusive chunk rectangle (corners normalised).
  --csv                 CSV stdout (seed,chunk_x,chunk_z,hash) instead
                        of the human table. Timings always go to stderr.
  --large-biomes        TerrainGenerator::new(seed, true) (default false).
  --self-check          Verify empty-chunk pin + determinism (see docs).
  --empty-hash          Print EMPTY_CHUNK_HASH and exit.
  --                      End flag parsing; rest are positional seeds.

EXAMPLES:
  golden_hash --seeds 42 --radius 1
  golden_hash --seeds 42,3364116392406593341,-4731273322343239275 --radius 0 --csv
  golden_hash --chunks 0,0 42
  golden_hash --self-check

EXIT CODES: 0 ok/help, 1 self-check FAIL, 2 usage error.
";

/// Fully-resolved CLI after defaults and conflict checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cli {
    pub seeds: Vec<i64>,
    pub x_min: i32,
    pub x_max: i32,
    pub z_min: i32,
    pub z_max: i32,
    pub csv: bool,
    pub self_check: bool,
    pub empty_hash: bool,
    pub large_biomes: bool,
}

/// Outcome of [`parse_args`]: a runnable CLI, a `--help` request, or a
/// usage error message (printed with [`USAGE`] by the caller).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseOutcome {
    Run(Box<Cli>),
    Help,
    Error(String),
}

fn parse_seed_list(text: &str, what: &str, out: &mut Vec<i64>) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err(format!("{what}: empty seed list"));
    }
    for token in text.split(',') {
        let token = token.trim();
        if token.is_empty() {
            return Err(format!("{what}: empty seed in list {text:?}"));
        }
        let seed: i64 = token
            .parse()
            .map_err(|_| format!("{what}: invalid i64 seed {token:?}"))?;
        out.push(seed);
    }
    Ok(())
}

fn parse_i32_pair(text: &str, what: &str) -> Result<(i32, i32), String> {
    let parts: Vec<&str> = text.split(',').collect();
    if parts.len() != 2 {
        return Err(format!("{what}: expected X,Z, got {text:?}"));
    }
    let parse = |s: &str| -> Result<i32, String> {
        s.trim()
            .parse::<i32>()
            .map_err(|_| format!("{what}: invalid i32 coordinate {s:?} in {text:?}"))
    };
    Ok((parse(parts[0])?, parse(parts[1])?))
}

fn parse_range(text: &str) -> Result<(i64, i64, i64, i64), String> {
    let parts: Vec<&str> = text.split(',').collect();
    if parts.len() != 4 {
        return Err(format!("--range: expected X0,Z0,X1,Z1, got {text:?}"));
    }
    let mut coords = [0i64; 4];
    for (slot, part) in coords.iter_mut().zip(&parts) {
        *slot = part
            .trim()
            .parse::<i64>()
            .map_err(|_| format!("--range: invalid i64 coordinate {part:?} in {text:?}"))?;
    }
    Ok((coords[0], coords[1], coords[2], coords[3]))
}

/// Parse `args` (excluding argv[0]). Pure and total: every malformed
/// input is `ParseOutcome::Error`, never a panic.
pub fn parse_args(args: &[String]) -> ParseOutcome {
    match parse_args_inner(args) {
        Ok(outcome) => outcome,
        Err(message) => ParseOutcome::Error(message),
    }
}

fn parse_args_inner(args: &[String]) -> Result<ParseOutcome, String> {
    let mut seeds: Vec<i64> = Vec::new();
    let mut center: Option<(i32, i32)> = None;
    let mut center_via_chunks = false;
    let mut radius: Option<i32> = None;
    let mut range: Option<(i64, i64, i64, i64)> = None;
    let mut csv = false;
    let mut self_check = false;
    let mut empty_hash = false;
    let mut large_biomes = false;
    let mut positional_only = false;

    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];

        if positional_only {
            parse_seed_list(arg, "positional seed", &mut seeds)?;
            i += 1;
            continue;
        }
        if arg == "--" {
            positional_only = true;
            i += 1;
            continue;
        }
        if arg == "--help" || arg == "-h" || arg == "help" {
            return Ok(ParseOutcome::Help);
        }

        // Split `--flag=value` inline form for long flags.
        let (flag, inline_value): (&str, Option<String>) = if let Some(eq) = arg.find('=') {
            if arg.starts_with("--") {
                (&arg[..eq], Some(arg[eq + 1..].to_string()))
            } else {
                (arg.as_str(), None)
            }
        } else {
            (arg.as_str(), None)
        };

        // Helper: value for a flag needing one (inline or next token,
        // consumed unconditionally so negative numbers survive).
        macro_rules! take_value {
            ($name:literal) => {{
                if let Some(v) = &inline_value {
                    i += 1;
                    v.clone()
                } else if i + 1 < args.len() {
                    let v = args[i + 1].clone();
                    i += 2;
                    v
                } else {
                    return Err(format!("{flag}: missing value (expected {})", $name));
                }
            }};
        }
        macro_rules! take_no_value {
            () => {{
                if inline_value.is_some() {
                    return Err(format!("{flag}: flag takes no value"));
                }
                i += 1;
            }};
        }

        match flag {
            "--seeds" => {
                let value = take_value!("LIST");
                parse_seed_list(&value, "--seeds", &mut seeds)?;
            }
            "--seed" => {
                let value = take_value!("I64");
                parse_seed_list(&value, "--seed", &mut seeds)?;
            }
            "--radius" => {
                if radius.is_some() {
                    return Err("--radius: given more than once".to_string());
                }
                if center_via_chunks {
                    return Err("--radius conflicts with --chunks (single chunk)".to_string());
                }
                let value = take_value!("N");
                let parsed: i64 = value
                    .trim()
                    .parse()
                    .map_err(|_| format!("--radius: invalid integer {value:?}"))?;
                if !(0..=i64::from(MAX_RADIUS)).contains(&parsed) {
                    return Err(format!("--radius: {parsed} outside 0..={MAX_RADIUS}"));
                }
                radius = Some(parsed as i32);
            }
            "--center" => {
                if center.is_some() {
                    return Err("--center/--chunks: centre given more than once".to_string());
                }
                let value = take_value!("X,Z");
                center = Some(parse_i32_pair(&value, "--center")?);
            }
            "--chunks" => {
                if center.is_some() {
                    return Err("--chunks conflicts with --center".to_string());
                }
                if radius.is_some() {
                    return Err("--chunks conflicts with --radius (single chunk)".to_string());
                }
                let value = take_value!("X,Z");
                center = Some(parse_i32_pair(&value, "--chunks")?);
                center_via_chunks = true;
            }
            "--range" => {
                if range.is_some() {
                    return Err("--range: given more than once".to_string());
                }
                let value = take_value!("X0,Z0,X1,Z1");
                range = Some(parse_range(&value)?);
            }
            "--csv" => {
                take_no_value!();
                csv = true;
            }
            "--large-biomes" => {
                take_no_value!();
                large_biomes = true;
            }
            "--self-check" => {
                take_no_value!();
                self_check = true;
            }
            "--empty-hash" => {
                take_no_value!();
                empty_hash = true;
            }
            _ if flag.starts_with('-') && flag.len() > 1 => {
                // Negative positional seeds: '-' directly followed by a
                // digit (e.g. -4731273322343239275) is a seed list.
                let second = flag[1..].chars().next();
                if second.is_some_and(|c| c.is_ascii_digit()) {
                    parse_seed_list(arg, "positional seed", &mut seeds)?;
                    i += 1;
                    continue;
                }
                return Err(format!("unknown flag {flag:?} (try --help)"));
            }
            _ => {
                parse_seed_list(arg, "positional seed", &mut seeds)?;
                i += 1;
            }
        }
    }

    if empty_hash && self_check {
        return Err("--empty-hash cannot be combined with --self-check".to_string());
    }
    if empty_hash && !seeds.is_empty() {
        return Err("--empty-hash cannot be combined with seeds".to_string());
    }
    if range.is_some() && (center.is_some() || radius.is_some()) {
        return Err("--range cannot be combined with --radius/--center/--chunks".to_string());
    }
    if !self_check && !empty_hash && seeds.is_empty() {
        return Err(
            "no seeds given (use positional seeds, --seeds LIST, or --seed I64; try --help)"
                .to_string(),
        );
    }

    // Resolve chunk bounds in i64 first so centre ± radius cannot
    // overflow i32 silently, then require the i32 range.
    let (x_min, x_max, z_min, z_max): (i64, i64, i64, i64) = if let Some((x0, z0, x1, z1)) = range {
        (x0.min(x1), x0.max(x1), z0.min(z1), z0.max(z1))
    } else {
        let (cx, cz) = center.unwrap_or((0, 0));
        let r: i64 = if center_via_chunks {
            0
        } else {
            i64::from(radius.unwrap_or(1))
        };
        (
            i64::from(cx) - r,
            i64::from(cx) + r,
            i64::from(cz) - r,
            i64::from(cz) + r,
        )
    };
    let fits_i32 = |v: i64| v >= i64::from(i32::MIN) && v <= i64::from(i32::MAX);
    if !fits_i32(x_min) || !fits_i32(x_max) || !fits_i32(z_min) || !fits_i32(z_max) {
        return Err(format!(
            "chunk bounds ({x_min},{z_min})..=({x_max},{z_max}) outside i32 chunk coordinates"
        ));
    }

    let per_seed = (x_max - x_min + 1)
        .checked_mul(z_max - z_min + 1)
        .filter(|n| *n > 0)
        .ok_or_else(|| "chunk selection size overflow".to_string())?;
    let total = per_seed
        .checked_mul(seeds.len().max(1) as i64)
        .ok_or_else(|| "chunk selection size overflow".to_string())?;
    if total < 0 || total as u64 > MAX_TOTAL_CHUNKS {
        return Err(format!(
            "chunk selection of {total} chunks exceeds MAX_TOTAL_CHUNKS={MAX_TOTAL_CHUNKS} (split the run)"
        ));
    }

    Ok(ParseOutcome::Run(Box::new(Cli {
        seeds,
        x_min: x_min as i32,
        x_max: x_max as i32,
        z_min: z_min as i32,
        z_max: z_max as i32,
        csv,
        self_check,
        empty_hash,
        large_biomes,
    })))
}

// ---------------------------------------------------------------------------
// Self-check
// ---------------------------------------------------------------------------

/// Run all self-checks, reporting each to `out` plus a final bare
/// `PASS`/`FAIL` line. Returns `true` iff every check passed.
/// Checks: (1) pinned empty-chunk hash, (2) position-independence of
/// the content hash, (3) same-generator determinism, (4) fresh
/// generator reproducibility, (5) negative-seed determinism,
/// (6) sensitivity to a block id change, a meta change, a biome byte
/// change, and a heightmap change (proving each field is hashed).
pub fn run_self_check(out: &mut dyn Write) -> bool {
    run_self_check_inner(out).0
}

/// [`run_self_check`] core that also returns the first write error, if
/// any. Checks keep running after a write error (the verdict is still
/// computed); only the first error is kept. Callers writing to stdout
/// route a non-`BrokenPipe` error through [`report_write_error`],
/// while the public wrapper above preserves the historical
/// error-discarding behaviour for stderr reports.
fn run_self_check_inner(out: &mut dyn Write) -> (bool, Option<io::Error>) {
    let mut all_pass = true;
    let mut write_error: Option<io::Error> = None;
    let mut report = |name: &str, ok: bool, detail: String| {
        if let Err(e) = writeln!(
            out,
            "self-check {name}: {} {detail}",
            if ok { "PASS" } else { "FAIL" }
        ) {
            if write_error.is_none() {
                write_error = Some(e);
            }
        }
        all_pass &= ok;
    };

    let empty = Chunk::new(ChunkPos::new(0, 0));
    let empty_hash = hash_chunk(&empty);
    report(
        "empty-chunk-pin",
        empty_hash == EMPTY_CHUNK_HASH,
        format!("actual=0x{empty_hash:016x} pinned=0x{EMPTY_CHUNK_HASH:016x}"),
    );

    let empty_elsewhere = Chunk::new(ChunkPos::new(5, -7));
    report(
        "empty-chunk-position-independent",
        hash_chunk(&empty_elsewhere) == empty_hash,
        format!("hash=0x{:016x}", hash_chunk(&empty_elsewhere)),
    );

    let gen42 = TerrainGenerator::new(42, false);
    let first = gen42.generate_chunk(ChunkPos::new(0, 0));
    let second = gen42.generate_chunk(ChunkPos::new(0, 0));
    report(
        "determinism-same-generator-seed42",
        hash_chunk(&first) == hash_chunk(&second),
        format!("hash=0x{:016x}", hash_chunk(&first)),
    );

    let fresh = TerrainGenerator::new(42, false).generate_chunk(ChunkPos::new(0, 0));
    report(
        "determinism-fresh-generator-seed42",
        hash_chunk(&fresh) == hash_chunk(&first),
        format!("hash=0x{:016x}", hash_chunk(&fresh)),
    );

    let neg = TerrainGenerator::new(-4_731_273_322_343_239_275, false);
    let neg_a = neg.generate_chunk(ChunkPos::new(-1, 2));
    let neg_b = neg.generate_chunk(ChunkPos::new(-1, 2));
    report(
        "determinism-negative-seed",
        hash_chunk(&neg_a) == hash_chunk(&neg_b),
        format!("hash=0x{:016x}", hash_chunk(&neg_a)),
    );

    // Sensitivity: each mutation of an empty chunk must change the hash.
    let mut by_id = Chunk::new(ChunkPos::new(0, 0));
    by_id
        .set(0, 0, 0, BlockState::new(BlockId::new(1), 0))
        .expect("in-range test coordinates");
    report(
        "sensitivity-block-id",
        hash_chunk(&by_id) != empty_hash,
        format!("hash=0x{:016x}", hash_chunk(&by_id)),
    );

    let mut by_meta = by_id.clone();
    by_meta
        .set(0, 0, 0, BlockState::new(BlockId::new(1), 1))
        .expect("in-range test coordinates");
    report(
        "sensitivity-block-meta",
        hash_chunk(&by_meta) != hash_chunk(&by_id),
        format!("hash=0x{:016x}", hash_chunk(&by_meta)),
    );

    let mut by_biome = Chunk::new(ChunkPos::new(0, 0));
    by_biome.set_biome(3, 4, BiomeId::from_raw_u8(129));
    report(
        "sensitivity-biome-byte",
        hash_chunk(&by_biome) != empty_hash,
        format!("hash=0x{:016x}", hash_chunk(&by_biome)),
    );

    let mut by_height = Chunk::new(ChunkPos::new(0, 0));
    by_height.heightmap[2 * 16 + 1] = 0x1234;
    report(
        "sensitivity-heightmap",
        hash_chunk(&by_height) != empty_hash,
        format!("hash=0x{:016x}", hash_chunk(&by_height)),
    );

    if let Err(e) = writeln!(out, "{}", if all_pass { "PASS" } else { "FAIL" }) {
        if write_error.is_none() {
            write_error = Some(e);
        }
    }
    (all_pass, write_error)
}

// ---------------------------------------------------------------------------
// Main driver
// ---------------------------------------------------------------------------

fn execute(cli: &Cli) -> u8 {
    if cli.empty_hash {
        let empty = Chunk::new(ChunkPos::new(0, 0));
        let mut stdout = io::stdout().lock();
        let result =
            writeln!(stdout, "0x{:016x}", hash_chunk(&empty)).and_then(|()| stdout.flush());
        return match result {
            Ok(()) => 0,
            Err(e) => report_write_error(e),
        };
    }

    let standalone_self_check = cli.self_check && cli.seeds.is_empty();
    if cli.self_check {
        if standalone_self_check {
            let mut stdout = io::stdout().lock();
            let (ok, write_error) = run_self_check_inner(&mut stdout);
            let write_error = write_error.or_else(|| stdout.flush().err());
            // Unlike --help/--empty-hash (no verdict to report, so EPIPE
            // is unconditionally exit 0 via report_write_error), a failed
            // check must exit 1 even if its report could not be written.
            // So: checks failed -> 1 (still surfacing a non-EPIPE write
            // error on stderr); checks passed + EPIPE -> 0; checks
            // passed + other write error -> 1 via report_write_error.
            if !ok {
                if let Some(e) = write_error {
                    let _ = report_write_error(e);
                }
                return 1;
            }
            return match write_error {
                Some(e) => report_write_error(e),
                None => 0,
            };
        }
        // Combined mode: stdout must stay machine-clean.
        let mut stderr = io::stderr().lock();
        let ok = run_self_check(&mut stderr);
        if !ok {
            eprintln!("self-check FAILED; aborting before hash output");
            return 1;
        }
    }

    // parse_args guarantees seeds are present unless standalone modes
    // above already returned; keep a defensive guard anyway.
    if cli.seeds.is_empty() {
        eprintln!("error: no seeds given (try --help)");
        return 2;
    }

    let run_start = Instant::now();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());

    let header_result = if cli.csv {
        writeln!(out, "seed,chunk_x,chunk_z,hash")
    } else {
        writeln!(
            out,
            "{:>21} {:>8} {:>8}  hash",
            "seed", "chunk_x", "chunk_z"
        )
    };
    if let Err(e) = header_result {
        return report_write_error(e);
    }

    let mut chunks_done: u64 = 0;
    for &seed in &cli.seeds {
        let new_start = Instant::now();
        let generator = TerrainGenerator::new(seed, cli.large_biomes);
        eprintln!(
            "generator seed={seed} large_biomes={} new_elapsed_ms={:.3}",
            cli.large_biomes,
            new_start.elapsed().as_secs_f64() * 1_000.0
        );

        for chunk_z in i64::from(cli.z_min)..=i64::from(cli.z_max) {
            for chunk_x in i64::from(cli.x_min)..=i64::from(cli.x_max) {
                let start = Instant::now();
                let chunk = generator.generate_chunk(ChunkPos::new(chunk_x as i32, chunk_z as i32));
                let hash = hash_chunk(&chunk);
                let elapsed_ms = start.elapsed().as_secs_f64() * 1_000.0;
                eprintln!(
                    "elapsed seed={seed} chunk_x={chunk_x} chunk_z={chunk_z} elapsed_ms={elapsed_ms:.3}"
                );

                let row_result = if cli.csv {
                    writeln!(out, "{seed},{chunk_x},{chunk_z},0x{hash:016x}")
                } else {
                    writeln!(out, "{seed:>21} {chunk_x:>8} {chunk_z:>8}  0x{hash:016x}")
                };
                if let Err(e) = row_result {
                    return report_write_error(e);
                }
                chunks_done += 1;
            }
        }
    }

    if let Err(e) = out.flush() {
        return report_write_error(e);
    }
    eprintln!(
        "done chunks={chunks_done} total_elapsed_ms={:.3}",
        run_start.elapsed().as_secs_f64() * 1_000.0
    );
    0
}

/// Broken pipe (e.g. `| head`) is a clean early termination, not a
/// failure; any other write error is reported and exits `1`.
fn report_write_error(e: io::Error) -> u8 {
    if e.kind() == io::ErrorKind::BrokenPipe {
        0
    } else {
        eprintln!("error: writing stdout: {e}");
        1
    }
}

fn main() -> std::process::ExitCode {
    let raw_args: Vec<std::ffi::OsString> = env::args_os().skip(1).collect();
    let mut args: Vec<String> = Vec::with_capacity(raw_args.len());
    for raw in &raw_args {
        match raw.to_str() {
            Some(s) => args.push(s.to_string()),
            None => {
                eprintln!("error: non-UTF-8 argument {raw:?}\n\n{USAGE}");
                return std::process::ExitCode::from(2);
            }
        }
    }

    match parse_args(&args) {
        ParseOutcome::Help => {
            let mut stdout = io::stdout().lock();
            let result = write!(stdout, "{USAGE}").and_then(|()| stdout.flush());
            match result {
                Ok(()) => std::process::ExitCode::SUCCESS,
                Err(e) => std::process::ExitCode::from(report_write_error(e)),
            }
        }
        ParseOutcome::Error(message) => {
            eprintln!("error: {message}\n\n{USAGE}");
            std::process::ExitCode::from(2)
        }
        ParseOutcome::Run(cli) => std::process::ExitCode::from(execute(&cli)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn run_cli(list: &[&str]) -> Cli {
        match parse_args(&args(list)) {
            ParseOutcome::Run(cli) => *cli,
            other => panic!("expected Run, got {other:?} for {list:?}"),
        }
    }

    // -- FNV-1a core: published test vectors pin the algorithm itself.

    #[test]
    fn fnv1a_empty_is_offset_basis() {
        assert_eq!(hash_bytes(FNV_OFFSET_BASIS, b""), 0xcbf2_9ce4_8422_2325);
    }

    #[test]
    fn fnv1a_published_vectors() {
        assert_eq!(hash_bytes(FNV_OFFSET_BASIS, b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(
            hash_bytes(FNV_OFFSET_BASIS, b"foobar"),
            0x8594_4171_f739_67e8
        );
    }

    // -- hash_chunk: pin, position-independence, field sensitivity.

    #[test]
    fn empty_chunk_hash_is_pinned() {
        let empty = Chunk::new(ChunkPos::new(0, 0));
        assert_eq!(hash_chunk(&empty), EMPTY_CHUNK_HASH);
        assert_eq!(EMPTY_CHUNK_HASH, 0xc00e_37e7_38ae_6104);
    }

    #[test]
    fn empty_chunk_hash_ignores_position() {
        // Content-only hash: same (empty) content, different ChunkPos.
        let a = Chunk::new(ChunkPos::new(0, 0));
        let b = Chunk::new(ChunkPos::new(5, -7));
        assert_eq!(hash_chunk(&a), hash_chunk(&b));
    }

    #[test]
    fn block_id_meta_and_position_affect_hash() {
        let base = Chunk::new(ChunkPos::new(0, 0));
        let base_hash = hash_chunk(&base);

        let mut by_id = base.clone();
        by_id
            .set(0, 0, 0, BlockState::new(BlockId::new(1), 0))
            .unwrap();
        assert_ne!(hash_chunk(&by_id), base_hash, "block id must be hashed");

        let mut by_meta = by_id.clone();
        by_meta
            .set(0, 0, 0, BlockState::new(BlockId::new(1), 15))
            .unwrap();
        assert_ne!(
            hash_chunk(&by_meta),
            hash_chunk(&by_id),
            "meta must be hashed"
        );

        let mut elsewhere = base.clone();
        elsewhere
            .set(1, 0, 0, BlockState::new(BlockId::new(1), 0))
            .unwrap();
        assert_ne!(
            hash_chunk(&elsewhere),
            hash_chunk(&by_id),
            "block position must matter (scan order is positional)"
        );
    }

    #[test]
    fn biome_and_heightmap_affect_hash() {
        let base = Chunk::new(ChunkPos::new(0, 0));
        let base_hash = hash_chunk(&base);

        let mut by_biome = base.clone();
        by_biome.set_biome(15, 15, BiomeId::from_raw_u8(129));
        assert_ne!(
            hash_chunk(&by_biome),
            base_hash,
            "biome byte must be hashed"
        );

        let mut by_height_lo = base.clone();
        by_height_lo.heightmap[0] = 1;
        assert_ne!(
            hash_chunk(&by_height_lo),
            base_hash,
            "heightmap lo byte must be hashed"
        );

        let mut by_height_hi = base.clone();
        by_height_hi.heightmap[0] = 256;
        assert_ne!(
            hash_chunk(&by_height_hi),
            base_hash,
            "heightmap hi byte must be hashed"
        );
        assert_ne!(
            hash_chunk(&by_height_hi),
            hash_chunk(&by_height_lo),
            "heightmap values 1 and 256 must not collide via byte folding"
        );
    }

    #[test]
    fn generated_chunk_deterministic_seed42() {
        let gen = TerrainGenerator::new(42, false);
        let a = gen.generate_chunk(ChunkPos::new(0, 0));
        let b = gen.generate_chunk(ChunkPos::new(0, 0));
        assert_eq!(hash_chunk(&a), hash_chunk(&b));
        assert_ne!(hash_chunk(&a), EMPTY_CHUNK_HASH);
    }

    // -- CLI parsing: forms, negatives, conflicts, defaults.

    #[test]
    fn parse_seeds_list_with_negatives() {
        let cli = run_cli(&["--seeds", "42,3364116392406593341,-4731273322343239275"]);
        assert_eq!(
            cli.seeds,
            vec![42, 3_364_116_392_406_593_341, -4_731_273_322_343_239_275]
        );
    }

    #[test]
    fn parse_positional_and_seed_alias_merge_in_order() {
        let cli = run_cli(&["7,-8", "--seed", "9", "--seeds=-10,11"]);
        assert_eq!(cli.seeds, vec![7, -8, 9, -10, 11]);
    }

    #[test]
    fn parse_defaults_radius1_centre_origin() {
        let cli = run_cli(&["42"]);
        assert_eq!((cli.x_min, cli.x_max, cli.z_min, cli.z_max), (-1, 1, -1, 1));
        assert!(!cli.csv && !cli.large_biomes && !cli.self_check && !cli.empty_hash);
    }

    #[test]
    fn parse_radius_centre_csv() {
        let cli = run_cli(&["--seeds", "42", "--radius", "0", "--csv"]);
        assert_eq!((cli.x_min, cli.x_max, cli.z_min, cli.z_max), (0, 0, 0, 0));
        assert!(cli.csv);

        let cli = run_cli(&["42", "--center", "-3,5", "--radius", "2"]);
        assert_eq!((cli.x_min, cli.x_max, cli.z_min, cli.z_max), (-5, -1, 3, 7));
    }

    #[test]
    fn parse_chunks_single_and_range() {
        let cli = run_cli(&["--chunks", "-2,4", "42"]);
        assert_eq!((cli.x_min, cli.x_max, cli.z_min, cli.z_max), (-2, -2, 4, 4));

        // Range corners are normalised per axis.
        let cli = run_cli(&["42", "--range", "3,4,-1,2"]);
        assert_eq!((cli.x_min, cli.x_max, cli.z_min, cli.z_max), (-1, 3, 2, 4));
    }

    #[test]
    fn parse_conflicts_and_errors() {
        let bad: &[&[&str]] = &[
            &["--chunks", "0,0", "--radius", "1", "42"],
            &["--range", "0,0,1,1", "--radius", "1", "42"],
            &["--radius", "1", "--radius", "2", "42"],
            &["--radius", "-1", "42"],
            &["--seeds", ""],
            &["--seeds", "42,,1"],
            &["--seeds", "notanumber"],
            &["--bogus", "42"],
            &["--csv=true", "42"],
            &["--seeds"],            // missing value
            &[],                     // no seeds, no standalone mode
            &["--empty-hash", "42"], // conflicts with seeds
            &["--self-check", "--empty-hash"],
        ];
        for list in bad {
            assert!(
                matches!(parse_args(&args(list)), ParseOutcome::Error(_)),
                "expected Error for {list:?}"
            );
        }
        assert!(matches!(parse_args(&args(&["--help"])), ParseOutcome::Help));
        assert!(matches!(parse_args(&args(&["-h"])), ParseOutcome::Help));
    }
}
