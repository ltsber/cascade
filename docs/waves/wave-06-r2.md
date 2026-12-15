# Wave 6 — Reviewer R2 verdict (I3 sim III + I4 goals III)

Scope: `docs/waves/wave-06-spec.md` §R2 (= §12 R2 role), §I3 (§6), §I4 (§7),
frozen signatures §3.1–§3.3. Files audited read-only:
`crates/mc189-sim/src/animals.rs`,
`crates/mc189-sim/src/entities.rs`,
`crates/mc189-sim/src/animal_goals.rs`,
`crates/mc189-sim/tests/animals.rs` (successor), plus diffs against HEAD
(`1bdca80`) and targeted reads of `entities::AttackOnCollide` /
`AiScheduler::tick` / `play.rs` interact handling for exhaustiveness.

Evidence commands (offline, `CARGO_BUILD_JOBS=2`,
`TMPDIR=/home/ltsber/.cache/mc189-tmp`):

- `cargo test -p mc189-sim --offline` → **275 passed, 0 failed**
  (249 unit + 8 `tests/animals.rs` + 18 `tests/animals_wave5.rs` + 0 doc),
  matching the expected 275. Re-run at end of audit: identical.
- `cargo clippy -p mc189-sim --offline --all-targets -- -D warnings` →
  exit 0, clean.

Line numbers below are current-tree lines at audit time.

## A. I3 — `animals.rs` / `entities.rs`

### A1. `AnimalKind::Mooshroom`, spawn 96, `all()` 15-variant order — PASS
- Enum appended after `Wolf`, before `Ocelot` (`animals.rs:181`);
  `spawn_type()` → `96` (`:202`), `params()` → `&MOOSHROOM_PARAMS` (`:224`).
- `all() -> [AnimalKind; 15]` (`:237-255`) is spawn-id order:
  Bat65, Pig90, Sheep91, Cow92, Chicken93, Squid94, Wolf95,
  **Mooshroom96**, Ocelot98, Horse/Donkey/Mule/SkeletonHorse/ZombieHorse100,
  Rabbit101. Test `mooshroom_spawn_variant_zero_and_ids` pins
  `all().len()==15`, `all()[7]==Mooshroom`, `EntityKind::Mob(96)`,
  variant/markings 0, halved baby AABB 0.45×0.65.
- `species_params_match_mob_table` loops all 15 kinds against
  `entities::mob_size` (MOB_TABLE MushroomCow 96 = 0.9×1.3,
  `entities.rs:513-514`), so params↔table is machine-checked, not asserted
  by eye.

### A2. `MOOSHROOM_PARAMS` fields — PASS
`animals.rs:384-406` matches frozen §3.1 field-for-field and is
byte-identical in values to `COW_PARAMS` (`:356-378`) except
kind/spawn_type: width 0.9, height 1.3, health 10.0, walk 0.21,
panic 0.34, tempt `[296]`, breed `[296]`, fall_clamp 0.0, baby_scale 0.5,
`Mover::Land`, tex 64×32, growth 24000, empty prey/heal, no tame item.
Re-export single-home respected (`animal_cow_chicken.rs` re-exports only,
F8; that file is I5's line, value-equality pinned there).

### A3. Item consts + `InteractOutcome` appended variants — PASS (sim-side)
- `ITEM_BOWL=320`, `ITEM_RED_MUSHROOM=40`, `ITEM_MUSHROOM_STEW=282`
  (`animals.rs:152-154`) — frozen §3.2 values, pinned in
  `mooshroom_bowl_stew_bucket_not_applicable`.
- `Stewed{consume}` / `MooshroomSheared{consume}` appended after
  `NotApplicable` (`:931-932`); no existing variant reordered (append-only,
  F2).
- Exhaustiveness elsewhere: no exhaustive `InteractOutcome` match exists
  inside mc189-sim (only `assert_eq!` comparisons), so the sim crate is
  self-consistent — test+clippy green prove it. The one exhaustive consumer
  is `play.rs::outcome_consumes` (I7, Batch C). At audit start `play.rs`
  was unmodified and would not have compiled against the new variants;
  **during this audit I7 landed concurrently** (`Stewed`/`MooshroomSheared`
  added to `outcome_consumes` and `apply_interact_outcome`, `walk_bounds`
  supplied at the `AnimalTickInput` literal, `health_frac` in render-state
  literals). One residual game-crate compile error was observed at
  `play.rs:1168` (I7 `SpawnWorld` adapter returns `u8` where frozen §3.5
  signature wants `u16`) — that is R4/I7 scope, in a file actively being
  edited, and is **not** an I3/I4 defect. Integrator must re-check
  `mc189-game` once I7 settles (see Cross-batch note).

### A4. `AnimalWorld::ids()` spawn-order — PASS
`animals.rs:1691-1693`: `self.animals.iter().map(|a| a.entity.id).collect()`
— Vec order is spawn order (removals preserve relative order). Pinned with
a 3-spawn sequence in `mooshroom_spawn_variant_zero_and_ids`.

### A5. `WalkBounds` + `AnimalTickInput.walk_bounds` appended; `tick()` delegate `None` — PASS
- `WalkBounds{min_x,max_x,min_z,max_z}` (`:942-948`), inclusive-rect docs.
- `walk_bounds: Option<WalkBounds>` appended last (`:958`).
- `tick()` delegate passes `walk_bounds: None` (`:1146`, grep-verified
  single delegate site) → probe false, teleport unclamped: Wave-5 path
  bit-identical by construction. All other `AnimalTickInput` literals in
  sim updated (`animals_wave5.rs` test helper +1 line only; its #13
  live-parent scenario untouched).

### A6. `AiContext::ahead_out_of_bounds` additive (entities.rs) — PASS
`git diff` for `entities.rs` is **6 insertions, 0 deletions**: field
appended last (`entities.rs:928`), `ahead_out_of_bounds: false` in
`AiContext::new` (`:960`); `with_rng` delegates to `new` (`:964-968`), so
"both ctors default false" (§3.3) holds by construction. `can_despawn`,
`AttackOnCollide`, `MOB_TABLE`, `move_entity` untouched (diff has no other
hunks). Bridge assigns `ctx.ahead_out_of_bounds` pre-scheduler from the
pre-move pos/yaw (`animals.rs:1213-1214, 1326`).

### A7. `AnimalRenderState::health_frac` clamp formula — PASS (minor note)
Filled in `render_states` as `(health / params.health).clamp(0.0, 1.0)`
(`animals.rs:1680-1684`), field appended last (`:995`). Matches §3.3.
Note: a `params.health > 0.0` guard returns 0.0 for a hypothetical
zero-health param (avoids NaN); every shipped param has health > 0, so the
formula is equivalent on all real kinds. Test pins 0.5 (pig 5/10),
0.25 (wolf 2/8), 1.0 full, overheal clamp 1.0, negative-health clamp 0.0.

### A8. Bounds probe (2.0 ahead, inclusive rect, `None` ⇒ false) — PASS
`ahead_point_out_of_bounds` (`animals.rs:2159ff`): probe point
`pos + (-sin yaw, cos yaw)·2.0` (same yaw convention as
`ahead_is_blocked`), outside iff `px < min_x || px > max_x || pz < min_z ||
pz > max_z` → edges are inclusive-inside. Bridge gates with
`walk_bounds.is_some_and(...)` → `None` is always false. Test
`ahead_out_of_bounds_probe_edges_and_none_control` pins east-edge true /
generous-rect false / `None` false / `tick()` false / west-inside false /
north-edge true. Minor test gap (non-blocking): no assert with the probe
point *exactly* on an edge; inclusivity is verified by code read.

### A9. Teleport clamp incl. degenerate-rect skip — PASS
Tamed wolf/ocelot teleport (`>32`, existing draw order x-then-z
`next_double` unchanged): destination xz clamped into the 1.0-inset rect
only when bounds set **and** `inset_non_empty` (`min+1.0 <= max-1.0` on
both axes, `:2169ff`, clamp at `:1530-1535`). Interpretation verified:
degenerate on *either* axis skips the *whole* clamp (teleport still
happens to the unclamped dest) — consistent with §3.3's "degenerate rect
⇒ skip" (rect-level, not per-axis). Test pins clamped dest against an
independent `JavaRandom(31)` replication and degenerate-x (width 1.0)
unclamped dest. Minor test gap: degenerate-z not separately pinned; code
path is axis-symmetric.

### A10. Mooshroom interact rows vs §6.3 (first-match: sheep-shear → mooshroom → bucket/cow) — PASS
Inserted after sheep-shear, before bucket/cow (`animals.rs:1781-1809`):
- Shears + adult mooshroom → `MooshroomSheared{consume:false}`, queues
  `AnimalEvent::Shear{id}`, sets **no** state (`sheared`/`wool_regrow_ticks`
  untouched, kind stays Mooshroom) → repeatable. Pinned ×3 in
  `mooshroom_shear_repeatable_stays_mooshroom`.
- Shears + baby → `None`, no event queued. Pinned.
- Bowl(320) + adult → `Stewed{consume:true}`, queues `Milked{id}` (§3.2
  event reuse). Pinned.
- Bowl + baby → `None`. Pinned.
- Bucket + mooshroom (adult **and** baby) → `NotApplicable`, never
  `Milked` (no event). Pinned both ages.
- Dead mooshroom → early dead-return `NotApplicable` before all branches;
  missing id / squid / bat unchanged (`:1745-1747`).
- Wheat (296) falls through to the existing foods path (§9 of `interact`):
  no mooshroom-specific food code, as §6.3(c) requires.

### A11. Breeding sweep unchanged for mooshroom (wheat) — PASS
No hunk touches the breeding sweep (`animals.rs:1554-1634` — diff grep for
breed/Born/parent_id hits only the new params + new tests). Mooshroom
qualifies via `breed_foods=&[296]`, same-kind pair rule, `_ => (0,0)`
variant arm → baby variant 0, `parent_id=Some(first parent)`, midpoint
spawn. `mooshroom_breeds_with_wheat_same_cooldown` pins FedLove →
`Born{Mooshroom}`, `BREED_LOVE_TICKS` applied, both parents
`breed_cooldown_ticks == BREED_COOLDOWN_TICKS` + love consumed,
cooldown blocks re-feed (`None`), baby wheat → `Grew{true}` with
24000/10 growth decrement.

**I3 overall: PASS** (notes A7 guard, A8/A9 test gaps — all non-blocking;
code verified by read where tests are thin).

## B. I4 — `animal_goals.rs` + successor test

### B1. `WanderLand` out-of-bounds branch — PASS
Branch is `ctx.ahead_blocked || ctx.ahead_out_of_bounds` sharing the existing
repick (`animal_goals.rs:418-425`): `repick_heading`, yaw set, vel xz = 0,
`return` before `ticks_left` decrement → bout frozen, no walk that tick.
Grounded-only in production: `can_use` requires
`ctx.entity.on_ground && !in_water && !resting` (`:380-382`) and the
scheduler only ticks usable goals. Draws: `repick_heading_value`
(`:261-270`) is the pre-existing helper (≤8 `next_float` heading draws,
then +137° fallback; no-rng ⇒ immediate +137°) — the OOB branch introduces
no new draw shapes. Test `wanderland_out_of_bounds_repick_zero_vel_existing_draws_only`
replicates the exact sequence (begin_bout float + `next_int_bound(81)`,
then repick floats) and asserts `raw_seed()` equality, heading == replicated
repick, vel 0, `ticks_left == bout` (frozen), then resume decrementing after
probe clears. Parity caveat (pre-existing, shared with `ahead_blocked`):
a same-tick stuck-trigger `begin_bout` before the branch can reset the bout
— unchanged Wave-5 behaviour, not introduced here.

### B2. `HopMove` out-of-bounds branch — PASS
Grounded-only by structure: probe consulted only inside
`if ctx.entity.on_ground` (`animal_goals.rs:792-799`), same shared repick,
vel xz zeroed, return before bout decrement; airborne branch (`:806-815`)
never reads either probe (arc committed) — exactly §7.1. Test
`hopmove_out_of_bounds_grounded_turns_away_airborne_committed` pins:
grounded repick away from heading, no hop (`vel_y` untouched 0), vel xz 0,
`ticks_left` frozen at 30, no-rng fallback heading 10°→147° (+137°),
airborne heading/vel_y unchanged with bout advancing (30→29).

### B3. `PreyAttack` semantics — PASS (one minor production-path note)
Code: `animal_goals.rs:1332-1435`; consts `:1290-1297`.
- **Epsilon 0.05 strict**: progress iff `d < last_dist − 0.05`
  (`PREY_STALL_PROGRESS_EPSILON=0.05`, code `:1419`); else
  `since_progress += 1` (saturating); `last_dist` updated every target tick,
  distance = pre-move 3D `dist` to `ctx.target`. First tick after
  construction/target-loss: `last_dist=+∞` ⇒ counts as progress.
  Test pins 0.04-decrease = no progress, 0.06 = reset, unchanged = increment.
- **201st-tick trigger**: `since_progress > 200`
  (`PREY_STALL_LIMIT_TICKS=200`). Test: ticks 0..=200 delegate with
  `since_progress == tick` (tick 0 = progress baseline), tick 201 triggers.
- **Trigger tick**: tracker reset, `cooldown_until_tick = tick_count + 100`
  **and** mirror `cooldown_ticks_left = 100`, vel xz zeroed (vel_y untouched),
  `return` — delegation skipped (test asserts vel exactly 0 where inner
  would have set chase velocity). No damage that tick by construction.
- **Cooldown**: `can_use` false while `in_stall_cooldown` (`left>0 &&
  (until==0 || tick_count < until)`) — absolute-clock expiry wins over stale
  mirror; direct ticks during cooldown burn `cooldown_ticks_left` only
  (frozen-clock mirror) with vel zeroed, no chase/damage; resume tick clears
  and delegates. Test pins can_use false at trigger+99, true at +100,
  no melee damage on a direct cooldown tick at range 1.0, cleared fields on
  resume. Minor test gap (non-blocking): no test burns all 100 mirror ticks
  at a frozen `tick_count`; the mirror arithmetic is read-verified
  (decrement per direct tick, clear+delegate on reaching 0) and the
  absolute-clock production path is fully pinned.
- **Target-loss reset**: `tick` with `ctx.target=None` resets tracker to
  `+∞`/0 then delegates to inner (inner cooldown decrements saturating —
  matches `KillerBunnyAttack` delegation parity). Pinned by direct-tick
  test (50 stuck ticks → None tick resets → new target counts as progress).
  **Minor production-path note (non-blocking):** `AiScheduler::tick`
  (`entities.rs:1525-1538`) only ticks the first `can_use` goal, and
  `PreyAttack::can_use` is false with no target, so in scheduler flow the
  reset-on-None tick never runs and the tracker carries across a target gap
  (gap ticks are simply not counted). This cannot affect the KD#28 ridge
  scenario (target persists in aggro throughout) and strike-through distance
  progress on reacquisition still resets naturally when the new target is
  closer; worst case is a slightly early stall trigger after a gap. The
  docstring claim is true at the goal-API (direct-tick) level. Recommend a
  one-line doc clarification in a later wave; not a gate blocker.
- **Zero RNG**: neither `can_use` nor any `tick` path touches `ctx.rng`
  (inner `AttackOnCollide`, `entities.rs:1178-1195`, draws nothing;
  mutex delegates `MUTEX_MOVE`). Tests assert `raw_seed()` unchanged across
  chase/melee/stall/cooldown/resume, and
  `preyattack_probes_leave_nonprey_seed_sequence_unchanged` interleaves
  300 prey probes into the WanderLand/IdleLook seeded sequence on the same
  stream for seeds 42 and 777 with bit-identical output vs unprobed — the
  strongest form of the zero-draw pin.
- Delegation fidelity: chase speed, ≤2.0 melee via inner, 20t inner
  cooldown, `damage_dealt` reuse all pinned in
  `preyattack_delegates_chase_melee_cooldown_zero_rng`; sustained closing
  300 ticks never arms cooldown.

### B4. Scheduler replacements at same indices; counts unchanged — PASS
Only the goal *type* changed at four slots; `add_goal` counts identical
(diff is type swaps + docs):
- wolf wild (`wolf_wild_scheduler`, `animal_goals.rs:1690`): **index 1**,
  5 goals (Swim, PreyAttack, WanderLand, IdleLook, WatchClosest).
- wolf tamed (`:1574`): **index 1**, 6 goals (…FollowOwner at 2).
- ocelot wild (`:1550`): **index 5**, 9 goals (Swim, AvoidPlayer, Panic,
  Tempt×2, PreyAttack@5, WanderLand, IdleLook, WatchClosest).
- ocelot tamed (`:1592`): **index 1**, 9 goals.
All pinned behaviorally by running index in
`prey_rows_use_preattack_at_same_indices_counts_unchanged` (chase velocity =
`attack_speed(p)` at the expected indices) plus pre-existing scheduler
tests updated only in slot-name comments. `entities::AttackOnCollide`
verbatim (entities diff has no hunk there) — hostiles/killer-bunny unaffected.

### B5. Mooshroom = cow row, 8 goals — PASS
`species_scheduler` match arm adds `AnimalKind::Mooshroom` to the
Pig/Sheep/Cow/Chicken arm (`animal_goals.rs:1624-1635`) with graze flag
`kind == Sheep` = false → Swim, Panic, MateNear, Tempt×1 (296),
FollowParent, WanderLand, IdleLook, WatchClosest{6} = **8 goals, no Graze**.
Test pins count equality with cow and WanderLand reached at index 5.

### B6. Successor test semantics (`tests/animals.rs`) — PASS
Diff is minimal (24+/12−): rename to
`baby_pig_halved_aabb_follows_live_parent_wave6` (`tests/animals.rs:375`),
halved-AABB asserts verbatim (`:388-392`), header/comments updated. Live
wiring added: `b.parent_id = Some(mother)` (`:409`) after installing the
species scheduler; first active tick now asserts **both** spec-required
`vel[0] > walk_speed` toward the mother (+x) **and** the stronger
`speed_xz ≈ 1.25` (FollowParent speed) — strictly stronger than §7.3's
">= walk" minimum. Mirrors `animals_wave5.rs` #13, which is untouched
except the forced `walk_bounds: None` literal field.

**I4 overall: PASS** (minor notes B3 target-loss scheduler path +
frozen-clock test gap — non-blocking; all frozen §7.1/§7.2 semantics
verified in code and pinned by tests).

## Cross-batch note (not an R2 defect)
During this audit the I7 agent landed `play.rs` changes concurrently
(Batch C). Observed at that moment: exhaustive `InteractOutcome` handling
for `Stewed`/`MooshroomSheared` present, `walk_bounds` wired, `health_frac`
literals updated; one remaining `mc189-game` compile error in I7's own
`SpawnWorld` adapter (`play.rs:1168`, `u8` vs frozen `u16`). R2 makes no
verdict on I7/Batch-C; integrator/R4 must re-verify `mc189-game` after I7
settles. The sim crate (R2 scope) is green and clippy-clean as-is.

## Findings register
| # | Sev | Item | Disposition |
|---|---|---|---|
| R2-1 | minor | PreyAttack target-loss reset unreachable via `AiScheduler` (tick never called with `target=None` in production); docstring overstates | Non-blocking; doc clarification later wave |
| R2-2 | minor (test gap) | Frozen-clock mirror countdown expiry not pinned by a 100-direct-tick frozen test; code read-verified | Non-blocking |
| R2-3 | minor (test gap) | Probe exact-edge inclusivity + degenerate-z teleport not directly asserted; code read-verified | Non-blocking |
| R2-4 | note | `health_frac` zero-health guard vs literal formula; equivalent for all shipped params | Non-blocking |
| R2-5 | cross-batch | `mc189-game` compile error observed in concurrently-landing I7 adapter (`play.rs:1168`) | R4/integrator scope, re-verify after I7 |

## Overall verdicts
- **I3 (sim III): PASS**
- **I4 (goals III + successor): PASS**

No load-bearing defects found in R2 scope. All frozen §3.1–§3.3 signatures,
§6.3 interact rows, §7.1 bounds branches, and §7.2 PreyAttack semantics
(epsilon, 201st-tick trigger, skipped delegation, dual cooldown clocks,
zero RNG, same-index swaps, unchanged counts) verified against code;
`cargo test -p mc189-sim` 275/275 green; clippy `-D warnings` sim clean.
