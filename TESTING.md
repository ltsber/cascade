# Testing & Differential Verification

Rule: compile ≠ works. Every subsystem gets (a) unit tests, (b) a
differential harness vs. the installed original where behavior is observable.

## Harnesses to build (TODO Phase 14)

- **Worldgen**: same seed → Rust chunks vs original chunks; compare every
  block (id+meta), biome byte, structure/feature placement, chunk metadata.
  Seeds: negative, 0, large, edge cases + seeds from user's own saves.
- **Physics**: scripted inputs from fixed state → per-tick trace diff
  (position, velocity, onGround).
- **Rendering**: same world/camera/settings → screenshot diffs.
- **Gameplay**: scripted interactions → resulting-state diffs.
- **Protocol**: golden packet bytes + loopback/live 1.8.9 server tests.
- **Save format**: original → Rust save → original loads it (and reverse);
  semantic diff of chunk NBT.

Every mismatch → KNOWN_DIFFERENCES.md + tracked fix before “complete”.

Golden seeds from the user's real saves (Agent 31): `New World`
-4731273322343239275, `fps test cr` 3364116392406593341, `fps test world`
-3369461037977538742 — regenerate/compare their chunks in differential tests
(copies only; never mutate originals).

## Current tests

- `mc189-java-math`: oracle vectors (66 checks: scramble, nextInt,
  nextInt(bound) incl. rejection loop + power-of-two path, nextLong,
  nextDouble/Float bit-exact, nextBoolean, nextBytes, reseed semantics).
- `mc189-nbt`: hand-built byte vector, full round-trip (all tag kinds),
  truncation/bad-id/negative-length rejection.

Adopted (Agent 32): hashes committed / data local; semantic vs storage
chunk hashes fenced per abstraction; `tests/golden/seeds.txt` registry;
tiers L0 unit -> L1 oracle -> L2 golden-S (default) -> L3 golden-M
(ignored) -> L4 real-assets (ignored, `MC189_MC_DIR`, panics w/ instructions
if unset) -> L5 screenshots (never CI). `mc189-testutil` owns SHA-256
(NIST vectors), streaming parsers, temp-copy guards. User saves = Anvil
parse goldens ONLY, never worldgen oracles (modified worlds).

Adopted (Agent 39): `Verified` needs an EV packet (commit, exact harness
command, oracle client-JAR SHA-256, inputs on copies, pre-registered
tolerance, auditor != author, KD links). Bit-exact classes (RNG/worldgen/
protocol/save semantics) zero tolerance; physics/render tolerances
declared BEFORE runs. `[x]` only at Tested+. Constants changes auto-stale
Verified rows; expiry 90 days/2 releases. Retroactive scope fix: Random
stream is Verified for integer/float/double/bool/bytes + gaussian
*consumption pattern*; gaussian *values* = Incomplete (KD S3).

Regression matrix (Agent 37): 14-seed set (canonical/48-bit edges/i64
edges + 3 user seeds; stream-equivalence classes asserted separately from
oracle worldgen hashes) × pairwise covering array (75 runs vs 225 factorial)
× stages T/P/L, scan-driven biome coverage (biome is output, not input),
physics scripts PH-01..24 on hand-built grids, packet PK-01..20, save
SV-01..10. P0 ~116 chunk gens locally; live-oracle jobs external-only.
H-INV1/2 (do flat/large/amplified/customized affect Nether/End?) is a P0
experiment embedded in the matrix.

Run: `cargo test --workspace` (jobs capped at 2 via .cargo/config.toml).
