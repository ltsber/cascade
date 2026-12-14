//! Micro-benchmark harness for worldgen noise (measurement only).
//!
//! This is an example binary, not library code: it does not change any
//! `mc189-worldgen` behaviour or outputs. It uses only `std::time::Instant`
//! (no criterion / extra dependencies), fixed seeds, a warmup run, and a
//! checksum folded from every sample so the compiler cannot optimize the
//! timed loops away. The checksum also serves as a fidelity spot-check:
//! for a given seed(s), grid and iteration count it must be identical
//! across runs on the same platform.
//!
//! Cases (1 op = 1 sample; BENCH_ITERS is the total sample count):
//!   * `ImprovedNoise::with_seed(7, ForwardRemaining).sample` over a fixed
//!     16x16x16 grid, cycled in order.
//!   * `NoiseOctaves::with_seed(7, 4, ForwardRemaining).sample2d` over a
//!     fixed 64x64 grid, cycled in order.
//!
//! Recommended (release mode; debug timings are meaningless):
//!   cargo run --release --offline -p mc189-worldgen --example bench_noise
//! Scale with BENCH_ITERS, e.g.:
//!   BENCH_ITERS=100000 cargo run --release --offline -p mc189-worldgen --example bench_noise

use std::env;
use std::hint::black_box;
use std::time::Instant;

use mc189_worldgen::{ImprovedNoise, NoiseOctaves, ShuffleVariant};

const SEED: i64 = 7;
const OCTAVE_COUNT: usize = 4;
const DEFAULT_ITERS: u64 = 2_000_000;
const WARMUP_CAP: u64 = 250_000;
const GRID3_LEN: usize = 16 * 16 * 16; // 4096, power of two
const GRID2_LEN: usize = 64 * 64; // 4096, power of two
const CHECKSUM_INIT: u64 = 0xcbf2_9ce4_8422_2325;
const GOLDEN: u64 = 0x9e37_79b9_7f4a_7c15;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

fn parse_iters() -> u64 {
    match env::var("BENCH_ITERS") {
        Ok(raw) => match raw.trim().parse::<u64>() {
            Ok(n) if n > 0 => n,
            _ => {
                eprintln!(
                    "warning: ignoring invalid BENCH_ITERS={raw:?}; using default {DEFAULT_ITERS}"
                );
                DEFAULT_ITERS
            }
        },
        Err(_) => DEFAULT_ITERS,
    }
}

/// Order-sensitive fold of one output word into the checksum.
fn fold(acc: u64, word: u64) -> u64 {
    (acc ^ word.wrapping_add(GOLDEN)).wrapping_mul(FNV_PRIME)
}

/// Fixed 16x16x16 sampling grid (deterministic, non-integer coordinates
/// spanning negative and positive ranges). Built once, outside timing.
fn grid3() -> Vec<(f64, f64, f64)> {
    let mut grid = Vec::with_capacity(GRID3_LEN);
    for i in 0..GRID3_LEN {
        let gx = (i & 15) as f64;
        let gy = ((i >> 4) & 15) as f64;
        let gz = ((i >> 8) & 15) as f64;
        grid.push((gx * 3.17 - 23.5, gy * 2.71 - 20.25, gz * 3.17 - 23.5));
    }
    grid
}

/// Fixed 64x64 sampling grid for `sample2d`. Built once, outside timing.
fn grid2() -> Vec<(f64, f64)> {
    let mut grid = Vec::with_capacity(GRID2_LEN);
    for i in 0..GRID2_LEN {
        let gx = (i & 63) as f64;
        let gz = ((i >> 6) & 63) as f64;
        grid.push((gx * 3.17 - 100.5, gz * 3.17 - 100.5));
    }
    grid
}

/// Run `iters` samples (cycling the grid from its start) and return the
/// folded checksum. Starting the cycle from index 0 on every invocation
/// means the timed checksum depends only on (seed, grid, iters) — never
/// on the warmup count.
fn run_improved(noise: &ImprovedNoise, grid: &[(f64, f64, f64)], iters: u64) -> u64 {
    debug_assert!(grid.len().is_power_of_two());
    let mask = grid.len() - 1;
    let mut acc = CHECKSUM_INIT;
    for idx in 0..iters {
        let (x, y, z) = grid[(idx as usize) & mask];
        acc = fold(acc, noise.sample(x, y, z).to_bits());
    }
    acc
}

fn run_octaves2d(octaves: &NoiseOctaves, grid: &[(f64, f64)], iters: u64) -> u64 {
    debug_assert!(grid.len().is_power_of_two());
    let mask = grid.len() - 1;
    let mut acc = CHECKSUM_INIT;
    for idx in 0..iters {
        let (x, z) = grid[(idx as usize) & mask];
        acc = fold(acc, octaves.sample2d(x, z).to_bits());
    }
    acc
}

fn report(name: &str, iters: u64, elapsed: std::time::Duration, checksum: u64) {
    black_box(checksum);
    let ns_per_op = elapsed.as_nanos() as f64 / iters as f64;
    println!(
        "{name:<38} {ns_per_op:>9.2} ns/op  elapsed={elapsed:<12?} \
         iters={iters:<9} seed={SEED} checksum=0x{checksum:016x}"
    );
}

fn main() {
    println!("mc189-worldgen :: noise micro-benchmarks (example only; library untouched)");
    println!("Recommended: cargo run --release --offline -p mc189-worldgen --example bench_noise");
    println!(
        "Scale: BENCH_ITERS=<n> samples/case (default {DEFAULT_ITERS}, \
         warmup=min(iters,{WARMUP_CAP}))"
    );

    let iters = parse_iters();
    let warmup = iters.min(WARMUP_CAP);
    println!("seed={SEED} samples_per_case={iters} warmup={warmup}");

    // Case 1: single ImprovedNoise over a 3D grid.
    let noise = ImprovedNoise::with_seed(SEED, ShuffleVariant::ForwardRemaining);
    let grid_3d = grid3();
    println!(
        "grid3: {} points (16x16x16, cycled); ImprovedNoise::with_seed({SEED}, ForwardRemaining)",
        grid_3d.len()
    );
    black_box(run_improved(&noise, &grid_3d, warmup));
    let start = Instant::now();
    let checksum = run_improved(&noise, &grid_3d, iters);
    let elapsed = start.elapsed();
    report("improved_noise.sample (3d grid)", iters, elapsed, checksum);

    // Case 2: 4-octave NoiseOctaves via sample2d over a 2D grid.
    let octaves = NoiseOctaves::with_seed(SEED, OCTAVE_COUNT, ShuffleVariant::ForwardRemaining);
    let grid_2d = grid2();
    println!(
        "grid2: {} points (64x64, cycled); NoiseOctaves::with_seed({SEED}, {OCTAVE_COUNT}, \
         ForwardRemaining).sample2d",
        grid_2d.len()
    );
    black_box(run_octaves2d(&octaves, &grid_2d, warmup));
    let start = Instant::now();
    let checksum = run_octaves2d(&octaves, &grid_2d, iters);
    let elapsed = start.elapsed();
    report(
        "noise_octaves4.sample2d (2d grid)",
        iters,
        elapsed,
        checksum,
    );
}
