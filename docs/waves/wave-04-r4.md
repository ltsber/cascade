# Wave 4 — R4 review (I7 play.rs integration + I8 sounds)

Reviewer R4, independent audit of spec §9 (I7) and §10 (I8) against the
tree as audited **2026-12-15 ~06:49 IST**. Method: full reads/greps of
`play.rs`, `animal_sounds.rs`, pose/model helpers, glow renderer +
`Renderer` trait; python cross-check of `sounds.json`; own cargo runs
(offline, `CARGO_BUILD_JOBS=2`, `TMPDIR=/home/ltsber/.cache/mc189-tmp`);
one bounded live run + screenshot (X healthy, §A5).

Snapshot notes (load-bearing for line numbers / status):

- HEAD = `d7a8f49 feat(wave3-fix+wave4): …` (combined Wave-3-fix +
  Wave-4 commit). `play.rs` mtime 01:27, unchanged during this audit.
- **Mid-audit tree change:** at ~06:46–06:49 the integrator landed the
  I2 renderer binding as *uncommitted* modifications to
  `crates/mc189-render/src/glow_renderer.rs` + `lib.rs`. Glow line
  numbers below are as of 06:49 and may drift; the play.rs verdicts are
  unaffected (play.rs still does not call the new API — §A4).

## Verdict summary

| Item | Verdict |
|---|---|
| A1 Scheduler installed at spawn (every animal) | **PASS** |
| A2 Env hooks parse & semantics (spawn/tempt/log) | **PASS** (2 minor notes) |
| A3 Tick in 20 Hz accumulator + pause freeze | **PASS** |
| A4 Render path (atlas binding, cull, yaw, poses, submit) | **FAIL — blocker** (mesh/pose/cull logic PASS; submission missing in play.rs) |
| A5 I7 logs in `/tmp/opencode/i7/` | **LIMIT** (absent; audited vs code + own runs) |
| **I7 overall** | **FAIL** (sim integration correct; animals invisible — spec §9 render + §15.3 cannot pass until §A4 fix) |
| B I8 `animal_sounds.rs` | **PASS** (1 minor doc inaccuracy) |
| Live capture | **done** (X OK; log + screenshot — visuals FAIL by code, see §A5) |

---

## A. I7 — `crates/mc189-game/src/play.rs` (spec §9)

### A1. Scheduler installed at spawn for every spawned animal — PASS

- Single spawn path: `spawn_showcase_animals` (play.rs:791–810), sole
  production caller at :1537; the only `animals.spawn(` call in
  `mc189-game` is :801. No other path can create a scheduler-less animal.
- Per animal in the `ANIMAL_SPAWNS` loop (:797–807):
  `animals.spawn(params, [x, surface_y(world,x,z), z], baby)`, then
  `if let Some(state) = animals.get_mut(id) { state.scheduler =
  species_scheduler(state.params); state.entity.persistence_required =
  true; state.entity.yaw = yaw_deg_facing(…) }` (:802–805). Exactly the
  spec §5/I4 contract — `AnimalWorld::spawn` deliberately starts with an
  empty `AiScheduler::new()` (animals.rs:356) and documents that callers
  must install goals via `get_mut` (animals.rs:338–339), so without this
  animals would settle and idle in place.
- Test `showcase_spawn_installs_schedulers_persistence_and_wanders`
  (:3473–3513) asserts for **all 5 ids**: non-empty `scheduler.goals`,
  `persistence_required`, feet at surface y=64, baby flag on id[4], and
  >1-block displacement of at least one animal within 200 ticks. Passes
  in the full game run (§Tests).

### A2. Env hooks — `CASCADE_SPAWN_ANIMALS` / `CASCADE_TEMPT_ITEM` / `CASCADE_ANIMALS_LOG` — PASS

- Parse (`new()`, :1522–1524): `env_is_one` (:717–719) requires exact
  `"1"` (no trim — `" 1"`/`"true"`/`"0"` ⇒ false, pinned by test
  :3381–3385); `parse_tempt_item` (:724–726) = trimmed `u16`, garbage /
  negative / overflow ⇒ `None`, exactly spec §9. Both read once at
  construction beside the other `CASCADE_*` probes.
- Spawn semantics (:768–774): Pig (2.5, 2.5), Sheep (−2.5, 2.5),
  Cow (2.5, 5.0), Chicken (−2.5, 5.0), baby Pig (0.0, 5.0) around
  centre `[8.5, spawn_y, 8.5]` — 5 animals, species order and
  ±2.5/±5 magnitudes per spec; all inside the synchronously loaded
  centre chunk (asserted :3461–3465). Y per animal = top-down first
  solid +1 via `surface_y` (:753–762, fallback 72.0), unit-tested on a
  hand-built `VoxelWorld` (:3433–3442). `persistence_required=true`
  (§5 step 7 anti-despawn) at :804.
  - *Minor:* all z-offsets are positive (south half only); "±2.5/±5" in
    spec is ambiguous, x signs do vary. Acceptable literal reading.
  - *Minor:* `surface_y` scans the whole column top-down, so an animal
    under a tree canopy would spawn on the canopy. Literal spec
    ("first solid below spawn scan"); noted, not a finding.
- Tempt precedence (:729–745, :1927): `tempt_item_for` returns the
  `CASCADE_TEMPT_ITEM` override **first, unconditionally**, else the
  selected hotbar item iff stack non-empty and `selected_is_food`
  (survival food table). Test :3398–3412 pins override-wins at slots
  0/12, food fallback (bread/steak ids), block/depleted ⇒ `None`.
  The returned id is still membership-tested per species in sim
  (`tempt_hit`, animals.rs:459). Note `"0"` parses to `Some(0)` (air) —
  harmless, never matches a tempt food.
- Event logging / drain (:1926–1955): `tick_animals` consumes the `Vec`
  returned by `AnimalWorld::tick` by value each tick.
  `Died` always logs one line with I8 `sound_name(kind,&ev)`;
  everything else logs only under `animals_log` (spec requires
  LayEgg/Shear gated; logging Hurt/Ambient gated too is a superset,
  fine). **No unbounded accumulation:** sim `tick` does
  `mem::take(&mut pending_events)` first (animals.rs:415) — the only
  pusher is `hurt()` (:400), which play.rs never calls, so the pending
  vec is empty in the showcase; per-tick event vecs are iterated and
  dropped in `tick_animals`. Probe (:2509–2530): every 120 frames
  `cascade-animals: n=<count> tick=<t> pig0=<pos|none>` exactly as spec.
- Env-off: empty `AnimalWorld`, `build_animal_meshes` early-returns
  (0,0) when `!spawn_animals` (:1964). *Minor:* the entity atlas is
  still built at startup even env-off (:1525–1533) — CPU-only waste,
  no behavioural/visual difference; spec §9 load step is unconditional.

### A3. Tick placement + pause freeze — PASS

- `TICK_SECS=0.05` (:56) accumulator only — no second timer.
  `self.tick_animals()` at :2333 inside
  `while !screens_active && accumulator >= TICK_SECS && ticks < 8`,
  after `step_player`/hand/survival ticks, subtracting `TICK_SECS`
  per iteration.
- Pause freeze (SETTINGS-WIRE interaction): while any screen is open
  (`screens_active`, :2158) the loop body never runs and the
  accumulator is drained to 0 (:2337–2339), with the explicit comment
  "no player tick, no survival/eat tick, **no animal tick**"
  (:2257–2261). **Animals freeze with the world when a screen is
  open — correct, and documented in code.** Rendering/mesh-building
  continues while paused (frozen poses redrawn), which is correct.
- Live confirmation: probe `tick=` advanced 303 → 599 during the
  bounded live run (§A5).

### A4. Render path — FAIL (blocker is I7 submission, not mesh logic)

Mesh/pose/cull logic (all verified in code + unit test
`build_animal_mesh_counts_hurt_tint_and_baby_scale`, :3538–3647):

- **64-block cull:** `animals.render_states(cam, 64.0)` (:1973) →
  Euclidean `≤ r²` filter (animals.rs:622–649), called with
  `cam.pos = player.eye_pos()` (:2485–2486, :2507). Placement after
  chunk draws (:2498–2501), before hand draw/`present` (:2551) ✓.
- **Yaw:** spawn facing via `yaw_deg_facing` = `atan2(−dx, dz)` deg
  (:778–782; 0=+z, 90=−x, pinned :3467–3469). Builder rotation
  `wx = lx·cosY − lz·sinY; wz = lx·sinY + lz·cosY` (model.rs:597–598,
  normals :570–574) matches spec §4 verbatim.
- **Walk phase → legs:** `walk_phase` accumulated in sim
  (animals.rs:556–558) → state (:639) → `pig_sheep_pose_for_state` /
  `cow_pose` / `chicken_pose` → `quadruped_pose` diagonal
  `sin(walk)·0.65` `[s,−s,−s,s]` (model.rs:1047–1067); chicken legs
  `[s,s,0,0]`, `s=sin(walk)·0.5` (:1081–1100). Leg swing applied
  per-leg-pivot in the builder.
- **Hurt tint:** `state.hurt_ticks > 0` (:889) → `build_part_mesh(…,
  hurt)` → `shade_for` g/b ×0.3 (model.rs:366–368). Test asserts r>g
  on all verts when hurt, grey when not. (Unreachable live in the
  showcase — play.rs never calls `hurt()` — but the path is correct.)
- **Baby scale:** pig/sheep via `pig_sheep_pose_for_state` (baby⇒0.5,
  model_pig_sheep.rs:306); cow/chicken via `species_scale(is_baby)`
  (model_cow_chicken.rs:328–334). Uniform scale only (no ×1.35 head
  ratio) — the I6-documented deviation, KD-acceptable. Test asserts
  baby top < adult top.
- **Graze/wing/peck consumption:** `build_animal_mesh` (:838–891)
  dispatches correctly per kind: pig/sheep `pig_sheep_pose_for_state`
  (graze arrives folded in sim `head_pitch`, helper passes
  `graze_pitch=0` so the builder's `head_pitch+graze_pitch` cannot
  double-apply — model.rs:502, documented model_pig_sheep.rs:282–286);
  sheep wool overlay via `sheep_model(state.sheared)` (test: 8 vs 6
  parts); cow `cow_pose` neutral head; chicken `chicken_pose` with
  `state.falling` ⇒ wing `sin(tick·0.6)·0.9` only while falling,
  else 0, plus deterministic peck (model.rs:1086–1096). Grep confirms
  these are the call sites play.rs uses; part counts pig 7 / sheep
  8·6 / cow 9 / chicken 8 asserted in test.
- **Entity-atlas binding in the renderer (landed mid-audit):**
  `Renderer::set_entity_atlas` default no-op (lib.rs:599);
  `GlowRenderer.entity_texture` (glow_renderer.rs:247), upload
  NEAREST min/mag, **no mipmap**, flip-vertical, invalid⇒keep-previous
  (:816–877); `texture0_source` = EntityAtlas iff
  `(Entity, has_texture)` (:207–212), shared by `draw_mesh` (:1003
  via `texture0_for_layer` :469–474) and `draw_gpu_layer` (:591) so
  every draw rebinds TEXTURE0 and chunk draws cannot leak the entity
  texture; `destroy()` deletes it (:659). Its 3 unit tests pass
  (§Tests). As library code this satisfies spec §4.

**Why FAIL:** play.rs never uses any of it.

1. `new()` never calls `renderer.set_entity_atlas(&img)` — instead it
   prints `BLOCKED-ON-I2 … not landed` (:1544–1562), a comment that is
   now stale re the renderer but describes an omission that remains.
2. `build_animal_meshes(&self, …)` (:1963–1987) builds each mesh,
   counts vertices, then `drop(mesh)` (:1984) — the
   `draw_mesh(&mesh, RenderLayer::Entity)` line exists only in a
   comment (:1978–1983). It takes `&self`, so it *cannot* call the
   `&mut self` renderer; the frame code discards the stats
   (`let _animal_mesh_stats`, :2506–2508).
3. Net effect: with `CASCADE_SPAWN_ANIMALS=1` animals simulate,
   wander, tempt and probe-log, but **nothing is ever drawn** — spec
   §9 render step and §15 exit-gate live evidence (4 species visible)
   fail. Screenshot confirms (§A5).

Fix (exactly as play.rs's own comment prescribes, now unblocked):
call `renderer.set_entity_atlas(&img)` once when `load_entity_atlas`
succeeds in `new()`; make the per-frame animal draw `&mut`-capable
(inline in `update` between chunk draws and `present`, or change
`build_animal_meshes` to `&mut self`) and submit
`draw_mesh(&mesh, RenderLayer::Entity)`; delete the BLOCKED logs.
No renderer change needed.

### A5. I7's own logs + live capture — LIMIT (logs) / done (live run, FAIL visuals)

- `/tmp/opencode/i7/` **does not exist** (checked; no i7-named files
  under `/tmp/opencode`). I7's test/clippy claims therefore could not
  be audited against its logs; substituted own runs (§Tests) — all
  green, consistent with code. **LIMIT-logs noted.**
- Live capture: **done** (not LIMIT-X). `xdpyinfo` OK (:0 healthy).
  Bounded debug run
  (`CASCADE_SPAWN_ANIMALS=1 CASCADE_ANIMALS_LOG=1
  CASCADE_TEMPT_ITEM=296 ./target/debug/cascade --play --seed 42`):
  booted, `spawned 5 showcase animals (ids [1..5], entity_atlas=true)`,
  `BLOCKED-ON-I2 …` line, then probe lines
  `cascade-animals: n=5 tick=303 pig0=[11.0, 63.9, 11.0]` →
  `tick=599 pig0=[11.0, 64.1, 11.0]` (tick advancing live; pig0 x/z
  displacement <0.1 at 1dp between probes — inconclusive at this
  rounding/terrain, unit wander test on flat stone is the stronger
  evidence; sim AI quality is R2's scope). Screenshot at ~28 s
  (`/tmp/opencode/r4-live.png`, seed 42, yaw 0 toward water/slope)
  shows terrain + hand and **no animal pixels** — consistent with
  §A4 (primary evidence is `drop(mesh)`, not the screenshot alone).
  The binary raced the renderer landing, but play.rs was unchanged,
  so the no-draw conclusion holds for the current tree.

### A6. Scope/gate notes

- Animal code in play.rs is confined to the §9 helpers/fields/
  `tick_animals`/`build_animal_meshes`/probe + tests; the screens-pause
  gate is reused, not modified, for animals.
- FIXC2-gate ordering and an I7-only diff cannot be verified: I7
  landed inside the combined Wave-3-fix+Wave-4 commit `d7a8f49`
  (`hand.rs` in the same commit). Recorded as LIMIT, not a finding
  against I7 code.

---

## B. I8 — `crates/mc189-sim/src/animal_sounds.rs` (spec §10) — PASS

- **Frozen signature + alias:** `pub fn sound_name(kind: AnimalKind,
  ev: &AnimalEvent) -> Option<&'static str>` (:71) exactly as spec;
  `sound_for_event` (:111–113) delegates identically; the full-table
  test asserts alias agreement on all 20 kind×event combos.
- **Mapping vs `sounds.json` on disk** (python, independent of the
  Rust test): `local-assets/vanilla-1.8.9/assets/minecraft/sounds.json`
  has 246 keys; exactly 13 `mob.{pig,sheep,cow,chicken}.*` keys
  (say/death|hurt|shear|plop/step as documented :15–20). All 9
  distinct non-None mapped names exist as keys:
  `mob.pig.say/.death`, `mob.sheep.say/.shear`, `mob.cow.say/.hurt`,
  `mob.chicken.say/.hurt/.plop` — **assert pass, zero missing**.
  Absent-key claims verified true: no `mob.pig.hurt`, `mob.sheep.hurt`,
  `mob.sheep.death`, `mob.cow.death`, `mob.chicken.death`; the 4
  `mob.*.step` keys and player-wide `random.eat` exist but have no
  event row (documented :22–27). Fallback rows (pig/sheep hurt→say,
  sheep died→say, cow died→hurt, chicken died→say) are marked
  FALLBACK with per-row confidence (HIGH/MED/LOW) in the module table
  (:37–58) — honest, not dressed as DIRECT.
- **Died embedded-kind precedence:** match binds `kind: died_kind`
  from the event and ignores the passed `kind` (:87–96), documented
  (:66–70, dead animal already removed) and tested
  (`died_uses_embedded_kind_over_passed_kind`: Pig-arg/Cow-event ⇒
  `mob.cow.hurt`, etc.). Consistent with play.rs passing the embedded
  kind for Died (:1941).
- **None cases correct:** LayEgg ⇒ `Some(mob.chicken.plop)` for
  chicken only, else `None`; Shear ⇒ `Some(mob.sheep.shear)` for
  sheep only, else `None` (:97–105). No `*.eat` (or any invented key)
  anywhere in code — `.eat` appears only in comments stating absence.
  Tests `silent_combinations_return_none` + full 20-cell table pin it.
- **Tests:** 4/4 pass (§Tests), including the textual `sounds.json`
  key-presence test — which genuinely ran here (assets present,
  `checked>0` asserted), matching my python assert.
- *Minor doc inaccuracy:* module doc (:5–6) says I3's tick "emits
  `AnimalEvent::Ambient`" — grep shows `Ambient` is never constructed
  in `mc189-sim` outside this mapper/tests (enum exists,
  animals.rs:288). The Ambient rows are therefore currently dead
  (future Wave-72 use); mapping itself is correct pure logic. Fix the
  comment or emit Ambient in I3; not an I8 mapping defect.
- `docs/waves/wave-04-animals.md` §4 still says all three env hooks
  are "Pending — I7 Batch C" (it predates I7 landing) and contains no
  per-species sound table to disagree with the mapper (only log-line
  mentions :224/:344). Stale-status minor; tables that exist agree.

**I8 overall: PASS.**

---

## Tests / clippy (own runs, this tree)

| Command | Result |
|---|---|
| `cargo test -p mc189-game animal --offline` | **3 pass**, 124 filtered (substring matches only 3 of 7 I7 tests — the other 4 are named `surface_y_*`, `tempt_item_for_*`, `showcase_*`) |
| `cargo test -p mc189-game --offline` (full) | **127 pass, 0 fail** — includes all 7 I7 tests: `animal_env_flag_and_tempt_item_parse_table`, `animal_spawn_plan_shape_and_centre_chunk`, `build_animal_mesh_counts_hurt_tint_and_baby_scale`, `surface_y_first_solid_and_fallback`, `tempt_item_for_override_then_selected_food`, `showcase_spawn_installs_schedulers_persistence_and_wanders`, `showcase_tempt_moves_cow_toward_player_with_wheat` |
| `cargo test -p mc189-sim animal_sounds --offline` | **4 pass**, 165 filtered (`full_mapping_table`, `died_uses_embedded_kind_over_passed_kind`, `silent_combinations_return_none`, `mapped_names_exist_in_sounds_json_when_assets_present`) |
| `cargo test -p mc189-render texture0 --offline` (post-binding tree) | **3 pass** (`texture0_source_*`) |
| `cargo clippy -p mc189-game -p mc189-render --offline --all-targets -- -D warnings` | **clean (exit 0)**, run both pre- and post-renderer-landing |

`model.rs` allows status: exactly two narrow
`#[allow(clippy::too_many_arguments)]` — on frozen-signature
`build_part_mesh` (:484, "frozen spec §4 signature") and the `pb`
table-row constructor (:620). No file/module-level allows. Clippy
`-D warnings` passes *because* of these two documented allows;
nothing else suppressed.

Logs: `/tmp/opencode/r4-*.log`; live: `/tmp/opencode/r4-live2.log`,
screenshot `/tmp/opencode/r4-live.png`.

## Required fix before Wave-4 exit (I7 only)

1. Wire the now-landed renderer binding in play.rs (§A4 recipe):
   `set_entity_atlas` once at load + `draw_mesh(…, RenderLayer::Entity)`
   per animal per frame; remove BLOCKED-ON-I2 log/comments.
2. Re-run live capture (§15.3): screenshot must show the 5 showcase
   animals textured; probed tick/pos lines alone are insufficient.
3. Refresh `wave-04-animals.md` §4 status (no longer "Pending") and
   fix the I8 `Ambient`-emission comment (or emit it in I3).

Everything else in R4 scope (scheduler install, env semantics, tempt
precedence, event drain, accumulator+pause ticking, cull/yaw/pose/
hurt/baby/graze/wing mesh logic, sound mapping) is correct as audited.
