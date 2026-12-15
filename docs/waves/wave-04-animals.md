# Wave 4 — Animals reference / runbook (pig · sheep · cow · chicken)

Status: **REFERENCE compiled from spec + tree, 2026-12-14.** Sources:
`docs/waves/wave-04-spec.md` (§5–§11 normative; §12–§13 sketches) and tree
reads of `crates/mc189-sim/src/entities.rs` `MOB_TABLE` (lines 349–557).
This doc is I8's deliverable per spec §10. It transcribes spec candidate
tables; where I5/I6 in-code derivation tables are not yet in tree, it says
so instead of presenting recalled dims as resolved (spec §10: "Transcribes
I5/I6 in-code tables; disagreement = R4 finding" — see Mismatch Register).

Tree state at writing: **no** `crates/mc189-sim/src/animal*.rs`,
`crates/mc189-render/src/model*.rs`, or `CASCADE_*ANIMAL*` /
`CASCADE_TEMPT_ITEM` matches in `crates/` (glob/grep verified). I1–I6 and
I7 are therefore **pending in tree**; everything below describes the
frozen spec contract they must land against, except `MOB_TABLE` sizes
and the pre-existing goals, which are verified present.

Confidence key (spec usage): **HIGH** pin/file-verified · **MED-HIGH /
MED** alpha-bbox-supported · **LOW** recalled, unresolved · **RECALL**
from memory, not independently verified this pass.

---

## 1. Species table (Wave 4)

`AnimalKind { Pig, Sheep, Cow, Chicken }`, spawn ids 90..93 (spec §5).
AABB width×height from `MOB_TABLE` (`entities.rs:476-499`), **verified
against tree this pass — spec §1.1 and tree agree exactly, no mismatch.**
`MOB_TABLE` is frozen (spec F2): implementers copy, never edit.

| Species | Spawn id | AABB W×H (blocks) | Eye height* | Health | Baby scale | Tempt foods (item ids) | Fall clamp | Texture (runtime, 64×32) |
|---|---|---|---|---|---|---|---|---|
| Pig | 90 | 0.9 × 0.9 | 0.765 (=0.9×0.85) | 10 RECALL-HIGH (§7) | 0.5 (§5) | 391 carrot, 392 potato (§7) | 0 (none) | `entity/pig/pig.png` |
| Sheep | 91 | 0.9 × 1.3 | 1.105 (=1.3×0.85) | 8 RECALL-HIGH (§7) | 0.5 (§5) | 296 wheat (§7) | 0 (none) | `entity/sheep/sheep.png` + `entity/sheep/sheep_fur.png` (wool overlay) |
| Cow | 92 | 0.9 × 1.3 | 1.105 (=1.3×0.85) | 10 RECALL (§8) | 0.5 (§5) | 296 wheat (§8) | 0 (none) | `entity/cow/cow.png` |
| Chicken | 93 | 0.4 × 0.7 | 0.595 (=0.7×0.85) | 4 RECALL (§8) | 0.5 (§5) | 295 wheat seeds, 361 pumpkin seeds, 362 melon seeds (§8) | 0.12 (`vel_y ≥ −0.12` falling, §5/§8) | `entity/chicken.png` |

\* Eye height: spec §1.1 states "Eye height = `height*0.85` except
Player/Enderman (weakest data, file says so — kept)." Values above are
that rule applied to the verified `MOB_TABLE` heights. **Flag:** the
`eye_height` computation site in `entities.rs` was not re-read in the
final verification pass (server restart interrupted it); treat the rule
as spec-sourced, re-confirm against `entities.rs` when I3 lands.

Item ids: raw 1.8.9 ids as sim consts (spec §1.4) — `items::ITEMS` is an
empty stub (items.rs:29), there are no spawn eggs (egg item 383 absent).
Confidence HIGH per spec §1.4 ("pin-verified against the 1.8.9 id
table"); registry table proper is Wave 39+ scope. Wheat 296, wheat
seeds 295, carrot 391, potato 392, melon seeds 362, pumpkin seeds 361.
Golden carrot 396 and other Wave-5 foods appear only in §12 sketches.

Speeds (spec §2/F7 — goal-native blocks/tick displacement, **RECALL-LOW
candidates, tests assert direction/displacement not exact speed**):
walk ≈0.20–0.24, tempt ≈0.25, panic ≈0.33–0.38. Per-species
`SpeciesParams.walk_speed/panic_speed` values are I5/I6's to pin inside
those bands (spec §5 `SpeciesParams` struct). Do not quote exact
per-species speeds from this doc — none are frozen in spec.

### 1.1 Drops (RECORDED, NOT IMPLEMENTED Wave 4)

Spec §10, RECALL-HIGH, explicitly "not implemented Wave 4":

| Species | Drops (recorded) |
|---|---|
| Pig | porkchop 319 |
| Sheep | mutton 423 + wool 35 |
| Cow | beef 363 + leather 334 |
| Chicken | chicken 365 / feather 288 / egg 344 |

Wave-4 sim emits `Died` events only — "no drops/particles Wave 4 — KD"
(spec §5.7). Chicken eggs in Wave 4 are event-only (`LayEgg`, §5.6);
no item entity until Wave 5.

### 1.2 Baby scale

- Sim AABB ×0.5 (`height*(baby?0.5:1)` in the §5 tick bridge mirror;
  width likewise per §6 "halved AABB"). Documented approximation:
  "1.8.9 baby hitbox data weak; Wave 6 verifies" (spec §5).
- Render: I2 pose `scale`, species tables supply head ratio, default
  ×1.35 head parts — approx, KD (spec §5). Per-species baby head ratios
  are I5/I6 derivation-gate outputs, **pending in tree**.
- `FollowParent` is wired for babies but `parent_pos=None` Wave 4
  (spec §5.1/§6.4) ⇒ inert until Wave 5 breeding. `is_baby/love_ticks`
  live in `AiContext`, not on `Entity` (spec §1.1).

## 2. Model parts + confidence (per species)

Textures are runtime-only from the prepared tree
`local-assets/vanilla-1.8.9/assets/minecraft/textures/entity/`
(142 PNGs, never committed, spec F1/§1.5). Wave-4 allowlist (I1):
exactly `entity/chicken`, `entity/pig/pig`, `entity/sheep/sheep`,
`entity/sheep/sheep_fur`, `entity/cow/cow` — 5 sprites, all 64×32.
Part dims below are spec §7/§8 **candidate** (recalled MCP-style) tables
with spec-time alpha-bbox evidence. **Resolved dims: PENDING** — the
§7/§8 derivation gate (each I5/I6 file's own decode + unfold arithmetic
must fit 64×32, or the axis-swap/overflow resolution is written down)
has no in-tree table yet at writing. R3 enforces; Wave 6
screenshot-compare is the pixel-parity arbiter (spec §13). Do not treat
LOW rows as ship-ready geometry.

Coordinate convention (spec §4): ground-up model pixels, origin at feet
centre, +z front at yaw 0, +y up; builder converts px/16 to blocks.

### 2.1 Pig (`pig_model()`, I5 — pending)

| Part | Size px (W×H×D as spec'd) | Tex off | Conf. | Evidence (spec §7) |
|---|---|---|---|---|
| Head | 8×8×8 | (0,0) | MED-HIGH | alpha top+bottom cols8–23 rows0–7, sides cols0–31 rows8–15 = exact 8³ unfold |
| Snout | 4×3×1 | (16,16) | LOW | alpha rows16–19 cols16–21 consistent; recalled dims |
| Body | 10×10×16 | (28,8) | **LOW — conflict** | recalled unfold 52×26 **overflows** 64×32 at (28,8); alpha body bbox cols28–63 rows8–31 (36×24) fits (10w × 16h × 8d) ⇒ axis-swap hypothesis; I5 MUST resolve |
| Legs ×4 | 4×6×4 | (0,16) shared | MED-HIGH | alpha top cols4–11 rows16–19, sides cols0–15 rows20–25 = 4×6×4 unfold; pivots (±3,·,±5) recalled |

Height sanity: pig model top ≈16px = 1.0 block vs AABB 0.9 —
model-overhang is vanilla-like, KD-noted (spec §7). Saddle texture
`pig/pig_saddle.png` is collected Wave 5, not Wave 4 (§1.5).

### 2.2 Sheep (`sheep_model(sheared)`, I5 — pending)

| Part | Size px | Tex off | Conf. | Evidence (spec §7) |
|---|---|---|---|---|
| Head | 6×6×8 | (0,0) | MED | alpha top cols8–19 rows0–7, sides cols0–27 rows8–13 |
| Body core | 10×16×20 cand. | (28,8) | LOW | alpha bbox cols28–55 rows8–29 (28×22); recalled unfold overflows — resolve like pig body |
| Legs ×4 | 4×12×4 | (0,16) shared | MED-HIGH | alpha sides rows20–31 cols0–15 ⇒ dy=12 |
| Wool body/head | core +2/axis (+1/side) | same offsets on `sheep_fur` | LOW | fur alpha head sides rows6–11 cols0–23; body fur bbox cols28–55 rows8–29; I5 derives wool offsets from fur alpha |
| Ears | small boxes, head sides | — | LOW | recalled; include only if alpha supports, else omit + KD |

Wool overlay parts are `layer=1` on `entity/sheep/sheep_fur`, omitted
when `sheared` (spec §7). Height sanity: legs 12 + body rise ⇒ top
≈21px ≈1.3 blocks ✓ AABB (spec §7). Sheep-only extras: `Graze` goal
(§6.8, §3 below) and `shear()` stub hook (§7: sets `sheared`, emits
`AnimalEvent::Shear` via I3 tick; real shear interaction Wave 5).

### 2.3 Cow (`cow_model()`, I6 — pending)

| Part | Size px | Tex off | Conf. | Evidence (spec §8) |
|---|---|---|---|---|
| Head | 8×8×8 | (0,0) | MED | alpha head+horns rows0–13 cols0–27 (eyes rows9–13) |
| Horns ×2 | 1×3×1 | (22,0) area | LOW | grey px cols22–25 rows0–3; base rotZ ∓0.35 recalled |
| Body | 10×20×14 cand. | (18,4) | LOW | alpha bbox cols18–61 rows4–31 (44×28); unfold-fit to resolve (as §7) |
| Legs ×4 | 4×12×4 | (0,16) shared | MED-HIGH | alpha top rows16–19 cols4–11, sides rows20–31, hoof-dark row31 |
| Udder | 6×4×6 cand. | (52,0) area | LOW | pink px cols52–57 rows0–6 + cols30–35 rows26–31 |
| Muzzle | part of head front | (0,8)ish | LOW | pink px rows7–13 cols2–4, 15–17 |

### 2.4 Chicken (`chicken_model()`, I6 — pending; LOW throughout)

| Part | Size px | Tex off | Conf. | Evidence (spec §8) |
|---|---|---|---|---|
| Body | 6×8×6 | (0,9) cand. | LOW | alpha rows9–14 cols6–17 top; rows15–22 cols0–23 sides |
| Head | 5×6×5 | (0,0) | LOW | alpha rows0–8 cols3–22 tangled w/ beak; recalled pivots |
| Beak | 4×2×1 | (14,4) cand. | LOW | orange px rows0–7 cols14–17 region |
| Wattle | 2×2×1 | (14,7) cand. | LOW | red px below beak rows4–8 |
| Wings ×2 | 1×4×6 | (0,22) cand. | LOW | side alpha rows15–22; pivot at body sides for flap |
| Legs ×2 | 1×3×1 | (17,13) cand. | LOW | thin alpha cols28–29 rows13–22 (unfold tangled w/ body) |

Chicken poses (spec §8): wing flap `wing_roll = sin(tick·0.6)·0.9 rad`
only while `state.falling`, else 0; peck = intermittent `head_pitch`
dips (0.5 rad, ~every 60–180 ticks via tick hash, deterministic, no rng
in render). Egg timer: init `6000+rng.next_int_bound(6000)` at spawn ⇒
`LayEgg` event + reset at 0; test hook `debug_set_egg_timer` (I6 file).
Height: legs 3 + body 8 ⇒ top ≈11px = 0.69 ✓ AABB 0.7 (spec §8).

## 3. AI summary (all species unless noted)

Scheduler factory `species_scheduler()` (spec §6), priority order
index 0 first, reusing existing `entities.rs` goals where they fit:

1. `Swim` (existing) — all species; bridge liquid drag (§5.3) does the
   rest. **Pre-existing in tree** (spec §1.1: sets `vel_y=0.12`).
2. `Panic` (existing; speed from params; 30-tick window candidate,
   frozen after R3 — spec §5.6).
3. `Tempt` (existing; foods from params, `stop_dist=2.0`; needs
   caller-set `held_item`+`target`).
4. `FollowParent` (existing; babies only; inert Wave 4, see §1.2).
5. `WanderLand` (**new**, I4): MOVE; `on_ground && !in_water`; heading
   re-picked every 40–120 ticks; **rejects headings where
   `ahead_blocked`** (solid-or-liquid 2-ahead probe — water-edge
   avoidance); re-picks on `collided_horizontally`; 1-block ledges via
   jump assist. Existing `Wander` stays for hostiles — do not edit it.
6. `IdleLook` (**new**, I4): LOOK; random `head_yaw_add/head_pitch`
   every 40–100 ticks while idle.
7. `WatchClosest{6.0}` (existing).
8. `Graze` (**new**, I4 — **sheep only** via factory flag): LOOK;
   active 40–100 ticks when `standing_on_grass`, `head_pitch=0.85`;
   entry cooldown ≥600 ticks candidate.

Tick bridge essentials (spec §5, frozen numbers): gravity
`vy=(vy−0.08)*0.98` pre-move (chicken clamped), temp-`PlayerBody`
mirror into `collision::move_entity` (never fork collision), liquid
`vy=vy*0.8−0.02` post-move when in water, jump assist
(`collided_horizontally && on_ground` + move goal ran ⇒ next tick
`vel_y=0.42`), `on_ground ⇒ vel_y=0`, 0.005 snap. `walk_phase +=
horiz_dist * 5.2` (candidate). Despawn reuses `can_despawn`
(dist>128 instant; exactly one `next_int_bound(800)` draw iff
`!persistent && 32<dist≤128`; never ≤32 — RNG contract load-bearing,
I3 must not change it, spec §1.1/F2). Debug-spawned animals get
`persistence_required=true` so the showcase doesn't vanish (§5.7).

Pre-existing goals verified present in spec §1.1 inventory (`Swim`,
`Panic`, `Wander`, `WatchClosest`, `Tempt`, `Mate`, `FollowParent`,
`AvoidEntity`, targets `HurtByTarget`/`NearestAttackable`).

## 4. Environment hooks (play.rs integration, I7)

All three hooks are **I7 Batch-C work, pending in tree** — not yet
implemented at writing (grep-verified absent from `crates/`). Spec §9
is explicit: I7 starts only after the Wave-3 FIXC2 hand fix lands
(hard gate, spec §0/§16 R-3). "Implemented by I7 later in wave" below
means: specified now, code arrives in Batch C. None of the three is
spec-optional or deferred to Wave 5/6.

| Env var | Spec (§9) semantics | Status |
|---|---|---|
| `CASCADE_SPAWN_ANIMALS=1` | `spawn_animals:bool`; on spawn: pig, sheep, cow, chicken + baby pig at ±2.5/±5-block offsets around `[8.5, spawn_y, 8.5]`, Y = first solid below (`surface_y` helper); `persistence_required=true` | **Pending — I7 Batch C** (gated on FIXC2 landing) |
| `CASCADE_TEMPT_ITEM=<id>` | `tempt_item: Option<u16>` passed to `animals.tick(...)`; parse-fail ⇒ `None`. Debug-showcase affordance because the hotbar has no wheat (spec §1.4) | **Pending — I7 Batch C** |
| `CASCADE_ANIMALS_LOG=1` | `animals_log:bool`; `LayEgg`/`Shear` events log only under it (`Died` always logs one `eprintln!`); probe every 120 frames: `cascade-animals: n=<count> tick=<t> pig0=<pos\|none>` | **Pending — I7 Batch C** |

Related I7 facts (spec §9): entity atlas built beside `load_atlas()`
at pitch 64, `renderer.set_entity_atlas(&img)` once on success; on
failure log once, animals simply not drawn, world still boots. Render
cull radius 64 blocks (`render_states(player.eye_pos(), 64.0)`).
Tick inside the existing `TICK_SECS=0.05` accumulator after
`step_player`/hand ticks — no second timer. Env-off behaviour must be
bit-identical (empty `AnimalWorld` only). Events routed through I8's
sound-name mapper (log line only, no audio — Wave 72 consumes).

## 5. Live capture runbook (T2 evidence)

Activation (spec §11 T2 / §15 exit gate 3):

```
CASCADE_SPAWN_ANIMALS=1 CASCADE_ANIMALS_LOG=1 CASCADE_TEMPT_ITEM=296 \
  cargo run --release -p mc189-game
```

(296 = wheat: tempts sheep + cow. For pig/carrot use `=391`, for
chicken/seeds use `=295` — §1 food table.) Evidence filed by T2 in
`docs/waves/wave-04-t2.md` (spec §11); screenshots must show the 4
species (+baby pig) wandering, sheep graze, tempt-follow.

Prerequisites: prepared runtime asset tree present (entity PNGs load at
runtime only, F1); if the entity dir is absent the world still boots
with no animal draws (I1 soft-skip, §3 of spec) — a boot-with-no-animals
result is a *valid* adversarial outcome to record, not a crash.

### 5.1 Screenshot checklist (per species: pig, sheep, cow, chicken)

Capture each species adult, plus baby pig once each pose permits:

- [ ] **Side** (profile, yaw ≈90°/270°) — leg count, body length, head
      vs body proportions; pig snout; cow horns + udder; chicken beak,
      wattle, wings folded.
- [ ] **Front** (facing camera) — pig snout plate; sheep face + ears
      (wool overlay head present); cow muzzle + horns; chicken beak/
      wattle centred, wings at sides.
- [ ] **Top** (overhead) — body width vs 0.9 AABB (0.4 chicken); sheep
      wool body wider than core; chicken wing boxes at sides.
- [ ] **Walk** (mid-stride, diagonal leg pairs opposed) — leg swing
      `sin(walk_phase)·0.65 rad` (pig/sheep pose, spec §7); chicken
      legs alternating; body not clipping ground at stride extremes.
- [ ] **Swim** (in/edge of water) — body afloat, legs paddling or
      tucked, head above surface; chicken wings **not** flapping while
      merely swimming (flap is falling-only, §2.4); no sink-to-bed.
- [ ] Species specials: sheep **graze** (head pitched down on grass,
      never on stone); sheep **sheared** (wool overlay absent);
      chicken **fall flap** (wings rolled while falling);
      **hurt tint** (red flash, `hurt_ticks>0`) if safely triggerable;
      **baby pig** beside an adult (halved AABB, larger head ratio);
      **tempt-follow** (species tracks player holding its food,
      stops ≥1.5 blocks — spec §6 test band).

Record per shot: species, pose, yaw, env vars, seed/world if known.
Missing-asset control: one boot with entity assets unavailable ⇒
boots, no draws, note it (spec §11 T2).

## 6. Headless test commands (per species scenario)

**Attribution flag:** the tasking for this doc said "spec §I6 list";
the scenario list actually lives in spec **§6** (I4 integration file,
`crates/mc189-sim/tests/animals.rs`, Batch C) and the exit-gate
restatement in **§15.2**; spec §8 (I6) itself lists no scenarios beyond
the `debug_set_egg_timer` hook. Commands below use spec-verbatim
invocations (§3/§5/§6/§9 accepts + §15). All cargo runs in this repo:
`--offline`, `CARGO_BUILD_JOBS<=2`, `TMPDIR=/home/ltsber/.cache/mc189-tmp`
(spec §0) — prepend those env settings to every command.

```
# Full sim suite incl. Batch-C integration file (§6 accept)
TMPDIR=/home/ltsber/.cache/mc189-tmp CARGO_BUILD_JOBS=2 \
  cargo test -p mc189-sim --offline

# Animals-only filtered runs (spec §5 accept form)
cargo test -p mc189-sim animals --offline
cargo test -p mc189-sim --test animals --offline
```

Per-scenario expectations (fixture: flat floor top y=64, 1-block ledge,
water pool id 9, grass id 2 — spec §6):

| Scenario | Species | Pass condition (spec §6) |
|---|---|---|
| Spawn-settle | all 4 | settles on floor fixture |
| Wander | all 4 | displacement >2 blocks/600 ticks, never ends in pool |
| Tempt | cow/sheep 296, chicken 295, pig 391 (+ wrong-item control) | approaches with right item, stops ≥1.5; inactive wrong/no item |
| Panic | all 4 | flees attacker ≥3 blocks/100 ticks |
| Swim | all 4 | stays afloat in surface band after 200 ticks, does not sink to bed |
| Ledge | all 4 | crosses 1-block ledge (jump assist) |
| Baby scale | pig (baby) | settles/wanders at halved AABB |
| Egg event | chicken | `LayEgg` fires via `debug_set_egg_timer` hook |
| Graze | sheep | pitch set on grass, never on stone |
| Determinism | all 4 | same seed ⇒ identical pos after 200 ticks; ×2 seeds |

Goal-level checks (spec §6 tests): WanderLand never picks a
water/solid-blocked heading; Swim > Panic > Tempt > Wander priority;
IdleLook varies head yaw, body still. ⚠ Swim-at-pool-edge oscillation
is a known open risk (spec R-6) — T2 owns the adversarial 1-deep-pool
re-run; a wobble there is recorded, not silently passed.

Related accepts: `cargo test -p mc189-render atlas` (I1),
`cargo test -p mc189-render` (I2), `cargo test -p mc189-game` (I7),
full `scripts/gate.sh` (default + `--release`, test count ≥491 + new,
zero lost — §11 T1/§15).

## 7. Known limitations (Wave 4)

- **No pathfinding** (spec R-5): straight-line + jump/step assist +
  heading rejection only. Goal speeds are displacement-unit candidates
  (F7), not vanilla pathing speeds.
- **Horse deferred to Wave 5** (spec §12): 128×128 textures force
  entity-atlas pitch 128, markings need a second blended overlay draw,
  saddle/armor boxes, tame + ride scoping decision (recommendation:
  AI + golden-carrot tempt in W5, ride control deferred Wave 39+).
- **Model dims LOW–MED confidence** (spec R-1): pig/sheep/cow body
  unfolds overflow at recalled offsets (axis-swap hypotheses open);
  chicken parts LOW throughout (tangled alpha). Wave 4 claims
  *plausible* models only; **Wave 6 screenshot-compare is the
  pixel-parity arbiter** (spec §8 gate, §13). Baby AABB/head-ratio
  approx (R-7), fullbright entities (no per-block light sampling,
  spec §4 — KD-noted).
- **No drops, particles, or death poof**; egg is event-only; sheep
  shear is a stub hook (no shears interaction); item ids are sim
  consts pending the registry items table (spec §1.4, D2 list §11).
- **Entity mipmaps off** (NEAREST/no-mip, KD deviation vs block atlas,
  F6) — revisit with the lightmap/world systems in later waves.
- **No audio**: `animal_sounds.rs` (I8) is a pure name-mapping stub
  with per-row confidence; playback is Wave 72. `Died`/`LayEgg`/`Shear`
  events route to log lines only in Wave 4.
- **Breeding inert**: `Mate`/`FollowParent` exist but `parent_pos=None`
  and no love-mode feeding in Wave 4; baby grow-up timer is Wave 6
  polish (spec §13). Chicken jockey explicitly excluded (Wave 39+).

## 8. Wave 5 / 6 roster preview (sketches — NOT this wave)

Source: spec §12 (Wave 5) and §13 (Wave 6). AABB/texture rows below are
`MOB_TABLE`-verified where marked ✓ (tree read this pass); behaviour
text is spec sketch, RECALL unless noted.

### 8.1 Wave 5

| Animal | Spawn id | AABB ✓ | Texture | Sketch (spec §12) |
|---|---|---|---|---|
| Rabbit | 101 | 0.6 × 0.7 | 64×32 ×8 skins (incl. toast/caerbannog) | hop AI (intermittent jump-move), timid flee |
| Horse family | 100 (horse) | 1.4 × 1.6 | 128×128: 7 coats + donkey + mule + skeleton/zombie horse + 4 markings + 3 armor | pitch-128 atlas, markings overlay, saddle/armor boxes, tame (particles deferred), ride deferred per §7 above |
| Wolf | 95 | 0.6 × 0.8 | 64×32: wolf / angry / tame / collar | bone 352 tame, sit/follow-owner (teleport >48), creeper-avoid; combat targeting Wave 39+ |
| Ocelot | 98 | 0.6 × 0.8 | 64×32: ocelot/black/red/siamese | raw fish 349 tempt, avoid player unless sneaking, cat variants when tamed |
| Squid | 94 | 0.95 × 0.95 | 64×32 | touch-and-go sink/rise swim (non-gravity mover needed), ink particles w/ particle wave |
| Bat | 65 | 0.5 × 0.9 | **64×64** (IHDR-verified, spec R-4 — do not assume 64×32) | flight/roost AI (non-gravity mover; ceiling-roost vs orbit in W5 spec) |

Wave-5 interactions (spec §12): breeding (feed tempt food ⇒ love mode
600 ticks + hearts deferred, `Mate`+`FollowParent` live, baby spawn /
grow-up); sheep shear (shears 359 ⇒ wool item, `sheared` visual live);
cow milk (bucket 325); pig carrot-on-stick/saddle (329 ⇒ saddle
layer); chicken egg 344 thrown ⇒ hatch roll ⇒ chick; spawn eggs item
383 damage=spawn type (needs registry items table or consts — W5
decision).

### 8.2 Wave 6

- **Mooshroom** (spawn 96 ✓ AABB 0.9×1.3, `cow/mooshroom.png` 64×32):
  cow model + mushroom back boxes; shear ⇒ cow + red mushroom 40.
- **Donkey/mule/skeleton-horse/zombie-horse** completed (§1.5 inventory).
- **Natural spawning**: caps + `spawn_position_valid` +
  `can_despawn` already in `entities.rs`; per-species biome/light/Y/
  grass rules (creature light ≥9, bat ≤3 & y≤63, squid water y46–62),
  chunk-eligibility counting. Wave-4 debug spawns are
  `persistence_required=true`; natural-spawn persistence is Wave 6.
- **Screenshot-compare harness**: fixed camera per animal (adult+baby
  × 4 yaw angles), independent tiny rasteriser fed the same part
  tables as geometry-error detector (no Mojang binaries), diff
  threshold + human-reviewed live shots — arbiter for every LOW row
  in §2 above.
- Polish: sheep wool colours by metadata, hurt-flash curve, death
  poof with particles, baby grow-up timer live.

## 9. Mismatch register (spec vs tree vs tasking)

| # | Item | Finding |
|---|---|---|
| M-1 | `MOB_TABLE` animal sizes, spec §1.1 vs tree | **No mismatch.** Pig 90 0.9×0.9, Sheep 91 0.9×1.3, Cow 92 0.9×1.3, Chicken 93 0.4×0.7, Squid 94 0.95×0.95, Wolf 95 0.6×0.8, MushroomCow 96 0.9×1.3, Ocelot 98 0.6×0.8, Horse 100 1.4×1.6, Rabbit 101 0.6×0.7, Bat 65 0.5×0.9 — all verified at `entities.rs:476-557`. |
| M-2 | I8 doc must "transcribe I5/I6 in-code tables" (spec §10) | **Cannot yet:** no `model_pig_sheep.rs` / `model_cow_chicken.rs` / `animal_pig_sheep.rs` / `animal_cow_chicken.rs` in tree (glob-verified). §2 therefore transcribes spec §7/§8 candidates and marks resolved dims PENDING. R4 must re-diff this doc against I5/I6 tables when they land; any change = doc fix, not silent edit. |
| M-3 | Tasking: "headless test commands from spec §I6 list" | **Attribution mismatch:** scenario list is spec §6 + §15.2; §8 (I6) has only the egg-timer hook. §6 of this doc cites the correct sections. |
| M-4 | Tasking: env hooks "implemented by I7 later in wave vs pending" | **Clarified:** all three (`CASCADE_SPAWN_ANIMALS`, `CASCADE_TEMPT_ITEM`, `CASCADE_ANIMALS_LOG`) are I7 Batch-C, pending in tree, gated on FIXC2. None is done; none is Wave-5/6-deferred. See §4. |
| M-5 | Eye-height rule (spec §1.1) | Rule transcribed, per-species values computed from verified heights; computation site not re-read this pass (restart interruption). Re-confirm when I3 lands. See §1 footnote. |
| M-6 | Bat texture dims | Spec §1.5/R-4 corrects the naive 64×32 assumption: **64×64 IHDR-verified**. Wave-5 spec must not reuse 64×32 pitch logic for bat. |
| M-7 | Pig model height vs AABB | Spec §7's own flag, preserved: model top ≈1.0 vs AABB 0.9 — vanilla-like overhang, KD-note, not a doc error. |

No other spec/tree disagreements found in the reads performed. Health,
speeds, drops, and item ids remain RECALL-grade in spec and are marked
as such above — this doc does not upgrade their confidence.
