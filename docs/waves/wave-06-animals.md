# Wave 6 — Animals III reference (mooshroom · natural spawning · screenshot arbiter)

Status: **REFERENCE compiled from spec + tree, 2026-12-15 (I8 Batch B);
F2 staleness sweep Wave-7 I5 (play-side items below are LANDED).**
Counterparts: `docs/waves/wave-04-animals.md`, `docs/waves/wave-05-animals.md`.
Spec: `docs/waves/wave-06-spec.md` (§11.4 is this document's charter).
This pass transcribes **landed** tree state for the mooshroom, sounds,
spawn director, and harness tools; play-side items (§3.6 envs, natural
spawn wiring, pose-shot mode) landed with I7 (**Batch C**, W6 gate
PASS-WITH-EXCEPTIONS, `wave-06-verifier.md`) and are recorded as
landed below (W7-I5 sweep verified by grep of `play.rs`). Disagreement
between this doc and landed code is an R4 finding (spec §11.3/§11.4).

Sources (read this pass): canonical params `MOOSHROOM_PARAMS`
(`crates/mc189-sim/src/animals.rs:384-406`) + W4 consts (`:306-407`);
mooshroom interact outcomes (`animals.rs:926-932,1781-1807`); sounds
(`crates/mc189-sim/src/animal_sounds.rs`, this wave's I8 edit);
mooshroom model derivation (`crates/mc189-render/src/model_mooshroom.rs`
header); atlas allowlist (`crates/mc189-render/src/atlas.rs:266-318`,
43 sprites); spawn director (`crates/mc189-sim/src/animal_spawn.rs`
header + spec §9.2–§9.4); play envs (`crates/mc189-game/src/play.rs` —
§3.6 envs **landed W6 I7 Batch C**, grep-verified W7-I5:
`CASCADE_POSE_SHOT` parse + ready line, `CASCADE_POSE`,
`CASCADE_POSE_YAW_DEG`, `CASCADE_POSE_SHOT_EXIT_TICKS`,
`CASCADE_SPAWN_ANIMALS3`, `CASCADE_NATURAL_SPAWN` all present);
`sounds.json` key inventory probed directly (246 keys).

Confidence key: **HIGH** measured/pin-verified · **MED** recalled but
consistent with pixels/tree · **LOW/RECALL** memory-grade tripwires ·
**LANDED-I7 (W6 Batch C)** play-side items specced at W6 §10 and landed
by I7 in `play.rs` (W7-I5 wording).

---

## 1. Species table (all 15 kinds)

`AnimalKind` is now 15 kinds (`animals.rs:173-189`, spawn-id order in
`all()` at `:237-255`; mooshroom appended after wolf, spawn id 96).
AABB/health/foods copied from the canonical `SpeciesParams` consts
(single home, F8). Eye height = `height × 0.85`. Every kind:
`baby_scale=0.5`, `growth_ticks=24000` (mooshroom verified in its
const; W4/W5 kinds per `wave-05-animals.md` §1).

| Species | Spawn id | AABB W×H | Eye* | Health | Tempt | Breed | Texture(s) (runtime) | Core sounds† |
|---|---|---|---|---|---|---|---|---|
| Bat | 65 | 0.5 × 0.9 | 0.765 | 6 | — | — | 64×64 `entity/bat` | `mob.bat.{idle,hurt,death}` |
| Pig | 90 | 0.9 × 0.9 | 0.765 | 10 | 391, 392 | 391, 392 | 64×32 `entity/pig/pig` (+saddle) | `mob.pig.say` / `mob.pig.death` |
| Sheep | 91 | 0.9 × 1.3 | 1.105 | 8 | 296 | 296 | 64×32 `entity/sheep/sheep` (+fur) | `mob.sheep.say` (+`shear`) |
| Cow | 92 | 0.9 × 1.3 | 1.105 | 10 | 296 | 296 | 64×32 `entity/cow/cow` | `mob.cow.{say,hurt}` |
| **Mooshroom** | **96** | **0.9 × 1.3** | **1.105** | **10** | **296** | **296** | **64×32 `entity/cow/mooshroom`** | **cow keys (zero own keys)** |
| Chicken | 93 | 0.4 × 0.7 | 0.595 | 4 | 295, 361, 362 | 295, 361, 362 | 64×32 `entity/chicken` | `mob.chicken.{say,hurt,plop}` |
| Squid | 94 | 0.95 × 0.95 | 0.8075 | 10 | — | — | 64×32 `entity/squid` | **none — silent (HIGH)** |
| Wolf | 95 | 0.6 × 0.8 | 0.68 | 8 | — | — | 64×32 wolf ×4 (+collar) | `mob.wolf.bark`‡ / `hurt` / `death` |
| Ocelot | 98 | 0.6 × 0.8 | 0.68 | 10 | 349, 460 (sneak) | 349, 460 (tamed) | 64×32 cat skins ×4 | `mob.cat.{meow,hitt,hiss}`§ |
| Horse | 100 | 1.4 × 1.6 | 1.36 | 20 | 396 | 296, 353, 260, 322, 396 | 128×128, 7 coats | `mob.horse.{idle,hit,death}` |
| Donkey | 100 | 1.4 × 1.6 | 1.36 | 20 | 396, 322 | 322, 396 | 128×128 `entity/horse/donkey` | `mob.horse.donkey.{idle,hit,death}` |
| Mule | 100 | 1.4 × 1.6 | 1.36 | 20 | — (sterile) | — | 128×128 `entity/horse/mule` | shares plain horse |
| Skeleton horse | 100 | 1.4 × 1.6 | 1.36 | 15 | — | — | 128×128 `entity/horse/horse_skeleton` | `mob.horse.skeleton.{idle,hit,death}` |
| Zombie horse | 100 | 1.4 × 1.6 | 1.36 | 20 | — | — | 128×128 `entity/horse/horse_zombie` | `mob.horse.zombie.{idle,hit,death}` |
| Rabbit | 101 | 0.6 × 0.7 | 0.595 | 3 | 391, 396, 37 | 391, 396 | 64×32, 8 skins | `mob.rabbit.{idle,hurt,death}` |

\* `height × 0.85` rule. † Normative full table is
`animal_sounds.rs` module doc (§3); no audio playback (Wave 72).
‡ Wolf Ambient FALLBACK/MED. § Ocelot Died FALLBACK/LOW; key is
`mob.cat.hitt` (double-t).

---

## 2. Mooshroom (Wave 6, I3 sim + I5 model)

- **Kind/params (HIGH, §3.1 frozen, landed):** `MOOSHROOM_PARAMS`
  (`animals.rs:384-406`): spawn 96, 0.9×1.3, health 10, walk 0.21,
  panic 0.34, tempt/breed wheat 296, `fall_clamp 0.0`, `baby_scale
  0.5`, Land mover, tex 64×32, no variant (`variant`/`markings`
  always 0), scheduler row = cow row (§7.2, I4).
- **Texture (HIGH, PIL-decoded §1.3 + I5 recount):**
  `entity/cow/mooshroom.png` 64×32, 1637 opaque px, alpha
  byte-identical to `cow.png` (0 alpha-diff px); 1090 px pure
  recolor browns→reds ((160,15,16)×532, (148,14,15)×398,
  (168,16,18)×153; greys/pinks unchanged). 1.8.9 = **red mooshroom
  only** (brown variant + lightning conversion are 1.13+, deferred).
  Atlas: 43 sprites (`entity/cow/mooshroom` inserted sorted), still
  7×7/1024².
- **Model (I5, derivation-gated):** `mooshroom_model()` clones the cow
  table at `TEX_MOOSHROOM` (9 parts, value-pinned). Mushroom caps
  (`PART_MUSHROOM_1..3`): **painted-only, caps = ∅ (KD)** — the §8.1
  gate found no colour-supported cap rects (no unclaimed alpha), so
  no cap boxes ship; acceptable gated outcome per §15 R-5. Revisit
  only if the §11.3 arbiter extent-proves the omission wrong (C2).
- **Interacts (I3 §6.3, first-match after sheep-shear, before
  bucket/cow; confidences frozen there):**
  - shears 359 + adult ⇒ `MooshroomSheared{consume:false}`, queues
    `Shear{id}`; **stays a mooshroom, no persistent state,
    repeatable** (drops 5× red mushroom 40 are the caller-side item
    outcome; MED, §15 R-1 overrides the W4 "shear⇒cow" sketch).
    Baby ⇒ `None`. No regrow timer (documented simplification KD).
  - bowl 320 + adult ⇒ `Stewed{consume:true}`, queues `Milked{id}`
    (stew 282 caller-side; HIGH). Baby ⇒ `None`.
  - bucket + mooshroom ⇒ `NotApplicable` (cow-only category, frozen).
  - wheat 296 falls through to the existing foods path (zero new code).
  Item ids frozen §3.2: `ITEM_BOWL=320`, `ITEM_RED_MUSHROOM=40`,
  `ITEM_MUSHROOM_STEW=282` (`animals.rs:149-151`).

---

## 3. Sounds — Wave-6 additions (I8 §11.1)

`sounds.json` re-probed 2026-12-15: **246 keys, zero
`mob.mooshroom.*` / `mob.mushroom.*` keys** (cow = exactly
`mob.cow.{say,hurt,step}`). Mooshroom therefore shares the cow keys
(HIGH). Full mooshroom row of the 15×11 grid (normative table in
`animal_sounds.rs`):

| Event | Mooshroom | Basis |
|---|---|---|
| Ambient | `mob.cow.say` | key DIRECT, assignment FALLBACK/MED |
| Hurt | `mob.cow.hurt` | key DIRECT, assignment FALLBACK/MED |
| Died | `mob.cow.hurt` | FALLBACK/MED (mirrors cow; no `mob.cow.death`) |
| Attack | `mob.cow.hurt` | derived: attacker's Hurt key (§11.1) |
| Born | `mob.cow.say` | derived: Ambient key of embedded kind |
| GrownUp | `mob.cow.say` | derived: Ambient key |
| Milked (stew) | `mob.cow.say` | FALLBACK/MED (bowl queues `Milked`) |
| Shear | `mob.cow.say` | FALLBACK/LOW (shear queues `Shear`; drops are item outcome, not sound) |
| LayEgg / Bucked / Tamed | — | None (chicken / horse-family only) |

Table pins: 97 non-None cells (was 89; mooshroom adds 8, all cow
keys, distinct-key count unchanged at 36); absent-prefix pins now
include `mob.mooshroom.`/`mob.mushroom.`. Tests:
`cargo test -p mc189-sim --lib animal_sounds` (9 tests).

---

## 4. Natural spawning (I6 sim + I7 wiring landed, W6 Batch C)

- **Director (landed):** `crates/mc189-sim/src/animal_spawn.rs` —
  `SpawnWorld` probe trait, `SpawnCategory`, `SpawnEntry`,
  `biome_spawn_list(biome_raw: u8, cat)`, `SpawnDirector::new(seed)`
  with its own `JavaRandom` (F5). Algorithm/draw order §9.2,
  validity §9.3, **frozen biome table §9.4** (61 biome ids in 19
  families; membership restrictions HIGH, weights/groups
  RECALL-LOW-MED, tests pin the table). Sim has no worldgen dep
  (F4) — the table is raw-`u8`-keyed in sim.
- **Play wiring (LANDED-I7, §10.2):** `CASCADE_NATURAL_SPAWN=1`
  (default OFF, D-a) ⇒ director `new(seed^0x53504157)` (`play.rs`
  `spawn_director: natural_spawn.then(|| SpawnDirector::new(seed ^
  0x5350_4157))`, grep-verified W7-I5), `SpawnWorld` adapter over
  `VoxelWorld`, walk-bounds rect from the loaded-desired chunk set.
  Live-verified W6-T2 (`wave-06-t2.md` §2: 12 logged in-ring spawns,
  PASS on log/probe evidence).
- HIGH rows: mooshroom↔mushroom-field only `{14,15}` (mooshroom
  8·4–8, ground {110 mycelium, 2 grass}), ocelot↔jungle/edge,
  squid↔water (ocean+river, y∈[46,62]). Never natural: mule,
  skeleton/zombie horse, killer bunny (category `None`).

---

## 5. Environment hooks

Landed (W4/W5, unchanged): `CASCADE_SPAWN_ANIMALS`,
`CASCADE_SPAWN_ANIMALS2`, `CASCADE_TEMPT_ITEM`,
`CASCADE_ANIMAL_VARIANT/MARKINGS`, `CASCADE_ANIMALS_LOG`.

LANDED-I7 (W6 §3.6/§10, Batch C — in `play.rs`, grep-verified W7-I5;
pose-shot parse/ready line in `PlayApp::new()`, `pose_override` in the
render loop):

| Env | Meaning |
|---|---|
| `CASCADE_POSE_SHOT=<kind>:<adult\|baby>` | spawn one posed specimen (15 lowercase kinds; unknown ⇒ off+log) |
| `CASCADE_POSE=<idle\|walk\|graze\|sit\|hang\|fly\|swim>` | pose override applied in the render loop |
| `CASCADE_POSE_YAW_DEG=<f32>` | specimen yaw in degrees |
| `CASCADE_POSE_SHOT_EXIT_TICKS=<u64>` | ticks until exit (default 40, 0 = never) |
| `CASCADE_SPAWN_ANIMALS3=1` | mooshroom showcase-III (adult+baby) |
| `CASCADE_NATURAL_SPAWN=1` | §4 director on (default off, D-a) |

Ready line (spec §10.3): `cascade-pose-shot: ready kind=.. pose=..
yaw=..` on stderr. The harness (§6) parses exactly this.

---

## 6. Screenshot arbiter harness (§11.2/§11.3, I8 Batch B)

- **`tools/pose_shot.py`** — per shot: launch the release binary
  own-process with §3.6 envs (`--exit-ticks` default 400 so capture
  finishes before natural exit), wait for the ready line, sleep
  `--present-delay` (default **1.6 s**, added W7-I5: the ready line
  precedes the first present on a contended display — W6-T2 measured
  ≥19/55 defective stock captures at delay≈0, a 1.5 s delay runner
  fixed all 55; pid-match discipline unchanged), resolve
  the window **by pid match only** (foreign windows never touched),
  capture with `import -window`, await natural exit, save
  `/tmp/opencode/pose-shots/<kind>_<age>_<pose>_yaw<deg>.png`.
  Frozen set (§11.2): 15 kinds adult/idle/yaw{0,90} (30) + babies
  pig/sheep/cow/mooshroom/chicken/rabbit/horse idle/yaw90 (7) +
  walk pig/cow/horse/wolf (4) + graze sheep/horse/rabbit (3) +
  sit wolf/ocelot (2) + bat hang/fly (2) + squid swim (1) +
  cow/mooshroom yaw{45,180,270} (6) = **55** (spec text says
  "≈47"; the enumerated list is normative — §9 M-1).
  No display ⇒ non-zero exit (2), §11.3b Rust-extent fallback
  labelled. `--self-test`: pure-function checks (set/env/filenames/
  ready-line parsing), no binary/display needed.
- **`tools/compare_animals.py`** — writes
  `docs/waves/wave-06-pose-report.md`: centre-ROI mask (dist>24
  from **both** scene backgrounds — median of ROI top-3 rows
  (sky) and bottom-3 rows (ground), Wave-7 §8 I5 replacing the W6
  corner-median), aspect = bbox w/h vs frozen memory table
  ±15% (front/side: pig .71/1.14, sheep .48/.95, cow .50/.69,
  mooshroom .50/.69, chicken .43/.50, rabbit .55/.9, horse-family
  .45/1.5, wolf .5/1.1, ocelot .45/1.0, squid .9/.8, bat .8/.7 —
  RECALL-LOW tripwire) + palette (species runtime texture top-5
  colours × shading {1,.8,.6,.51} ±12, PASS ≥0.50 mask px).
  Per-kind PASS/FAIL/LIMIT. `--self-test`: synthetic PNGs via a
  stdlib writer, read back through the stdlib decoder, PASS/FAIL/
  LIMIT cases.
- **§11.3b fine arbiter (I5/I6 Batch C2, not I8):** Rust zero-pose
  projected extents vs the same table — where part fixes get teeth.
  Landed W6 Batch C2; re-run live by W6-T2 (3 passed,
  `wave-06-t2.md` §4).

Status (W7-I5 sweep): both self-tests PASS (`pose_shot.py`
40 checks incl. present-delay default/explicit-0;
`compare_animals.py` 18 checks incl. two-tone scene-bg + F1
`horse_black` synthetics); texture palettes verified against the
real tree (mooshroom top colour (160,15,16), cow (63,48,36) — the
§1.3 recolor). **Live captures LANDED W6 via the T2 delay runner**
(§3.6 envs landed I7 Batch C; 55/55 tool-OK PNGs in
`/tmp/opencode/pose-shots-w6/` — `wave-06-t2.md` §1.2). The stock
harness at delay≈0 measured **≥19/55 defective** first-pass
captures on the contended display (foreign-window content at
identical geometry; pid-match ≠ content guarantee) — fixed in-tree
by W7-I5's `--present-delay` (default 1.6 s). The W6
`compare_animals.py` §11.3a run printed FAIL ×15, **artefact-proven**
(corner-median mask = whole ROI, 94–100% of ROI px) — addressed
tool-side by W7-I5 (scene backgrounds + F1 `horse_black` palette;
F1 measured verdict-neutral, LOW, `wave-06-t2.md` §1.3); a W7
re-run is reported in `wave-07-pose-report.md`.

Recorded W6 arbiter verdicts (pointer: `wave-06-t2.md` §1.3/§4/§5;
§11.3b Rust zero-pose extents are the working fine arbiter):

| Kind / LOW item | Verdict (wave-06-t2.md) |
|---|---|
| cow (udder slab) | **CONFIRMED-OK** — pink udder flush under rear belly |
| chicken (legs + col-36 line) | **CONFIRMED-OK** legs / omission stands |
| sheep (2×6 strip / ears omitted) | **CONFIRMED-OK** ears / **LIMIT** strip (unobservable from side) |
| horse (neck/muzzle/ears/tail + (80,0) plate) | **WRONG-EXTENT** by ±15% tripwire (front .56 vs .45 **+24%**, side 1.11 vs 1.50 **−26%**; screenshot side ~1.15 corroborates Rust) — parts present; geometry revisit is the W7-I3 evidence-gated item |
| rabbit (44 px remnant omitted) | **CONFIRMED-OK** |
| bat (107 px remnant omitted) | **LIMIT** — all 4 bat shots too small/lip-occluded to assess |
| other kinds (§11.3a front/side/palette) | FAIL ×15 as printed = tool/scene artefact (whole-ROI mask), not evidence against the animals (`wave-06-t2.md` §1.3) |
| natural spawn live | **PASS** log/probe (12 in-ring spawns) / **LIMIT** screenshot (occlusion) (`wave-06-t2.md` §2) |

---

## 7. Doc corrections landed this wave (§11.4, text only)

- `model_rabbit_squid_bat.rs` header: rabbit coverage 864/898 →
  **854/898**, remnant 34 px → **44 px** (6 px rows9–10 cols32–35 +
  28 px row31 strip + 10 bounding-corner px at rows15/20/24 on the
  shin/haunch/foot unfolds; R3 §A1 recount). No geometry change.
- `model_horse_wolf_ocelot.rs` header: alpha sentence already
  carries the chestnut caveat (**4627 px, +7 at row68
  cols{2,3,4,51–54}**; six other coats 4620 — landed by I6 C2);
  this pass fixes the remaining wording: "`horse/` holds 18 files"
  → "**15 files + 3 armor files**" (both occurrences).

---

## 8. Known limitations / KD pointers (canonical list = D2)

Mooshroom semantics MED (drops-5-red, stays-mooshroom, no-bucket,
no regrow timer — §15 R-1); caps painted-only ∅ (§15 R-5); spawn
weights/groups/sand+mycelium allowances RECALL-LOW-MED (§15 R-2);
bat no-ceiling rule + y≤63 (KD); water cap 5 (tree value, §15 R-6);
arbiter aspects RECALL-LOW ±15% tripwire (§15 R-7); love hearts
skipped (no particle system). Per-species LOW placements carried
from W4/W5 unchanged pending the §11.3 arbiter (§11.3b extents).

## 9. Mismatch register (spec vs tree)

- **M-1 (spec arithmetic):** §11.2 says "≈47" shots; its own
  enumerated set sums to 55. Harness implements the enumeration
  (55). R4 to confirm.
- **M-2 (tree breakage, observed 2026-12-15):**
  `crates/mc189-sim/tests/animals_wave5.rs:156` fails to compile
  (`AnimalTickInput` missing `walk_bounds`, I3 §3.3 append). Not in
  I8's edit scope; owner I3/I4 (Batch-C successor work, §7.3). Sim
  **lib** tests (incl. all `animal_sounds`) pass; integration
  targets blocked until fixed.
- **M-3 (kind-token spelling) — RESOLVED/verified (W7-I5):** play.rs
  `POSE_KIND_TOKENS` (15 lowercase tokens, snake_case
  `skeleton_horse`/`zombie_horse`, pinned by
  `pose_shot_token_table_15_kinds_and_garbage`) exactly matches the
  harness `KINDS` in `tools/pose_shot.py` — no mismatch, no fix owed.
