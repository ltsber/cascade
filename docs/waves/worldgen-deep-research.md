# Worldgen Deep Research — Why Ours Diverges from Vanilla 1.8.9, and the Fix Sequence

Status: READ-ONLY research report (2026-12-15). No code was changed for this
report. Every file:line reference below was read on disk at this commit.
Evidence tags used throughout:

- **CONFIRMED** — verified in this repo's code on disk, or by running the
  existing tests/examples (read-only).
- **PARENT-EVIDENCE** — measured by the parent session and supplied in the
  task brief (seed check + chunk diff numbers); not re-derived here because
  re-measuring needs a vanilla chunk dump this session did not take.
- **PUBLIC-KNOWLEDGE** — reconstructed from public sources via the `gai`
  tool (Google AI Mode, machine policy: gai first), batch of 8 questions,
  then a batch of 5 follow-ups. gai cited the Minecraft Wiki (Noise
  generator/Tables, Far Lands, World generation, Biome, Structure pages),
  wiki.vg/MCP deobfuscation write-ups, and Forge forums. Where gai
  explicitly could not verify a value, this report says so and marks the
  value LOW confidence or "fit from goldens" instead of guessing.
- **INFERENCE** — deduction from CONFIRMED code + PUBLIC-KNOWLEDGE.

Confidence per parameter: HIGH / MED / LOW, as in WORLDGEN.md.

---

## 1. Executive summary

Ours does not diverge from vanilla 1.8.9 in one place. It diverges at
**every pipeline stage**, starting at the very first one. The candidate in
`crates/mc189-worldgen/` is an honest, well-documented *shape* model
(docs say UNVERIFIED everywhere — see `lib.rs:3-5`, `WORLDGEN.md`), but its
seeding families, layer semantics, noise construction, and density
constants are invented candidates, not the vanilla algorithms. Any one of
the top three causes below alone would produce 0% exact-match chunks; all
three together explain the observed spawn divergence completely.

Observed divergence (**PARENT-EVIDENCE**, seed `3364116392406593341`,
identical on both sides per SEEDCHECK `level.dat match=true`):

| Metric | Original | Ours |
|---|---|---|
| Biome match at spawn area | Deep Ocean uniform | 0% match (Forest/Savanna) |
| Floor height | reference | +24..+41 blocks too high |
| Water cells / chunk | 4344–6692 | 0 |
| Surface-aligned cells | reference | 0% |

Ranked causes (evidence strength in brackets):

1. **Biome GenLayer pipeline is a different algorithm family — first
   divergence, at layer 0.** [CONFIRMED code + PUBLIC-KNOWLEDGE HIGH]
   Ours invents a SplitMix-style per-cell hash feeding a fresh
   `java.util.Random` per cell (`biome.rs:75-108`), assigns *biomes
   directly* at continent scale from a weighted 13-biome table
   (`biome.rs:1071-1101`), and fakes zooms as a single-chain ancestor walk
   (`biome.rs:1237-1283`). Vanilla assigns only land/ocean *flags* at
   continent scale, zooms with neighbour-dependent rules over 2x2 parent
   cells, seeds each layer with a 64-bit LCG (`6364136223846793005` /
   `1442695040888963407`), and only assigns biome IDs halfway down the
   chain. There is no seed for which these two pipelines can agree except
   by accident. This alone explains 0% biome match and Deep Ocean vs
   Forest/Savanna at spawn.
2. **Noise octave construction is wrong in three independent ways.**
   [CONFIRMED code; vanilla form PUBLIC-KNOWLEDGE MED-HIGH]
   (a) Ours seeds each octave with `nextLong()` from a wrapper Random
   (`noise.rs:196-202`); vanilla passes one shared `Random` through every
   octave constructor, so octaves consume one continuous stream.
   (b) Ours *skips* the draw when the Fisher-Yates bound is 1
   (`noise.rs:81-85`); Java `nextInt(1)` still consumes a draw, so our
   three offset draws are shifted by one stream position even if the
   shuffle form is right. (c) Ours builds 5 noise objects
   (16/16/8/16/4) in invented order (`terrain.rs:225-231`); vanilla builds
   7 (16/16/8/4/10/16/8 incl. a 10-octave main noise we lack entirely)
   from the same stream, so every octave seed after the first object is
   permuted. Every noise field is therefore a different field, not a
   shifted version of the right one.
3. **Density function constants are invented placeholders.**
   [CONFIRMED — the file says so itself, `terrain.rs:26-38`]
   Scales `1/512`, `1/256`, gradient `0.125`, selector clamp `[-1,1]`,
   depth bias `0.35`, height scales `16.0`/`32.0` (all `terrain.rs:109-129`)
   have no sourced relationship to vanilla's `684.412` / `342.206` /
   `171.103` / `8.55515` sampling-step family, its `selector/10`-style
   blend, its 2D (XZ-only) depth+main noises, or its post-clamp. Combined
   with partly-invented biome heights (§5) this fully explains a floor
   floating +24..+41 blocks high with zero water: with Forest/Savanna
   heights (`0.1`/`0.125` base) fed through centre `63 + base*16` plus a
   weak `0.125`/block gradient, almost every column's zero-crossing sits
   above sea level, so the water fill (`terrain.rs:569`) never triggers.
   Note: 0 water cells is a *consequence* of causes 1+3, not a separate
   water-fill bug (the fill rule itself is roughly right, §2.5).
4. **Surface stage is incomplete even where its constants are plausible.**
   [CONFIRMED code; vanilla PUBLIC-KNOWLEDGE MED]
   No snow layer, no water freezing to ice, no mesa clay bands, beach band
   invented, filler depth fixed at 3 instead of noise-varying. The
   underwater gravel/sand thresholds (`-0.35`/`0.15`, `terrain.rs:136-137`)
   are the one place our constants plausibly *do* match vanilla memory —
   but they are evaluated with the wrong noise field (cause 2) and the
   wrong stream position, so outputs still differ everywhere.
5. **Carve / decorate / structures / loot are not wired into the game at
   all.** [CONFIRMED — grep: zero callers outside `mc189-worldgen/src`]
   `VoxelWorld::load_chunk` (`crates/mc189-game/src/voxel.rs:45-59`) does
   exactly `generate_chunk` + sky-light fill. `carve_chunk`,
   `decorate_chunk*`, structure placement, and loot rolls are dead code in
   the shipped path. This explains missing caves/ores/trees/structures,
   but it does **not** explain the biome/floor/water divergence — those
   are base-stage failures (causes 1–3) and would remain even with carving
   wired. Do not let "wire up the carver" masquerade as a worldgen fix.
6. **Population-seed odd-forcing form is probably wrong.**
   [CONFIRMED code `terrain.rs:236-237` uses `| 1`; PUBLIC-KNOWLEDGE MED
   says vanilla uses `nextLong()/2*2+1`]
   For negative odd draws the two forms differ, so ~half of all seeds
   would desync every population-seeded feature (bedrock today, ores/
   trees once wired). Cheap to discriminate from goldens (§7).
7. **Interpolation association + heightmap convention unverified.**
   [CONFIRMED code `terrain.rs:479-499`, flag at `:153`]
   Even with a perfect lattice, our x-then-y-then-z lerp nesting can
   differ from vanilla by ±1 ulp → ±1 block at density near zero.
   Heightmap `top+1` is plausibly correct vanilla behaviour, but must be
   proven, not assumed (§5, §7).

**First divergence point (INFERENCE from 1+2):** the biome layer graph,
at its very first layer (`GenLayerIsland` seeding + land/ocean flag
assignment), *before* any terrain noise is sampled for a chunk. Everything
downstream (biome bytes, biome heights fed to density, surface blocks)
inherits it. Fix order must therefore be biomes → noise → density →
surface → carve → populate (§8). Fitting density constants against wrong
biomes/noise would be fitting noise to noise.

What is *not* wrong (CONFIRMED, keep): `java.util.Random` stream exactness
(`mc189-java-math`, oracle-tested; gaussian values last-ulp caveat stands,
KNOWN_DIFFERENCES); lattice geometry 5x5x33 at 4x8 spacing; sea level 63;
section index `(y&15)*256+(z&15)*16+(x&15)` candidate is in fact the
vanilla layout shape; 61-biome ID/name/village table; chunk storage
conventions in `mc189-world` (biome index `z*16+x`); loot tables/orders
in `loot.rs` (Agent 44, HIGH) — all reusable once the streams feeding
them are right. Existing tests pass (57 passed, 2 ignored structure
goldens; re-run read-only for this report, offline, jobs=2): the
candidate is self-consistent, which proves determinism and nothing else.
`golden_hash` pins (`docs/waves/wave-01-golden-baselines.md`) are
*candidate* baselines, explicitly not vanilla goldens — they must be
re-pinned deliberately as each stage fit lands (§8 R9).

---

## 2. Original 1.8.9 pipeline, reconstructed stage by stage

For each stage: what vanilla does (PUBLIC-KNOWLEDGE, confidence-tagged),
what our code does (CONFIRMED, file:line), and the fix. No Mojang code
text is reproduced; formulas are described in our own words.

### 2.1 Seed entry and stream inventory

Vanilla (PUBLIC-KNOWLEDGE): one `long` world seed. From it, several
*independent* deterministic streams are derived, never one global stream:

- the biome layer graph (each layer seeded from the world seed, §2.2);
- the chunk-provider constructor Random: draws population multipliers,
  then constructs all noise objects from that same continuing stream (§2.3);
- per-chunk generation Random, reseeded per chunk as
  `(chunkX*a + chunkZ*b) XOR worldSeed` (§2.6);
- per-origin carver/structure Randoms, reseeded per origin chunk with
  structure-specific multipliers/salts (§2.7, §2.8).

Ours (CONFIRMED): `TerrainGenerator::with_shuffle_variant`
(`terrain.rs:225-251`) draws noise objects from `JavaRandom(seed)` in
order low/high/selector/depth/surface, then draws pop multipliers from a
*fresh* `JavaRandom(seed)` (correct independence), and `BiomeGrid` takes
the raw seed and invents its own mixing (`biome.rs:95-108`). The
*inventory* idea is right; every stream's contents are wrong (§3 table).

### 2.2 Biome GenLayer pipeline

**Vanilla (PUBLIC-KNOWLEDGE, sequence MED, seeding MED-HIGH, zoom
semantics MED):**

Seeding. Each GenLayer carries a 64-bit LCG state advanced by
`state = state*6364136223846793005 + 1442695040888963407` (wrapping).
`setSeed(worldSeed)` derives a per-layer seed from the world seed with a
layer-specific mix; `initChunkSeed(x,z)` further mixes the layer seed
with the cell coordinates through repeated LCG steps before any draw, so
any cell can be evaluated in any order with identical results. Random
choices extract high bits (`nextInt(bound)` with the usual Java
bound handling on the LCG state — *not* `java.util.Random`).

Layer chain (best-known 1.8.9 order; exact zoom counts MED/LOW — golden
fit decides, §7). Coarse to fine:

1. `GenLayerIsland` — coarse grid (cell ≈ 256 blocks normal biomes) of
   land/ocean flags only: mostly ocean (0), occasional land (1).
   No biome IDs exist yet anywhere in the graph at this scale.
2. `GenLayerZoom` fuzzy x2 — irregular edges (see zoom rules below).
3. `GenLayerAddIsland` — flips some ocean cells near land to land.
4. `GenLayerZoom` fuzzy x2.
5. `GenLayerAddIsland` x3.
6. `GenLayerAddSnow` — carves frozen-region masks (later becomes
   frozen ocean / ice plains / cold taiga variants).
7. `GenLayerAddIsland`, then `GenLayerZoom` normal x2 (cleaner edges),
   alternating with more `GenLayerAddIsland` passes while zooming to
   biome-relevant scale.
8. Biome assignment on land cells (`GenLayerBiomeTerrain`-family
   combined with the snow mask): temperate/dry/cold biome *groups* are
   painted onto the landmass; ocean stays 0. This is the first point
   biome IDs exist. Temperature/rainfall fields play **no** role in
   assignment in 1.8.9 — assignment is purely these discrete layer ops
   (CONFIRMED by WORLDGEN.md correction + gai batch 1 Q1; temp/rain only
   drive river-vs-frozen-river, surface snow, and decoration).
9. `GenLayerHills` (+ mutant encoding parent+128): neighbour-aware
   upgrades to hills/plateau/edge forms, then rare mutant rolls.
10. `GenLayerShore`: land cells adjacent (in the layer's neighbour
    sense) to ocean become beach-family (Beach / Stone Beach /
    Cold Beach / Mushroom Shore by parent type).
11. `GenLayerDeepOcean`: ocean cells whose neighbours are all ocean
    (deep interior) become Deep Ocean (24). This is why the original
    spawn area can be *uniformly* Deep Ocean: the spawn continent cell
    is ocean, and every source cell within the layer's lookahead is
    ocean too.
12. River chain `GenLayerRiverInit` → zooms → `GenLayerRiver` →
    `GenLayerRiverMix`: a separate sparse river mask (1/0 cells plus
    flow-direction encoding 2..5) is built, zoomed/normalised, then
    mixed over land biomes → River (7) or Frozen River (11) by the
    snowy-mask / temperature rule; ocean and mushroom biomes excluded.
13. `GenLayerSmooth` + final zooms to 1 block = 1 cell. Normal biomes:
    256-block continent cell → 8 doublings of resolution
    (2^8); large biomes: 1024-block cell → 10 doublings. (Our
    `SEQ_CONTINENT_CELL_*`/`SEQ_ZOOM_COUNT_*`, `biome.rs:41-46`, have the
    right *shape*; gai did not independently confirm 256/1024 — MED.)

Zoom semantics (the part ours gets structurally wrong). Vanilla zoom
evaluates a 2x2 block of parent cells. Interior quadrants copy a parent;
on the crossing lines it calls a magnify choice between two candidate
parent *values*: **fuzzy** zoom picks uniformly at random
(`nextInt(2)` coin flip); **normal** zoom favours the value when both
candidates agree, breaking ties by coin flip. The choice therefore
depends on neighbouring parent values, not only on the target cell's
coordinates. A point-query that walks one ancestor chain (ours) cannot
reproduce this: at a crossing, vanilla's output is a function of 2–4
parent cells, ours is a function of 1.

**Ours does differently (CONFIRMED):**

- Seeding: bespoke xor-shift/multiply hash + fresh `JavaRandom` per cell
  (`biome.rs:75-108`). Wrong family entirely (LCG vs SplitMix+JavaRandom).
- Continent: directly picks a biome ID from a weighted 13-biome list
  with 28% ocean (`biome.rs:50,1071-1101`). Vanilla continent cells hold
  flags 0/1 only; biome IDs are born mid-chain. Our weights and 28% are
  invented (file admits UNVERIFIED, `biome.rs:13-18`).
- Zooms: single-chain ancestor walk, inherit prob 3/4 (normal) or 1/2
  (fuzzy), else step to an E/S/SE neighbour parent (`biome.rs:1237-1278`).
  No neighbour values are ever compared. Fuzzy positions are guessed
  (`idx==0 || idx+3==total`, `:1268`).
- Variant scale: snow/hills/mutant rolls all evaluated at one captured
  ancestor cell (`:1274-1282`) with invented percentages
  (`biome.rs:52-60`) and invented sub-rolls (e.g. Forest→Roofed 1/5,
  `nextInt(5)`/`(6)`/`(2)` arms at `:1130-1169`). Vanilla hills/mutant
  layers are neighbour-aware and run at their own scales.
- Shore/deep: cardinal probes at fixed distances 6/24 blocks
  (`biome.rs:62-64,1293-1315`) as point queries. Vanilla shore/deep are
  grid layers with their own neighbour rules (deep-ocean conversion
  needs ocean on the relevant neighbour cells, not "no land within 24
  blocks in 4 directions" — the two disagree exactly at coast shapes).
- Rivers: axis-aligned segments on a 256-block grid, 40% activation,
  half-width 3 (`biome.rs:66-68,1317-1364`). Vanilla rivers are a
  zoomed mask chain with flow encoding; ours cannot produce vanilla
  river shapes at any parameter setting.
- `temperature` *is* used by ours for frozen-river choice via the biome
  table (`:1356-1363`) — directionally like vanilla, but via invented
  table temps/threshold 0.05 (`:71`) instead of the snow mask.

**Fix:** replace `BiomeGrid` internals with an array-based layer graph
(area queries `getInts(x,z,w,d)`), LCG seeding, flag-only continent,
magnify-rule zooms, then the chain above. This is R1 in §8. Keep the
public `biome_at(x,z)` signature and the 61-biome table (table heights
fixed separately in R3). Acceptance: biome bytes exact (§7 stage 1).

### 2.3 Noise octaves (ImprovedNoise / NoiseOctaves)

**Vanilla (PUBLIC-KNOWLEDGE: shuffle/offsets MED-HIGH via gai batch 1 Q2
citing MCP 1.8.9 references; counts MED):**

- Permutation: identity `0..255`, then **forward Fisher-Yates**: for
  `i=0..255`, draw `j = i + nextInt(256-i)`, swap `p[i]`,`p[j]`; mirror
  into a doubled 512 table. (This is our `ForwardRemaining` *form*.)
- Offsets after the shuffle, in order: `x=nextDouble()*256`,
  `y=nextDouble()*256`, `z=nextDouble()*256`.
- `NoiseOctaves` construction: **the same `Random` object is passed to
  every octave's ImprovedNoise constructor in sequence** — there is no
  `nextLong()` seeding inside the wrapper (gai batch 1 Q2, explicit).
  Octave `i` samples at frequency `2^i`, amplitude `(1/2)^i`, accumulated
  in octave order. (Independent memory agrees: the wrapper holds an
  array built by looping `new ImprovedNoise(rand)` over the shared rand.)
- ChunkProviderGenerate builds, from its constructor Random in order
  (MED): min/low 16 octaves, max/high 16, selector/main-selector 8,
  surface 4, main 10, depth 16, plus an 8-octave mob-spawner noise used
  only for slime-chunk-adjacent spawning decisions (irrelevant to
  terrain, but it *does* consume stream if constructed from the same
  rand — order matters only if construction is interleaved; pin down in
  R2 by golden fit).

Gradient/fade/trilinear core (PUBLIC-KNOWLEDGE HIGH, canonical improved
Perlin): quintic fade `t^3(t(6t-15)+10)`, 16-case gradient selection,
lattice coords `& 255` into the doubled table, trilinear lerp tree.
Ours matches this core (CONFIRMED `noise.rs:33-175`) including the
doubled-table indexing; keep it.

**Ours does differently (CONFIRMED):**

- `noise.rs:197-198`: per octave, `seed = rand.next_long()` then a
  *fresh* `JavaRandom(seed)`. Vanilla: no nextLong; shared stream.
  Every octave after the first has the wrong permutation *and* wrong
  offsets.
- `noise.rs:81-85`: when `256-i <= 1` the draw is skipped (`j=i`). At
  `i=255`, bound is 1; vanilla calls `nextInt(1)` which consumes one
  `next(31)` step (JavaRandom pow-2 path). Our offset draws therefore
  start one step early **even within a single octave**. (If fitting
  shows vanilla loops only `i<255`, this flips — but gai reports
  `0..255` inclusive; treat consuming the draw as the hypothesis to
  beat, §7.)
- `terrain.rs:227-231`: construction order low(16), high(16),
  selector(8), depth(16), surface(4) from one stream — counts for
  low/high/selector/surface match vanilla, but depth is built 4th
  instead of 6th, surface 5th instead of 4th, and the 10-octave main
  noise (+ mob noise) are absent. Since streams are sequential, order
  permutes every later object's seeds.
- `noise.rs:235-238` `sample2d` fixes y=0 — plausible for vanilla's 2D
  overload, but vanilla's 2D depth/main noises are sampled with their
  own scale/amp overloads; pin in R2/R3.

**Fix (R2):** `NoiseOctaves::new` takes the shared `&mut JavaRandom` and
constructs each `ImprovedNoise::from_random(rand)` directly (delete the
nextLong form; keep `ShuffleVariant` only as a fitting knob until
goldens decide, then delete the loser). Always consume the bound-1 draw.
Build objects in vanilla order with vanilla counts, main noise included.
Acceptance: §7 stage 2 (heightmap correlation must jump before any
density tuning; if it does not, construction order hypothesis is wrong —
try order permutations as fitting knobs, one at a time).

### 2.4 Density field and biome height blending

**Vanilla (PUBLIC-KNOWLEDGE: lattice HIGH; step constants MED via gai
batch 2 Q2 + Minecraft Wiki Noise/Tables & Far Lands; blend/post-clamp
MED-LOW — gai could not fully verify, fit from goldens):**

- Lattice: 5x5 horizontal nodes (local 0,4,8,12,16) x 33 vertical
  (y=0,8,...,256) per chunk — **ours matches** (`terrain.rs:95-97`).
- Per lattice node, biome base height + variation are smoothed over a
  small neighbour kernel around the node (offsets of ±2 blocks in x/z
  are the remembered shape — MED; weights to fit). Ours: equal-weight
  average over (±2,±2) (`terrain.rs:103-104,290-310`) — plausible shape,
  unproven weights.
- Shape noises: low (16 oct) and high (16 oct) sampled 3D with large
  steps from the `684.412` family: per-block increments correspond to
  divisors `684.412` (x/z), `342.206` (halved), `171.103` (y =
  684.412/4). Selector (8 oct) steps `8.55515` (=684.412/80) horizontal,
  `4.277575` vertical. Selector value `s` becomes blend factor
  `t = clamp((s/10 + 1)/2, 0, 1)`-family (gai batch 2 Q2; exact
  divisor/offset MED-LOW, fit it). Shape `= lerp(t, low, high)`, then
  scaled by biome height variation (and the main 10-octave noise enters
  the depth term below).
- Depth/main: 2D XZ noises (main 10 oct, depth 16 oct) with steps
  around `200`/`100` (depth) and factor `1.1214` inside the height term
  (MED). They shift the vertical centre per (x,z) column — they are
  **not** sampled per-y. The vertical term combines node y-index and the
  depth value with the `8.55515`/`684.412` constants (exact algebra
  LOW — reconstruct by fitting, §7; do not trust any remembered formula
  blindly).
- Post-process: density kept if positive, scaled/clamped otherwise
  (vanilla eases the negative side so interpolation zero-crossings are
  stable; exact form LOW, fit it). Solid iff final density > 0.
- Interpolation: trilinear over the 4x8x4 cells, linear (no extra
  easing beyond Perlin fade inside the noises). Vanilla nesting order
  is by its generateTerrain loops (x/z columns, then y) — association
  must be matched bit-for-bit in R3; ours is x→y→z (`terrain.rs:479-499`).

**Ours does differently (CONFIRMED):** invented composition
(`terrain.rs:312-366`): centre `63 + base*16`, gradient `0.125`/block,
shape × `(0 + variation*32)`, depth (wrongly 3D, sampled per-y) × `0.35`,
selector clamped from `[-1,1]`, all sampling scales `1/512`/`1/256`
(equivalent-form divisors 512/256 vs vanilla 684.412-family — wrong
frequencies by ~25–170%). No main noise. No post-clamp. Biome heights
partially invented (§5). This is the direct cause of +24..+41 floor and,
via §1 cause 3, zero water. §5 grades every constant.

**Fix (R3):** implement the §2.4 shape with named knobs for every
MED/LOW constant (selector divisor/offset, depth algebra, post-clamp,
kernel weights); fit stage-wise against heightmaps (§7). Do not tune
before R1+R2 land — wrong biomes/noise make density fitting meaningless.

### 2.5 Surface replacement, water/ice/snow/bedrock

**Vanilla (PUBLIC-KNOWLEDGE: structure MED-HIGH; thresholds MED via gai
batch 1 Q5 + Forge biome-terrain write-ups; gai batch 2 Q5 explicitly
unverified — fit):**

Per column, scanning top-down over the density-solid column with a
per-column 2D surface-noise value `n` (surface noise, 4 octaves) plus
small jitter from the per-chunk Random:

- Top block = biome top block, then a noise-varying run of filler
  blocks (vanilla depth is `3 + n`-family, i.e. roughly 3±1, not fixed),
  then stone. **Ours fixes filler depth at 3** (`terrain.rs:133,564`).
- Underwater floors: by `n` thresholds — gravel below ≈`-0.35`, sand
  below ≈`0.15`, else dirt; clay appears in shallow margins at its own
  band (MED). **Ours has gravel/sand/dirt at exactly `-0.35`/`0.15`**
  (`terrain.rs:136-137,395-401`) — plausibly the right constants from
  prior research memory, but: no clay, top=filler same material (vanilla
  varies), and `n` comes from our wrong surface field at scale `1/256`.
- Snow: if effective temperature ≤0.05-family threshold and the cell
  above the surface is air, a snow layer (id 78) sits *on* the top block
  (extra block, doesn't replace it). **Ours never places snow.**
- Ice: water cells whose temperature is freezing become ice (id 79) at
  the surface. **Ours always places still water (9,0)**
  (`terrain.rs:163,171,570`). In Deep Ocean spawn this alone breaks
  columns even if everything else matched (frozen ocean biomes exist).
- Beach handling is biome-driven (Beach biome's own top/filler =
  sand/sand) plus shore-layer placement (§2.2), **not** a y-band rule.
  Ours invents `top ∈ [63-3, 63+1] ⇒ sand/sandstone` (`terrain.rs:134-135,
  402-403`) — wrong mechanism, will paint sandstone under far too many
  columns once heights are right.
- Mesa: hardened-clay banding by y with per-column noise offset +
  red-sand top. **Ours has no mesa special case in terrain surface code**
  (only the table's top/filler). Extreme-hills stone exposure likewise
  absent.
- Water fill: cells above the solid surface up to sea level 63 are
  water (then frozen per above). Ours does this only above the highest
  solid (`terrain.rs:569`) — visually equivalent for open ocean; enclosed
  air pockets stay air in both (they become caves only after carving).
  Keep, but move freezing into it.
- Bedrock: y=0 always; y=1..4 by rolls of the form
  `rand.nextInt(5)` compared per level as the column scan descends
  (gai batch 1 Q5: `y <= rand.nextInt(5)` checked per y step — MED;
  this yields strictly decreasing chances 4/5,3/5,2/5,1/5-ish for
  y=1..4 *conditioned on draw order*, very different from ours).
  **Ours:** separate fresh population-seeded Random,
  `nextDouble() < 0.5*0.5^(y-1)`, x/z/y loop order
  (`terrain.rs:142-144,505-520`) — wrong stream, wrong form, wrong order.
  Vanilla draws bedrock from the per-chunk generation Random (§2.6)
  during the same pass that uses surface jitter, so draw interleaving
  matters for bit-exactness.

**Fix (R4):** column scan in vanilla order with vanilla draw points;
noise-varying filler; clay/sand/gravel/dirt thresholds as knobs;
snow/ice by temperature; delete the beach y-band (biome table + shore
layer do it); mesa banding + hills stone exposure as biome special
cases; bedrock `nextInt(5)` form on the per-chunk stream. Acceptance:
§7 stage 3 (surface blocks exact with density masked in).

### 2.6 Per-chunk seeding + populate order + decoration/ores

**Vanilla (PUBLIC-KNOWLEDGE: seed formula MED-HIGH via gai batch 2 Q4;
stage order MED via gai batch 2 Q4 + Agent 41/44 in-repo):**

Provider constructor draws `a = nextLong()/2*2+1`,
`b = nextLong()/2*2+1` (force-odd by truncation — **not** `|1`; differs
for negative odd draws). Per chunk (both base generation and populate
reseed the provider Random):
`setSeed((chunkX*a + chunkZ*b) XOR worldSeed)` with wrapping long
arithmetic (addition, then XOR — note ours matches this shape,
`terrain.rs:279-284`, except the `|1` forcing and except bedrock is the
only consumer today).

Populate order (func_177460_a family; MED, fit in R6):
structures → lakes (water `nextInt(4)==0`, lava rarer roll +
`nextInt(nextInt(248)+8)` Y) → dungeons (8 attempts,
`nextInt(16)+8` offsets) → biome decoration (trees, big mushrooms,
flowers, grass, mushrooms, dead bush, cactus, reeds, lily pads,
pumpkins per decorator fields×multipliers) with ore generation
(`genStandardOre1/2` + emerald special) sequenced inside/after
decoration per 1.8.9 (exact interleave MED-LOW — gai batch 2 Q4 puts
minables inside decoration after surface features; Agent 41 candidate
was lakes→dungeons→minables→decorations. **This interleave is a P0
golden-fit knob, §7**) → sand/gravel discs → snow/ice touch-ups.
Any extra/missing draw desyncs the rest of the chunk (WORLDGEN.md locked
correction — CONFIRMED project rule).

**Ours (CONFIRMED):** `decorate.rs` runs ores→trees→flora
(`decorate.rs:1327-1344`), no structures/lakes/dungeons/discs stages,
chunk-local writes only (canopy spill across borders dropped,
`decorate.rs:17-22`), surface found by block scan instead of heightmap
(`:24-27`), centre-biome for all counts (`:227-229`), simplified tree
shapes, ore blob walk = independent triangular offsets per candidate
(`:482-539`) whereas vanilla's minable generator walks a connected blob
from the centre (each step moves ±1 from the last placed candidate —
MED, fit). Ore table counts/sizes/Y-bounds are mostly HIGH from Agent 41
(kept, §6) except lapis triangular composition and emerald formula (LOW,
ours guesses at `decorate.rs:195-208,612-625`). And none of it runs in
game (§1 cause 5).

### 2.7 Carve (caves/ravines)

**Vanilla (PUBLIC-KNOWLEDGE MED via gai batch 1 Q6 + Agent 41):**
per-origin-chunk worms replayed into the 3x3 neighbourhood (ours has the
right *shape*, `carve.rs:15-28`). Cave origin: 15 attempts, gate
`nextInt(7)==0` (~2.1 systems), start `x/z = nextInt(16)` in origin,
start `y = nextInt(nextInt(120)+8)`, yaw/pitch/scale floats, worm steps
with gaussian yaw/pitch drift, radius = scale × sin-taper × jitter
(plus rare large-worm fork `1 + 3*float*float` at 1/10 — gai Q6),
branch/room/stop rolls, lava fill for carved cells at y≤10 over a
floor. Protected surfaces: desert/mesa/mega-taiga/mushroom biomes'
surface materials (sand/red-sandstone?/mycelium/podzol-family) not
carved. Ravine: `nextInt(50)==0` gate per origin, centre Y, long
horizontal walk, width-by-Y profile with end taper (ours parametrises
the same shape).

Exact origin seeding: MapGenBase-family reseed per origin chunk
(MED): `setSeed((originX*a) XOR (originZ*b) XOR worldSeed XOR salt)`-family
with its own a/b/salt — ours uses `(x*a) ^ (z*b) ^ seed ^ salt(0)` with
`|1` multipliers (`carve.rs:65-66,150-162`). XOR-vs-+ and salt are
unfitted knobs. Our per-step draw order (jitter→move→gaussians→shrink→
branch→room→stop, `carve.rs:276-353`) is a *candidate* — vanilla order
differs in detail (e.g. room carve draws, branch recursion point);
golden-fit P0#9.

**Ours additionally (CONFIRMED):** `carve_chunk` requires the caller to
supply all 3x3 base chunks or skips origins (`carve.rs:457-474`), updates
neither heightmap nor biomes, and is never called (§6). Cell-centre
(+0.5) sphere convention (`carve.rs:244-248`) is a guess — vanilla
carves by ellipsoid test on block coords with its own rounding.

### 2.8 Structures + loot (placement only; building pieces are later work)

**Vanilla (PUBLIC-KNOWLEDGE: grid/salt family MED-HIGH via gai batch 1
Q8; our empirical goldens from Agent 40 in-repo):**
grid kinds (village/scattered/monument) use 32-chunk cells,
`seed = cellX*341873128712 + cellZ*132897987541 + worldSeed + salt`,
offsets `nextInt(24)` per axis, then biome gate at the candidate.
**Our multipliers already match** (`structures.rs:53-56`); salts are
`0` placeholders (`:60-67`) — gai reports village salt `10387312`
(MED, testable immediately against the ignored goldens
`structures.rs:1174-1205`: village `(17,-19)` seed `-3369461037977538742`,
monument `(-15,9)` seed `3364116392406593341`). Mineshaft: per-chunk
`nextInt(80) < max(|x|,|z|)` then `nextDouble() < 0.004` (gai supports
0.004 standard; 0.001 is the conflicting candidate — ours has 0.004,
`structures.rs:86`, keep as hypothesis). Stronghold: 3 positions,
`Random(worldSeed)`, angle offset `nextDouble()*2π`, per stronghold
distance `1408+nextInt(1281)` blocks at +120° steps, then outward search
for a valid-biome chunk (ours truncates without search,
`structures.rs:587-600` — fix in R7). Loot tables/orders in `loot.rs`
are Agent-44 HIGH and reusable as-is once structures emit chests.

---

## 3. Seed-flow map (first divergence pinpointed)

`S` = world seed (`3364116392406593341` at spawn). "Draws" = sequential
consumption from that stream. Rows are in pipeline order; the first row
where original and ours *can* differ is the first divergence.

| # | Stream | Original (PUBLIC-KNOWLEDGE) | Ours (CONFIRMED) | Verdict |
|---|---|---|---|---|
| 0 | level.dat seed `S` | identical both sides (PARENT-EVIDENCE: SEEDCHECK match=true; in-repo default seed `main.rs:317`, seeds registry TESTING.md) | same value fed in | AGREE — last agreement point |
| 1 | Biome layer seeds | per-layer LCG mix of `S`, then per-cell `initChunkSeed(x,z)` LCG steps (`biome.rs` has no equivalent) | `cell_seed` SplitMix-ish hash → fresh JavaRandom per cell (`biome.rs:95-108`) | **DIVERGE — FIRST DIVERGENCE** |
| 2 | Continent cells | flags 0/1 only (Island+AddIsland) | weighted biome IDs, 28% ocean (`biome.rs:1071-1101`) | diverge (consequence of #1 design) |
| 3 | Zooms/variants/rivers | neighbour-value magnify; snow/hills/shore/deep/river grid layers | single-chain walk; invented %s; cardinal probes; grid rivers | diverge |
| 4 | Provider ctor Random: pop multipliers | `a,b = nextLong()/2*2+1` (MED) | `a,b = nextLong()\|1` (`terrain.rs:236-237`) | diverge for ~half of seeds (neg. odd draws) |
| 5 | Provider ctor Random: noise objects | shared stream through 16/16/8/4/10/16(/8) octaves, in order; each octave: 256 shuffle draws (incl. bound-1) + 3 offset doubles | nextLong-per-octave fresh Randoms; bound-1 skipped; order 16/16/8/16/4, no main noise | diverge (every field) |
| 6 | Per-chunk base Random | `setSeed((cx*a+cz*b)^S)`; bedrock + surface jitter draws interleaved in column scan | same formula shape but only bedrock, own loop order (`terrain.rs:505-520`) | diverge in consumers |
| 7 | Carve origin Randoms | MapGenBase-family reseed `(ox*a)^(oz*b)^S^salt` (form/salt MED-LOW) | same printed shape, salt 0, `\|1` mults (`carve.rs:150-162`) | unknown — fit |
| 8 | Populate Random | fresh reseed `#6` formula; structures→lakes→dungeons→decorate/ores… | never seeded/run in game (§6) | diverge (absent) |
| 9 | Structure cell Randoms | `cellX*341873128712+cellZ*132897987541+S+salt(kind)`; `nextInt(24)` x2 | identical multipliers, salt 0 (`structures.rs:490-513`) | diverge only via salt |

Reading: divergence #1 is not a parameter error, it is an algorithm-family
error. Even if every later row were fixed, biome bytes would still differ
everywhere. Conversely rows 4–6 are *parameter/order* errors on the right
shapes — fixable by fitting once #1–#3, #5 are structurally correct.

Sanity anchor (CONFIRMED): with seed `S`, ours yields Forest/Savanna at
spawn (PARENT-EVIDENCE) because row 2 puts a land-biome continent cell at
origin and row 1's hash makes it Forest/Savanna. Original yields uniform
Deep Ocean because rows 1–3 put an ocean flag continent there and rows
10–11 (§2.2) convert its interior to Deep Ocean. No row-4+ fix can move
that outcome; only R1 can.

---

## 4. Biome deep-dive: why Forest/Savanna here, Deep Ocean there

Four independent reasons, in causal order (INFERENCE on CONFIRMED code +
PUBLIC-KNOWLEDGE):

1. **Different continent semantics.** Vanilla's first layers decide only
   land-vs-ocean. At seed `S` the origin continent cell is ocean and
   stays ocean through the AddIsland passes (no land grows into it), so
   spawn sits in open ocean. Ours decides *which biome* at continent
   scale (`biome.rs:1073-1087` weights: Forest 16, Savanna 8, Plains 18…
   of 112 land weight, 28% ocean gate). For `S` at origin our hash +
   weights land on Forest/Savanna. Uniformity is also impossible for
   us: our shore/deep point-probes (6/24 blocks) can only recolour
   edges, while vanilla's DeepOcean layer converts whole ocean interiors.
2. **Different zoom decision function.** Vanilla normal zoom at a
   crossing compares the two parent *values*; identical parents
   propagate deterministically, making large uniform regions (uniform
   Deep Ocean over the whole spawn view is the expected vanilla outcome
   deep inside a continent cell). Our zoom coin-flips per cell along one
   chain (`biome.rs:1241-1253`), guaranteeing salt-and-pepper biome
   mixtures at every scale regardless of seed. 0% cell-wise match is the
   expected outcome of comparing these two functions, not bad luck.
3. **Different seeding family.** Vanilla per-cell LCG mixing means
   neighbouring cells' rolls are correlated through shared layer state
   in the specific way the layer graph intends; our per-cell independent
   JavaRandoms (seeded by SplitMix-style hash) produce statistically
   independent rolls per cell — no parameter tuning of percentages
   (`biome.rs:50-60`) can restore vanilla's spatial correlation structure.
4. **Mid-chain steps we move or invent.** Snow-mask timing, biome-group
   assignment, hills-at-variant-scale, shore, deep-ocean, river mix:
   ours compresses snow+hills+mutant into one ancestor cell with
   invented percentages and sub-dice (`biome.rs:1106-1184`), probes
   shore/deep cardinally, and carves rivers on a 256-grid. Each invented
   step is another independent divergence multiplier. Temperature is
   *not* an assignment input in 1.8.9 (both gai and WORLDGEN.md agree);
   our frozen-river temperature use (`biome.rs:1359`) is the only
   temp-driven biome choice and it is downstream of the river mask we
   get wrong anyway.

What to keep (CONFIRMED good): the 61-ID table, names (Agent 11
corrections, e.g. 23 JungleEdge / 24 Deep Ocean / 140 Ice Spikes),
village set {1,2,35} exactly, mutant = parent+128 with signed-byte
storage (`biome.rs:1012-1067`, `mc189-world` biome storage). Heights in
the same table are a separate problem (§5).

**Proof obligation for R1 (see §7):** biome bytes exact-match on fresh
vanilla chunks across seeds/chunks *before* any density work. If R1's
chain order hypothesis is wrong in the middle (zoom counts, snow
position), stage-1 diffing localises it: compare at coarse scale first
(continent flags via ocean-vs-land mask), then biome-group scale, then
full IDs. Do not debug R1 with full-chunk hashes.

---

## 5. Terrain shape deep-dive: every terrain.rs constant graded

Verdicts: **MATCH** (known-correct), **PLAUSIBLE** (right shape/value
maybe, unproven), **WRONG** (contradicts PUBLIC-KNOWLEDGE), **UNKNOWN**
(no sourced value; fit from goldens — WORLDGEN.md P0#5/#6). "Vanilla ref"
gives the best public value; LOW-confidence refs are fitting starting
points, not truths.

| Constant (file:line) | Ours | Vanilla ref (confidence) | Verdict |
|---|---|---|---|
| `SEA_LEVEL` (`terrain.rs:75`) | 63 | 63 (HIGH, locked WORLDGEN.md) | MATCH |
| `LOW/HIGH/SELECTOR/DEPTH/SURFACE_OCTAVES` (`:84-88`) | 16/16/8/16/4 | 16/16/8/16/4 **plus main 10** (MED) | MATCH counts, MISSING main noise |
| `LATTICE_SPACING_XZ/Y` (`:91-92`), `NODES_XZ/Y` (`:95-97`) | 4 / 8, 5 / 33 | 4 / 8, 5 / 33 (HIGH) | MATCH |
| `KERNEL_OFFSETS` (±2,±2) (`:103`) | 4 corners | remembered vanilla kernel shape (MED) | PLAUSIBLE |
| `KERNEL_WEIGHTS` (`:104`) | 0.25 ×4 | unknown (LOW) | UNKNOWN — fit |
| `BASE_HEIGHT_SCALE` (`:109`) | 16.0 | no such scale; heights enter via variation-scaled shape + depth algebra (MED) | WRONG (invented) |
| `HEIGHT_VAR_SCALE` (`:110`) | 32.0 | variation multiplies shape directly in step units (MED) | WRONG (invented) |
| `DEFAULT_BIOME_*` (`:111-112`) | 0.0/0.0 | unregistered → Ocean fallback (Agent 11) | WRONG fallback (harmless only because grid always returns registered) |
| `VERTICAL_GRADIENT` (`:115`) | 0.125/block | vertical term from node-y index with 8.55515/684.412 algebra (LOW-MED) | WRONG (invented) |
| `SHAPE_BASE_BIAS` (`:116`) | 0.0 | shape scaled by variation (no separate bias term in remembered form) (MED) | WRONG/UNKNOWN |
| `DEPTH_BIAS` (`:117`) | 0.35 | depth is 2D column shift inside vertical algebra, not additive 3D term (MED) | WRONG |
| `SELECTOR_BLEND_MIN/MAX` (`:118-119`) | -1 / +1 clamp | `t≈clamp((s/10+1)/2)` family (LOW-MED, gai) | WRONG — fit divisor/offset |
| `LOW_SCALE` 1/512 (`:122`), `LOW_Y_FACTOR` 1.0 (`:123`) | divisor 512, y unscaled | 684.412 xz / 342.206 / 171.103 y (MED) | WRONG frequencies |
| `HIGH_SCALE` 1/256 (`:124`), factor (`:125`) | divisor 256 | same 684.412 family (MED) | WRONG |
| `SELECTOR_SCALE` 1/512 (`:126`) | divisor 512 | 8.55515/684.412 steps (MED) | WRONG |
| `SELECTOR` sampled at y=0 (`:339`) | y fixed 0 | selector is 2D-ish in remembered form (sampled x,0,z) (MED) | PLAUSIBLE |
| `DEPTH_SCALE` 1/512 + `DEPTH_Y_FACTOR` (`:127-128`), sampled per-y (`:353-359`) | 3D depth | 2D depth steps ~200/100 (MED) | WRONG (dimensionality + scale) |
| main noise | absent | 10-octave 2D, factor 1.1214 in height term (MED/LOW) | MISSING |
| post-clamp (density≤0 easing) | absent (`:500` raw >0 test) | vanilla eases negative side (LOW) | MISSING — fit |
| `SURFACE_SCALE` 1/256 (`:129`) | divisor 256 | surface step unknown (LOW; gai unverified) | UNKNOWN — fit |
| `FILLER_DEPTH` (`:133`) | fixed 3 | 3 + surface-noise-varying (MED) | PLAUSIBLE centre, WRONG fixedness |
| `BEACH_MIN/MAX_OFFSET` (`:134-135`) | [-3,+1] band | no y-band; biome+shore driven (MED) | WRONG mechanism — delete |
| `UNDERWATER_GRAVEL/SAND_THRESHOLD` (`:136-137`) | -0.35 / 0.15 | same remembered values (MED) | PLAUSIBLE constants, wrong field |
| clay underwater | absent | clay band exists (MED) | MISSING |
| `BEDROCK_MAX_Y` (`:142`) | 4 | 0..4 rolls (MED-HIGH) | MATCH range |
| `BEDROCK_Y1_CHANCE/DECAY` (`:143-144`) | 0.5×0.5^(y-1) doubles | `nextInt(5)` per-level form (MED) | WRONG form+stream |
| `POPULATION_SEED_ODD_MASK` (`:149`, used `:236-237`) | `\|1` | `/2*2+1` (MED, gai) | WRONG for neg. odd — fit discriminates |
| `HEIGHTMAP_TOP_SOLID_PLUS_ONE` (`:153`) | true | plausibly vanilla (MED) | PLAUSIBLE — prove in R3/R4 |

Biome height table (`biome.rs:207-1010`, graded against the gai-confirmed
subset + family memory; full 61-value table was **not** verified by gai —
batch 1 Q4 refused, batch 2 Q3 only echoed prompt examples):

- **MATCH-known (HIGH/MED):** Ocean 0: -1.0/0.1; Deep Ocean 24: -1.8/0.1;
  Plains 1: 0.125/0.05; Desert 2: 0.125/0.05; River 7: -0.5/0.0;
  Beach 16: 0.0/0.025 (family); Extreme Hills 3: 0.45/0.5;
  Mushroom Island 14: 0.9/1.0. (Our values at `biome.rs:215,530,228,241,
  307,426,254,400`.)
- **PLAUSIBLE family defaults:** other hills/plateau at blanket
  0.45/0.5, forest/taiga/jungle/savanna family at 0.1/0.1 — remembered
  vanilla values vary per biome (e.g. jungle/taiga variations are not
  all 0.1 in MCP memory; treat every non-listed row as UNKNOWN until
  fit). File admits this (`biome.rs:199-206`).
- **SUSPECT:** Ice Spikes 140 at 0.125/0.05 (`biome.rs:818`) and all
  mutant rows inheriting parent/hills values by rule (`:732-733`) —
  mutants have their own constructor values in vanilla; fit each.
- Temps/rainfall: Jungle 0.95 correct per Agent 11; ID161 temp
  unresolved (0.25 vs 0.3, `biome.rs:916-918`) — only affects snow/river/
  decoration edges, fit late.
- Top/filler blocks: mostly right by constructor memory (MED); mesa
  filler stained-vs-hardened split (`:694-730`) and podzol assignments
  need golden confirmation in R4.

Net: even a perfect density function fed our current height table would
misplace every non-{ocean,plains,desert,river,beach,extreme,mushroom}
column. R3 must fit heights *with* density (they are jointly identified
by heightmaps; separate them only via ocean columns where heights are
known — §7).

---

## 6. Carve / decorate / structures / loot: state and original behaviour

**Wiring (CONFIRMED):** none of it runs in the game.

- `grep -rn "carve_chunk|decorate_chunk|structure_at_cell|mineshaft_chance|
  stronghold_positions|roll_chest" crates/ --include="*.rs"` excluding
  `mc189-worldgen/src` returns **zero callers**. The only worldgen entry
  the game uses is `TerrainGenerator::generate_chunk` via
  `VoxelWorld::load_chunk` (`voxel.rs:53`) + `play.rs:2527,2538,2956`.
- Consequence: no caves, ravines, ores, trees, flora, lakes, dungeons,
  structures, or chest loot ever appear; `terrain_populated` stays false
  (CONFIRMED `terrain.rs:23-24`, `mc189-world/src/lib.rs:141-159`).
  Evicted chunks regenerate pristine (voxel.rs:61-66) — consistent with
  no populate stage existing yet.
- `loot.rs` is therefore purely a library of tables + stream-order
  functions (Agent 44 HIGH: book pre-roll → count → pick/size/slot with
  overwrite; totals pinned by tests). It becomes live only when R7/R8
  emit chests on the populate stream.

**Carve (`carve.rs`, CONFIRMED shape, UNVERIFIED params):** right
architecture (3x3 origin replay, protected biomes desert/mushroom/
mega-taiga/mesa `carve.rs:55-58,176-196`, lava ≤10 `:120,224-241`,
bedrock/liquid immunity `:200-213`), wrong/unfitted everything numeric:
attempts/gates/start-Y are Agent-41 candidates (15 / nextInt(7) /
nextInt(nextInt(120)+8) — gai batch 1 Q6 supports these forms, MED);
worm radii/drifts/branch/room/stop constants (`carve.rs:79-141`) are
invented; draw order candidate (`:276-353`); origin seeding salt 0 +
`|1` multipliers (`:150-162`); sphere test on cell centres (`:261-268`)
vs vanilla ellipsoid rounding; ravine profile invented (`:392-440`).
Heightmap not updated after carving (`:27-28`) — vanilla updates
heightmap through generation; R5 must decide ownership (carve before
heightmap finalisation, or recompute tops in carve).

**Decorate (`decorate.rs`, CONFIRMED):** ore table HIGH parts (coal
20/17/<128, iron 20/9, gold 2/9 — mesa bonus correctly absent as
1.10+, redstone 8/8, diamond 1/8, `decorate.rs:171-191`) sit on a
*guessed* blob walk (independent triangular offsets, `:482-539`) and
guessed centres (lapis triangle `:612-618`, emerald `3+nextInt(6)`,
Y 4..31, centre-biome gate `:620-625,722-739` — all LOW). Tree counts
mostly LOW (`:250-293`; plains special-roll `nextInt(10)` guess
`:269,1133-1146`). Tree *shapes* simplified squares (`:925-1112`) —
leaf patterns, branch/vine detail, fancy-oak variants all absent.
Flora single-block simplifications (`:1207-1318`). Stage order
ores→trees→flora is a candidate that contradicts gai's
decoration-then-ores reading (§2.6) — P0 fit knob. Border spill:
canopies clipped to chunk (`:17-22`) vs vanilla world writes — R6 needs
a world-writer or 3x3 populate halo (vanilla populates with neighbour
base loaded; ARCHITECTURE.md D10 populate-guard in server glue).

**Structures (`structures.rs`, CONFIRMED):** persistence model is
evidenced and complete (data/*.dat schema, extras preserved verbatim,
`:1-18` docs + round-trip tests) — keep untouched. Placement: grid
multipliers likely right, salts 0 (wrong), monument gate simplified to
centre-biome-only (`:522-546`), stronghold search missing (§2.8),
mineshaft stream position (which point in populate it draws) unfitted.
Two ignored golden tests already encode the empirical starts — R7's
first move is trying salt 10387312 (village) + fitting monument salt
against `(-15,9)` without hardcoding from two points (Agent 40 warning,
`structures.rs:23-27`).

**Integration order (vanilla, §2.6):** base terrain (density+surface+
bedrock) → carve (in base generation, before populate) → populate per
chunk (structures, lakes, dungeons, decoration/ores, discs, snow/ice)
→ lighting by later stages (out of scope here; `voxel.rs` sky-fill is a
placeholder, not vanilla lighting). R5/R6 wire in that order; wiring
decorate before carve-fit would bake wrong cave mouths under trees.

---

## 7. Verification methodology: fitting against the original correctly

Rules already locked in-repo (CONFIRMED): fresh disposable vanilla worlds
only, copies never originals, hash before/after, work in
`/tmp/opencode/oracle-work/<run-id>/`, Tier-1 clean clone (no Forge —
primary instance is Forge+mods, invalid as vanilla oracle), Tier-2
headless server preferred for sweeps once a 1.8.9 server JAR is locally
available by user consent to /tmp only (TESTING.md, WORLDGEN.md golden
procedure). User saves are Anvil-parse goldens only, **never** worldgen
oracles (player edits/population state). This report took no new oracle
captures; everything oracle-shaped below is the procedure to execute.

Stage-wise golden diffing (never tune by aggregate counts — WORLDGEN.md):

| Stage | Compare (mask everything later out) | Metric / gate | Fit target |
|---|---|---|---|
| 0 streams | candidate Random vs Java oracle vectors | exact (done, `mc189-java-math`) | — |
| 1 biomes | 256 biome bytes per chunk only | exact-match %; first-mismatch (x,z); ocean-mask diff at coarse scale first | R1 chain order/seeding/zoom rules |
| 2 noise+density shape | solid/air mask per block (ignore top/filler type, ignore carved/populated cells by masking to density-only columns? practically: compare heightmap + solid mask on *unpopulated* vanilla chunks generated headless with populate disabled where possible, else mask y<surface caves by density-sign consistency) | heightmap exact % + MAE; zero-crossing offset histogram | R2 construction; R3 scales/blend/depth/post-clamp/heights jointly |
| 3 surface | top+filler block pair per column (density mask fixed from stage 2) | exact % per column; confusion by (biome, material) | R4 thresholds, snow/ice, bedrock rolls |
| 4 carve | vanilla chunk minus (stage-3 base replay) vs our carve replay on same base | carved-cell exact %; worm start localisation | R5 origin seed/salt, worm params/draw order |
| 5 populate | full chunk vs ours, stage order fixed | per-feature first-mismatch with stream-position logging | R6 order/forms; R7 salts; R8 loot-on-stream |

Practical notes:

- **Isolating stages in vanilla output:** vanilla chunks on disk are
  fully populated+lit. Stage masks above are therefore *comparisons on
  derived quantities* (biome bytes; heightmap; top-solid per column;
  solid/air), not separate vanilla runs — except where a headless
  server/custom generator can disable populate/carve for capture
  (preferred for stages 2–4; if unavailable, derive masks and accept
  slower fitting). Never edit a copied world beyond spawn/metadata
  presets needed for deterministic capture (TESTING.md).
- **First-mismatch discipline:** one P0/P1 constant triaged per mismatch,
  reported as (seed, chunk, x,y,z, stage, expected, got). Aggregate
  scores (`docs/waves/wave-01-golden-baselines.md` hashes) are regression
  pins for *our* candidate, never fit objectives.
- **100+ seed sweep design:** seeds = the 11-entry registry
  (`tests/golden/seeds.txt`: 3 user + 8 synthetic/edge incl. i64 min/max,
  2^53+1) + deterministic pseudo-random 100 seeds (fixed list, committed)
  + targeted seeds (deep-ocean spawn, mesa, mushroom, extreme hills —
  found by *vanilla* biome scan, not ours). Chunks per seed: spawn 5x5,
  one village-cell chunk + one monument-cell chunk (from vanilla
  data/*.dat), 4 far-field chunks (e.g. ±1000 blocks) for far-lands
  scale sanity. Stage gates: stage 1 must be 100% exact on all before
  stage-2 fitting starts; stage 2 heightmap 100% before stage 3; etc.
  Runtime budget: vanilla capture is the bottleneck (human/Tier-2 runs);
  candidate-side sweeps reuse `golden_hash` (offline, jobs≤2, ~45ms/chunk
  debug per wave-01 record — release for sweeps).
- **Discriminating experiments already queued by this report:**
  (a) bound-1 draw consumption: fit both forms at stage 2, only one can
  reach exact heightmaps; (b) `|1` vs `/2*2+1`: use a seed whose first
  `nextLong()` is negative-odd (compute offline from JavaRandom, no
  oracle needed to *select* it) — bedrock/ore positions then discriminate;
  (c) shuffle variant ForwardRemaining vs AnySwap: stage-2 correlation
  test before exact fitting; (d) village salt 10387312 vs ignored golden
  (`structures.rs:1174-1187`) — one-line test, do first in R7;
  (e) selector `/10` divisor: fit over a small grid at stage 2 with
  everything else frozen.
- **Re-pinning:** each landed fit updates `golden_baselines.rs` pins +
  `wave-01-golden-baselines.md` table in the same change with provenance
  (seed set, oracle capture id). Never silently re-pin.

---

## 8. Fix roadmap (ordered, concrete)

Effort: S ≤2d, M ≈1wk, L ≈2–4wk (one engineer, incl. golden capture
latency). Acceptance = stage gate in §7. No item starts before its
predecessor's gate (fitting downstream of a wrong upstream stage is
wasted work — the central lesson of §1).

| ID | Work | Files | Effort | Acceptance test |
|---|---|---|---|---|
| R0 | Harness: stage-mask diff tool (biome-only / heightmap / solid-mask / full hashes over existing FNV spec v1, per-stage CSV + first-mismatch), vanilla capture script (temp copies, Tier-1/2, manifests) | new `examples/stage_diff.rs` (later change; not this report), `TESTING.md` procedure refs | M | tool reproduces wave-01 candidate pins; stage-1 diff on `S` spawn shows 0% (baseline proof) |
| R1 | Biome GenLayer rewrite: array layers, LCG seeding (`setSeed`/`initChunkSeed`), Island/AddIsland flag continent, magnify zooms (fuzzy+normal), AddSnow, biome-group assignment, Hills+mutant, Shore, DeepOcean, RiverInit/Zoom/River/Mix, Smooth; keep `biome_at` API + 61 table | `crates/mc189-worldgen/src/biome.rs` | L | **stage 1 exact**: biome bytes 100% on sweep (§7); spawn `S` = uniform Deep Ocean |
| R2 | Noise construction fix: shared-Random octaves (remove nextLong), consume bound-1 draw, vanilla order/counts incl. main 10-octave; keep variant knob until goldens decide | `noise.rs`, `terrain.rs:225-231` | S–M | stage-2 correlation jump; then exact with R3 |
| R3 | Density fit: 684.412-family scales, selector formula knobs, 2D depth+main algebra, post-clamp, kernel weights, interpolation nesting order, biome height table fit (ocean-anchored), heightmap convention proof | `terrain.rs`, `biome.rs` heights, (noise scales via R2 knobs) | L | **stage 2 exact**: heightmap + solid mask 100% on sweep; floor offset 0 (was +24..+41) |
| R4 | Surface: vanilla column scan + draw points, noise-varying filler, clay band, snow/ice, mesa bands, hills stone; delete beach y-band; bedrock `nextInt(5)` on per-chunk stream; fix pop-multiplier form (`/2*2+1` hypothesis) | `terrain.rs` | M | **stage 3 exact**: top/filler per column 100%; bedrock pattern exact; water+ice cells match (was 0) |
| R5 | Carve wiring + fit: supply 3x3 base in `load_chunk` path (generate neighbours base-only), origin seed/salt + worm draw-order fit, ellipsoid rounding, heightmap ownership | `carve.rs`, `crates/mc189-game/src/voxel.rs` (`load_chunk`), `play.rs` streaming | L | **stage 4 exact** on carved-cell mask; caves cross borders identically; no hand-edits to `mc189-world` storage |
| R6 | Populate wiring + fit: structures→lakes→dungeons→decorate/ores order fit, world-writer for canopy spill, heightmap-based surface lookup, blob-walk + tree-shape fits, per-feature draw logging | `decorate.rs`, new populate module in worldgen, `voxel.rs`/`play.rs` populate-once guard (D10) | L | **stage 5 exact** per feature class; trees spill across borders correctly |
| R7 | Structures placement fit: village salt test (10387312) vs ignored goldens, monument/scattered salts, mineshaft stream point + 0.004-vs-0.001 discrimination, stronghold outward search | `structures.rs` | M | ignored goldens un-ignore and pass; placement exact on sweep cells |
| R8 | Loot live: chests emit on populate stream (book pre-roll order preserved), dungeon spawner mob-table (zombie/skeleton/spider only, Agent 40) | `loot.rs` (ready), R6/R7 emitters | S–M | chest contents exact vs goldens given same stream position |
| R9 | Sweep + re-pin + docs: 100+ seed stage gates green, re-pin candidate baselines with provenance, update WORLDGEN.md P0/P1 (close fitted items), KNOWN_DIFFERENCES entries for residuals (gaussian ulp, HashMap enchant order in `loot.rs:38-42`) | `tests/golden_baselines.rs`, `docs/waves/wave-01-golden-baselines.md`, `WORLDGEN.md`, `KNOWN_DIFFERENCES.md` | M | stage gates 1–5 at 100% on committed sweep; pins labelled vanilla-golden only where proven |

Sequencing notes:

- R1 before R2/R3 is mandatory (§3 row 1). R2 can technically land in
  parallel code-wise, but its acceptance test needs R1+R3 context — do
  R2's one-line fixes (`noise.rs:81-85,196-202`) early as cheap wins,
  gate them at R3.
- R5 wiring must not precede R3/R4 gates: carving a wrong base buries
  the signal. Carve *code* can be fitted on synthetic solid chunks
  meanwhile (existing `carve.rs` tests do this).
- Biggest unknowns that could reorder effort: exact R1 middle-chain
  order (LOW-MED confidence) and R3 depth/post-clamp algebra (LOW).
  Budget one discovery spike each (§7 coarse-mask diffing) before
  committing L estimates.
- Nothing here requires touching `mc189-java-math` Random (verified),
  `mc189-world` storage (verified shapes), `loot.rs` tables (HIGH), or
  `structures.rs` persistence (evidenced). The blast radius is
  `biome.rs`, `noise.rs`, `terrain.rs`, `carve.rs`, `decorate.rs`,
  placement half of `structures.rs`, plus game-side wiring in
  `voxel.rs`/`play.rs`.

---

## Appendix A. Source map for web claims

All web claims via `gai` (Google AI Mode), two batches, 2026-12-15.
gai returned prose with inline source pointers; no Mojang text was copied
into this report. Named sources gai cited, by claim:

- GenLayer architecture/seeding/zoom modes, LCG constants
  `6364136223846793005`/`1442695040888963407`: Minecraft Wiki + MCP 1.8.9
  `net.minecraft.world.gen.layer` write-ups (batch 1 Q1 partial,
  batch 2 Q1). Exact downstream zoom counts: gai rated moderate-to-low —
  hence MED/LOW tags in §2.2.
- Forward Fisher-Yates shuffle, XYZ offsets, shared-Random octaves,
  octave counts 16/16/8/4/10/16/8: MCP 1.8.9 references via Minecraft
  Forge Forums ("NoiseGeneratorOctaves 1.8.9 Source") + xfgryujk noise
  write-up (batch 1 Q2).
- Lattice 5x5x33 @4x8, `684.412/342.206/171.103`, `8.55515`, selector
  `8.55515/684.412/171.103`, depth ~200/100, factor `1.1214`: Minecraft
  Wiki "Noise generator/Tables", "Far Lands (Java Edition)", "World
  generation" (batch 1 Q3, batch 2 Q2). `1.1214`/`2.8284` specific roles
  only partially verified — LOW.
-_replaceBlocksForBiome_ column scan, snow temp rule, bedrock
  `nextInt(5)` per-level, underwater material bands: Minecraft Forge
  Forums biome-terrain threads + RTG-1.8.9 references (batch 1 Q5).
  Exact noiseGen4 thresholds/clay band: **gai batch 2 Q5 explicitly
  unverified** — our `-0.35/0.15` graded PLAUSIBLE on memory, fit in R4.
- Biome baseHeight table: **gai could not verify the full table**
  (batch 1 Q4 refused; batch 2 Q3 echoed prompt examples only, citing
  Minecraft Wiki Biome page + a Minecraft Forum height investigation).
  §5 therefore grades only the confirmed subset as MATCH-known.
- MapGenCaves/MapGenRavine forms (15 attempts, `nextInt(7)`,
  `nextInt(nextInt(120)+8)`, gaussian drift, lava ≤10, ravine
  `nextInt(50)`): MCP 1.8.9 MapGenCaves/MapGenRavine references (batch 1
  Q6) — MED; numeric worm constants remain golden-fit (P0#9).
- Populate seed `(cx*a+cz*b)^S`, `nextLong()/2*2+1`, stage order,
  lake/dungeon rolls, ore order: MCP/Forge 1.8.9 descriptions (batch 2
  Q4) — MED; interleave of ores vs surface decoration LOW, fit in R6.
- Structure grid `341873128712`/`132897987541`/`nextInt(24)`, village
  salt `10387312`, mineshaft gate + 0.004, stronghold
  `1408+nextInt(1281)`/120°: Minecraft Wiki Structure/Mineshaft pages +
  github MCP references (batch 1 Q8) — MED-HIGH for multipliers, MED
  for salts/probability. In-repo empirical starts (Agent 40) are the
  discriminating goldens.

## Appendix B. What was run for this report (read-only)

- Full reads: WORLDGEN.md, RESEARCH.md, TESTING.md (head), all of
  `crates/mc189-worldgen/src/{lib,biome,noise,terrain,carve,decorate,
  structures,loot}.rs`, `mc189-java-math/src/random.rs`,
  `mc189-world/src/lib.rs`, `mc189-game/src/voxel.rs` (load path),
  `golden_hash.rs` docs, `wave-01-golden-baselines.md`.
- `grep` wiring audit (§6): zero non-worldgen callers of carve/decorate/
  structures/loot entry points.
- `cargo test --offline -p mc189-worldgen` (jobs=2,
  `TMPDIR=/home/ltsber/.cache/mc189-tmp`): **57 passed, 0 failed,
  2 ignored** (the two structure empirical goldens), golden_baselines
  7 passed. Proves candidate determinism only.
- `deja` recall for prior worldgen decisions was attempted before
  writing and had not returned (index still building); nothing in this
  report depends on it. No user saves were touched. No vanilla chunks
  were generated in this session — §7 is the procedure for whoever
  executes R0.
