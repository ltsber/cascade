# Wave 6 — Reviewer R3 verdict (I5 mooshroom + I6 spawn director / horse arbiter)

Scope: `docs/waves/wave-06-spec.md` §R3 (role, §12), §I5 (§8), §I6 (§9),
arbiter §§8.2/9.5 (+ §11.3b extents), frozen types §3.1/§3.4/§3.5.
Files audited read-only: `crates/mc189-render/src/model_mooshroom.rs`,
`crates/mc189-sim/src/animal_cow_chicken.rs`, `crates/mc189-sim/src/animal_spawn.rs`,
`crates/mc189-render/src/model_horse_wolf_ocelot.rs`, plus targeted reads of
`model.rs`/`model_cow_chicken.rs` cow tables, `animals.rs` params/interact,
`entities.rs` caps, and `git diff -p HEAD` for the I6 horse file. Runtime
textures decoded with Pillow from
`local-assets/vanilla-1.8.9/assets/minecraft/textures/entity/` (read-only;
no pixels embedded, F1).

Evidence commands (offline, `CARGO_BUILD_JOBS=2`,
`TMPDIR=/home/ltsber/.cache/mc189-tmp`):

- `cargo test --offline -p mc189-sim animal_spawn` → **12 passed**, 0 failed.
- `cargo test --offline -p mc189-sim` → **275 passed, 0 failed**
  (249 unit — the 12 `animal_spawn` tests are inside this 249, 237 filtered
  in the subset run above — + 8 `tests/animals.rs` + 18 `tests/animals_wave5.rs`
  + 0 doc). Recount note: the sim total is **275 including** the 12 spawn
  tests, not 275+12; this matches the R2 recount of the same tree.
- `cargo test --offline -p mc189-render model_mooshroom` → **5 passed**, 0 failed
  (render lib total 110 tests, 105 filtered out).
- `cargo test --offline -p mc189-render w6_arbiter_zero_pose_extents_pinned`
  → **1 passed**.
- `cargo clippy --offline -p mc189-sim -p mc189-render --all-targets -- -D warnings`
  → exit 0, clean.

Line numbers below are current-tree lines at audit time.

## A. I5 — mooshroom model (`model_mooshroom.rs` + `animal_cow_chicken` re-export)

### A1. Alpha-diff-0 / RGB-diff / new colours (independent PIL recount) — PASS

My own Pillow decode of `cow/cow.png` vs `cow/mooshroom.png` (both 64×32):

- **Alpha diff = 0 px**; alpha values ∈ {0,255} in both; opaque px
  **1637 = 1637**; bbox 0–63 / 0–31 in both. Alpha channel is identical,
  exactly as claimed (`model_mooshroom.rs:25-29`).
- **RGB diff = 1090 px** exactly. Transition counter reproduces the module
  table (`:32-40`) to the pixel: (63,48,36)→(160,15,16) ×529,
  (53,42,31)→(148,14,15) ×398, (67,53,37)→(168,16,18) ×111,
  (68,54,38)→(168,16,18) ×42, (52,41,30)→(146,14,15) ×1 (brown→red subtotal
  **1081**), plus 9 non-brown px: three greys at (41..43,4) → red, and six
  white/grey head-north px at (6,8),(7,8),(12,8),(13,8),(7,9),(12,9) → black.
  Pinks/hoof greys unchanged, matching `:42-47`.
- New opaque colours in mooshroom not in cow = **exactly 4**:
  (146,14,15)×1, (148,14,15)×398, (160,15,16)×532, (168,16,18)×153.
  Lost cow colours = the five browns + (201,201,201)/(255,255,255) (the six
  black-turned head px). This **refines spec §1.3's "5 new colours" to 4** —
  the module docs already record this correction (`:47-52`, incl. the exact
  529+2+1 / 111+42 splits reconciling the spec's 532/153 totals). Spec
  erratum, code/docs correct.

### A2. Cow-clone equivalence + caps-empty gate — PASS

- Builder (`model_mooshroom.rs:147-155`) is a true clone-by-construction:
  `cow_model()` mapped with only `texture: TEX_MOOSHROOM` swapped, `..p`
  carrying every other field. `mooshroom_pose` delegates to
  `model_cow_chicken::cow_pose` (`:161-163`).
- Test `cow_geometry_cloned_at_mooshroom_texture` (`:258-288`) is real, not
  cosmetic: it zips mooshroom vs cow parts and asserts **all 8 non-texture
  `PartBox` fields** (id, offset, size, tex_offset, pivot, rotation, mirror,
  layer — exhaustive against the `PartBox` definition at `model.rs:233-243`)
  plus `texture == TEX_MOOSHROOM` / cow `== TEX_COW`, no snout part, all
  layer 0. `mooshroom_pose_is_cow_pose` (`:349-394`) asserts `PartPose`
  equality over three (phase,yaw,pitch,scale) tuples, diagonal gait
  FL==BR / FR==BL at 0.65, and vertex-level leg-move/body-static behaviour.
  UV/fits pins (`:212-256`) hold the cow unfolds (head [0,0,28,14], body
  [18,4,44,28], legs [0,16,16,16], udder [52,0,12,7]).
- Caps-empty decision is sound and honestly gated (`:67-98`): my recount of
  the cow face-rect union (head/body/leg/horn/udder unfolds from the cow
  table) covers **1636/1637** mooshroom opaque px; the sole outside-face px
  is **(63,0)** pink (247,175,175), shared with cow, which lies **inside the
  udder unfold** [52,0,12,7] — so the unfold union covers **1637/1637 (100%)**
  and there is **zero unclaimed alpha** anywhere. Every cow face is 100%
  opaque on mooshroom except udder east/south (0%, attachment), identical to
  cow. Body-top rect (28,4,12,10) recounts to 74 new-red + 46 shared greys
  (23×(129,129,129), 18×(161,161,161), 5×(179,179,179)) — cow's grey patches,
  no distinct cap painting. Per §8.1 ("caps ship only if colour-supported,
  else ∅ + KD painted-only") the shipped `caps = ∅` is the correct gated
  outcome (§15 R-5), pinned by `caps_painted_only_no_mushroom_parts`
  (`:290-316`: no ids 29–31, count == 9).

### A3. §8.2 arbiter skip decisions documented per item — PASS

`model_mooshroom.rs:100-120` gives a per-item disposition for **every** §8.2
LOW item, and each matches its home-file record:

| §8.2 item | Disposition in tree | Verified |
|---|---|---|
| Cow udder (LOW) | cloned unchanged; `model_mooshroom.rs:60,109-110`; home `model_cow_chicken.rs:37` (incl. (63,0) stray) | PIL: (63,0) both textures |
| Horn tilt Rz∓0.35 (RECALL) | HIGH dims / LOW tilt, unchanged; `model_mooshroom.rs:57,110`; home `model_cow_chicken.rs:34` | table read |
| Chicken legs + col-36 line | recount 5 px, every candidate ≤1 painted face, not modelled; `model_mooshroom.rs:110-111`; home `model_cow_chicken.rs:43` | PIL: col36 rows3–7 = 5× pale yellow (224,204,105) |
| Sheep 2×6 strip / ears | recount 12 px both sheep textures, best ear candidate steals a body px, ears omitted; `model_mooshroom.rs:112-113`; home `model_pig_sheep.rs:30` | 2×6=12 arithmetic |
| Rabbit placements/hind-legs/44px remnant | recount 854/898 face-covered; `model_mooshroom.rs:114-115`; home header corrected 864→**854/898, 44px** (`model_rabbit_squid_bat.rs` diff is doc-lines only) | PIL: rabbit opaque 898 |
| Bat wing remnant | recount 107 px uncovered; `model_mooshroom.rs:115-116`; home `model_rabbit_squid_bat.rs:75` | table read |
| Baby head ×1.35 | `head_scale` field landed (I2) but 1.0 carried — §8.2 conditional on side-extent support, none produced; `model_mooshroom.rs:117-120`, pinned `head_scale==1.0` at `:374` | grep: no other species sets ≠1.0 |
| Squid / pig snout | capture-only per §8.2; `model_mooshroom.rs:116` | — |

All skips are evidence-gated ("fix only harness/extent-proven-wrong", §8.2;
no §11.2 captures exist in-tree to fix against) — no silent drops.
Doc nit (non-blocking): `model_cow_chicken.rs:54-57` still says the ×1.35
baby ratio "cannot be expressed", which I2's `head_scale` has made stale;
the mooshroom module docs state the current gated-skip correctly.

### A4. `MOOSHROOM_PARAMS` re-export + shear gate 359 — PASS (with notes)

- `animal_cow_chicken.rs:49`: `pub use crate::animals::{CHICKEN_PARAMS,
  COW_PARAMS, MOOSHROOM_PARAMS};` — the mooshroom const's single canonical
  home is `animals.rs:384-406`, whose fields match frozen §3.1 verbatim
  (96, 0.9×1.3, health 10, walk 0.21, panic 0.34, tempt/breed [296], Land,
  tex 64×32). **Note the prompt's flag:** the equality assert in
  `cow_chicken_params_match_canonical_and_mob_table` (`:145`) is now
  *tautological* — both names resolve to the same re-exported item, so it
  cannot detect drift. That is the F8 strength working as intended (no
  second home to drift from); the non-trivial pins in the same test
  (spawn_type 96, health, foods, tex, MOB_TABLE 0.9×1.3 at `:146-157`)
  carry the weight, plus `animals.rs`'s own param test.
- Shear gate: `try_shear_item` (`animal_pig_sheep.rs:98-104`, `ITEM_SHEARS
  = 359` at `:86`) is **sheep-only** — it delegates to `shear()`, which
  returns false for any non-sheep (`:73-76`). The mooshroom path does *not*
  go through it: `animals.rs:1787-1793` gates `item == Some(ITEM_SHEARS)`
  (`ITEM_SHEARS = 359`, `animals.rs:140`) + adult mooshroom →
  `MooshroomSheared{false}` + queued `Shear`, no persistent state (stays
  mooshroom, repeatable; §6.3/R-1). Correct separation; no cross-mode leak.

**A overall (I5): PASS.**

## B. I6 — spawn director (`animal_spawn.rs`) + horse arbiter doc-only

### B1. Frozen API signatures verbatim — PASS

`animal_spawn.rs:99-144, 518-541` matches §3.5 exactly:
`SpawnWorld{spawn_block_id(u16), spawn_biome_raw(u8), spawn_light(u8),
spawn_chunk_loaded(bool)}`; `SpawnCategory{Creature, WaterCreature,
Ambient}`; `SpawnEntry{kind, weight:u32, min_group:u8, max_group:u8}`;
`biome_spawn_list(biome_raw:u8, cat) -> &'static [SpawnEntry]`;
`spawn_category(kind) -> Option<SpawnCategory>` with **None for Mule /
SkeletonHorse / ZombieHorse** (`:142`, pinned in the coverage test);
`SpawnDirector::new(seed:i64)` / `tick(&mut self, a:&mut AnimalWorld,
w:&dyn SpawnWorld, player_pos:[f64;3], loaded_chunks:&[(i32,i32)]) ->
Vec<u32>`, own private `JavaRandom`. Module registered at `lib.rs:18`.

### B2. Algorithm / draw order — PASS

Read `tick` (`:535-630`) against §9.2 step-for-step:

1. **Eligible** (`eligible_chunks :454-473`): caller's list is copied,
   **sorted + deduped** (enforces the sorted-unique precondition rather
   than assuming it), filtered by `spawn_chunk_loaded` and 2D centre
   distance `(cx·16+8, cz·16+8)` ∈ **[24,128] inclusive**. Ring-boundary
   test pins centre-128 inclusive / beyond excluded (`:1048-1091`).
2. **Caps**: `caps = spawn_caps(eligible.len())` (`:545`, delegating to
   `entities.rs:789-797`, base/289 floor); live counts via `ids()` +
   `spawn_category` (`category_count :477-485`); `count >= cap ⇒ continue`
   *before any draw* for that category. Zero-draw at cap is pinned by
   `rng.raw_seed()` equality over 5 cap-0 ticks (`:1186-1200`) and the
   filled-creature-cap fixture (`:1202-1235`). (Cap is checked once per
   category attempt, so a group may overshoot within its tick — this is
   the §9.2 step-2→6 order; the seed-42 pin below codifies a 4-sheep
   group at creature cap 1.)
3. **Attempt draws** (`:558-563`): chunk `next_int_bound(n)`, x
   `next_int_bound(16)`, z `next_int_bound(16)`; empty biome list stops
   after exactly those three draws.
4. **Weighted pick** (`:565-572`, `weighted_pick :501-510`):
   `next_int_bound(Σw)`, first entry whose cumulative weight strictly
   exceeds the pick. Boundaries pinned (`:897-914`): plains picks
   0/11→Sheep, 12/21→Pig, 22→Chicken, 45/`total−1`→Donkey, `total`→None.
5. **Group** (`:573-581`): `min` with **no draw** when min==max, else
   `min + next_int_bound(max−min+1)`.
6. **Members**: leader validates at the attempt (x,z) (bat: y drawn at
   `:584-588`, after the group draw, before validation); **invalid leader
   aborts the attempt with no further draws** (`:589-592`). Members 1..group
   get **≤3 tries** each with fresh (x,z) (bat: fresh `next_int_bound(64)`
   y after x/z per try), first valid wins, failed members simply don't
   spawn (`:595-611`).
7. **Variants post-validation only** (`spawn_member :621-630` →
   `roll_variant :491-497`): Horse coat **`next_int_bound(7)` then markings
   `next_int_bound(5)`** (written order at `:493`, replicated against an
   independent stream with raw-seed equality in `:917-945`); Rabbit one
   `next_int_bound(7)` (0..=6, never killer 7); all other kinds (incl.
   Donkey) draw nothing and get (0,0) — `raw_seed` unchanged asserted.
   Spawn is adult `spawn_with_variant`, `species_scheduler` installed,
   `persistence_required=false` (`:624-628`); ids returned in spawn order.

- **Seed-42 first-tick pin** (`director_seeded_first_tick_pinned
  :1142-1183`) is a real hard-coded pin: ids [1,2,3,4], four Sheep at
  [-95.5,64,74.5] / [-91.5,64,79.5] / [-91.5,64,75.5] / [-85.5,64,65.5],
  (variant,markings)=(0,0) — any chunk/x/z/pick/group/member draw-order
  drift fails it. The 12-tick twin-run determinism test (`:1094-1140`)
  additionally pins persistence=false, scheduler installed, rabbit/horse
  variant ranges.

### B3. Validity gates — PASS

`validate_position :409-448` + helpers, per §9.3:

- Chunk-not-loaded rejects first (`:419-421`).
- **Land** (`land_feet_y :340-371`): top-down first non-air cell is the
  ground; snow layer **78 resolves to the cell below** for the ground-id
  check (`:348-355`), feet sit at first-non-air+1; feet+head cells must be
  air (`:360-365`); `spawn_light(feet) ≥ 9` (`:438-440`);
  `spawn_position_valid(true, dist3D)` with the position at the feet-cell
  centre (`:444-447`, constants 24/128 at `entities.rs:781-782`).
  Ground sets (`ground_allows :324-332`): default `{2}`; rabbit/horse/donkey
  `{2,12}`; mooshroom `{110,2}`. The 20-case kind×ground table test
  (`:948-1008`) covers all three sets + snow-over-grass/stone/sand, and
  tick-level fixtures cover light 8-vs-9, desert-sand, mushroom-mycelium,
  plains-on-mycelium rejection (`:1238-1325`).
- **Squid** (`squid_feet_y :375-392`): highest water cell (8/9) must be in
  **[46,62]** (out-of-band highest cell rejects immediately), cell above
  air-or-water, no light rule; band edges 45/46/62/63 pinned (`:1011-1023`)
  plus tick-level band spawn/reject (`:1328-1359`).
- **Bat** (`:423-434`): per-try `next_int_bound(64)` y (0..=63), feet+head
  air, `spawn_light ≤ 3`, 3D ring, **no ceiling rule** (no scan above the
  drawn cell). Light 0/3 pass, 4/15 fail; tick-level dark-cave spawn at
  light 3 / never at 4 (`:1360-1389`).

Observation (non-blocking): a land ground at the scan top (y=255) would
query feet/head at 256/257 — no test pins the build-limit edge. The trait
contract (`:95-98`) requires total impls returning air/0-style answers, so
this is an adapter obligation, not a director defect.

### B4. Biome table (61 ids, raw u8) — PASS

`ALL_BIOME_IDS :244-264` and the family match arms (`:269-302`) transcribe
§9.4. Spot-checked families against the spec text:

- **Plains/savanna** {1,129,35,36,163,164}: Sheep12·4, Pig10·4, Chicken10·4,
  Cow8·4, Horse5·2–6, Donkey1·1–3 — exact (`PLAINS_CREATURE :164-171`).
- **Desert** {2,17,130}: Rabbit10·1–3, Horse5·2–6, Donkey**2**·1–3 — exact.
- **Jungle-edge** {23,151}: **not ocelot-only** — Chicken10·4 + Ocelot2·1–2
  (`:215-218`); plain jungle {21,22,149} is Chicken-only with no ocelot.
  (Spec §9.4's HIGH shorthand "ocelot↔jungle/edge" is loose wording; the
  frozen table rows are unambiguous and the code follows them — ocelot
  appears in exactly {23,151}, pinned by the coverage test `:835-840`.)
- **Mushroom** {14,15}: Mooshroom8·4–8 **only** — exact (`:228`); pinned
  exactly-{14,15} in tests (`:829-834`).
- **Ocean** {0,10,24}: creature ∅, water Squid10·1–3, ambient bat — exact.
- **Dead** {8,9}: creature ∅, water ∅, ambient bat — exact (creature-empty
  families beach/river/ocean/dead all fall through to EMPTY, pinned `:853-858`).
- **Ambient**: Bat10·1–8 for **all 61** ids (`AMBIENT :238`, gated on
  `ALL_BIOME_IDS.contains`), empty for unlisted ids — exact, incl. the
  RECALL-LOW mushroom/ocean inclusion.
- Remaining families (forest+swamp sharing the forest set, birch = forest +
  rabbit appended, taiga/cold-taiga wolf rows, snow, extreme hills, mesa,
  roofed, river-water) all match §9.4 weights/groups; the coverage test
  (`:765-895`) machine-pins 61 unique ids, positive weights, sane groups,
  entry-kind↔category agreement, and never-natural kinds appearing nowhere.
  Table-order note: forest uses the plains order truncated
  (Sheep,Pig,Chicken,Cow), consistent with §9.4's plains listing order.

### B5. Stream independence (F5) — PASS

`director_draws_do_not_consume_animalworld_stream` (`:1392-1471`) exists and
proves both halves:

1. **Attempts**: a persistent pig+scheduler traced 30 ticks bit-identically
   with vs without a no-spawn director ticking before each tick — the
   director still draws its own stream every category attempt, so equality
   proves those draws never touch `AnimalWorld`'s stream.
2. **Spawns**: director desert spawns (rabbit/horse/donkey — variant draws
   on the director stream) on an unticked world leave the world stream
   untouched, proven by the following chicken's egg timer (one world-stream
   `next_int_bound(6000)` inside `spawn_with_variant`,
   `animals.rs:1050-1054`) being identical with/without director spawns.

The one documented exception is correctly scoped: a director-spawned
*chicken* would draw its egg timer from the world stream inside
`spawn_with_variant`, exactly as a caller-side `spawn()` does (F5-exempt in
§3.5; stated at `:74-77`). No goal/validation/variant draw touches the
world stream anywhere in `tick`.

### B6. Horse/wolf/ocelot arbiter — doc-only verified — PASS

Per-item disposition at `model_horse_wolf_ocelot.rs:78-108`, every claim
re-verified:

- **Chestnut 4627 header fixed**: YES — `:27-30` now reads six coats at
  4620 px with chestnut **4627 px, +7 at row 68 cols {2,3,4,51–54}**
  (replacing the old false "all 7 alpha-identical (4620)"). My PIL recount:
  black/brown/creamy/darkbrown/gray/white = 4620 each, chestnut = **4627**,
  brown↔chestnut alpha diff = exactly those 7 px at row 68 (alpha 1–2).
  The "18 files" saddle count was likewise corrected to 15+3 (`:37-38`).
- **(80,0) plate**: stays omitted (`:63` table, `:91-96` disposition) —
  cols80–115 rows0–11 recount **296/432 opaque** in brown (exact), ear-right
  unfold (80,1) already claims cols80–83 rows1–6, no recalled part claims
  the remainder; a plate box would double-sample claimed texels. No (80,0)
  part exists in `horse_model`.
- **Horse neck/muzzle/ears/tail**: placements stay RECALL LOW-MED — pixels
  pin sizes/UVs, not pivots; the ±15% tripwire exceedance is flagged for
  the I8 capture arbiter, not treated as proof (`:84-91`).
- **Wolf tail**: split stays (6,9,6)+(13,4,2); tail rect cols21–50 rows7–12
  recounts **180/180 opaque**, candidate splits alpha-identical over the
  same union, so §9.5's "only if extents discriminate" condition is not met
  and KD stands (`:97-100`). Tail droop already parameterised by
  `health_frac` in `wolf_model` (`:520-532`).
- **Ocelot snout**: stays omitted — cols0–15 rows10–15 recount **40 jagged
  opaque px** (exact; refines the older ~48px table estimate); FR/BR leg
  anomaly re-verified by recount: (8,16) rect opaque rows16–20, fully
  transparent rows21–23, while (0,16) is opaque throughout; dy=6 kept so
  feet reach the ground plane (`:103-108`).
- **No geometry changed**: `git diff -p HEAD` on the file shows only module
  doc hunks (chestnut/saddle sentences, the §9.5 disposition block), one
  doc-comment wording fix in `horse_model`'s header, and the added extent
  test — **zero `PartBox` builder rows touched**.
- **Extent pins** (`w6_arbiter_zero_pose_extents_pinned :1292-1347`, ran
  green): horse x[-10,10] y[0,36] z[-14.84,25] (**20×36×39.84**), wolf
  13×17.79×20.93, ocelot 10×19×19.65. Spot-recomputed from the builders:
  horse max-y = mane offset 24 + size 12 = **36** ✓; horse width = body
  offset −10, size 20 ✓; wolf max-x = tail offset −6.5, size 13 ✓; ocelot
  max-y = ear offset 15 + size 4 = **19** ✓. Doc aspects check:
  horse 20/36=.56, 39.84/36=1.11; wolf .73/1.18; ocelot .53/1.03 ✓.

**B overall (I6): PASS.**

## Overall R3 verdict: PASS

- **I5 (mooshroom): PASS** — alpha-identical/1090-px recolor recount exact,
  clone test exhaustive over all `PartBox` fields, caps-empty gate sound
  (1637/1637 unfold coverage, sole stray (63,0) inside udder unfold),
  §8.2 dispositions complete per item, re-export single-home (equality test
  tautological by construction — noted, harmless), shear gated at 359 via
  `interact`, not the sheep-only `try_shear_item`.
- **I6 (spawn director + horse arbiter): PASS** — frozen §3.5 signatures
  verbatim, §9.2 draw order exact (sorted/deduped eligible, [24,128] 2D
  centre, caps with zero draws at cap, table-order weighted walk, no-draw
  min==max groups, ≤3 member retries, leader-invalid abort, post-validation
  variant draws with horse coat(7)→markings(5) order), §9.3 validity gates
  for land (incl. snow-below, per-species ground sets, light≥9), squid band
  [46,62], and bat (light≤3, y≤63, no ceiling) all conformant and pinned,
  §9.4 61-id table exact (jungle-edge = chicken+ocelot, not ocelot-only;
  mushroom = mooshroom-only; ocean/dead creature-empty; bat in all 61),
  stream independence proven in both halves, horse arbiter genuinely
  doc-only (chestnut 4627, (80,0) plate, wolf tail, ocelot snout all
  documented with recount-exact evidence, builders untouched).

Non-blocking notes for the integrator (none affect the verdicts):
spec §1.3 "5 new colours" is 4 on the pixels (module docs already correct);
spec §9.4 HIGH-shorthand "ocelot↔jungle/edge" vs its own table (code follows
the table); stale "cannot be expressed" baby line at
`model_cow_chicken.rs:55`; land-scan build-limit edge untested (adapter-side
totality obligation). Full sim recount: **275 total including** the 12
`animal_spawn` tests (249 unit + 8 + 18 + 0 doc), all green; clippy
`-D warnings` clean for both crates.
