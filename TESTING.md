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

Run: `cargo test --workspace` (jobs capped at 2 via .cargo/config.toml).
