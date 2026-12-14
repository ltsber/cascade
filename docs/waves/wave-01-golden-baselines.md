# Wave 1 — GOLDEN candidate baselines pinned in-tree (T2)

> **CANDIDATE baselines, NOT vanilla goldens.**
> Every hash below is the output of the *current candidate* terrain
> generator (`mc189_worldgen::terrain::TerrainGenerator`, unverified
> against vanilla Minecraft 1.8.9; see `crates/mc189-worldgen/src/lib.rs`
> and `terrain.rs`). They exist to detect *any* change to generation
> bit-for-bit. They must never be cited as 1.8.9 behaviour. When Waves
> 16–25 fit the P0/P1 constants against real vanilla goldens, these
> values are *expected* to change and must be updated deliberately
> (see "Replacement by Waves 16–25" below) — never silently re-pinned
> to make a failing test pass.

This document closes D1 gap **G1**: the golden hashes previously lived
only in agent reports. They are now pinned in-tree by the integration
test `crates/mc189-worldgen/tests/golden_baselines.rs`, which recomputes
each hash **independently of the example binary** (its own FNV-1a
implementation, written from the spec-v1 documentation in
`crates/mc189-worldgen/examples/golden_hash.rs`, applied directly to
`TerrainGenerator` + `mc189_world::Chunk` values in-process). Agreement
between the two implementations is therefore a genuine dual-implementation
cross-check, not a tautology.

Note: these are FNV **spec v1** content hashes (the `golden_hash` format),
not the separate testutil `ChunkGolden` v1 (SHA-256) capture format.

## Pinned hashes and dual-implementation agreement

Agreement **Y** = the value claimed by the example
(`--empty-hash` / CSV runs of `golden_hash`) equals the value computed
independently by the integration test, verified by running both during
Wave 1 T2 (2026-12-14, offline, `CARGO_BUILD_JOBS=2`,
`TMPDIR=/home/ltsber/.cache/mc189-tmp`).

| Seed | Chunk (x, z) | Hash (FNV-1a spec v1) | Example vs integration-test agreement |
|---:|---:|---|:---:|
| *(empty chunk, no seed)* | (0, 0) | `0xc00e37e738ae6104` | **Y** |
| `3364116392406593341` | (0, 0) | `0x0e6321bad54763fd` | **Y** |
| `-4731273322343239275` | (0, 0) | `0xd1cf0f3ef64e83e7` | **Y** |
| `-3369461037977538742` | (0, 0) | `0x0d0e0735962bf51f` | **Y** |
| `42` | (0, 0) | `0xb7156b1deae5d08b` | **Y** |
| `42` | (-1, -1) | `0xb10abf6cc94b92c0` | **Y** |

The empty-chunk pin is `Chunk::new(ChunkPos::new(0, 0))` (all-air blocks,
zero biome bytes, zero heightmap) and is also the example's
`EMPTY_CHUNK_HASH` / `--empty-hash` output.

### Hash spec v1 (summary; authoritative text in `examples/golden_hash.rs`)

Byte-wise FNV-1a 64 from offset basis `0xcbf29ce484222325`, prime
`0x100000001b3` (`h = (h XOR b) * prime mod 2^64`), folding in order:

1. ASCII domain `mc189-golden-hash-v1` (20 bytes), then one `0x00` byte.
2. Blocks `[id, meta]` for `y` in `0..256`, `z` in `0..16`, `x` in `0..16`
   via `Chunk::get(x, y, z)` (131,072 bytes).
3. One `0x00` byte, then all 256 raw biome bytes (`z*16 + x`, bit-exact).
4. One `0x00` byte, then all 256 heightmap `u16`s little-endian.

Total: 131,863 bytes/chunk. Chunk position, light, populated flags and
extra NBT are deliberately not hashed. The integration test's own
hasher is additionally pinned against the published FNV-1a vectors
(`"" → 0xcbf29ce484222325`, `"a" → 0xaf63dc4c8601ec8c`,
`"foobar" → 0x85944171f73967e8`).

## How to regenerate / verify

```text
# Integration test (independent implementation; the in-tree pin):
TMPDIR=/home/ltsber/.cache/mc189-tmp CARGO_BUILD_JOBS=2 \
  cargo test --offline -p mc189-worldgen --test golden_baselines

# Example implementation (must agree with the table above):
cargo run --offline -p mc189-worldgen --example golden_hash -- \
  --seeds 3364116392406593341,-4731273322343239275,-3369461037977538742,42 \
  --radius 0 --csv
cargo run --offline -p mc189-worldgen --example golden_hash -- \
  --chunks -1,-1 --csv 42
cargo run --offline -p mc189-worldgen --example golden_hash -- --empty-hash
cargo run --offline -p mc189-worldgen --example golden_hash -- --self-check
cargo test --offline -p mc189-worldgen --example golden_hash
```

If any pin fails, the mismatch report (computed vs pinned) is the
finding: do not edit the expected value to match silently. The
integrator decides which implementation (test, example, or generator)
is wrong.

## Replacement by Waves 16–25 (candidate → vanilla goldens)

1. Waves 16–25 recover the P0/P1 worldgen constants by fitting against
   **real vanilla goldens**: chunks produced by original 1.8.9, compared
   through a differential harness (Rust chunk vs original-generated
   chunk), not through these candidate hashes.
2. As each fit lands, candidate outputs change in exactly the chunks/
   seeds the fit intends. The pinned constants in
   `tests/golden_baselines.rs` **and** this table are updated in the
   same change, with the vanilla source (seed, chunk set, dump
   provenance) recorded alongside.
3. A pin may only be relabelled from "candidate" to "vanilla golden"
   once the corresponding chunks demonstrably match original-generated
   chunks bit-for-bit under the differential harness.
4. If the hash *format* itself ever changes, bump the spec version in
   the domain string (`mc189-golden-hash-vN`), re-pin the empty-chunk
   hash, and update both implementations in the same change; hashes
   from different spec versions are incomparable.

## Wave 1 T2 verification record (report-only; no fixes made)

Test counts (`cargo test -p mc189-worldgen --offline`, jobs ≤ 2,
offline; full workspace suite intentionally not rerun by T2 —
covered by T1):

- Library unit tests: **57 passed, 0 failed, 2 ignored**.
- New integration tests (`golden_baselines`): **7 passed**
  (6 pins + 1 published-FNV-vector test).
- Doc-tests: 0 passed (no doctests in crate).
- Example unit tests (`--example golden_hash`): **13 passed**.
- `golden_hash --self-check`: all 9 checks `PASS`, exit 0.

Adversarial CLI probes (example binary; **no panics observed in any
probe**):

| Probe | Exit | Result |
|---|:---:|---|
| `--self-check` | 0 | 9 `PASS` lines + `PASS`; seed-42 determinism hash `0xb7156b1deae5d08b` |
| `--radius 999` | 2 | `--radius: 999 outside 0..=256` (guardrail), clean usage error |
| `--seeds ""` and `--seeds=` | 2 | `empty seed list`, clean usage error |
| Seeds `i64::MIN`, `i64::MAX` (`--radius 0 --csv`) | 0 | `0x15107a3e6b7397e2`, `0x53680554140aaa23` |
| Seed token `9223372036854775808` (> i64 max) | 2 | `invalid i64 seed`, clean usage error |
| `--range 5,5,-5,-5` (inverted corners, seed 42) | 0 | Corners normalised per axis; 121 chunks (`-5..=5` × `-5..=5`), first row `42,-5,-5,0x8ec1c4107a1111f0` |
| `--range 2,0,0,2` (single-axis inversion) | 0 | 9 chunks, normalised; `(0,0)` row matches the seed-42 pin |
| Duplicate seeds `--seeds 42,42 --radius 0` | 0 | Duplicates preserved; two identical rows `0xb7156b1deae5d08b` |
| Large list: 1,000 seeds, `--radius 0 --csv` | 0 | 1,001 stdout lines, ~47.6 s in debug (~43–70 ms/chunk) |
| Huge list: 10,000 seeds, `--radius 0` | —timeout (180 s)— | No panic; debug generation is simply too slow to finish (extrapolated ≈480 s). Performance note only, not a correctness failure |
| 30,000 seeds as one `--seeds` argument | (never exec'd) | OS `E2BIG` limit on a single argument (~169 KB) hit before exec — environment limit, not a program bug |
| 30,000 positional seeds, `--radius 1` | 2 | Total-chunk guardrail: `270000 exceeds MAX_TOTAL_CHUNKS=250000`, clean usage error |
| `--radius 256` (single seed) | 2 | Radius allowed, but total guardrail rejects `263169 > 250000`, clean usage error |
| `--range 2147483647,2147483647,-2147483648,-2147483648` | 2 | `chunk selection size overflow` (checked arithmetic), no wrap/panic |
