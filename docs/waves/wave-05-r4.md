# Wave 5 — R4 independent audit: I7 play.rs integration + I8 sounds extension

Reviewer: R4 (spec `docs/waves/wave-05-spec.md` §R4/§I7/§I8).
Mode: read-only code audit; only this verdict file written. No commit.
All cargo runs: `CARGO_BUILD_JOBS=2 TMPDIR=/home/ltsber/.cache/mc189-tmp … --offline`.

## Execution evidence

| Command | Result |
|---|---|
| `cargo test --offline -p mc189-game animal` | **9 passed, 0 failed** (128 filtered out) |
| `cargo test --offline -p mc189-game` | **137 passed, 0 failed** (matches the expected full-game count) |
| `cargo test --offline -p mc189-sim animal_sounds` | **8 passed, 0 failed** (213 filtered in the lib binary; second binary 0/8 filtered) |
| `cargo clippy --offline -p mc189-game --all-targets -- -D warnings` | **clean, exit 0** |
| Python parse of `local-assets/vanilla-1.8.9/assets/minecraft/sounds.json` | **246 keys; 36 distinct mapped names in the mapping code, all 36 present, 0 missing** (details §B1) |

## Verdict summary

| Item | Verdict |
|---|---|
| A1. `SPAWN_ANIMALS2` plan, env clamps, killer bunny, scheduler/persistence install, Born/Tamed bookkeeping | **PASS-WITH-EXCEPTION (minor, R4-1)** |
| A2. Render arms for all 14 kinds | **PASS** (documented LIMITs, §A2) |
| A3. `tick_with_input` sneak plumbing, pause freeze, event logging | **PASS-WITH-EXCEPTION (minor, R4-2)** |
| A4. Pick / interact precedence / consume rules / eat gate | **PASS** (code-inspected sequencing, §A4) |
| A5. Live-capture evidence audit (`/tmp/opencode/i7w5/`) | **PASS-WITH-EXCEPTION**: horse/donkey tame PASS live; wolf-tame live **LIMIT honest** (not demonstrated) |
| B1–B8. I8 sounds mapping vs `sounds.json`, precedence, fallbacks, tests | **PASS** (all sub-items) |
| **I7 overall** | **PASS-WITH-EXCEPTIONS (minor only, none blocking)** |
| **I8 overall (sounds scope)** | **PASS** |
| **R4 overall** | **PASS-WITH-EXCEPTIONS (minor only)** |

---

# A. I7 — `play.rs` integration

File: `crates/mc189-game/src/play.rs` (4779 lines). The Wave-5 diff is
18 hunks, all on animal/interact surfaces (imports, spawn plans, pick
helpers, `build_animal_mesh`, `PlayApp` animal fields/`new`,
`tick_animals`, pick/eat/interact wiring in `update`, probe line, tests);
no unrelated surface is touched. Deletions are the old pitch-64 atlas
call, the hardcoded 64×32 texture dims, `species_scale` /
`pig_sheep_pose_for_state` (replaced by the continuous `render_scale`),
and the old `tick_animals()` signature.

## A1. Spawn showcase II — **PASS-WITH-EXCEPTION (minor, R4-1)**

**Plan (`animal2_spawn_plan`, `play.rs:968-1043`):** 8 entries —
adult rabbit `[5.0, 5.0]`, baby rabbit `[5.0, 2.5]`, horse
`[-5.0, 5.0]`, donkey `[-2.5, 5.0]`, wolf `[-5.0, -5.0]`, ocelot
`[-5.0, -2.5]`, squid `[2.5, -5.0]`, bat `[5.0, -5.0]`. All offsets
`|off| ≤ 5`, inside the synchronously loaded centre chunk from
`[8.5, _, 8.5]` (3.5..13.5), same convention as the W4 plan
(`ANIMAL_SPAWNS`, `:893-899`). Test
`animal2_spawn_plan_shape_variants_and_clamps` (`:4364-4408`) pins
kinds/order/babies/offsets. Live logs agree (§A5).

**Env clamps:** both flags read with exact-`"1"` semantics in
`PlayApp::new` (`:2051-2058`, `env_is_one`). Markings:
`parse_animal_markings` clamps `min(4)` at parse (`:849-851`) and the
plan clamps again (`:970`). Variant: `parse_animal_variant`
(`:842-844`) itself does **not** clamp (absent/garbage/overflow ⇒ 0),
but the plan clamps the horse coat `horse_variant.min(6)` (`:969`),
and the render-side coat lookup clamps again
(`horse_coat_texture`, `model_horse_wolf_ocelot.rs:165-167`).
Functionally coat ∈ 0..=6 and markings ∈ 0..=4. Tests:
`animal_variant_markings_parse_table` (`:4350-4361`, incl. `"999"` ⇒ 0
via u8-overflow parse failure) and the plan test (`9 → 6/4`).

**Finding R4-1 (LOW, cosmetic):** the startup log prints the raw
unclamped variant (`variant={animal_variant}`, `:2113-2114`) while the
spawned coat is the clamped value. With `CASCADE_ANIMAL_VARIANT=9`
the log would claim 9 for a coat-6 horse. Behaviour is correct; only
the log line misleads.

**Killer bunny:** plan gives the adult rabbit variant 7 iff
`killer_bunny` (`:981`; baby stays white/1, `:982`), and
`spawn_showcase_animals2` sets `entity.named = true` only for the
adult rabbit entry (`:1083-1085`). Test
`showcase2_spawn_installs_schedulers_persistence_named_and_bat_height`
(`:4411-4443`) verifies variant 7 + named, baby unnamed, and the plain
run (variant 0, unnamed).

**Bat / squid Y:** bat is the only lifted entry (`y_offset = 6.0`,
`:1040`); spawn Y is `surface_y + y_offset` (`:1065`). Test asserts
bat feet at 70.0 over the y=64 stone fixture (`:4436`). Squid
`y_offset = 0.0` with the dry-flop caveat documented in-code
(`:1019-1028`) — surface spawn as spec'd.

**Scheduler + persistence install:** `spawn_showcase_animals2`
(`:1052-1090`) spawns via `spawn_with_variant` (`:1067-1073`), sets
`tamed` from the plan entry, installs `tamed_scheduler` iff the entry
is tame-flagged else `species_scheduler` (`:1076-1080`; the default
plan has none tame-flagged, pinned by test `:4391-4394`), sets
`persistence_required = true` (`:1081`) and centre-facing yaw
(`:1082`). Test asserts non-empty schedulers + persistence for all 8
(`:4418-4426`). The W4 showcase path is unchanged in shape
(`:916-935`) and both id lists append in call order (`:2085-2117`).

**Born — no double-install claim verified in sim code:**
`tick_animals`' Born arm only appends the id (deduplicated,
`:2506-2510`). The breeding sweep in `animals.rs` genuinely installs
the scheduler itself: after `spawn_with_variant` it sets
`baby.parent_id` and `baby.scheduler = species_scheduler(params)`
(`animals.rs:1515-1520`) before emitting `Born` (`:1526`). The play.rs
comment (`:2487-2491`) is accurate — play does not re-install.

**Tamed swap on the `Tamed` event:** play re-installs
`tamed_scheduler` for Wolf/Ocelot only (`:2514-2521`). This is
redundant-but-harmless: the bridge's `tame_roll` already installs the
tamed scheduler at tame time (`animals.rs:1826, 1831`), so play's
re-install on the next tick replaces it with an identical fresh table.
Horses correctly get no swap — `horse_roll` (`animals.rs:1855-1868`)
changes no scheduler, and `tamed_scheduler` delegates to
`species_scheduler` for non-wolf/ocelot kinds
(`animal_goals.rs:1446`), so there is nothing to swap.

## A2. Render arms, all 14 kinds — **PASS** (documented LIMITs)

`build_animal_mesh` (`:1249-1407`) is an exhaustive 14-arm match over
`state.kind` (compiler-checked): Pig, Sheep, Cow, Chicken, Rabbit,
Squid, Bat, Horse, Donkey, Mule, SkeletonHorse, ZombieHorse, Wolf,
Ocelot. All snapshot fields it consumes are filled by
`render_states` (`animals.rs:1557-1581`).

- **Horse family:** `horse_coat_model(variant, markings, saddled, armor)`
  for Horse, and `donkey/mule/skeleton_horse/zombie_horse_model(
  markings, saddled, armor)` for the rest (`:1313-1367`), all from
  render-state fields. In the model layer, markings duplicate every
  core box at `layer=2` (`model_horse_wolf_ocelot.rs:386-394`) and
  armor duplicates body/head-group boxes at `layer=2` (`:395-406`);
  `saddled` is deliberately consumed as state-only (`let _ = saddled`,
  `:240` — no horse-saddle texture exists on disk, spec §1.3 KD). No
  saddle parts are emitted. ✓
- **Wolf:** `wolf_model(tamed, angry, sitting, 1.0)` (`:1369`) —
  texture precedence angry > tamed > wild
  (`model_horse_wolf_ocelot.rs:194-202`), collar overlay =
  mane box duplicated as `PART_COLLAR` at `layer=2` on `wolf_collar`
  iff tamed (`:601-607`); sit pose via `wolf_pose(...,
  following, sitting, 1.0, scale)` (`:1370-1379`) →
  `body_pitch = WOLF_SIT_BODY_PITCH`, hind-leg fold, head comp
  (`model_horse_wolf_ocelot.rs:647-651`). **LIMIT (documented in
  code, `:1243-1245`):** `health_frac` is hardcoded 1.0 because the
  snapshot carries no health, so the sitting tail droop / wag health
  terms always read full-health. Also `collar_color` is filled into
  the snapshot (`animals.rs:1576`) but never consumed in play —
  the collar renders its fixed texture with no dye tint. Both are
  honest in-code LIMITs, not silent gaps.
- **Ocelot:** `ocelot_model(tamed, variant)` (`:1382`) → wild skin
  untamed, `cat/{black,red,siamese}` morph by `variant % 3` when
  tamed (`model_horse_wolf_ocelot.rs:206-212`). ✓
- **Pig saddle:** overlay appended iff `state.saddled`
  (`:1258-1260`, `pig_saddle_parts()` layer-2 body duplicate). ✓
- **Bat hang:** `bat_pose(tick, hanging, scale)` (`:1312`) →
  `body_pitch = π` hang inversion, `wing_roll = 0` while hanging
  (`model_rabbit_squid_bat.rs:596-608`). ✓
- **Continuous baby scale:** `render_scale` (`:859-870`) =
  `baby_scale + (1 − baby_scale)·clamp(growth_progress)`, adults
  exactly 1.0, non-finite progress reads adult. This mirrors the sim
  `scale()`/`growth_progress()` pair (`animals.rs:763-786`) that also
  drives the effective AABB (§A4). Test
  `render_scale_continuous_growth` (`:4618-4629`) pins 0/0.5/1 →
  0.5/0.75/1.0. ✓
- **Per-kind texture dims:** `tex_w/tex_h` come from
  `kind.params()` (`:1393-1402`), replacing the old hardcoded 64×32.
  Horse family 128×128 (`animals.rs:443-548`), bat 64×64
  (`:666-667`), everything else 64×32. Entity atlas built at pitch
  128 (`load_entity_atlas`, `:1217-1227`). ✓

Tests: `build_animal_mesh_counts_hurt_tint_and_baby_scale`
(`:4193-4317`) and `build_animal_mesh_wave5_kinds_and_state_arms`
(`:4632-4778`) pin vertex-count deltas for rabbit skins (equal),
bat hang (equal count, positions differ), horse markings/armor
(strictly more), wolf collar (9 → 10 parts), wolf angry (texture-only,
equal count), wolf sit (positions differ), ocelot morph builds, pig
saddle (7 → 8 parts). Minor test gap (observation only): the play
test does not assert horse `saddled` adds zero parts; verified in
code above and pinned at the render layer per its module doc.

## A3. Tick plumbing, sneak, pause, logging — **PASS-WITH-EXCEPTION (minor, R4-2)**

**Sneak plumbing — correct.** One frame snapshot:
`sneak = bind_down(keybinds.sneak, &snap)` (`:2738`; default bind is
Shift, `screens_ui.rs:1023`; Shift resolves to `snap.shift`,
`:607`). That single bool feeds `step_player` (`:2893`),
`tick_animals(sneak)` (`:2958`), and `interact(..., sneak)`
(`:3032`). `tick_animals` passes it into
`AnimalTickInput.sneaking` (`:2496-2503`) alongside
`held = tempt_item_for(...)` (override wins, else selected food slot,
`:739-752`, `:2495`). Bridge side: `ctx.player_sneaking = sneaking`
(`animals.rs:1230`) gates the sneak-required tempt check
(`animals.rs:1161`). Caveat inherent to the egui snapshot model:
several sim ticks in one frame reuse the same frame-level bool —
there is no per-tick input history to do otherwise. ✓

**Pause freeze — correct (inspection).** The whole tick loop is gated
`while !screens_active && accumulator >= TICK_SECS` (`:2892`);
`tick_animals` runs only inside it. When a screen is open the
accumulator is drained to 0 (`:2962-2964`), so resume cannot burst
through stale ticks. Documented at `:2480-2483` and `:2875-2879`. No
unit test covers `update()` sequencing (see §A4 note) — verified by
reading the gate.

**Event logging — correct, with R4-2.** Bookkeeping in
`tick_animals` (`:2504-2554`): Born appends (dedup), Died removes from
`animal_ids`, Tamed swaps (§A1). `Died` always logs one line with the
embedded-kind sound (`:2538-2543`), independent of
`CASCADE_ANIMALS_LOG`; every other variant logs only under
`animals_log` (`:2544-2551`), with species resolved via
`animals.get(id)` (the attacker for `Attack`). The id-extraction
match (`:2524-2536`) is exhaustive over all 11 variants. There is no
stored event log: `events` is a per-tick local (`:2496`) consumed and
dropped each tick — no unbounded event accumulation. The 120-frame
probe (`:3163-3185`) prints `n=animals.len()` (world truth) plus the
additive per-kind suffix over tracked ids.

**Finding R4-2 (LOW):** `animal_ids` is pruned only on `Died`
(`:2511-2513`), but the sim despawn path removes animals silently —
no `Died` event (`animals.rs:1452-1454`) — and Born babies are not
`persistence_required` (the sweep sets only parent/scheduler,
`animals.rs:1515-1520`; spawn default is false,
`entities.rs:99`). A born-then-despawned baby therefore leaves a
stale id in `animal_ids` forever: the Vec grows monotonically with
total born-then-despawned count over a session. Practical impact is
negligible (showcase animals are persistent; babies despawn only
>32 blocks out), and both consumers filter through `animals.get(id)`
(pick `:1176`, kind suffix `:1199`), so no wrong behaviour follows —
but strictly, the "no unbounded accumulation" claim holds for events
and fails, mildly, for `animal_ids`.

**Env-off behaviour:** with both spawn flags off,
`build_animal_meshes` returns immediately (`:2567`), `tick_animals`
runs `tick_with_input` on an empty world (no events), and pick over
empty `animal_ids` is always `None`, so place/eat paths are
unaffected. The one non-bit-identical startup artefact when flags
are off is the pitch-128 entity-atlas build/upload — which is the
spec §4-mandated call-site change, and the atlas is built (but never
drawn) exactly as in W4.

## A4. Interact: pick, precedence, consume, eat gate — **PASS**

**Pick geometry.** `pick_animal_from_entries` (`:1099-1157`) is a
textbook slab ray-AABB test over feet-centred boxes
(`pos ± width/2`, `pos.y..pos.y+height`): direction normalised,
non-positive/non-finite reach or direction and degenerate boxes pick
nothing, ray-origin-inside reports distance 0 (`:1144`), reach is
inclusive (`dist > reach` skips), nearest wins with strict `<` so
ties keep the earlier entry. `pick_animal` (`:1166-1189`) builds
entries from tracked ids via `effective_width()/effective_height()`
— the continuous baby-scaled AABB (`animals.rs:790-797` over
`scale()`, `:763-772`) — and skips dead-pending animals
(`health <= 0`, `:1177`). Tests `:4543-4599` cover nearest/reach/
miss/inside/degenerate inputs and the world wrapper incl. dead-skip.
Reach is `gamemode.reach()` (`:2868`; Creative 5.0 / Survival 4.5,
`gamemode.rs:110-121, 300-307`), the same value the block raycast
uses (`:3001`).

**Precedence on the press edge, even for `NotApplicable`.** The pick
is computed before the tick loop (`:2862-2873`: requires `use_down`,
pre-frame captured, no screen, no Escape; press = `use_pressed`
edge), and the interact branch (`:3019-3046`) sits before the
place branch (`:3047+`) and fires regardless of outcome — swing +
`cancel_eating` + `interact` + apply + log, with no outcome check.
Sim returns `NotApplicable` for squid/bat/dead (`animals.rs:1634-1636`),
so clicking one still consumes the press and places nothing — as
spec'd (§10.3). Capturing-click protection matches break/place
(`was_captured`).

**Consume rules.** `held_item_for_interact` (`:761-774`): override
wins; else the selected slot's id iff count > 0; a depleted slot
reads as empty hand (`None`) — what drives sit-toggle/horse attempts.
`apply_interact_outcome` (`:811-838`) decrements iff
`outcome_consumes && override.is_none() && HOTBAR[selected].id ==
item && count > 0` (`:820-826`); `Milked` never consumes
(`outcome_consumes`, `:791`) so the bucket stack is net-unchanged,
with `gives=325(milk_bucket)` counted+logged (`:828-831`);
`Sheared` increments the dropped-wool counter with
`gives=35(wool) dropped` (`:832-835`) — sim returns
`Sheared{consume:false}` (`animals.rs:1668`), so shears are never
decremented. All rules pinned by
`held_item_for_interact_table` + `apply_interact_outcome_consume_milk_shear_rules`
(`:4446-4540`: matching slot, override no-decrement, slot-mismatch
no-decrement, milk net-count, shear log, sit-toggle no-op).

**Eat drive not double-triggered.** `drive_eating_tick`
(`:656-693`) writes the decremented count back itself (`:689`) on
completion, so it must never run on an animal-pick frame. It doesn't:
the drive is gated `animal_pick_now.is_none()` (`:2931`), and the
interact branch cancels any in-progress eat (`:3027-3029`). One
decrement path per frame, maximum. Note: this sequencing lives in
`e
...[truncated 7518 chars]