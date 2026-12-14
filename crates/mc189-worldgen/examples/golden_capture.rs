//! Golden-capture tool: candidate baselines in `mc189-testutil`
//! ChunkGolden v1 format (Wave-02 §I6; complements, never supersedes,
//! the frozen FNV-1a spec-v1 pin in `golden_hash.rs` /
//! `tests/golden_baselines.rs`).
//!
//! ## Candidate baselines, NOT vanilla goldens
//!
//! Every hash written here is a **candidate baseline**: the output of
//! the *current* candidate terrain generator
//! (`TerrainGenerator::new(seed, false)`, unverified against vanilla
//! Minecraft 1.8.9 — see `crates/mc189-worldgen/src/lib.rs` and
//! `terrain.rs` module docs) at capture time. The golden files are
//! labelled `generator default-candidate-wave02` for exactly this
//! reason. They are regression evidence only and must never be cited
//! as 1.8.9 behaviour.
//!
//! The frozen FNV dual pin (`examples/golden_hash.rs` spec v1 +
//! `tests/golden_baselines.rs`) is untouched by this tool. On any
//! conflict between the FNV pin and these SHA-256 files, the FNV pin
//! wins and the mismatch is reported, never silently re-pinned.
//! SHA-256 here is the `mc189-testutil` file-hashing layer
//! (`sha256_domain`); it does not replace or alter the FNV stream.
//!
//! ## Frozen SHA-256 definition (Wave-1 §I6 + Wave-2 single-part freeze)
//!
//! `sha256_domain(domain, parts)` is `mc189-testutil`'s
//! domain-separated digest:
//! `SHA256(u64LE(len(domain)) || domain || for each part:
//! u64LE(len(part)) || part)`.
//!
//! Source chunk for every hash: `TerrainGenerator::new(seed, false)`
//! `.generate_chunk(ChunkPos)` **as-is** (no lighting, population, or
//! other post-processing steps are applied by this tool).
//!
//! Byte streams (all integers little-endian where applicable):
//!
//! 1. Terrain stream `T` (131,072 bytes): for `y` in `0..256`, then
//!    `z` in `0..16`, then `x` in `0..16`: the block-state id byte,
//!    then the meta byte (`chunk.get(x, y, z)`; an absent section
//!    reads as air `(0, 0)`).
//! 2. Biome stream `B` (256 bytes): all 256 raw biome bytes in
//!    storage order `index = z*16 + x` (the `i8` values of
//!    `chunk.biomes` preserved bit-exactly as `u8`).
//! 3. Heightmap stream `H` (512 bytes): all 256 heightmap `u16`
//!    entries in storage order `z*16 + x`, each little-endian.
//! 4. Section stream `S_y` (8,192 bytes, per allocated section `y`):
//!    that section's 4,096 `(id, meta)` pairs in `y,z,x` order within
//!    the section (local `y` in `0..16`, then `z` in `0..16`, then
//!    `x` in `0..16`, via `Section::get_block`).
//!
//! Hashes and domains — **single-part streams** (`parts = &[bytes]`)
//! for every stream above; the one exception is the empty
//! features/structures pair, which uses **zero parts** (`parts = &[]`,
//! not one empty part):
//!
//! - `terrain_hash`    = `sha256_domain("mc189/chunk/terrain", &[T])`
//! - `chunk_hash`      = `sha256_domain("mc189/chunk/chunk", &[T])`
//!   (same stream `T` as `terrain_hash`, fenced by domain)
//! - `storage_hash`    = `sha256_domain("mc189/chunk/storage", &[T])`
//!   (same stream `T` again, fenced by domain; Anvil storage hashing
//!   is a later wave)
//! - `biome_hash`      = `sha256_domain("mc189/chunk/biome", &[B])`
//! - `heightmap_hash`  = `sha256_domain("mc189/chunk/heightmap", &[H])`
//! - `section_hash` (per allocated section `y`) =
//!   `sha256_domain("mc189/chunk/section", &[S_y])`; an absent section
//!   (`chunk.section(y).is_none()`) produces **no** section line.
//! - `features_hash`   = `sha256_domain("mc189/chunk/features", &[])`
//! - `structures_hash` = `sha256_domain("mc189/chunk/structures", &[])`
//!   (terrain generation emits neither today; never copy a terrain
//!   hash into these fields)
//! - `presence_mask`: bit `y` set iff `chunk.section(y).is_some()`.
//!
//! Empty-chunk pins (`Chunk::new(ChunkPos::new(0, 0))`: no sections,
//! all-air blocks, zero biomes, zero heightmap; the example tests pin
//! these exact values):
//!
//! - `terrain_hash`    `38c9a86a5723d8e7b13ec4dc5a2260319d736bfa0c982f5340a8c2470b8b1fce`
//! - `chunk_hash`      `09d853284272ab22030f0fceb329c523ab6bade9289c6203298eb1308ec44439`
//! - `storage_hash`    `0bf421c5a1a1baef6e2479420bd479d9311c2154fd452af41adca3267d80397d`
//! - `biome_hash`      `7618a13ccefc0f69d2fb9997e015394f838d33393fb22349732ad1c386d75a04`
//! - `heightmap_hash`  `68222ea82ee7d1785ffaca2659bce7d7b1b66e52d143d47a34147ce6ca292b5c`
//! - `features_hash`   `bfc4d6a8e529b62b35f1f91f213b687fba0dc7872f84adbbf2f1d30dcf0108fe`
//! - `structures_hash` `ff402bace238f938070ad033813d141c0eb3216cf350350cfb501cde4d6d1e49`
//! - `section_hash` of one allocated all-air section:
//!   `b387455825fa96b7b730a04f88470c389bfd931212c45e609d8918a7ae69fef4`
//!
//! ## Output files (ChunkGolden v1, via the canonical testutil writer)
//!
//! One file per selected seed: `<slug>_dim0.golden.txt` in the output
//! directory, `dim 0`, `generator default-candidate-wave02`. Chunk
//! order inside a file is deterministic `z,x` ascending. The default
//! capture set is the radius-1 cross at the origin — 5 chunks per
//! file, in `z,x` order: `(0,-1)`, `(-1,0)`, `(0,0)`, `(1,0)`,
//! `(0,1)`. `--radius 0` captures only the centre chunk `(0,0)`;
//! `--radius 1` is the cross (the Wave-02 capture scope). Each file
//! is re-parsed with `ChunkGolden::from_file` after writing and
//! compared against the in-memory value; a mismatch is an error.
//!
//! ## CLI
//!
//! ```text
//! golden_capture --seeds-file PATH [--user-only] [--out-dir DIR] [--radius 0|1]
//! golden_capture --seed I64[,I64...] [--seeds-file PATH] [--out-dir DIR] [--radius 0|1]
//! golden_capture --help
//! ```
//!
//! * Paths are relative to the current working directory. From the
//!   repository root the committed registry is
//!   `crates/mc189-worldgen/tests/golden/seeds.txt`; from the crate
//!   directory it is `tests/golden/seeds.txt`.
//! * Without `--seed`, seeds come from `--seeds-file` (parsed with
//!   `SeedRegistry::from_file`) in file order; `--user-only`
//!   restricts the selection to `kind=user` entries (the 3 user
//!   seeds). The committed baselines are exactly that `--user-only`
//!   set (3 files × 5 cross chunks).
//! * `--seed` (repeatable, comma-separated values allowed)
//!   **overrides** the seeds-file selection: exactly those `i64`
//!   values are captured, in the order given, duplicates removed
//!   keeping the first occurrence. The slug for a seed value is
//!   looked up in `--seeds-file` when that file is also given and
//!   contains the value; otherwise it is synthesized as `seed-<value>`.
//!   `--seed` cannot be combined with `--user-only`.
//! * `--out-dir` defaults to `tests/golden` and is created if absent.
//! * `--flag=value` inline forms are accepted for value flags.
//! * Exit codes: `0` success (incl. `--help`), `1` runtime failure
//!   (I/O, parse, or self-verify mismatch), `2` CLI usage error.
//!   Progress lines go to stderr; nothing is printed to stdout
//!   except `--help`.
//!
//! Examples:
//!
//! ```text
//! cargo run --offline -j 2 -p mc189-worldgen --example golden_capture -- \
//!     --seeds-file crates/mc189-worldgen/tests/golden/seeds.txt \
//!     --out-dir crates/mc189-worldgen/tests/golden --user-only --radius 1
//! cargo run --offline -j 2 -p mc189-worldgen --example golden_capture -- \
//!     --seeds-file crates/mc189-worldgen/tests/golden/seeds.txt \
//!     --out-dir /tmp/opencode/golden-all --radius 1
//! cargo test --offline -j 2 -p mc189-worldgen --example golden_capture
//! ```
//!
//! Note: plain `cargo test -p mc189-worldgen` compiles this example
//! but does not run its unit tests; the `--example golden_capture`
//! form above (or `--examples`) is required for those.

use std::env;
use std::io::{self, Write};
use std::path::PathBuf;

use mc189_core::ChunkPos;
use mc189_testutil::{sha256_domain, ChunkGolden, ChunkGoldenEntry, SectionGolden, SeedRegistry};
use mc189_worldgen::terrain::TerrainGenerator;

/// Golden `generator` header label (candidate, not vanilla).
pub const GENERATOR_LABEL: &str = "default-candidate-wave02";
/// Dimension captured by this tool (overworld only, Wave-02 scope).
pub const DIMENSION: i32 = 0;
/// Default output directory (relative to the current working directory).
pub const DEFAULT_OUT_DIR: &str = "tests/golden";

pub const DOMAIN_TERRAIN: &str = "mc189/chunk/terrain";
pub const DOMAIN_CHUNK: &str = "mc189/chunk/chunk";
pub const DOMAIN_STORAGE: &str = "mc189/chunk/storage";
pub const DOMAIN_BIOME: &str = "mc189/chunk/biome";
pub const DOMAIN_HEIGHTMAP: &str = "mc189/chunk/heightmap";
pub const DOMAIN_SECTION: &str = "mc189/chunk/section";
pub const DOMAIN_FEATURES: &str = "mc189/chunk/features";
pub const DOMAIN_STRUCTURES: &str = "mc189/chunk/structures";

/// Radius-1 cross at the origin, in deterministic `z,x` ascending
/// file order: `(0,-1)`, `(-1,0)`, `(0,0)`, `(1,0)`, `(0,1)`.
pub const CROSS_CHUNKS_ZX: [(i32, i32); 5] = [(0, -1), (-1, 0), (0, 0), (1, 0), (0, 1)];

/// Chunk positions for a supported `--radius` value (`0` = centre
/// only, `1` = radius-1 cross). Callers validate the radius first
/// (see [`parse_args`]); any other value yields the centre only as a
/// defensive default and is never produced by the CLI parser.
pub fn chunks_for_radius(radius: u32) -> Vec<(i32, i32)> {
    match radius {
        1 => CROSS_CHUNKS_ZX.to_vec(),
        _ => vec![(0, 0)],
    }
}

/// Build the full terrain stream `T` for `chunk` (module docs, item 1):
/// `y` 0..256, then `z` 0..16, then `x` 0..16; `(id, meta)` pairs;
/// absent section = air `(0, 0)`. Exactly 131,072 bytes.
fn terrain_stream(chunk: &mc189_world::Chunk) -> Vec<u8> {
    let mut stream = Vec::with_capacity(256 * 16 * 16 * 2);
    for y in 0..256u16 {
        for z in 0..16u8 {
            for x in 0..16u8 {
                let state = chunk.get(x, y, z);
                stream.push(state.id().get());
                stream.push(state.meta());
            }
        }
    }
    stream
}

/// Build one section stream `S_y` (module docs, item 4): the
/// section's 4,096 `(id, meta)` pairs in local `y,z,x` order.
/// Exactly 8,192 bytes.
fn section_stream(section: &mc189_world::Section) -> Vec<u8> {
    let mut stream = Vec::with_capacity(16 * 16 * 16 * 2);
    for ly in 0..16u8 {
        for lz in 0..16u8 {
            for lx in 0..16u8 {
                let state = section.get_block(lx, ly, lz);
                stream.push(state.id().get());
                stream.push(state.meta());
            }
        }
    }
    stream
}

/// Compute the ChunkGolden entry for one already-generated chunk,
/// under the frozen definition in the module docs.
pub fn entry_for_chunk(chunk: &mc189_world::Chunk) -> ChunkGoldenEntry {
    let stream_t = terrain_stream(chunk);
    let terrain_hash = sha256_domain(DOMAIN_TERRAIN, &[&stream_t]);
    let chunk_hash = sha256_domain(DOMAIN_CHUNK, &[&stream_t]);
    let storage_hash = sha256_domain(DOMAIN_STORAGE, &[&stream_t]);

    let mut biome_stream = [0u8; 256];
    for (i, &raw) in chunk.biomes.iter().enumerate() {
        biome_stream[i] = raw as u8;
    }
    let biome_hash = sha256_domain(DOMAIN_BIOME, &[&biome_stream]);

    let mut heightmap_stream = Vec::with_capacity(512);
    for &entry in &chunk.heightmap {
        heightmap_stream.extend_from_slice(&entry.to_le_bytes());
    }
    let heightmap_hash = sha256_domain(DOMAIN_HEIGHTMAP, &[&heightmap_stream]);

    let mut presence_mask: u16 = 0;
    let mut sections = Vec::new();
    for y in 0..16u8 {
        if let Some(section) = chunk.section(y) {
            presence_mask |= 1u16 << y;
            let stream_s = section_stream(section);
            let hash = sha256_domain(DOMAIN_SECTION, &[&stream_s]);
            sections.push(SectionGolden::new(y, hash));
        }
    }

    ChunkGoldenEntry {
        x: chunk.pos.x,
        z: chunk.pos.z,
        presence_mask,
        terrain_hash,
        chunk_hash,
        storage_hash,
        biome_hash,
        heightmap_hash,
        features_hash: sha256_domain(DOMAIN_FEATURES, &[]),
        structures_hash: sha256_domain(DOMAIN_STRUCTURES, &[]),
        sections,
    }
}

/// Generate `chunks` (in the given order) for `seed` with the
/// candidate generator and assemble the golden file value.
pub fn build_golden(seed: i64, chunks: &[(i32, i32)]) -> ChunkGolden {
    let generator = TerrainGenerator::new(seed, false);
    let entries = chunks
        .iter()
        .map(|&(x, z)| {
            let chunk = generator.generate_chunk(ChunkPos::new(x, z));
            entry_for_chunk(&chunk)
        })
        .collect();
    ChunkGolden {
        seed,
        dim: DIMENSION,
        generator: GENERATOR_LABEL.to_string(),
        chunks: entries,
    }
}

/// One selected seed: registry slug (or synthesized slug) + value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedSeed {
    pub slug: String,
    pub value: i64,
}

/// Resolve the capture selection (module docs, CLI section):
/// non-empty `seed_overrides` win over the registry selection;
/// otherwise `user_only` filters the registry to `kind=user`.
/// Override duplicates are removed keeping the first occurrence.
pub fn select_seeds(
    registry: &SeedRegistry,
    user_only: bool,
    seed_overrides: &[i64],
) -> Vec<SelectedSeed> {
    if !seed_overrides.is_empty() {
        let mut out: Vec<SelectedSeed> = Vec::new();
        for &value in seed_overrides {
            if out.iter().any(|s| s.value == value) {
                continue;
            }
            let slug = match registry.seeds.iter().find(|s| s.value == value) {
                Some(entry) => entry.slug.clone(),
                None => format!("seed-{value}"),
            };
            out.push(SelectedSeed { slug, value });
        }
        return out;
    }
    registry
        .seeds
        .iter()
        .filter(|entry| !user_only || entry.is_user())
        .map(|entry| SelectedSeed {
            slug: entry.slug.clone(),
            value: entry.value,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// CLI parsing (hand-rolled; no extra dependencies, works offline).
// ---------------------------------------------------------------------------

pub const USAGE: &str = "\
golden_capture — candidate-baseline golden capture for mc189-worldgen (Wave-02 §I6)

NOTE: baselines are CANDIDATE output of the current (unverified vs
vanilla) generator, NOT vanilla goldens; generator label is
`default-candidate-wave02`. This tool COMPLEMENTS the frozen FNV
spec-v1 pin (examples/golden_hash.rs); on conflict the FNV pin wins.
See the module docs in examples/golden_capture.rs for the frozen
SHA-256 stream/domain definition.

USAGE:
  golden_capture --seeds-file PATH [--user-only] [--out-dir DIR] [--radius 0|1]
  golden_capture --seed I64[,I64...] [--seeds-file PATH] [--out-dir DIR] [--radius 0|1]
  golden_capture --help

ARGS:
  --seeds-file PATH     Seed registry (SeedRegistry format, 11 entries
                        in tests/golden/seeds.txt). Seeds are taken in
                        file order unless --seed overrides.
  --user-only           Restrict registry selection to kind=user
                        (3 seeds). Cannot combine with --seed.
  --seed I64            Capture exactly this seed (repeatable;
                        comma-separated lists allowed). Overrides the
                        seeds-file selection. Slug is looked up in
                        --seeds-file when given, else `seed-<value>`.
  --out-dir DIR         Output directory (default tests/golden;
                        created if absent). One `<slug>_dim0.golden.txt`
                        file per seed.
  --radius 0|1          0 = centre chunk (0,0) only; 1 = radius-1
                        cross (5 chunks, default). Other values error.
  --help / -h           Show this usage.

Paths are relative to the current working directory (from the repo
root: crates/mc189-worldgen/tests/golden/seeds.txt).

EXIT CODES: 0 ok/help, 1 runtime failure, 2 usage error.
";

/// Fully-resolved CLI after defaults and conflict checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cli {
    pub seeds_file: Option<PathBuf>,
    pub user_only: bool,
    pub seed_overrides: Vec<i64>,
    pub out_dir: PathBuf,
    pub radius: u32,
}

/// Outcome of [`parse_args`]: a runnable CLI, a `--help` request, or a
/// usage error message (printed with [`USAGE`] by the caller).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseOutcome {
    Run(Box<Cli>),
    Help,
    Error(String),
}

fn parse_seed_values(text: &str, what: &str, out: &mut Vec<i64>) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err(format!("{what}: empty seed value"));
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

/// Parse `args` (excluding argv[0]). Pure and total: every malformed
/// input is `ParseOutcome::Error`, never a panic.
pub fn parse_args(args: &[String]) -> ParseOutcome {
    match parse_args_inner(args) {
        Ok(outcome) => outcome,
        Err(message) => ParseOutcome::Error(message),
    }
}

fn parse_args_inner(args: &[String]) -> Result<ParseOutcome, String> {
    let mut seeds_file: Option<PathBuf> = None;
    let mut user_only = false;
    let mut seed_overrides: Vec<i64> = Vec::new();
    let mut out_dir: Option<PathBuf> = None;
    let mut radius: Option<u32> = None;

    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];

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
        // consumed unconditionally so negative seed values survive).
        macro_rules! take_value {
            () => {{
                if let Some(v) = &inline_value {
                    i += 1;
                    v.clone()
                } else if i + 1 < args.len() {
                    let v = args[i + 1].clone();
                    i += 2;
                    v
                } else {
                    return Err(format!("{flag}: missing value"));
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
            "--seeds-file" => {
                if seeds_file.is_some() {
                    return Err("--seeds-file: given more than once".to_string());
                }
                let value = take_value!();
                if value.trim().is_empty() {
                    return Err("--seeds-file: empty path".to_string());
                }
                seeds_file = Some(PathBuf::from(value));
            }
            "--out-dir" => {
                if out_dir.is_some() {
                    return Err("--out-dir: given more than once".to_string());
                }
                let value = take_value!();
                if value.trim().is_empty() {
                    return Err("--out-dir: empty path".to_string());
                }
                out_dir = Some(PathBuf::from(value));
            }
            "--seed" => {
                let value = take_value!();
                parse_seed_values(&value, "--seed", &mut seed_overrides)?;
            }
            "--user-only" => {
                take_no_value!();
                user_only = true;
            }
            "--radius" => {
                if radius.is_some() {
                    return Err("--radius: given more than once".to_string());
                }
                let value = take_value!();
                let parsed: i64 = value
                    .trim()
                    .parse()
                    .map_err(|_| format!("--radius: invalid integer {value:?}"))?;
                if parsed != 0 && parsed != 1 {
                    return Err("--radius: only 0 (centre chunk) and 1 (radius-1 cross, \
                         5 chunks) are supported by this capture tool"
                        .to_string());
                }
                radius = Some(parsed as u32);
            }
            _ if flag.starts_with('-') && flag.len() > 1 => {
                return Err(format!("unknown flag {flag:?} (try --help)"));
            }
            _ => {
                return Err(format!(
                    "unexpected positional argument {arg:?} \
                     (use --seeds-file PATH or --seed I64; try --help)"
                ));
            }
        }
    }

    if user_only && !seed_overrides.is_empty() {
        return Err(
            "--seed overrides the seeds-file selection and cannot be combined \
             with --user-only"
                .to_string(),
        );
    }
    if seeds_file.is_none() && seed_overrides.is_empty() {
        return Err(
            "no seeds given (use --seeds-file PATH, optionally with --user-only, \
             or --seed I64; try --help)"
                .to_string(),
        );
    }

    Ok(ParseOutcome::Run(Box::new(Cli {
        seeds_file,
        user_only,
        seed_overrides,
        out_dir: out_dir.unwrap_or_else(|| PathBuf::from(DEFAULT_OUT_DIR)),
        radius: radius.unwrap_or(1),
    })))
}

// ---------------------------------------------------------------------------
// Capture driver
// ---------------------------------------------------------------------------

/// Run a capture: load the registry (if any), resolve the selection,
/// generate and write one golden file per seed, and self-verify each
/// written file by re-parsing it and comparing against the in-memory
/// value. Returns the written paths in selection order.
pub fn run(cli: &Cli) -> Result<Vec<PathBuf>, String> {
    let registry = match &cli.seeds_file {
        Some(path) => SeedRegistry::from_file(path)
            .map_err(|e| format!("reading seeds file {}: {e}", path.display()))?,
        None => SeedRegistry::default(),
    };
    let selected = select_seeds(&registry, cli.user_only, &cli.seed_overrides);
    if selected.is_empty() {
        return Err(
            "no seeds selected (empty registry, or --user-only matched no \
             kind=user entries)"
                .to_string(),
        );
    }

    std::fs::create_dir_all(&cli.out_dir)
        .map_err(|e| format!("creating out-dir {}: {e}", cli.out_dir.display()))?;

    let chunks = chunks_for_radius(cli.radius);
    let mut written = Vec::with_capacity(selected.len());
    for seed in &selected {
        let golden = build_golden(seed.value, &chunks);
        let path = cli.out_dir.join(format!("{}_dim0.golden.txt", seed.slug));
        golden
            .write_file(&path)
            .map_err(|e| format!("writing {}: {e}", path.display()))?;
        let reparsed = ChunkGolden::from_file(&path)
            .map_err(|e| format!("re-parsing {}: {e}", path.display()))?;
        if reparsed != golden {
            return Err(format!(
                "self-verify mismatch for {}: re-parsed golden differs \
                 from the value just written",
                path.display()
            ));
        }
        eprintln!(
            "wrote {} seed={} chunks={}",
            path.display(),
            seed.value,
            golden.chunks.len()
        );
        written.push(path);
    }
    Ok(written)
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
            print!("{USAGE}");
            let _ = io::stdout().flush();
            std::process::ExitCode::SUCCESS
        }
        ParseOutcome::Error(message) => {
            eprintln!("error: {message}\n\n{USAGE}");
            std::process::ExitCode::from(2)
        }
        ParseOutcome::Run(cli) => match run(&cli) {
            Ok(_) => std::process::ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("error: {e}");
                std::process::ExitCode::from(1)
            }
        },
    }
}

/// Path to the committed seed registry (used by the unit tests; the
/// CLI itself takes all paths from its arguments).
#[cfg(test)]
fn committed_seeds_file() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/seeds.txt")
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc189_core::ChunkPos;
    use mc189_testutil::{to_hex, TempDirGuard};

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn run_cli(list: &[&str]) -> Cli {
        match parse_args(&args(list)) {
            ParseOutcome::Run(cli) => *cli,
            other => panic!("expected Run, got {other:?} for {list:?}"),
        }
    }

    // -- Empty-chunk SHA pins (all seven hashes + empty section). -----
    // Expected values were computed independently from the module-doc
    // definition (Python hashlib reimplementation of sha256_domain
    // framing); this test pins the Rust stream builders against them.

    #[test]
    fn empty_chunk_sha_pins_all_seven_hashes() {
        let empty = mc189_world::Chunk::new(ChunkPos::new(0, 0));
        let entry = entry_for_chunk(&empty);
        assert_eq!(entry.x, 0);
        assert_eq!(entry.z, 0);
        assert_eq!(entry.presence_mask, 0);
        assert!(entry.sections.is_empty());
        assert_eq!(
            to_hex(&entry.terrain_hash),
            "38c9a86a5723d8e7b13ec4dc5a2260319d736bfa0c982f5340a8c2470b8b1fce"
        );
        assert_eq!(
            to_hex(&entry.chunk_hash),
            "09d853284272ab22030f0fceb329c523ab6bade9289c6203298eb1308ec44439"
        );
        assert_eq!(
            to_hex(&entry.storage_hash),
            "0bf421c5a1a1baef6e2479420bd479d9311c2154fd452af41adca3267d80397d"
        );
        assert_eq!(
            to_hex(&entry.biome_hash),
            "7618a13ccefc0f69d2fb9997e015394f838d33393fb22349732ad1c386d75a04"
        );
        assert_eq!(
            to_hex(&entry.heightmap_hash),
            "68222ea82ee7d1785ffaca2659bce7d7b1b66e52d143d47a34147ce6ca292b5c"
        );
        assert_eq!(
            to_hex(&entry.features_hash),
            "bfc4d6a8e529b62b35f1f91f213b687fba0dc7872f84adbbf2f1d30dcf0108fe"
        );
        assert_eq!(
            to_hex(&entry.structures_hash),
            "ff402bace238f938070ad033813d141c0eb3216cf350350cfb501cde4d6d1e49"
        );
        // The seven hashes are pairwise distinct on the empty chunk
        // (domain fencing actually fences; no field copies another).
        let hashes = [
            entry.terrain_hash,
            entry.chunk_hash,
            entry.storage_hash,
            entry.biome_hash,
            entry.heightmap_hash,
            entry.features_hash,
            entry.structures_hash,
        ];
        for (i, a) in hashes.iter().enumerate() {
            for b in &hashes[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }

    #[test]
    fn allocated_empty_section_hash_pin_and_presence() {
        let mut chunk = mc189_world::Chunk::new(ChunkPos::new(3, -2));
        chunk.ensure_section(5);
        let entry = entry_for_chunk(&chunk);
        assert_eq!(entry.presence_mask, 1u16 << 5);
        assert_eq!(entry.sections.len(), 1);
        assert_eq!(entry.sections[0].y, 5);
        assert_eq!(
            to_hex(&entry.sections[0].hash),
            "b387455825fa96b7b730a04f88470c389bfd931212c45e609d8918a7ae69fef4"
        );
        assert!(entry.section_present(5));
        assert!(!entry.section_present(4));
    }

    // -- One generated chunk recomputed from the header spec. --------
    // This helper is written directly from the module-doc definition
    // with literal domain strings (it does not call entry_for_chunk,
    // terrain_stream, or section_stream), so agreement is a genuine
    // recomputation cross-check for a reviewer (R3) to repeat.

    fn recompute_entry_from_header_spec(chunk: &mc189_world::Chunk) -> ChunkGoldenEntry {
        // Stream T: y 0..256, z 0..16, x 0..16 of (id, meta).
        let mut stream_t: Vec<u8> = Vec::new();
        for y in 0..256u16 {
            for z in 0..16u8 {
                for x in 0..16u8 {
                    let state = chunk.get(x, y, z);
                    stream_t.push(state.id().get());
                    stream_t.push(state.meta());
                }
            }
        }
        assert_eq!(stream_t.len(), 131_072);

        // Stream B: 256 raw biome bytes, storage order z*16+x
        // (which is chunk.biomes array order).
        let stream_b: Vec<u8> = chunk.biomes.iter().map(|&b| b as u8).collect();
        assert_eq!(stream_b.len(), 256);

        // Stream H: 256 u16 LE, storage order.
        let mut stream_h: Vec<u8> = Vec::new();
        for &h in &chunk.heightmap {
            stream_h.extend_from_slice(&h.to_le_bytes());
        }
        assert_eq!(stream_h.len(), 512);

        let mut presence_mask: u16 = 0;
        let mut sections = Vec::new();
        for y in 0..16u8 {
            if let Some(section) = chunk.section(y) {
                presence_mask |= 1u16 << y;
                let mut stream_s: Vec<u8> = Vec::new();
                for ly in 0..16u8 {
                    for lz in 0..16u8 {
                        for lx in 0..16u8 {
                            let state = section.get_block(lx, ly, lz);
                            stream_s.push(state.id().get());
                            stream_s.push(state.meta());
                        }
                    }
                }
                assert_eq!(stream_s.len(), 8_192);
                sections.push(SectionGolden::new(
                    y,
                    sha256_domain("mc189/chunk/section", &[&stream_s]),
                ));
            }
        }

        ChunkGoldenEntry {
            x: chunk.pos.x,
            z: chunk.pos.z,
            presence_mask,
            terrain_hash: sha256_domain("mc189/chunk/terrain", &[&stream_t]),
            chunk_hash: sha256_domain("mc189/chunk/chunk", &[&stream_t]),
            storage_hash: sha256_domain("mc189/chunk/storage", &[&stream_t]),
            biome_hash: sha256_domain("mc189/chunk/biome", &[&stream_b]),
            heightmap_hash: sha256_domain("mc189/chunk/heightmap", &[&stream_h]),
            features_hash: sha256_domain("mc189/chunk/features", &[]),
            structures_hash: sha256_domain("mc189/chunk/structures", &[]),
            sections,
        }
    }

    #[test]
    fn generated_chunk_recomputed_from_header_spec() {
        let generator = TerrainGenerator::new(42, false);
        for pos in [ChunkPos::new(0, 0), ChunkPos::new(-1, 2)] {
            let chunk = generator.generate_chunk(pos);
            assert_eq!(
                entry_for_chunk(&chunk),
                recompute_entry_from_header_spec(&chunk),
                "chunk at {pos:?} must match the header-spec recomputation"
            );
        }
    }

    #[test]
    fn generated_entry_presence_mask_matches_sections() {
        let chunk = TerrainGenerator::new(42, false).generate_chunk(ChunkPos::new(0, 0));
        let entry = entry_for_chunk(&chunk);
        assert_ne!(entry.presence_mask, 0, "generated chunk has sections");
        assert_eq!(
            entry.sections.len(),
            entry.presence_mask.count_ones() as usize
        );
        for y in 0..16u8 {
            let allocated = chunk.section(y).is_some();
            assert_eq!(entry.section_present(y), allocated, "y={y}");
            assert_eq!(
                entry.sections.iter().any(|s| s.y == y),
                allocated,
                "section line presence for y={y}"
            );
        }
        // Section lines are in ascending y order.
        let ys: Vec<u8> = entry.sections.iter().map(|s| s.y).collect();
        let mut sorted = ys.clone();
        sorted.sort_unstable();
        assert_eq!(ys, sorted);
    }

    // -- Seed registry + selection. -----------------------------------

    #[test]
    fn committed_seeds_file_is_the_11_entry_registry() {
        let registry = SeedRegistry::from_file(committed_seeds_file()).unwrap();
        let expected: [(&str, i64, &str); 11] = [
            ("new-world", -4731273322343239275, "user"),
            ("fps-test-cr", 3364116392406593341, "user"),
            ("fps-test-world", -3369461037977538742, "user"),
            ("zero", 0, "synthetic"),
            ("neg-one", -1, "synthetic"),
            ("one", 1, "synthetic"),
            ("i64-min", i64::MIN, "synthetic"),
            ("i64-max", i64::MAX, "synthetic"),
            ("pow53-plus-1", 9007199254740993, "synthetic"),
            ("pow48-minus-1", 281474976710655, "edge"),
            ("neg-pow48", -281474976710656, "edge"),
        ];
        assert_eq!(registry.len(), 11);
        for (got, &(slug, value, kind)) in registry.seeds.iter().zip(&expected) {
            assert_eq!(got.slug, slug);
            assert_eq!(got.value, value);
            assert_eq!(got.kind, kind);
        }
        // --user-only selection is exactly the first three, in order.
        let selected = select_seeds(&registry, true, &[]);
        assert_eq!(
            selected,
            vec![
                SelectedSeed {
                    slug: "new-world".to_string(),
                    value: -4731273322343239275,
                },
                SelectedSeed {
                    slug: "fps-test-cr".to_string(),
                    value: 3364116392406593341,
                },
                SelectedSeed {
                    slug: "fps-test-world".to_string(),
                    value: -3369461037977538742,
                },
            ]
        );
        // Full (non-user-only) selection preserves file order, 11 seeds.
        let all = select_seeds(&registry, false, &[]);
        assert_eq!(all.len(), 11);
        assert_eq!(all[0].slug, "new-world");
        assert_eq!(all[10].slug, "neg-pow48");
        // --seed override resolves slugs through the registry when present.
        let overridden = select_seeds(&registry, false, &[3364116392406593341, 42, 42]);
        assert_eq!(
            overridden,
            vec![
                SelectedSeed {
                    slug: "fps-test-cr".to_string(),
                    value: 3364116392406593341,
                },
                SelectedSeed {
                    slug: "seed-42".to_string(),
                    value: 42,
                },
            ]
        );
    }

    // -- Capture file set: --user-only == 3 seeds x 5 cross chunks. ---

    #[test]
    fn user_only_capture_writes_three_files_of_five_cross_chunks() {
        let dir = TempDirGuard::new().unwrap();
        let cli = Cli {
            seeds_file: Some(committed_seeds_file()),
            user_only: true,
            seed_overrides: Vec::new(),
            out_dir: dir.path().to_path_buf(),
            radius: 1,
        };
        let written = run(&cli).unwrap();
        assert_eq!(written.len(), 3);

        let mut names: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(
            names,
            vec![
                "fps-test-cr_dim0.golden.txt".to_string(),
                "fps-test-world_dim0.golden.txt".to_string(),
                "new-world_dim0.golden.txt".to_string(),
            ]
        );

        let expected: [(&str, i64); 3] = [
            ("new-world", -4731273322343239275),
            ("fps-test-cr", 3364116392406593341),
            ("fps-test-world", -3369461037977538742),
        ];
        for (slug, value) in expected {
            let path = dir.path().join(format!("{slug}_dim0.golden.txt"));
            let golden = ChunkGolden::from_file(&path).unwrap();
            assert_eq!(golden.seed, value, "{slug}");
            assert_eq!(golden.dim, 0, "{slug}");
            assert_eq!(golden.generator, GENERATOR_LABEL, "{slug}");
            let coords: Vec<(i32, i32)> = golden.chunks.iter().map(|c| (c.x, c.z)).collect();
            assert_eq!(coords, CROSS_CHUNKS_ZX.to_vec(), "{slug}");
            for entry in &golden.chunks {
                for y in 0..16u8 {
                    assert_eq!(
                        entry.section_present(y),
                        entry.sections.iter().any(|s| s.y == y),
                        "{slug} chunk ({},{}) presence vs section lines y={y}",
                        entry.x,
                        entry.z
                    );
                }
            }
        }
    }

    #[test]
    fn seed_override_capture_writes_synthesized_slug_file() {
        let dir = TempDirGuard::new().unwrap();
        let cli = Cli {
            seeds_file: None,
            user_only: false,
            seed_overrides: vec![42],
            out_dir: dir.path().to_path_buf(),
            radius: 0,
        };
        let written = run(&cli).unwrap();
        assert_eq!(written.len(), 1);
        assert_eq!(
            written[0].file_name().unwrap().to_string_lossy(),
            "seed-42_dim0.golden.txt"
        );
        let golden = ChunkGolden::from_file(&written[0]).unwrap();
        assert_eq!(golden.seed, 42);
        assert_eq!(golden.chunks.len(), 1);
        assert_eq!((golden.chunks[0].x, golden.chunks[0].z), (0, 0));
    }

    #[test]
    fn build_golden_is_deterministic() {
        let chunks = chunks_for_radius(1);
        let a = build_golden(3364116392406593341, &chunks);
        let b = build_golden(3364116392406593341, &chunks);
        assert_eq!(a, b);
        assert_eq!(a.to_string(), b.to_string());
    }

    // -- CLI parsing. --------------------------------------------------

    #[test]
    fn parse_defaults_and_forms() {
        let cli = run_cli(&["--seeds-file", "tests/golden/seeds.txt"]);
        assert_eq!(cli.radius, 1);
        assert!(!cli.user_only);
        assert_eq!(cli.out_dir, PathBuf::from(DEFAULT_OUT_DIR));

        let cli = run_cli(&[
            "--seeds-file=tests/golden/seeds.txt",
            "--user-only",
            "--out-dir",
            "out",
            "--radius",
            "0",
        ]);
        assert!(cli.user_only);
        assert_eq!(cli.out_dir, PathBuf::from("out"));
        assert_eq!(cli.radius, 0);

        let cli = run_cli(&["--seed", "-4731273322343239275,42", "--seed=7"]);
        assert_eq!(cli.seed_overrides, vec![-4731273322343239275, 42, 7]);
        assert_eq!(chunks_for_radius(cli.radius), CROSS_CHUNKS_ZX.to_vec());
        assert_eq!(chunks_for_radius(0), vec![(0, 0)]);
    }

    #[test]
    fn parse_conflicts_and_errors() {
        let bad: &[&[&str]] = &[
            &[],                                                  // no seeds at all
            &["--user-only"],                                     // no seeds source
            &["--seeds-file"],                                    // missing value
            &["--seeds-file", ""],                                // empty path
            &["--seed", "1", "--user-only"],                      // override vs user-only
            &["--seed", "notanumber"],                            // bad i64
            &["--seed", "1,,2"],                                  // empty list element
            &["--radius", "2", "--seed", "1"],                    // unsupported radius
            &["--radius", "-1", "--seed", "1"],                   // negative radius
            &["--radius", "x", "--seed", "1"],                    // non-integer radius
            &["--bogus", "--seed", "1"],                          // unknown flag
            &["--user-only=true", "--seed", "1"],                 // value on boolean flag
            &["--seed", "1", "--seed", "2", "--seed"],            // trailing missing value
            &["42"],                                              // positional not accepted
            &["--seeds-file", "a", "--seeds-file", "b"],          // duplicate
            &["--out-dir", "a", "--out-dir", "b", "--seed", "1"], // duplicate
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
