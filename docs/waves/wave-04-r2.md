# Wave 4 — Reviewer R2 verdict (I3 animals framework + I4 animal goals)

Reviewer: R2 (independent audit, read-only on code). Date: 2026-12-15.
Scope: `docs/waves/wave-04-spec.md` §R2/§I3/§I4, §5 (bridge), §6
(priorities), read first; code audited in
`crates/mc189-sim/src/animals.rs`, `animal_goals.rs`, `entities.rs`,
`player.rs`, `collision.rs` (plus `animal_pig_sheep.rs` /
`animal_cow_chicken.rs` / `play.rs` only where they pin I3/I4
contracts). No code was modified; this file is the only write.

## Commands run (evidence)

```text
CARGO_BUILD_JOBS=2 TMPDIR=/home/ltsber/.cache/mc189-tmp \
  cargo test -p mc189-sim --offline
  → running 169 tests … test result: ok. 169 passed; 0 failed
    (lib unittests; 0 integration tests — there is no tests/ dir, see B13)
CARGO_BUILD_JOBS=2 TMPDIR=/home/ltsber/.cache/mc189-tmp \
  cargo clippy -p mc189-sim --offline --all-targets -- -D warnings
  → Finished, no warnings
```

In-file test counts in the audited files: `animals.rs` 14,
`animal_goals.rs` 25 (plus 3 in `animal_pig_sheep.rs`, 5 in
`animal_cow_chicken.rs`, 4 in `animal_sounds.rs`).

Verdict scale: **PASS** = spec-faithful, evidence-backed.
**PASS-WITH-NOTE** = correct as coded; a documented ambiguity, edge,
or spec-inherited limitation the integrator should confirm.
**CONDITIONAL** = code correct but a named deliverable/condition is
unmet before the §6/§15 accept can be claimed.

---

## A) I3 — `animals.rs` (AnimalWorld / SpeciesParams / bridge)

### A1. Frozen signatures and types (§5) — **PASS**

Verbatim against spec §5:

- `AnimalKind { Pig, Sheep, Cow, Chicken }` (`animals.rs:89-94`),
  spawn ids 90–93 (`spawn_type()`, :98-105), plus additive
  `params()` / `all()` helpers only.
- `SpeciesParams` fields in spec order — `kind, spawn_type, width,
  height, health, walk_speed, panic_speed, tempt_foods, fall_clamp,
  baby_scale` (:133-146). Canonical values pinned by
  `species_params_match_mob_table` (:809-833): sizes equal
  `entities::mob_size`, health pig 10 / sheep 8 / cow 10 / chicken 4,
  foods pig [391,392], sheep/cow [296], chicken [295,361,362],
  `fall_clamp` chicken 0.12 / others 0, `baby_scale` 0.5.
- `AnimalState` carries every spec field (:207-224:
  `entity, params, scheduler, is_baby, age_ticks, hurt_ticks,
  panic_ticks, walk_phase, prev_pos, egg_timer, sheared`).
  Additive wrapper-only fields (`love_ticks, attacker_pos,
  collided_horizontally/vertically, head_yaw_add, head_pitch,
  standing_on_grass, ahead_blocked, jump_pending, pending_shear,
  shear_seen`, :225-252) are necessary because §1.1 forbids growing
  `Entity`; they break no frozen signature.
- `AnimalEvent` is exactly the spec enum (:285-291:
  `Hurt{id,amount}, Died{id,kind}, Ambient{id}, LayEgg{id,pos},
  Shear{id}`).
- `AnimalWorld::{new(seed:i64), spawn(params,pos,baby)->u32,
  hurt(id,amount,attacker)->bool, tick(&dyn BlockWorld, player_pos,
  player_held_item)->Vec<AnimalEvent>, render_states(cam,radius),
  len(), get(id)}` (:323-674) match spec signatures verbatim;
  `AnimalRenderState` (:296-310) has exactly the spec fields.
  Additives (`get_mut`, `is_empty`, `tick_count`,
  `debug_set_egg_timer` at :679) are non-breaking.
- Duplicate-value copies of the four `*_PARAMS` in
  `animal_pig_sheep.rs`/`animal_cow_chicken.rs` (I5/I6 homes per
  §7/§8) are value-pinned to the canonical consts by tests in both
  files, and `play.rs` spawns via `kind.params()` — drift is
  test-guarded, though two homes remain a standing trap (note only).

### A2. Integrator-added `AiContext` fields: defaults + additive-only diff — **PASS**

- `git diff b6d67c2 HEAD -- crates/mc189-sim/src/entities.rs` is
  **+10 lines, insertions only**: the four fields
  (`ahead_blocked: bool, standing_on_grass: bool, head_yaw_add: f32,
  head_pitch: f32`, `entities.rs:902-905`) and their defaults in
  `AiContext::new` (`false, false, 0.0, 0.0`, :925-928).
  `with_rng` (:932-936) delegates to `new()`, so both constructors
  default identically. Nothing else in `entities.rs` changed in
  Wave 4 — in particular `can_despawn` (see A9) is untouched.
- `Entity` gained no fields (§1.1/§5 wrapper rule honoured).

### A3. Bridge steps 1–2: probes → ctx copies, pose copy-back — **PASS-WITH-NOTE**

`AnimalWorld::tick` (`animals.rs:445-503`) implements spec step 1
then step 2 in order:

- Probes are computed per animal from pre-move pos/yaw and stored on
  the state before the scheduler runs: `in_water` = any overlapped
  block `is_liquid` over the effective AABB (`overlapped_liquid`,
  :694-712, flush faces excluded via the `1e-7` shrink);
  `standing_on_grass` = block below feet centre (`pos[1]-0.01`
  floor) has id 2 (:717-722); `ahead_blocked` = solid-or-liquid at
  feet level, along yaw `(-sin, cos)` (:726-737, `collision_boxes`
  non-empty for solid, `is_liquid` short-circuit).
- Copy sites (:465-496): state probes/pose are read into locals,
  `AiContext::with_rng(entity, rng)` is built (defaults zero), then
  `ctx.ahead_blocked / standing_on_grass / head_yaw_add /
  head_pitch` are overwritten from state, `target` is
  `Some(player_pos)` **iff** `player_held_item ∈ params.tempt_foods`
  (:459, :482), `held_item` is passed through unconditionally (:483),
  `nearby_entities` = all other animals' positions (:449-454),
  `tick_count` = world tick (1-based, :413/:485), `in_water`,
  `hurt_recently = panic_ticks > 0`, `attacker_pos` masked to
  `Some` only while `panic_ticks > 0` (:487-488), `parent_pos =
  None` (§5 Wave-4 ruling, :489), `is_baby`/`love_ticks` copied.
  After `scheduler.tick`, pose outputs flow back:
  `state.head_yaw_add/head_pitch = ctx.head_yaw_add/head_pitch`
  (:493-496), and `render_states` reads them (:640-641).
- Notes (non-blocking):
  1. **Probe distance.** Spec §5 contradicts itself ("2-ahead
     probe" in the additive-fields paragraph vs "at feet+1 ahead"
     in step 1). Code implements the step-1 reading:
     `AHEAD_PROBE_DIST = 1.0` ahead of the feet centre at feet
     level (:81, documented deviation :53-57). Defensible for
     Wave-4 widths (0.55–0.8 blocks beyond the leading footprint),
     but it is a single feet-row point sample: a pool whose water
     occupies only the row *below* feet level is not seen until
     the animal steps in. Integrator/T2 should confirm against the
     §6 pool fixture; the definition itself is spec-frozen.
  2. **Player is not in `nearby_entities`.** Only other animals are
     copied, so `WatchClosest` (which reads `nearby_entities`
     only) can never look at the player through `AnimalWorld` —
     a lone animal has nothing to watch. §6.7 says "look at
     player/nearest"; §5 step 1 does not mandate `nearby_entities`
     contents, so this is a minor functional gap, not a frozen-
     signature breach. Flag for the integrator (appending
     `player_pos` would fix it).
  3. `held_item` is passed through even when the item is not a
     tempt food (target stays `None`). Harmless because `Tempt`
     re-checks the item itself (see B8); pinned by
     `tempt_target_wiring` (:1122-1144).

### A4. Physics bridge: temp `PlayerBody`, deg↔rad — **PASS**

`animals.rs:519-535`: per tick a fresh `PlayerBody::new(pos)` is
filled with `vel`, `yaw = entity.yaw.to_radians()`,
`pitch = entity.pitch.to_radians()`, `width/height = effective
(baby-scaled)`, `eye_height = eff_h * 0.85`, `on_ground`,
`in_water`; `collision::move_entity(&mut body, world)` is called
(the frozen signature, collision.rs:69 — no forked collision);
then `pos`, `on_ground`, `yaw = body.yaw_degrees()`,
`pitch = body.pitch.to_degrees()`, and both `collided_*` flags are
copied back. `move_entity` does not modify `vel`, so
`entity.vel` (set by goals/gravity) correctly remains the
authoritative velocity; `sneaking`/`in_lava` defaults on the temp
body are irrelevant to the non-sneak move. Deg→rad and rad→deg
both occur exactly once per tick in each direction; the
`-90°` round-trip is pinned lossless (`water_post_move_drag_and_
probes`, :1248-1251). `Entity.yaw/pitch` stay degrees throughout
the wrapper, as §1.1 requires.

### A5. Gravity / liquid drag: reuse, not redeclaration — **PASS**

All numbers are imported from `player` (:66-69), nothing is
redeclared in `animals.rs`: `GRAVITY_PER_TICK 0.08`,
`GRAVITY_DRAG 0.98`, `JUMP_VELOCITY 0.42`, `WATER_DRAG 0.8`,
`LIQUID_GRAVITY_PER_TICK 0.02`, `SMALL_VY_SNAP 0.005`
(`player.rs:102,104,106,120,142,147`). Order per spec §5 step 3
("implement exactly"): dry gravity pre-move
`vy = (vy − 0.08) · 0.98` *instead of* the jump when armed
(:508-515), chicken clamp, temp-body move, then in-water post-move
`vy = vy·WATER_DRAG − LIQUID_GRAVITY_PER_TICK` (:537-540),
`on_ground ⇒ vy = 0`, small-|vy| snap (:542-547). This pre-move
dry-gravity phase differs from `PlayerBody::tick`'s post-move
gravity (`player.rs:494-504`), but §5 mandates the pre-move order
for animals verbatim, so this is spec-faithful, not a defect.
The same `is_liquid` boolean drives both probe and drag, so lava
would use water drag — again exactly what §5 froze
(`in_water`/`WATER_DRAG`), noted for Wave 5+.

### A6. Chicken fall clamp — **PASS**

`clamp_fall` (:683-690) applies `vy ≥ −fall_clamp` only when
`fall_clamp > 0`, called pre-move (:517) and again after the
liquid drag (:541). Chicken terminal velocity is therefore
−0.12 during the actual displacement; other species (clamp 0)
are genuinely unclamped (guard is `> 0.0`, not `≥`). Pinned by
`chicken_fall_clamp_limits_terminal_velocity` (:955-986): chicken
`vy = −0.12` after 10 ticks while pig `vy < −0.5`, chicken lands
at y=64 within 300 ticks. Water sink fixed point (−0.1) sits
above the clamp, so clamp never fights buoyancy.

### A7. Jump assist conditions — **PASS-WITH-NOTE**

Arming (:550-553): `jump_pending = !in_water &&
collided_horizontally && on_ground && move_goal_ran`, where
`move_goal_ran` is derived from the scheduler's returned index
via the goal's `MUTEX_MOVE` bit (:497-502) — i.e. Swim/Panic/
Tempt/FollowParent/WanderLand count, LOOK goals do not.
Consumption next tick (:509-510): `vy = JUMP_VELOCITY` pre-move,
replacing (not compounding with) gravity, per §5 step 4 verbatim.
Notes: (1) the extra `!in_water` guard is not in §5 step 4's
literal condition; it mirrors `PlayerBody::tick`'s "liquid wins"
rule (:445-454) and prevents a nonsensical 0.42 while swimming —
documented at :30-31, accepted. (2) Because `move_entity`'s step
assist clears `collided_horizontally` on a successful 0.6 step
(collision.rs:124-125), the assist arms only on genuine
1-block blocks — correct layering. (3) `jump_pending` is cleared
unconditionally each tick (:516), so a pending jump is a strict
one-tick offer. Pinned end-to-end by
`one_block_ledge_jump_assist` (:1162-1189).

### A8. Walk phase and timers (steps 5–6) — **PASS**

`walk_phase += horiz_dist · 5.2` from pre-move to post-move XZ
(:555-558, `WALK_PHASE_PER_BLOCK`, monotonic while walking,
frozen while idle by construction). Timers (:564-573):
`age_ticks` saturating +1, `hurt_ticks` saturating −1,
`panic_ticks` −1 with `attacker_pos` cleared exactly at expiry,
`love_ticks` saturating −1 (inert Wave 4 — never set by any
Wave-4 path, only copied into ctx per §5). Hurt sets
`PANIC_WINDOW_TICKS = 30` / `HURT_FLASH_TICKS = 10` (:74-76).

### A9. Despawn RNG contract untouched — **PASS**

Strongest evidence in this audit:

- `can_despawn` (`entities.rs:809-820`) is byte-unchanged by
  Wave 4 (the `entities.rs` diff is only the A2 additive fields).
  Its contract — no draw if persistent; instant true if
  `dist > 128`; exactly one `next_int_bound(800)` iff
  `!persistent && 32 < dist ≤ 128`; no draw at `dist ≤ 32` —
  is intact in the function itself.
- Call sites in `animals.rs`: exactly one call per living animal
  per tick (:609-614), in spawn order, after the death checks —
  `can_despawn(dist(post-move pos, player), entity.is_persistent(),
  rng)`. Both death paths `continue` before reaching it
  (top-of-loop :425-432 and post-timer :595-606), so **a dead
  animal consumes no despawn draw**, as required. Removal is
  silent (no `Died` event on despawn — §5 reserves `Died` for
  health ≤ 0).
- Pinned by `despawn_far_entity_and_rng_contract` (:1029-1070):
  instant band, persistent-never, ≤32-never, and the
  draw-0/nonzero seed search proving the despawn draw is the
  first stream draw for a pig with an empty scheduler.

### A10. Determinism: single `JavaRandom` stream order — **PASS**

One stream per `AnimalWorld` (`JavaRandom::new(seed)`, :327; the
only other `JavaRandom::new` in the file is a test seed-search
helper). Production draw order is total and spawn-ordered:
(1) chicken spawn draws `next_int_bound(6000)` at `spawn()` call
time (:348-349); (2) per animal per tick, in Vec order — scheduler
goals draw via `ctx.rng` (the same stream passed by `with_rng`,
:477), then chicken egg-reset draw (:590-591), then the despawn
draw inside `can_despawn`. No hash-map iteration, threads, or
second RNG exists in the production tick path (`animal_goals`
only ever draws from `ctx.rng`). Pinned by
`determinism_same_seed_same_trajectory` (200 ticks, bit-identical
pos/walk_phase/age, :1072-1101). Same seed + world + inputs ⇒
same walk (F5 satisfied).

### A11. Events: Hurt queue, Died removal, LayEgg reset — **PASS-WITH-NOTE**

- **Hurt (queued):** `hurt()` (:387-402) returns `false` with no
  event/state change for unknown or already-dead ids; otherwise
  health drops immediately, `hurt_ticks` arms, positive amounts
  arm `panic_ticks = 30`, `attacker` is stored (overwritten even
  by `None`), and `AnimalEvent::Hurt` is pushed to
  `pending_events`, which the next `tick` takes first (:415) —
  so Hurt events precede that tick's own events, in call order,
  and a lethal Hurt yields `[Hurt, Died]` on the next tick
  (pinned :935-953). Death is *not* processed inside `hurt()` —
  the animal remains `get()`-visible until the next tick, per
  §5 step 7. Edge (caller-trust, unspecified): zero/negative
  amounts still set the hurt flash and queue an event, negative
  amounts can heal above `params.health` (no clamp) — §5 froze
  only the signature, so noted, not failed.
- **Died:** emitted once, animal removed end of its death tick
  (:425-432 pre-tick path — the reachable one, since goals
  cannot self-damage — and the defensive :595-606 path). No
  drops/particles (§5 KD).
- **LayEgg:** chicken-only countdown (:581-593), init and reset
  both `6000 + rng.next_int_bound(6000)` ∈ [6000, 12000),
  `LayEgg{id, pos}` carries the post-move position, timer resets
  on the firing tick from the same stream (A10 order). Setting
  the timer to 0 via the hook fires next tick (pinned in
  `animal_cow_chicken.rs`); non-chickens never count down
  (kind-gated, pinned). **Ambient** is defined but never emitted
  by any Wave-4 path (grep: only the enum and the sound-name
  mapper) — §5 steps 1–7 define no emission rule, so this is a
  dead variant awaiting a later wave, noted.
- **Shear** (I5 hook, §7): `pending_shear` flag or `sheared`
  false→true edge emits exactly once (:575-579), pinned in both
  `animals.rs` and `animal_pig_sheep.rs`.

### A12. Baby AABB — both dimensions — **PASS**

`scale()` (:261-267) returns `params.baby_scale` (0.5) for
babies; `effective_width/height` (:271-278) scale **both**
dimensions, and the bridge mirrors both into the temp
`PlayerBody` (:523-524) plus `eye_height = eff_h · 0.85` (:525).
This follows §5's "Baby: AABB ×0.5" over the step-3 shorthand
that shows only height (deviation documented :58-59, and the
review brief asks for both dims). Pinned: baby pig 0.45×0.45,
baby chicken 0.2×0.35, baby settles at identical feet pos
(:876-906). Minor trap, documented: `entity.width/height/
eye_height` on the stored `Entity` remain the *adult* params
values (:345-347) — callers must use `effective_*` for collision
size. The probe (`overlapped_liquid`) correctly uses effective
dims.

### A13. Spawn-time scheduler — **PASS-WITH-NOTE**

`spawn()` starts every animal with an empty `AiScheduler`
(:356); installing `species_scheduler` is the caller's step
(documented :337-339; Batch-A contract §14 forbade I3 waiting on
I4 internals). `play.rs` does install it
(`spawn_showcase_animals`, play.rs:803) and marks showcase
animals persistent per §5 step 7. A caller that forgets gets
gravity-settling statues — acceptable frozen-contract
consequence, flagged so the integrator does not misread it as a
framework bug.

### I3 overall: **PASS** (notes A3/A11/A13 are non-blocking)

All seven bridge steps are present with §5 numbers verbatim,
player constants are reused not redeclared, the `can_despawn`
RNG contract is provably untouched, determinism is single-stream
and spawn-ordered, and events/baby-AABB match the brief.

---

## B) I4 — `animal_goals.rs` (factory + goals)

### B1. Priority tables per species vs §6 — **PASS**

Factory `species_scheduler`/`build_scheduler`
(`animal_goals.rs:521-554`) emits, in order: `Swim` (0), `Panic`
(1), one `Tempt` per food in `params.tempt_foods`, `FollowParent`,
`WanderLand`, `IdleLook`, `WatchClosest{6.0}`, and `Graze` last
iff sheep. Resulting indices (index 0 first, per §6 1–8):

| Species | 0 | 1 | 2… | FollowParent | WanderLand | IdleLook | WatchClosest | Graze | len |
|---|---|---|---|---|---|---|---|---|---|
| Cow (1 food) | Swim | Panic | Tempt296 @2 | 3 | 4 | 5 | 6 | — | 7 |
| Sheep (1 food) | Swim | Panic | Tempt296 @2 | 3 | 4 | 5 | 6 | 7 | 8 |
| Pig (2 foods) | Swim | Panic | Tempt391 @2, 392 @3 | 4 | 5 | 6 | 7 | — | 8 |
| Chicken (3 foods) | Swim | Panic | Tempt295 @2, 361 @3, 362 @4 | 5 | 6 | 7 | 8 | — | 9 |

The per-food Tempt expansion is forced by the existing `Tempt`
struct holding a *single* `food_item` (`entities.rs:1270-1295`);
§6.3's singular "Tempt" is the concept, expansion preserves it.
Every index above is pinned by a dedicated test
(`scheduler_goal_counts_per_species`, priority tests for
Swim>Panic>Tempt>FollowParent>WanderLand on cow, pig
carrot@2/potato@3 with wheat falling through to WanderLand@5,
chicken seeds @2/@3/@4; `animal_goals.rs:623-791`). Graze is
sheep-only via the factory flag, last after WatchClosest,
exactly §6.7–8.

### B2. Factory speeds / stop distance — **PASS-WITH-NOTE**

`Panic::new(params.panic_speed)` (1); Tempt `stop_dist = 2.0`
(`TEMPT_STOP_DIST`, §6.3 verbatim) with `speed` overridden via
the pub field to `walk_speed · 1.25` (:531-533, legacy default
1.25 never survives the factory); `WanderLand::new(walk_speed)`.
The tempt-speed factor is not stated in §6 — it is derived from
§2/F7's "tempt ≈ 0.25" candidate (cow 0.2625, pig 0.275, sheep
0.25, chicken 0.30). Acceptable candidate territory per F7, but
flagged as an I4-chosen number, not a frozen one.

### B3. WanderLand core — **PASS**

`can_use = on_ground && !in_water && !resting` (:270-272, spec
§6.5 plus rest, see B4); bout heading held 40–120 ticks
(`pick_range(40,120)`, :247 — bounds pinned by
`wanderland_bout_holds_heading_then_repicks_and_rests`);
`heading_velocity` matches the existing `Wander` convention
(`[-sin·speed, cos·speed]`, yaw 0 = +z, :156-159); walks at
`params.walk_speed`; existing `Wander` untouched (not used by
the factory) per §6.5.

### B4. Rest-window adaptation: justified and sound — **PASS-WITH-NOTE**

The adaptation is **necessary, not decorative**. Verified:
`AiScheduler::tick` (`entities.rs:1493-1506`) selects the first
usable goal via `position(|g| g.can_use(ctx))` and ticks
**exactly one** goal per tick (mutex bits are informational in
this scheduler). Under §6's literal WanderLand `can_use`
(dry+grounded ⇒ true almost always), the LOOK goals placed
after it (`IdleLook`, `WatchClosest`, `Graze`) could never run
on dry land — their pose outputs would be dead code. The rest
window (30–70 ticks, zeroing horizontal velocity at entry,
:254-262) makes `can_use` false so the scheduler falls through;
`IdleLook` is then observed running with the body still through
the full scheduler loop (`scheduler_rest_window_lets_idlelook_
run_body_still`). Expiry is dual-clock but coherent: absolute
`rest_until_tick` for scheduler callers (the goal is not ticked
while resting, so the internal countdown stays frozen — expiry
is by clock, :208-216), internal countdown for direct-tick
callers with a frozen clock (:274-290). The 30–70 duration and
the resulting ~57–80% walk duty cycle are I4 candidates (not in
§6), documented as such (:31-39). Verdict: sound adaptation to
a frozen scheduler constraint; integrator should accept the
candidate numbers explicitly.

### B5. `ahead_blocked` turn-away + stuck re-pick — **PASS-WITH-NOTE**

- **Turn-away:** when `ctx.ahead_blocked` is true, WanderLand
  re-picks the heading (different from current, up to 8 draws,
  :233-243), sets `entity.yaw` to it, zeroes velocity, and does
  not walk that tick; the bout clock does not advance (:302-309).
  The bridge re-probes the new yaw next tick. This is *not*
  §6.5's literal "target-pick rejects headings where
  ahead_blocked" (candidate pre-validation) — impossible with
  the frozen ctx, which carries one boolean for the *current*
  yaw and no `BlockWorld`. The turn-away-and-wait is the only
  causal expression of that rule through the frozen contract,
  and with walk speed ≤0.24/tick vs a 1.0-ahead probe it turns
  before entry. Pinned by `wanderland_never_walks_into_blocked_
  ahead` (zero velocity on every blocked tick, yaw always
  changed, resumes at walk speed when the probe clears).
  Edge: in a fully enclosed spot WanderLand can monopolise the
  scheduler turning forever (bout clock frozen) — inherent to
  the probe-only design, noted.
- **Stuck re-pick (= `collided_horizontally`):** the flag lives
  on `AnimalState`, not in the frozen `AiContext`, so WanderLand
  emulates it: commanded-to-move last tick (`stuck_armed`,
  ref pos/tick captured at :314), grounded, exactly
  `tick_count == ref+1`, XZ unchanged (<1e-9) ⇒ re-pick
  (:226-231, :294-297). Detection takes ≤2 ticks against a wall
  (first tick may advance up to the wall). It cannot false-fire
  across scheduler preemptions (Swim/Panic/Tempt) or jump-assist
  airborne ticks, because the `ref+1` tick equality then fails
  — conservative in the right direction. Diagonal wall-slides
  that change XZ are left to the ahead probe. Pinned by
  `wanderland_stuck_repick_when_bridge_does_not_move_entity`.
  Accepted as a faithful emulation, documented (:43-50).

### B6. IdleLook — **PASS**

LOOK mutex (:390-392); active bout 40–100 ticks writing random
`head_yaw_add ∈ ±0.9` / `head_pitch ∈ ±0.35` (:360-376), then a
40–100 tick idle pause (neutral head, `can_use` false) so
Watch/Graze can run — the same single-goal necessity as B4.
Body yaw/velocity/position are never touched (pinned:
`idlelook_varies_head_yaw_body_still` — yaw varies across
bouts, body yaw stays 33.0, vel/pos stay 0). Note: an active
bout preempted by WanderLand freezes its internal countdown
and resumes the same pose after the rest window — continuous
pose, no spurious re-draw; acceptable.

### B7. Graze: gating, pitch, cooldown, hook latch — **PASS-WITH-NOTE** (goal) / hook unreachable in production

Goal logic is spec-exact (§6.8): LOOK mutex; sheep-only via
factory flag; `can_use = standing_on_grass && !in_water &&
(active || eligible)` (:468-470); active bout 40–100 ticks
writing `head_pitch = 0.85`, `head_yaw_add = 0` (:497-499);
leaving grass/in-water aborts without completion credit and
zeroes pitch (:473-480). Cooldown: on completion,
`cooldown_ticks_left = 600` and
`next_eligible_tick = tick_count + 600` (:504-505), gated by
the dual-clock `eligible()` (:451-453) — clock expiry for
scheduler callers, internal countdown for frozen-clock direct
callers. All pinned (`graze_sets_pitch_only_on_grass_and_
completes`, `graze_cooldown_gates_reentry_for_600_ticks`,
`graze_aborts_without_completion_when_leaving_grass`).

The completion hook (`completed_bouts += 1`,
`just_completed = true`, consumed via `take_just_completed`,
:501-503, :456-460) **works concretely but is unreachable
through the production path**: the factory boxes goals into
`AiScheduler.goals: Vec<Box<dyn Goal>>`, and neither
`AiScheduler` nor `AnimalWorld` exposes a downcast/accessor, so
nothing in `AnimalWorld::tick` can read the latch. Block
mutation (grass→dirt) is likewise impossible inside the goal
(no `BlockWorld` in ctx, no graze `AnimalEvent` variant in
§5) — the file documents this deferral (:55-64). Since §6.8
itself mandates only pitch + cooldown gate, this is a dead-hook
minor, not a §6 breach; but the integrator should either wire
access (accessor/downcast or a state-mirrored counter) in a
later wave or explicitly KD the latch as test-only. Related
scheduling consequence (spec-order-inherent, not an I4
defect): Graze sits after IdleLook and WatchClosest, so in a
clustered showcase (nearby animals ≤6 for WatchClosest) Graze
slots are rare — T2 graze evidence may need an isolated sheep.

### B8. Tempt bridge gating contract — **PASS** (hypothesis in brief refuted)

The brief's hypothesis "goal itself doesn't check held item" is
**false**: `Tempt::can_use` (`entities.rs:1290-1295`) requires
`ctx.held_item == Some(self.food_item)` **and**
`target_dist > stop_dist`. The bridge adds the species-level
gate on top: `target = Some(player_pos)` iff held ∈
`params.tempt_foods` (A3). Double gating is correct and safe:
wrong item ⇒ no target (bridge) and no goal (item check);
right item ⇒ exactly the matching per-food `Tempt` engages.
No max range exists at either layer (§6 specifies none).
Stop behaviour: engages while `dist > 2.0`, so it rests in
`(2.0 − step, 2.0]` — pinned `> 1.5` and `≤ 2.0`
(`tempt_engages_with_wheat_disengages_at_stop_and_rejects_
wrong`), satisfying §6's "stops ≥1.5". Bridge-level pig wiring
pinned in `animals.rs:tempt_target_wiring`; per-species index
pinning in B1; end-to-end cow approach through `AnimalWorld`
pinned in `play.rs:showcase_tempt_moves_cow_toward_player_
with_wheat`.

### B9. Swim reuse pin — **PASS-WITH-NOTE**

Existing `Swim` is used unchanged at index 0 (all species):
`can_use = in_water`, `tick` sets `vel_y = 0.12` and faces the
target if any (`entities.rs:999-1014`). The FIXA2 liquid drag
is applied by the I3 bridge post-move, not inside the goal
(§1.2/§5.3 supersession) — pinned by `swim_reuse_stub_velocity_
pinned` and the scheduler-priority test (idx 0, vel_y 0.12).
Note: Swim does not zero horizontal velocity, so an animal
walking into water keeps its XZ velocity while swimming
(velocity-persistence is the existing goal system's design);
and the resulting surface-band oscillation is spec risk R-6,
owned by T2 — no end-to-end swim-afloat test exists yet (B13).

### B10. Panic reuse pin — **PASS**

Existing `Panic` at index 1 with `Panic::new(params.panic_speed)`
(legacy 1.25 default never used by the factory); `can_use =
hurt_recently`, which the bridge drives from the 30-tick
`panic_ticks` window (A8) — expiry falls back to WanderLand
(pinned `panic_expires_when_hurt_flag_clears`). Tick flees the
attacker, else the target, else forward
(`entities.rs:1041-1052`); magnitude pinned to params speed
(`panic_goal_flees_attacker_magnitude_and_flag_expiry`, and
scheduler test Panic@1 fleeing −x at exactly `panic_speed`).
Edge noted: hurt with `attacker = None` flees the tempt target
if set, else straight ahead — unspecified in §5/§6, harmless.

### B11. FollowParent reuse pin — **PASS**

Existing unit struct at the index after Tempt(s), before
WanderLand, for all species: `can_use = is_baby && parent dist
> 3`, tick `move_towards(parent, 1.25)` (`entities.rs:
1322-1341`). The hard-coded 1.25 is legacy goal-native units,
explicitly preserved by F7 ("existing goal structs unchanged");
the factory does not (and per F7 should not) override it. In
`AnimalWorld` it is inert because the bridge always sets
`parent_pos = None` in Wave 4 (§5) — pinned both directly
(`followparent_reuse_inert_without_parent`: None⇒inert,
>3⇒trails, ≤3⇒inactive, adult⇒inactive) and at scheduler level
(FollowParent@3 beats WanderLand for a fabricated baby ctx).
Correct Wave-5-ready wiring.

### B12. WatchClosest position — **PASS-WITH-NOTE**

Factory places `WatchClosest::new(6.0)` after IdleLook, before
Graze (B1 table), unchanged existing goal (LOOK, faces nearest
`nearby_entities` within range). The only defect is the bridge
side (A3 note 2): `nearby_entities` never contains the player,
so in `AnimalWorld` it watches other animals only. Factory
ordering itself is spec-exact.

### B13. Batch-C integration file (§6 accept) — **CONDITIONAL** (deliverable missing)

`crates/mc189-sim/tests/animals.rs` **does not exist** (no
`tests/` directory in `mc189-sim` at all; `cargo test -p
mc189-sim` runs 0 integration tests). §6's heading assigns it
to Batch C and its Accept is "cargo test -p mc189-sim green
incl. new file", with end-to-end scenarios through
`AnimalWorld` + `species_scheduler` on the sparse fixture
(floor top y=64, 1-block ledge, water pool id 9, grass id 2):

| §6 scenario | Status in tree |
|---|---|
| Spawn-settle per species | ✅ `animals.rs` (all kinds, empty scheduler) |
| Wander >2 blocks/600 ticks, never ends in pool | ❌ goal-ctx unit only for blocked probe; no bridge pool run (`play.rs` wander test is >1 block/200 ticks, any-animal, flat stone) |
| Tempt per species + wrong-item control | ⚠️ pig bridge gating + per-species goal indices + cow end-to-end in `play.rs`; no per-species bridge approach/stop matrix |
| Panic flees ≥3 blocks/100 ticks | ❌ goal-direct + scheduler expiry only; no bridge distance run |
| Swim afloat in surface band after 200 ticks | ❌ stub pin + no-Swim sink test only; R-6 oscillation unproven either way |
| Ledge crossing | ✅ bridge (custom WalkEast goal, not species scheduler) |
| Baby pig settles/wanders at halved AABB | ⚠️ settles + AABB dims ✅; wander at halved AABB ❌ |
| Chicken egg via `debug_set_egg_timer` | ✅ (both hook copies) |
| Sheep graze pitch on grass / never stone (via render state) | ❌ goal-direct only; no `AnimalWorld` run |
| Determinism ×2 seeds | ⚠️ same-seed bridge (old `Wander`) + goal-sequence seed divergence; no species-scheduler bridge determinism |

This does not indict the goal code (B1–B12 verify the logic at
unit/scheduler level, and `play.rs` covers spawn+install+wander
+ cow tempt end-to-end), but the §6 Accept and the §15.2 exit
scenarios cannot be claimed literally until the file lands or
the scenarios are formally transferred to T2 evidence. Hence
CONDITIONAL rather than PASS for I4.

### I4 overall: **CONDITIONAL PASS**

Factory tables, indices, speeds/stop, and all goal behaviours
in the brief (WanderLand rest-window justification, turn-away,
Graze latch+cooldown, Tempt double gating, Swim/Panic/
FollowParent reuse pins) verify as coded and unit-pinned.
Conditions before §6 Accept: (1) land the Batch-C integration
file (or formally reassign its scenarios to T2 with evidence),
in particular the pool-wander, swim-afloat, panic-distance,
and graze-through-`AnimalWorld` runs that no current test
exercises; (2) integrator confirms the documented candidate
numbers (rest 30–70, tempt speed factor 1.25, turnaround
semantics) or records them as KD; (3) decide the Graze latch's
production accessibility (B7).

---

## Findings summary

| # | Severity | Finding | Where |
|---|---|---|---|
| 1 | Major (deliverable) | Batch-C `tests/animals.rs` absent; §6 end-to-end scenarios mostly unproven through `AnimalWorld`+`species_scheduler` | B13 |
| 2 | Minor | `WatchClosest` never sees the player (`nearby_entities` = animals only) | A3, B12 |
| 3 | Minor | Graze completion latch unreachable via boxed scheduler in production | B7 |
| 4 | Minor (spec ambiguity) | `ahead_blocked` 1.0-ahead feet-row point probe vs "2-ahead" wording; below-feet-row water unseen | A3 |
| 5 | Note | `Ambient` event never emitted (no §5 emission rule) | A11 |
| 6 | Note | Duplicate `*_PARAMS` / `ITEM_*` / `debug_set_egg_timer` copies across I3/I5/I6 files — value-pinned by tests, drift-guarded | A1 |
| 7 | Note | `hurt()` zero/negative amounts: flash+event, heal-above-max possible; caller-trusted | A11 |
| 8 | Note | Baby `entity.width/height` remain adult values; use `effective_*` | A12 |
| 9 | Note | Spec-order starvation: Graze behind IdleLook+WatchClosest in clusters (order is frozen) | B7 |

**R2 sign-off:** I3 **PASS**. I4 **CONDITIONAL PASS** (code
pass; Batch-C integration deliverable outstanding). No code
changes requested by R2 beyond the integrator decisions noted;
no frozen signature, RNG contract, or §5 number was found
violated.
