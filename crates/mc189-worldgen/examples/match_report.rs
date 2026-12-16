//! Chunk comparison report: candidate generation versus stored chunks.
//!
//! This example generates chunks with the candidate terrain generator
//! and, when reference region files are supplied, compares three
//! stage-masked quantities per chunk against the stored chunks:
//!
//! * biome bytes (256 per chunk, storage order `z*16 + x`),
//! * the stored heightmap (mean signed delta `ours - stored`, mean
//!   absolute delta, exact-entry count, min/max delta),
//! * the floor top per column (highest non-water solid block; mean
//!   signed/absolute delta, exact count, and per-chunk floor mean
//!   and standard deviation on both sides) — the stored heightmap
//!   counts the water surface in ocean columns, so the floor top is
//!   the quantity that measures terrain shape underwater,
//! * water and ice cell counts (block ids 8/9 and 79).
//!
//! Reference chunks are read with the `mc189-anvil` region reader from
//! copies of region files; this tool never writes to a save directory.
//! Reference chunks may be populated or edited after generation, so
//! block-for-block equality is not expected: biomes and heightmaps are
//! the generation-stage quantities compared here, and a stored
//! heightmap can also differ from the stored blocks where later
//! stages placed blocks above the terrain surface. The report prints
//! the stored heightmap of the reference chunk against its own
//! highest non-water solid block so the stored convention can be
//! checked directly.
//!
//! Only one reference seed is supported per run, because region files
//! carry no seed of their own: `--orig-seed` names the seed the
//! supplied `--region` files belong to. Chunks for other seeds are
//! reported with `orig_present=false` and no reference metrics.
//!
//! ## CLI
//!
//! ```text
//! match_report [--seeds LIST] [--orig-seed I64] [--region PATH]...
//!              [--radius N] [--center X,Z] [--csv] [--help]
//! ```
//!
//! * `--seeds LIST` — comma-separated world seeds (default:
//!   `3364116392406593341,42`).
//! * `--orig-seed I64` — seed the `--region` files belong to (default:
//!   `3364116392406593341`).
//! * `--region PATH` — a `.mca` copy to read reference chunks from;
//!   repeatable. With no `--region`, only candidate metrics print.
//! * `--radius N` — square chunk sample from `-N..=N` around the
//!   centre on both axes (default `1`, maximum `16`).
//! * `--center X,Z` — centre chunk (default `0,0`).
//! * `--csv` — machine-readable rows instead of the aligned table.
//!
//! Exit codes: `0` success, `1` runtime failure (unreadable region
//! file), `2` usage error. Progress and summary lines go to stderr in
//! CSV mode; in table mode the summary follows the table on stdout.
//!
//! Tooling note: generation reuses
//! `TerrainGenerator::new(seed, false)` exactly as the hash harness
//! in `examples/golden_hash.rs` does, so a chunk measured here is the
//! same chunk hashed there.

use std::collections::BTreeMap;
use std::env;
use std::io::{self, Write};
use std::path::PathBuf;

use mc189_core::ChunkPos;
use mc189_world::Chunk;
use mc189_worldgen::terrain::TerrainGenerator;

/// World seed of the reference save this tool was built for.
pub const DEFAULT_ORIG_SEED: i64 = 3364116392406593341;
/// Seeds measured when `--seeds` is not given.
pub const DEFAULT_SEEDS: [i64; 2] = [DEFAULT_ORIG_SEED, 42];
/// Maximum accepted `--radius` (guardrail, not a format limit).
pub const MAX_RADIUS: i32 = 16;

/// Block ids counted as water (flowing and still).
const WATER_IDS: [u8; 2] = [8, 9];
/// Block id counted as ice.
const ICE_ID: u8 = 79;

/// Per-chunk comparison metrics between a candidate chunk and a
/// reference chunk (or candidate-only metrics when no reference is
/// present).
#[derive(Debug, Clone, PartialEq)]
pub struct ChunkMetrics {
    pub seed: i64,
    pub chunk_x: i32,
    pub chunk_z: i32,
    /// Whether a reference chunk was present for this position.
    pub orig_present: bool,
    /// Biome bytes equal to the reference (out of 256; 0 if absent).
    pub biome_match: usize,
    /// Mean `(ours - stored)` heightmap delta over 256 columns.
    pub height_mean_delta: Option<f64>,
    /// Mean absolute heightmap delta over 256 columns.
    pub height_mean_abs_delta: Option<f64>,
    /// Heightmap entries exactly equal (out of 256).
    pub height_exact: Option<usize>,
    /// Smallest and largest signed heightmap delta.
    pub height_min_delta: Option<i32>,
    pub height_max_delta: Option<i32>,
    /// Stored heightmap mean of the candidate chunk.
    pub ours_height_mean: f64,
    /// Stored heightmap mean of the reference chunk.
    pub orig_height_mean: Option<f64>,
    /// Mean `(ours - reference)` floor-top delta over 256 columns,
    /// where the floor top excludes water (see module docs).
    pub floor_mean_delta: Option<f64>,
    /// Mean absolute floor-top delta over 256 columns.
    pub floor_mean_abs_delta: Option<f64>,
    /// Floor-top entries exactly equal (out of 256).
    pub floor_exact: Option<usize>,
    /// Floor-top mean and population standard deviation of the
    /// candidate and reference chunks.
    pub ours_floor_mean: f64,
    pub ours_floor_std: f64,
    pub orig_floor_mean: Option<f64>,
    pub orig_floor_std: Option<f64>,
    /// Mean `(stored heightmap - highest non-water solid y)`
    /// over the reference chunk columns. A value near `1` means the
    /// stored heightmap is `top solid + 1`; near `0` means it is the
    /// top solid y itself. Later-stage blocks above the surface push
    /// this above the generation convention, never below the
    /// generation-stage value for the same column.
    pub orig_heightmap_minus_top_solid: Option<f64>,
    /// Water cells (ids 8 and 9) in each chunk.
    pub water_ours: usize,
    pub water_orig: Option<usize>,
    /// Ice cells (id 79) in each chunk.
    pub ice_ours: usize,
    pub ice_orig: Option<usize>,
}

/// Highest non-water solid block in one column, if any block other
/// than air, flowing water, or still water is present.
fn top_solid(chunk: &Chunk, x: u8, z: u8) -> Option<i32> {
    (0..256u16).rev().find_map(|y| {
        let id = chunk.get(x, y, z).id().get();
        if id != 0 && !WATER_IDS.contains(&id) {
            Some(y as i32)
        } else {
            None
        }
    })
}

/// Floor tops (highest non-water solid y per column) plus their
/// mean and population standard deviation. Columns with no
/// non-water block contribute `-1` to the mean/std inputs so all
/// 256 columns are always counted (generation always places
/// bedrock, so generated chunks never hit that case).
fn floor_stats(chunk: &Chunk) -> ([i32; 256], f64, f64) {
    let mut tops = [0i32; 256];
    let mut sum: i64 = 0;
    for z in 0..16u8 {
        for x in 0..16u8 {
            let top = top_solid(chunk, x, z).unwrap_or(-1);
            tops[(z as usize) * 16 + x as usize] = top;
            sum += top as i64;
        }
    }
    let mean = sum as f64 / 256.0;
    let var: f64 = tops
        .iter()
        .map(|&t| {
            let d = t as f64 - mean;
            d * d
        })
        .sum::<f64>()
        / 256.0;
    (tops, mean, var.sqrt())
}

/// Count cells with the given block ids over the whole chunk.
fn count_blocks(chunk: &Chunk, ids: &[u8]) -> usize {
    let mut count = 0usize;
    for y in 0..256u16 {
        for z in 0..16u8 {
            for x in 0..16u8 {
                if ids.contains(&chunk.get(x, y, z).id().get()) {
                    count += 1;
                }
            }
        }
    }
    count
}

/// Compute the comparison metrics for one candidate chunk against an
/// optional reference chunk at the same position.
pub fn compare_chunk(seed: i64, ours: &Chunk, orig: Option<&Chunk>) -> ChunkMetrics {
    let water_ours = count_blocks(ours, &WATER_IDS);
    let ice_ours = count_blocks(ours, &[ICE_ID]);
    let ours_height_mean: f64 = ours.heightmap.iter().map(|&h| h as f64).sum::<f64>() / 256.0;
    let (ours_tops, ours_floor_mean, ours_floor_std) = floor_stats(ours);

    let Some(orig) = orig else {
        return ChunkMetrics {
            seed,
            chunk_x: ours.pos.x,
            chunk_z: ours.pos.z,
            orig_present: false,
            biome_match: 0,
            height_mean_delta: None,
            height_mean_abs_delta: None,
            height_exact: None,
            height_min_delta: None,
            height_max_delta: None,
            ours_height_mean,
            orig_height_mean: None,
            floor_mean_delta: None,
            floor_mean_abs_delta: None,
            floor_exact: None,
            ours_floor_mean,
            ours_floor_std,
            orig_floor_mean: None,
            orig_floor_std: None,
            orig_heightmap_minus_top_solid: None,
            water_ours,
            water_orig: None,
            ice_ours,
            ice_orig: None,
        };
    };

    let biome_match = ours
        .biomes
        .iter()
        .zip(orig.biomes.iter())
        .filter(|(&a, &b)| a == b)
        .count();

    let mut delta_sum: i64 = 0;
    let mut abs_sum: i64 = 0;
    let mut exact = 0usize;
    let mut min_delta = i32::MAX;
    let mut max_delta = i32::MIN;
    for (&a, &b) in ours.heightmap.iter().zip(orig.heightmap.iter()) {
        let delta = a as i32 - b as i32;
        delta_sum += delta as i64;
        abs_sum += delta.unsigned_abs() as i64;
        if delta == 0 {
            exact += 1;
        }
        min_delta = min_delta.min(delta);
        max_delta = max_delta.max(delta);
    }

    let orig_height_mean: f64 = orig.heightmap.iter().map(|&h| h as f64).sum::<f64>() / 256.0;

    // Stored heightmap versus the reference chunk's own highest
    // non-water solid block, per column. Columns with no such block
    // are skipped (an all-air column stores height 0 in either
    // convention).
    let mut hm_minus_top_sum: i64 = 0;
    let mut hm_columns = 0usize;
    for z in 0..16u8 {
        for x in 0..16u8 {
            if let Some(top) = top_solid(orig, x, z) {
                let stored = orig.heightmap[(z as usize) * 16 + x as usize] as i32;
                hm_minus_top_sum += (stored - top) as i64;
                hm_columns += 1;
            }
        }
    }
    let orig_heightmap_minus_top_solid = if hm_columns > 0 {
        Some(hm_minus_top_sum as f64 / hm_columns as f64)
    } else {
        None
    };

    let (orig_tops, orig_floor_mean, orig_floor_std) = floor_stats(orig);
    let mut floor_delta_sum: i64 = 0;
    let mut floor_abs_sum: i64 = 0;
    let mut floor_exact = 0usize;
    for (&a, &b) in ours_tops.iter().zip(orig_tops.iter()) {
        let delta = a - b;
        floor_delta_sum += delta as i64;
        floor_abs_sum += delta.unsigned_abs() as i64;
        if delta == 0 {
            floor_exact += 1;
        }
    }

    ChunkMetrics {
        seed,
        chunk_x: ours.pos.x,
        chunk_z: ours.pos.z,
        orig_present: true,
        biome_match,
        height_mean_delta: Some(delta_sum as f64 / 256.0),
        height_mean_abs_delta: Some(abs_sum as f64 / 256.0),
        height_exact: Some(exact),
        height_min_delta: Some(min_delta),
        height_max_delta: Some(max_delta),
        ours_height_mean,
        orig_height_mean: Some(orig_height_mean),
        floor_mean_delta: Some(floor_delta_sum as f64 / 256.0),
        floor_mean_abs_delta: Some(floor_abs_sum as f64 / 256.0),
        floor_exact: Some(floor_exact),
        ours_floor_mean,
        ours_floor_std,
        orig_floor_mean: Some(orig_floor_mean),
        orig_floor_std: Some(orig_floor_std),
        orig_heightmap_minus_top_solid,
        water_ours,
        water_orig: Some(count_blocks(orig, &WATER_IDS)),
        ice_ours,
        ice_orig: Some(count_blocks(orig, &[ICE_ID])),
    }
}

// ---------------------------------------------------------------------------
// CLI parsing (hand-rolled; no extra dependencies).
// ---------------------------------------------------------------------------

pub const USAGE: &str = "\
match_report — candidate chunks versus stored reference chunks

USAGE:
  match_report [--seeds LIST] [--orig-seed I64] [--region PATH]...
               [--radius N] [--center X,Z] [--csv]

ARGS:
  --seeds LIST       Comma-separated world seeds
                     (default 3364116392406593341,42).
  --orig-seed I64    Seed the --region files belong to
                     (default 3364116392406593341). Reference
                     metrics print only for this seed.
  --region PATH      Region file (.mca) to read reference chunks
                     from; repeatable. Read-only; pass a copy of
                     save region files, never a live save path the
                     game may rewrite.
  --radius N         Square sample -N..=N around the centre
                     (default 1, range 0..=16).
  --center X,Z       Centre chunk (default 0,0).
  --csv              CSV rows instead of the aligned table.
  --help             Show this usage.

EXIT CODES: 0 ok/help, 1 runtime failure, 2 usage error.
";

/// Fully-resolved CLI after defaults.
#[derive(Debug, Clone, PartialEq)]
pub struct Cli {
    pub seeds: Vec<i64>,
    pub orig_seed: i64,
    pub regions: Vec<PathBuf>,
    pub center_x: i32,
    pub center_z: i32,
    pub radius: i32,
    pub csv: bool,
}

/// Outcome of [`parse_args`].
#[derive(Debug, Clone, PartialEq)]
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
        out.push(
            token
                .parse()
                .map_err(|_| format!("{what}: invalid i64 seed {token:?}"))?,
        );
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
    let mut orig_seed: Option<i64> = None;
    let mut regions: Vec<PathBuf> = Vec::new();
    let mut center: Option<(i32, i32)> = None;
    let mut radius: Option<i32> = None;
    let mut csv = false;

    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if arg == "--help" || arg == "-h" || arg == "help" {
            return Ok(ParseOutcome::Help);
        }
        let (flag, inline_value): (&str, Option<String>) = if let Some(eq) = arg.find('=') {
            if arg.starts_with("--") {
                (&arg[..eq], Some(arg[eq + 1..].to_string()))
            } else {
                (arg.as_str(), None)
            }
        } else {
            (arg.as_str(), None)
        };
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
            "--seeds" | "--seed" => {
                let value = take_value!();
                parse_seed_list(&value, flag, &mut seeds)?;
            }
            "--orig-seed" => {
                if orig_seed.is_some() {
                    return Err("--orig-seed: given more than once".to_string());
                }
                let value = take_value!();
                orig_seed = Some(
                    value
                        .trim()
                        .parse()
                        .map_err(|_| format!("--orig-seed: invalid i64 seed {value:?}"))?,
                );
            }
            "--region" => {
                let value = take_value!();
                if value.trim().is_empty() {
                    return Err("--region: empty path".to_string());
                }
                regions.push(PathBuf::from(value));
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
                if !(0..=i64::from(MAX_RADIUS)).contains(&parsed) {
                    return Err(format!("--radius: {parsed} outside 0..={MAX_RADIUS}"));
                }
                radius = Some(parsed as i32);
            }
            "--center" => {
                if center.is_some() {
                    return Err("--center: given more than once".to_string());
                }
                let value = take_value!();
                center = Some(parse_i32_pair(&value, "--center")?);
            }
            "--csv" => {
                take_no_value!();
                csv = true;
            }
            _ if flag.starts_with('-') && flag.len() > 1 => {
                return Err(format!("unknown flag {flag:?} (try --help)"));
            }
            _ => {
                return Err(format!(
                    "unexpected positional argument {arg:?} \
                     (use --seeds LIST; try --help)"
                ));
            }
        }
    }

    if seeds.is_empty() {
        seeds = DEFAULT_SEEDS.to_vec();
    }
    Ok(ParseOutcome::Run(Box::new(Cli {
        seeds,
        orig_seed: orig_seed.unwrap_or(DEFAULT_ORIG_SEED),
        regions,
        center_x: center.map_or(0, |(x, _)| x),
        center_z: center.map_or(0, |(_, z)| z),
        radius: radius.unwrap_or(1),
        csv,
    })))
}

// ---------------------------------------------------------------------------
// Driver
// ---------------------------------------------------------------------------

fn fmt_opt(value: Option<f64>, digits: usize) -> String {
    match value {
        Some(v) => format!("{v:.digits$}"),
        None => "n/a".to_string(),
    }
}

fn fmt_opt_i32(value: Option<i32>) -> String {
    match value {
        Some(v) => v.to_string(),
        None => "n/a".to_string(),
    }
}

fn fmt_opt_usize(value: Option<usize>) -> String {
    match value {
        Some(v) => v.to_string(),
        None => "n/a".to_string(),
    }
}

/// Aggregate one seed over its compared chunks (reference-present
/// chunks only for the reference metrics). Returns a summary line.
fn summary_line(seed: i64, rows: &[ChunkMetrics]) -> String {
    let compared: Vec<&ChunkMetrics> = rows.iter().filter(|r| r.orig_present).collect();
    let ours_water: usize = rows.iter().map(|r| r.water_ours).sum();
    let ours_ice: usize = rows.iter().map(|r| r.ice_ours).sum();
    if compared.is_empty() {
        return format!(
            "SUMMARY seed={seed} chunks={} compared=0 water_ours={ours_water} ice_ours={ours_ice}",
            rows.len()
        );
    }
    let biome_match: usize = compared.iter().map(|r| r.biome_match).sum();
    let biome_total = compared.len() * 256;
    let mean_delta: f64 = compared
        .iter()
        .map(|r| r.height_mean_delta.unwrap_or(0.0))
        .sum::<f64>()
        / compared.len() as f64;
    let mean_abs: f64 = compared
        .iter()
        .map(|r| r.height_mean_abs_delta.unwrap_or(0.0))
        .sum::<f64>()
        / compared.len() as f64;
    let height_exact: usize = compared.iter().map(|r| r.height_exact.unwrap_or(0)).sum();
    let floor_mean_delta: f64 = compared
        .iter()
        .map(|r| r.floor_mean_delta.unwrap_or(0.0))
        .sum::<f64>()
        / compared.len() as f64;
    let floor_mean_abs: f64 = compared
        .iter()
        .map(|r| r.floor_mean_abs_delta.unwrap_or(0.0))
        .sum::<f64>()
        / compared.len() as f64;
    let floor_exact: usize = compared.iter().map(|r| r.floor_exact.unwrap_or(0)).sum();
    let orig_water: usize = compared.iter().map(|r| r.water_orig.unwrap_or(0)).sum();
    let orig_ice: usize = compared.iter().map(|r| r.ice_orig.unwrap_or(0)).sum();
    format!(
        "SUMMARY seed={seed} chunks={} compared={} biome_match={biome_match}/{biome_total} \
         ({:.2}%) height_mean_delta={mean_delta:.3} height_mean_abs_delta={mean_abs:.3} \
         height_exact={height_exact}/{} floor_mean_delta={floor_mean_delta:.3} \
         floor_mean_abs_delta={floor_mean_abs:.3} floor_exact={floor_exact}/{} \
         water_ours={ours_water} water_orig={orig_water} \
         ice_ours={ours_ice} ice_orig={orig_ice}",
        rows.len(),
        compared.len(),
        biome_match as f64 * 100.0 / biome_total as f64,
        biome_total,
        biome_total,
    )
}

/// Run the report. Returns the process exit code.
fn execute(cli: &Cli) -> u8 {
    // Reference chunks, keyed by position. Region files are read
    // once; a later file wins on duplicate positions (copies of one
    // save should not overlap).
    let mut reference: BTreeMap<ChunkPos, Chunk> = BTreeMap::new();
    for path in &cli.regions {
        match mc189_anvil::read_region_file(path) {
            Ok(chunks) => {
                eprintln!("region {} chunks={}", path.display(), chunks.len());
                reference.extend(chunks);
            }
            Err(e) => {
                eprintln!("error: reading region {}: {e}", path.display());
                return 1;
            }
        }
    }

    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());

    if cli.csv {
        if writeln!(
            out,
            "seed,chunk_x,chunk_z,orig_present,biome_match,biome_pct,height_mean_delta,\
             height_mean_abs_delta,height_exact,height_min_delta,height_max_delta,\
             ours_height_mean,orig_height_mean,floor_mean_delta,floor_mean_abs_delta,\
             floor_exact,ours_floor_mean,ours_floor_std,orig_floor_mean,orig_floor_std,\
             orig_heightmap_minus_top_solid,water_ours,water_orig,ice_ours,ice_orig"
        )
        .is_err()
        {
            return 1;
        }
    } else if writeln!(
        out,
        "{:>21} {:>8} {:>8} {:>5} {:>12} {:>10} {:>10} {:>10} {:>7} {:>8} {:>8} {:>7} {:>7}",
        "seed",
        "chunk_x",
        "chunk_z",
        "orig",
        "biome_match",
        "h_mean_d",
        "h_abs_d",
        "floor_d",
        "h_exact",
        "water_o",
        "water_r",
        "ice_o",
        "ice_r"
    )
    .is_err()
    {
        return 1;
    }

    let mut all_rows: Vec<ChunkMetrics> = Vec::new();
    for &seed in &cli.seeds {
        let generator = TerrainGenerator::new(seed, false);
        let mut rows: Vec<ChunkMetrics> = Vec::new();
        let mut confusion: BTreeMap<(u8, u8), usize> = BTreeMap::new();
        for cz in (cli.center_z - cli.radius)..=(cli.center_z + cli.radius) {
            for cx in (cli.center_x - cli.radius)..=(cli.center_x + cli.radius) {
                let pos = ChunkPos::new(cx, cz);
                let ours = generator.generate_chunk(pos);
                let orig = if seed == cli.orig_seed {
                    reference.get(&pos)
                } else {
                    None
                };
                let metrics = compare_chunk(seed, &ours, orig);
                if let Some(o) = orig {
                    for (&a, &b) in ours.biomes.iter().zip(o.biomes.iter()) {
                        *confusion.entry((b as u8, a as u8)).or_insert(0) += 1;
                    }
                }
                if cli.csv {
                    let biome_pct = if metrics.orig_present {
                        format!("{:.2}", metrics.biome_match as f64 * 100.0 / 256.0)
                    } else {
                        "n/a".to_string()
                    };
                    let _ = writeln!(
                        out,
                        "{seed},{cx},{cz},{},{},{biome_pct},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                        metrics.orig_present,
                        metrics.biome_match,
                        fmt_opt(metrics.height_mean_delta, 3),
                        fmt_opt(metrics.height_mean_abs_delta, 3),
                        fmt_opt_usize(metrics.height_exact),
                        fmt_opt_i32(metrics.height_min_delta),
                        fmt_opt_i32(metrics.height_max_delta),
                        fmt_opt(metrics.ours_height_mean.into(), 3),
                        fmt_opt(metrics.orig_height_mean, 3),
                        fmt_opt(metrics.floor_mean_delta, 3),
                        fmt_opt(metrics.floor_mean_abs_delta, 3),
                        fmt_opt_usize(metrics.floor_exact),
                        fmt_opt(metrics.ours_floor_mean.into(), 3),
                        fmt_opt(metrics.ours_floor_std.into(), 3),
                        fmt_opt(metrics.orig_floor_mean, 3),
                        fmt_opt(metrics.orig_floor_std, 3),
                        fmt_opt(metrics.orig_heightmap_minus_top_solid, 3),
                        metrics.water_ours,
                        fmt_opt_usize(metrics.water_orig),
                        metrics.ice_ours,
                        fmt_opt_usize(metrics.ice_orig),
                    );
                } else {
                    let biome = if metrics.orig_present {
                        format!("{}/256", metrics.biome_match)
                    } else if !cli.regions.is_empty() && seed == cli.orig_seed {
                        "missing".to_string()
                    } else {
                        "n/a".to_string()
                    };
                    let _ = writeln!(
                        out,
                        "{seed:>21} {cx:>8} {cz:>8} {:>5} {biome:>12} {:>10} {:>10} {:>10} {:>7} {:>8} {:>8} {:>7} {:>7}",
                        metrics.orig_present,
                        fmt_opt(metrics.height_mean_delta, 3),
                        fmt_opt(metrics.height_mean_abs_delta, 3),
                        fmt_opt(metrics.floor_mean_delta, 3),
                        fmt_opt_usize(metrics.height_exact),
                        metrics.water_ours,
                        fmt_opt_usize(metrics.water_orig),
                        metrics.ice_ours,
                        fmt_opt_usize(metrics.ice_orig),
                    );
                }
                rows.push(metrics);
            }
        }
        let summary = summary_line(seed, &rows);
        if cli.csv {
            eprintln!("{summary}");
        } else {
            let _ = writeln!(out, "{summary}");
        }
        if seed == cli.orig_seed && !confusion.is_empty() {
            let mut mismatches: Vec<((u8, u8), usize)> = confusion
                .iter()
                .filter(|(&k, _)| k.0 != k.1)
                .map(|(&k, &v)| (k, v))
                .collect();
            mismatches.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            for ((o, u), n) in &mismatches {
                eprintln!("CONFUSION seed={seed} orig={o} ours={u} count={n}");
            }
            let mut orig_totals: BTreeMap<u8, usize> = BTreeMap::new();
            let mut ours_totals: BTreeMap<u8, usize> = BTreeMap::new();
            for (&(o, u), &n) in &confusion {
                *orig_totals.entry(o).or_insert(0) += n;
                *ours_totals.entry(u).or_insert(0) += n;
            }
            for (&id, &n) in &orig_totals {
                eprintln!(
                    "BIOME_MARGINALS seed={seed} biome={id} orig={n} ours={}",
                    ours_totals.get(&id).copied().unwrap_or(0)
                );
            }
            for (&id, &n) in &ours_totals {
                if !orig_totals.contains_key(&id) {
                    eprintln!("BIOME_MARGINALS seed={seed} biome={id} orig=0 ours={n}");
                }
            }
        }
        all_rows.extend(rows);
    }
    let _ = all_rows;
    if out.flush().is_err() {
        return 1;
    }
    0
}

fn main() -> std::process::ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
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
        ParseOutcome::Run(cli) => std::process::ExitCode::from(execute(&cli)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc189_core::{BiomeId, BlockState};

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn run_cli(list: &[&str]) -> Cli {
        match parse_args(&args(list)) {
            ParseOutcome::Run(cli) => *cli,
            other => panic!("expected Run, got {other:?}"),
        }
    }

    #[test]
    fn parse_defaults() {
        let cli = run_cli(&[]);
        assert_eq!(cli.seeds, DEFAULT_SEEDS.to_vec());
        assert_eq!(cli.orig_seed, DEFAULT_ORIG_SEED);
        assert_eq!(cli.radius, 1);
        assert_eq!((cli.center_x, cli.center_z), (0, 0));
        assert!(cli.regions.is_empty());
        assert!(!cli.csv);
    }

    #[test]
    fn parse_full_form() {
        let cli = run_cli(&[
            "--seeds",
            "42,-7",
            "--orig-seed=42",
            "--region",
            "a.mca",
            "--region=b.mca",
            "--radius",
            "2",
            "--center",
            "-3,5",
            "--csv",
        ]);
        assert_eq!(cli.seeds, vec![42, -7]);
        assert_eq!(cli.orig_seed, 42);
        assert_eq!(cli.regions.len(), 2);
        assert_eq!(cli.radius, 2);
        assert_eq!((cli.center_x, cli.center_z), (-3, 5));
        assert!(cli.csv);
    }

    #[test]
    fn parse_errors() {
        for bad in [
            vec!["--bogus"],
            vec!["--radius", "17"],
            vec!["--radius", "x"],
            vec!["--seeds", ""],
            vec!["--seeds", "1,,2"],
            vec!["--orig-seed"],
            vec!["--csv=true"],
            vec!["42"],
        ] {
            assert!(
                matches!(parse_args(&args(&bad)), ParseOutcome::Error(_)),
                "expected Error for {bad:?}"
            );
        }
    }

    fn filled_chunk(pos: ChunkPos, biome: i8, top: u16, water_to: Option<u16>) -> Chunk {
        let mut chunk = Chunk::new(pos);
        for z in 0..16u8 {
            for x in 0..16u8 {
                chunk.set_biome(x, z, BiomeId(biome));
                for y in 0..=top {
                    chunk
                        .set(x, y, z, BlockState::new(mc189_core::BlockId::new(1), 0))
                        .unwrap();
                }
                if let Some(w) = water_to {
                    for y in (top + 1)..=w {
                        chunk
                            .set(x, y, z, BlockState::new(mc189_core::BlockId::new(9), 0))
                            .unwrap();
                    }
                }
                chunk.heightmap[(z as usize) * 16 + x as usize] = top + 1;
            }
        }
        chunk
    }

    #[test]
    fn compare_identical_chunks_matches_everything() {
        let a = filled_chunk(ChunkPos::new(0, 0), 24, 40, Some(63));
        let b = filled_chunk(ChunkPos::new(0, 0), 24, 40, Some(63));
        let m = compare_chunk(42, &a, Some(&b));
        assert!(m.orig_present);
        assert_eq!(m.biome_match, 256);
        assert_eq!(m.height_mean_delta, Some(0.0));
        assert_eq!(m.height_exact, Some(256));
        assert_eq!(m.floor_mean_delta, Some(0.0));
        assert_eq!(m.floor_exact, Some(256));
        assert_eq!(m.ours_floor_mean, 40.0);
        assert_eq!(m.orig_floor_mean, Some(40.0));
        assert_eq!(m.water_ours, 23 * 256);
        assert_eq!(m.water_orig, Some(23 * 256));
        assert_eq!(m.orig_heightmap_minus_top_solid, Some(1.0));
    }

    #[test]
    fn compare_detects_biome_and_height_deltas() {
        let ours = filled_chunk(ChunkPos::new(0, 0), 1, 70, None);
        let orig = filled_chunk(ChunkPos::new(0, 0), 24, 40, Some(63));
        let m = compare_chunk(42, &ours, Some(&orig));
        assert_eq!(m.biome_match, 0);
        assert_eq!(m.height_mean_delta, Some(30.0));
        assert_eq!(m.height_min_delta, Some(30));
        assert_eq!(m.height_max_delta, Some(30));
        assert_eq!(m.floor_mean_delta, Some(30.0));
        assert_eq!(m.floor_mean_abs_delta, Some(30.0));
        assert_eq!(m.water_ours, 0);
        assert_eq!(m.water_orig, Some(23 * 256));
    }

    #[test]
    fn compare_without_reference_reports_candidate_only() {
        let ours = filled_chunk(ChunkPos::new(2, -1), 4, 65, None);
        let m = compare_chunk(42, &ours, None);
        assert!(!m.orig_present);
        assert_eq!(m.height_mean_delta, None);
        assert_eq!(m.water_orig, None);
        assert_eq!(m.ours_height_mean, 66.0);
        assert_eq!(m.ours_floor_mean, 65.0);
        assert_eq!(m.floor_mean_delta, None);
    }
}
