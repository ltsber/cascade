# Worldgen R1 — GenLayer rewrite, stage 1 (INTERIM CHECKPOINT)

Status: STOPPED mid-lane by user directive (save progress / push / release).
Code is in `crates/mc189-worldgen/src/biome.rs` only (+ this file). No commit
by this lane. Offline, jobs<=2, TMPDIR=/home/ltsber/.cache/mc189-tmp used for
all cargo runs. `noise.rs`/`terrain.rs`/`voxel.rs` untouched.

## Done

- Replaced the invented SplitMix-hash + fresh-JavaRandom-per-cell + ancestor
  -walk pipeline (`biome.rs` old lines 35–1375) with a vanilla-shaped,
  rectangle-evaluated layer graph (`get_ints(x,z,w,d)` semantics; neighbour
  layers pull a 1-cell parent halo, zooms pull the covering parent rect).
- Per-layer seed = `worldSeed + layerSeedOffset`; per cell, the GenLayer
  LCG `initChunkSeed` mix (multiplier `6364136223846793005`, addend
  `1442695040888963407`, `x*x`/`z*z` terms, own^parent XOR) feeds a fresh
  exact `JavaRandom` from `mc189-java-math` (already a worldgen dependency;
  no local Random reimplementation). Offset scheme (LOW, fit-selected):
  zooms 2000-series, Hills/Shore/DeepOcean/Smooth/RiverNormalise
  1000-series, RiverInit/RiverMix 100, other layers sequential small ints.
  Plain sequential offsets were tried first and FAILED the spawn gate
  (centre was Beach 16); the 2000-series scheme passes it (below).
- Public API unchanged, so terrain.rs compiles unmodified:
  `BiomeGrid::new(seed, large)`, fields `seed`/`large`, `biome_at(x,z)`,
  `biome_info`, `is_village_biome`, `BIOME_TABLE` (61 entries, untouched).

## Layer sequence implemented (main chain, coarse→fine)

Island (flags 0/1, land iff nextInt(10)==0) → ZoomFuzzy → AddIsland →
ZoomFuzzy → AddIsland ×3 → AddSnow (flags 1/2/3/4) → AddIsland →
ZoomNormal → AddIsland → AddMushroomIsland (flag 5) → BiomeTerrain
(biome IDs born: warm `[2,2,2,35,35,1]` + rare Mesa/Jungle roll,
temperate `[4,29,3,1,27,6]`, cold `[12,12,12,30]`, ice→12, mushroom→14)
→ ZoomNormal → [large biomes: ZoomNormal ×2] → Hills (+mutant roll,
parent+128) → ZoomNormal ×2 → Shore → DeepOcean (centre 0 + all cardinal
neighbours 0 → 24, unconditional) → ZoomNormal ×2 → Smooth.
River branch off Hills (cell 16): RiverInit (nextInt(50)==0 seed) →
ZoomFuzzy ×2 → ZoomNormal → RiverNormalise (codes 2–5) → ZoomNormal →
RiverMix over Smooth output (ocean/mushroom excluded; Frozen River for
snow-enabled biomes). Main-chain zoom totals: 8 normal / 10 large
(256/1024-block island cells → 1 block = 1 cell). Magnify quadrants per
vanilla: (0,0) copies origin parent; edge quadrants coin-flip between
the two candidate parents (normal zoom short-circuits on equal parents,
no draw); (1,1) fuzzy uniform-of-4, normal honours matching pairs.

## Tests observed (before stop)

- `cargo test -p mc189-worldgen --lib biome::`: **14 passed** (6 pre-R1
  tests retained incl. distribution sanity; 8 new: spawn DeepOcean
  majority, same/different seed, magnify corner preservation (4×4 parent
  cells at zoom corners), zoom-child membership/constant parent, chain
  structure + 8/10 zoom counts, flag-stage invariants, LCG chunk-random
  determinism/bounds, deep-ocean/shore/river-mix cell rules).
- Stage-mask gate: seed `3364116392406593341`, radius-16 sample around
  (0,0) is **1089/1089 Deep Ocean (24)** (probe run; asserting test
  `spawn_seed_is_deep_ocean_majority` passes).
- Full lib suite: **71 passed, 0 failed, 2 ignored** (baseline 57 passed /
  2 ignored; delta includes this lane's +8 biome tests and the parallel
  noise lane's additions — zero biome tests lost).
- `tests/golden_baselines.rs`: 2 passed (FNV vectors, empty chunk),
  **5 candidate pins intentionally moved** (R1 changes biome bytes by
  design). NEW computed hashes for integrator re-pin (file not editable
  by this lane): seed 3364116392406593341 chunk(0,0)
  `0xef51a258a647d7c4` (was `0x0e6321bad54763fd`); seed 42 chunk(0,0)
  `0x32b953e6bd8f500e` (was `0xb7156b1deae5d08b`); seed 42 chunk(-1,-1)
  `0xf5546ea364ae9d1e` (was `0xb10abf6cc94b92c0`); seed
  -3369461037977538742 chunk(0,0) `0x3206d932293bdb07`
  (was `0x0d0e0735962bf51f`); seed -4731273322343239275 chunk(0,0)
  `0xc7cba07fe43f7660` (was `0xd1cf0f3ef64e83e7`).
- Clippy: `cargo clippy -p mc189-worldgen -- -D warnings` clean, and
  `--all-targets` clean after fixing 4 lints in biome.rs (identical
  if-blocks in zoom quadrants/tie branches, `21|22|23`→range,
  test `1|2|3|4`→range). No clippy lines outstanding at stop.

## NOT done (owed, in order)

1. `cargo fmt` not yet run (was next step). Run it scoped to this crate,
   verify via `git status` that only biome.rs changed, then re-run the
   lib test suite + clippy to confirm fmt changed nothing semantic.
2. Integrator: re-pin the 5 golden_baselines hashes above (deliberate
   R1 re-pin, same change) — or confirm via `golden_hash` example first.
3. terrain.rs follow-ups: **none required to compile** (signatures kept).
   Optional later (R3 integrator): nothing biome-API-shaped; terrain
   still consumes `biome_at`/`biome_info` heights unchanged.
4. PUBLIC-KNOWLEDGE-LOW, fit-from-goldens owed for every one: exact
   per-layer seed offsets; Island parent-null handling in chunk_random;
   AddSnow flag producers/bounds; AddMushroomIsland bound; warm-group
   rare roll; snow-group ratio (gai disagreed 3:1 vs 4:2); Hills
   trigger/mutant bounds and mesa/plateau arms; Shore exemptions;
   DeepOcean unconditional vs gai's unverified nextInt(6) roll;
   RiverInit bound/parent-ignored choice, RiverNormalise codes, Smooth
   majority rule; zoom placement around Hills/Shore; GenLayerVoronoiZoom
   final layer (not implemented — plain zooms reach cell 1). The
   gai-claimed Island origin force-land was deliberately NOT implemented
   (contradicts the Deep-Ocean spawn golden).
5. Constants provenance: LCG pair MED-HIGH (deep-research §2.2 + gai);
   magnify semantics MED-HIGH (gai + report); layer order MED; 256/1024
   cells and 8/10 zooms MED (report §2.2 item 13). Everything else LOW.
