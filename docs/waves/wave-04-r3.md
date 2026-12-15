# Wave 4 — R3 review (I5 pig/sheep + I6 cow/chicken)

Reviewer: R3 of Wave 4. Read-only on code; this file is the only write.
No commit. Spec read first: `docs/waves/wave-04-spec.md` §R3 (line 475),
§7/I5 (lines 350–379), §8/I6 (lines 381–414), §2/§4 frozen context.
Environment for every cargo run: `CARGO_BUILD_JOBS=2`,
`TMPDIR=/home/ltsber/.cache/mc189-tmp`, `--offline`.

## Commands run (verbatim results)

| Command | Result |
|---|---|
| `cargo test --offline -p mc189-render model_pig_sheep` | **6 passed**, 0 failed (`all_pig_sheep_parts_fit_64x32`, `pig_snout_present_no_separate_ear_parts`, `tables_match_model_rs`, `leg_swing_diagonal_pairs_from_walk_phase`, `graze_pitch_moves_head_down_vertex_check`, `wool_overlay_larger_than_core_by_spec_margin`) |
| `cargo test --offline -p mc189-render model_cow_chicken` | **8 passed**, 0 failed (`chicken_peck_dips_head_pitch_on_deterministic_cycle`, `chicken_wing_parts_exist_and_no_tail_part`, `cow_pose_neutral_head_diagonal_gait`, `cow_parts_present_no_separate_muzzle_part`, `falling_and_scale_helpers`, `tables_match_model_rs`, `uv_bounds_all_cow_chicken_parts_fit_64x32`, `fall_flap_pose_rotates_wings_only_while_falling`) |
| `cargo test --offline -p mc189-sim animal_pig_sheep` | **3 passed**, 0 failed (`pig_sheep_params_match_canonical_and_mob_table`, `schedulers_reuse_species_factory_counts`, `shear_sheep_emits_event_once_via_tick`) |
| `cargo test --offline -p mc189-sim animal_cow_chicken` | **5 passed**, 0 failed (`cow_chicken_params_match_canonical_and_mob_table`, `cow_never_lays_egg`, `egg_timer_hook_fires_layegg_with_pos`, `schedulers_reuse_species_factory_counts`, `chicken_fall_clamp_and_falling_render_state`) |
| `cargo test --offline -p mc189-render -p mc189-sim` (full suites) | all binaries ok: 64 render + 169 sim unit tests passed, 0 failed (remaining binaries 0 passed / 1 ignored) |
| `cargo clippy --offline -p mc189-render -p mc189-sim --all-targets -- -D warnings` | **exit 0, clean** (see §C3 for the `too_many_arguments` allows) |

## Independent pixel evidence (R3's own PIL decode, 2026-12-15)

Runtime PNGs under `local-assets/.../textures/entity/` (64×32 each),
alpha>0 counted opaque. Two coverage definitions, reported separately
because they differ on unfold padding corners: *bbox* = the whole
unfold rectangle `(u,v,2dx+2dz,dz+dy)`; *face-union* = the six spec §4
face rects only.

| Texture | Claimed parts (unfolds) | Opaque outside bbox | Opaque outside face-union |
|---|---|---|---|
| `pig/pig.png` (1274 opaque total) | head 8³@(0,0), snout 4,3,1@(16,16), body 10,16,8@(28,8), legs 4,6,4@(0,16) | **0** | **0** |
| `chicken.png` (504 opaque total) | body 6,8,6@(0,9), head 4,6,3@(0,0), beak 4,2,2@(14,0), wattle 4,2,2@(14,4), wings 1,4,6@(24,13), legs 1,2,1@(32,0) | **5** — (36,3..=7), pale yellow (224,204,105) | **5** — same pixels |
| `cow/cow.png` (1637 opaque total) | head 8,8,6@(0,0), body 12,18,10@(18,4), legs 4,12,4@(0,16), horns 1,3,1@(22,0), udder 5,6,1@(52,0) | 0 | **1** — (63,0), pink (247,175,175) |
| `sheep/sheep.png` (context) | head 6,6,8@(0,0), body 8,16,6@(28,8), legs 4,12,4@(0,16) | 0 | 12 — cols50–51 rows8–13 (the strip I5 documents as unresolved) |

Face-occupancy spot-checks (≥1 per species, all 100%): pig head north
64/64, sheep head north 36/36, sheep wool-head top on `sheep_fur` 36/36,
cow head north 64/64, cow body north 216/216, chicken head north 24/24,
chicken body top 36/36, chicken wing top 6/6. Chicken tail region:
cols38–63 rows13–22 = **0/260 opaque**; cols38–63 all rows = 0/832;
rows23–31 all cols = 0/576.

---

## A) I5 — pig/sheep

Files: `crates/mc189-render/src/model_pig_sheep.rs`,
`crates/mc189-sim/src/animal_pig_sheep.rs` (canonical tables/consts in
`model.rs` / `animals.rs`).

### A1. Part tables vs `model.rs` canonical — **PASS**

`tables_match_model_rs` (`model_pig_sheep.rs:393`) asserts
`assert_eq!(pig_model(), crate::model::pig_model())` and both
`sheep_model(true/false)` forms — `PartBox` derives `PartialEq` over
all 9 fields, so this is full value equality, not a spot check. Ran
green above. `all_pig_sheep_parts_fit_64x32` additionally pins the
resolved dims (pig body 10,16,8 unfold [28,8,36,24]; sheep body
8,16,6 unfold [28,8,28,22]; wool head 6,6,6 unfold [0,0,24,12]) and
`fits_in_texture` for every part. The spec §7 overflow candidates
(pig 10,10,16 / sheep 10,16,20) are rejected in the module table
with unfold arithmetic — derivation gate satisfied, nothing LOW
dressed as confirmed (sheep 2×6 strip stays explicitly LOW/omitted,
lines 29, 41).

### A2. Wool layer growth (layer=1: +1px/side geometry, stored-size UVs) — **PASS**

Read in `model.rs:532–545`: `grow = 1.0` iff `layer==1`;
geometry offset `offset−grow`, size `size+2·grow` per axis
(lines 535–544), while `rects_all = face_rects(part)` (line 545) is
computed from the *stored* size (`tex_dims(part.size)`,
lines 225–248) — so UVs use texture dims and only vertex positions
use the grown box (lines 581–608). `wool_overlay_larger_than_core_by_spec_margin`
proves it at vertex level: grown-vs-ungrown bbox differs by exactly
1px on every side of every axis for both wool parts, and grown wool
body world box is exactly px [−5,11,−9]..[5,19,9] vs core
[−4,12,−8]..[4,18,8] (the spec "+2/axis (+1/side)" margin).
`sheep_model(true)` emits no layer-1 parts and no fur texture
(6 parts vs 8 unsheared). Note the texture subtlety is handled
correctly: wool body stored size = core dims (fur alpha identical
to core), wool head stored 6,6,6 ≠ core 6,6,8 (fur head measured
6,6,6) — growth then yields 8×8×8 geometry.

### A3. Shear hook (`pending_shear` edge → one `Shear`, regrow re-arms) — **PASS**

`shear()` (`animal_pig_sheep.rs:100–110`): sheep-only (pig returns
false, changing nothing), already-sheared returns false, else sets
`sheared=true` + `pending_shear=true`. Consumption in
`animals.rs:575–579`: `if pending_shear || (sheared && !shear_seen)`
pushes exactly one `AnimalEvent::Shear{id}`, clears `pending_shear`,
then `shear_seen = sheared` — so neither the flag path nor a direct
`sheared=true` write can double-fire, and setting `sheared=false`
(regrowth hook) clears `shear_seen` on the next tick, re-arming a
later `shear()`. `shear_sheep_emits_event_once_via_tick` exercises
the whole sequence including pig no-op, idempotence, the `sheared`
flag carried in the render snapshot, and regrow→re-shear→second
event. Green.

### A4. Graze pitch path 0.85 (goal → pose → vertices) — **PASS**

Chain verified end-to-end in code: `GRAZE_HEAD_PITCH = 0.85`
(`animal_goals.rs:122`) → `Graze::tick` writes
`ctx.head_pitch = 0.85` on grass, 0.0 off grass/on completion
(lines 478, 497, 506) → bridge stores it back to state
(`animals.rs:493–496`) → `render_states` exposes it
(`animals.rs:640–641`) → `pig_sheep_pose_for_state` →
`quadruped_pose` puts it in `PartPose.head_pitch`
(`model.rs:1047–1066`) → builder sums `head_pitch + graze_pitch`
(line 502) and rotates head-group points about the head pivot
`rot_x(·, head_pitch)` (lines 337–339). Sim-side constant is a true
re-export (`SHEEP_GRAZE_PITCH = GRAZE_HEAD_PITCH`,
`animal_pig_sheep.rs:74`, pinned by test); render-side
`GRAZE_PITCH = 0.85` is a deliberate literal (render must not depend
on sim) pinned to the number by its own test. Vertex test
`graze_pitch_moves_head_down_vertex_check` asserts the front-top
corner drops >0.05 blocks, the head front drops, legs are untouched,
and that the `head_pitch` path and the `graze_pitch`-field path
produce identical meshes. Green. (Documented hazard, not a defect:
passing both paths at once double-applies — module docs lines
282–286; the state convenience form passes 0.0.)

### A5. Pig ears absence — **PASS**

R3's independent sweep: **0 opaque pixels outside the claimed pig
unfolds under both definitions** (bbox and face-union), out of 1274
opaque pixels total (table above). The module-doc claim
(`model_pig_sheep.rs:25`) is exact, not approximate; there is no
texture rect for an ear box, and `pig_model()` correctly emits none
(no ear `PartId` exists). The only face-union-uncovered pixels in
the sheep textures (12px strip) are a *sheep* question, already
documented LOW and omitted — not pig ears, and not silently guessed.

**I5 overall: PASS.**

---

## B) I6 — cow/chicken

Files: `crates/mc189-render/src/model_cow_chicken.rs`,
`crates/mc189-sim/src/animal_cow_chicken.rs`.

### B1. Part tables vs `model.rs` canonical — **PASS**

`tables_match_model_rs` (`model_cow_chicken.rs:388`) asserts full
value equality for `cow_model()` (9 parts) and `chicken_model()`
(8 parts); `uv_bounds_all_cow_chicken_parts_fit_64x32` pins resolved
dims/offsets and fit. Derivation table in the module docs records
every rejected spec candidate with its failure mode (cow head
8,8,8 faces 75% → resolved 8,8,6; cow body candidate unfold
48×34 overflows → resolved 12,18,10 filling cols18–61 rows4–31;
chicken beak offset (14,4) is actually the wattle → beak (14,0),
wattle (14,4); spec wing offset (0,22) faces 0–16% → resolved
(24,13)). R3's occupancy spot-checks (above) corroborate ≥1 part
per species at 100%.

### B2. Chicken wing-flap pose (falling-only roll; grounded == rest) — **PASS**

`model::chicken_pose` (`model.rs:1086–1090`):
`wing_roll = falling ? sin(tick·0.6)·0.9 : 0.0` — exactly the spec
formula, exactly 0 when grounded. Builder applies it about each
wing's own pivot with mirrored signs (+x `Rz(+roll)`, −x `Rz(−roll)`,
`model.rs:321–324, 340–346`). `falling` itself is
`!on_ground && vel_y < 0` in `render_states` (`animals.rs:644`),
mirrored by `chicken_falling` and exercised through the fall clamp
in `chicken_fall_clamp_and_falling_render_state`. Test
`fall_flap_pose_rotates_wings_only_while_falling` pins the angle at
tick 13 (sin 7.8 · 0.9), grounded `wing_roll == 0.0`, both wings'
vertices move while body vertices don't, and the grounded mesh at a
non-peck tick (1000 % 150 = 100) equals the rest mesh exactly.
Precision note: "grounded == rest" holds for the full mesh only
outside the peck window; wing vertices equal rest whenever grounded
regardless of peck — which is the correct reading of the spec.

### B3. Peck determinism — **PASS**

`model.rs:1091–1099`: `cyc = tick % 150`; peck =
`0.5·sin(cyc/12·π)` for `cyc < 12`, else 0; added to caller
`head_pitch`. Pure function of `tick` — no rng, no state.
`chicken_peck_dips_head_pitch_on_deterministic_cycle` pins peak
(cycle tick 6 → 0.5), quiet phase (tick 60 → 0), additivity over a
base pitch, no grounded flap, and same-tick-same-pose equality.
Minor deviation, recorded in-code and acceptable: spec said
"~every 60–180 ticks via tick hash"; implementation uses a fixed
150-tick cycle (inside that range) with a 12-tick dip — deterministic
as required, dip length was unspecified.

### B4. Egg hook (`debug_set_egg_timer` → `LayEgg` + reset; cow never) — **PASS**

Hook (`animal_cow_chicken.rs:98–100`) sets `state.egg_timer` only.
Tick logic (`animals.rs:581–593`) is chicken-only: decrement if >0;
at 0 push `LayEgg{id, pos: entity.pos}` and reset to
`6000 + rng.next_int_bound(6000)` (`EGG_TIMER_BASE/BOUND`,
`animals.rs:84–85`) — range [6000,12000) at both spawn (line 349)
and reset. `egg_timer_hook_fires_layegg_with_pos`: set 2 → no event
tick 1, `LayEgg` with exact settled pos tick 2, reset in range, and
the documented timer-0-fires-next-tick edge. `cow_never_lays_egg`:
cow spawn timer 0, hook set to 1, three ticks with no `LayEgg` and
the timer never counts down (stays 1). Both green. (Two identical
one-line hook copies exist — `animals.rs:679` and I6's — documented
in both files; the I6 test exercises both copies' effect on the
same field.)

### B5. Params equality with `animals.rs` canonical consts — **PASS**

`cow_chicken_params_match_canonical_and_mob_table`
(`animal_cow_chicken.rs:129`) asserts `COW_PARAMS == CANON_COW` and
`CHICKEN_PARAMS == CANON_CHICKEN` (full `SpeciesParams` value
equality incl. tempt-food slices), `kind.params()` round-trips,
MOB_TABLE sizes (0.9×1.3 / 0.4×0.7), health 10/4, foods
[296] / [295,361,362], `fall_clamp` 0.0/0.12. The pig/sheep twin
test (`animal_pig_sheep.rs:137`) pins the same properties for
90/91. Anti-drift tests exist and pass for all four species.

### B6. Chicken tail absence — **PASS**

R3 sweep: cols38–63 rows13–22 are **fully transparent (0/260)**,
as are cols38–63 for all rows and all of rows 23–31. No tail
texture rect can exist. Face-union-uncovered chicken pixels are
exactly the 5 pale-yellow pixels at (36,3..=7) — a 1px-wide line
that fits no box unfold; I6 documents it LOW/unmodelled
(`model_cow_chicken.rs:43`, `model.rs:101`) rather than inventing a
part. Cow cross-check reconciles the "exactly six pixels" claim
(module docs line 25): face-union outside = 5 chicken + 1 cow
(63,0) = 6. (Under the bbox definition the cow pixel sits in unfold
padding and counts as covered — the claim is exact under the
face-rect reading, which is the meaningful one.)

**I6 overall: PASS.**

---

## C) Cross-cutting

### C1. Spec-shape deviations (documented, justified) — **PASS**

`pig_sheep_pose`/`chicken_pose` take primitive fields instead of
`&AnimalRenderState` (spec §7/§8 pseudocode): mc189-render cannot
depend on mc189-sim, and the frozen §4 type is `PartPose`. Both
files document this at the function. Baby head-ratio ×1.35 (§5) is
not applied — uniform 0.5 scale only — recorded as a deviation in
`model_cow_chicken.rs:54–57` (builder has no head-group scale).
LOW-confidence geometry that remains (cow udder slab placement,
chicken legs, sheep 2×6 strip, col36 line) is flagged LOW in-code
with Wave 6 screenshot-compare named as arbiter — per the §8
derivation gate, documented never guessed.

### C2. Duplication risk (tables + egg hook + graze literal) — **PASS with note**

Species tables exist twice (`model.rs` canonical used by the
builder tests, §7/§8 files per ownership) and every pair is pinned
value-equal by `tables_match_model_rs` in both directions (the
tests compare the two functions directly). The graze 0.85 literal
exists on both sides of the crate boundary, each pinned to the
number 0.85 by its own crate's test. Residual risk is therefore
"a future edit must break a test to drift" — acceptable for Wave 4;
consolidating to a single table home is a Wave-6 cleanup candidate,
not an R3 blocker.

### C3. Clippy `too_many_arguments` allows in `model.rs` — **justified**

Four function-scoped allows in scope, no crate/file-level allow:
`model.rs:484` on `build_part_mesh` (10 args — the *frozen spec §4
signature*, spec lines 197–199; wrapping it would break the frozen
contract), `model.rs:620`, `model_pig_sheep.rs:48`,
`model_cow_chicken.rs:69` on the private `pb` table-row helpers
(9 args mirroring the 9 `PartBox` fields; a builder struct would
obscure the part tables it exists to make readable). Each carries
its justification inline. With them, `-D warnings` is clean
(exit 0 above) — everything else in both crates is still linted.

---

## Overall verdicts

| Item | Verdict |
|---|---|
| A1 pig/sheep tables vs `model.rs` | **PASS** |
| A2 wool layer-1 growth semantics | **PASS** |
| A3 shear hook once + regrow re-arm | **PASS** |
| A4 graze 0.85 goal→pose→vertices | **PASS** |
| A5 pig ears absence (pixel sweep) | **PASS** (0 outside, exact) |
| B1 cow/chicken tables vs `model.rs` | **PASS** |
| B2 wing flap falling-only, grounded==rest | **PASS** |
| B3 peck determinism | **PASS** |
| B4 egg hook → `LayEgg`+reset, cow never | **PASS** |
| B5 params equality vs `animals.rs` consts | **PASS** |
| B6 chicken tail absence (transparent cols38–63) | **PASS** (0/260 confirmed) |
| C3 `too_many_arguments` allows | **PASS — justified** (frozen signature / table-row helpers) |
| **I5 (pig/sheep)** | **PASS** |
| **I6 (cow/chicken)** | **PASS** |
| **R3 overall** | **PASS** — no blocking findings; LOW items already flagged in-code for Wave-6 arbiter |
