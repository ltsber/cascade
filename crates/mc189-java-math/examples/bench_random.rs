//! Micro-benchmark harness for `JavaRandom` (measurement only).
//!
//! This is an example binary, not library code: it does not change any
//! `mc189-java-math` behaviour or outputs. It uses only `std::time::Instant`
//! (no criterion / extra dependencies), a fixed seed, a warmup run, and a
//! checksum folded from every output so the compiler cannot optimize the
//! timed loops away. The checksum also serves as a fidelity spot-check:
//! for a given seed and iteration count it must be identical across runs.
//!
//! Recommended (release mode; debug timings are meaningless):
//!   cargo run --release --offline -p mc189-java-math --example bench_random
//! Scale with BENCH_ITERS (iterations per case), e.g.:
//!   BENCH_ITERS=100000 cargo run --release --offline -p mc189-java-math --example bench_random

use std::env;
use std::hint::black_box;
use std::time::Instant;

use mc189_java_math::JavaRandom;

const SEED: i64 = 42;
const DEFAULT_ITERS: u64 = 10_000_000;
const WARMUP_CAP: u64 = 1_000_000;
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

#[derive(Debug, Clone, Copy)]
enum Case {
    NextInt,
    /// Non-power-of-two bound, so this exercises the general
    /// (rejection-loop) path of `next_int_bound`, not the power-of-two path.
    NextIntBound100,
    NextLong,
    NextDouble,
}

/// Run `iters` fresh calls from `SEED` and return the folded checksum.
/// Creating a fresh RNG per invocation means the timed checksum depends
/// only on (seed, iters, call sequence) — never on the warmup count.
fn run(case: Case, iters: u64) -> u64 {
    let mut rng = JavaRandom::new(SEED);
    let mut acc = CHECKSUM_INIT;
    for _ in 0..iters {
        let word = match case {
            Case::NextInt => rng.next_int() as u64,
            Case::NextIntBound100 => rng.next_int_bound(100) as u64,
            Case::NextLong => rng.next_long() as u64,
            Case::NextDouble => rng.next_double().to_bits(),
        };
        acc = fold(acc, word);
    }
    acc
}

fn bench(name: &str, case: Case, iters: u64) {
    let warmup = iters.min(WARMUP_CAP);
    black_box(run(case, warmup));

    let start = Instant::now();
    let checksum = run(case, iters);
    let elapsed = start.elapsed();
    black_box(checksum);

    let ns_per_op = elapsed.as_nanos() as f64 / iters as f64;
    println!(
        "{name:<28} {ns_per_op:>9.2} ns/op  elapsed={elapsed:<12?} \
         iters={iters:<9} seed={SEED} checksum=0x{checksum:016x}"
    );
}

fn main() {
    println!("mc189-java-math :: JavaRandom micro-benchmarks (example only; library untouched)");
    println!(
        "Recommended: cargo run --release --offline -p mc189-java-math --example bench_random"
    );
    println!(
        "Scale: BENCH_ITERS=<n> (default {DEFAULT_ITERS}/case, warmup=min(iters,{WARMUP_CAP}))"
    );

    let iters = parse_iters();
    println!("seed={SEED} iters_per_case={iters}");

    bench("next_int", Case::NextInt, iters);
    bench(
        "next_int_bound(100) [rejection]",
        Case::NextIntBound100,
        iters,
    );
    bench("next_long", Case::NextLong, iters);
    bench("next_double", Case::NextDouble, iters);
}
