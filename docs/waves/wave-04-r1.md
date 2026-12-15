# Wave 4 — Reviewer R1 (I1 entity atlas + I2 model system)

Repo: `/home/ltsber/minecraft-1.8.9-rust` @ `d7a8f49 feat(wave3-fix+wave4): …`
Scope read first: `docs/waves/wave-04-spec.md` §R1 (§11), §I1 (§3), §I2 (§4),
frozen signatures §3/§4. Audit method: read-only code inspection, `git diff`
vs parent `b6d67c2` for the block-atlas path, independent Python (PIL)
re-decode of the runtime PNGs + pivot/UV recomputation, and live test/clippy
runs (`CARGO_BUILD_JOBS=2 TMPDIR=/home/ltsber/.cache/mc189-tmp cargo … --offline`).
No code was modified by this review; this file is the only write.

## Verdict summary

| Item | Verdict |
|---|---|
| A — I1 entity atlas (`atlas.rs::build_entity_atlas`) | **PASS** |
| B-core — I2 `model.rs` builder + species tables (`PartBox`/`PartPose`/`build_part_mesh`, pig/sheep/cow/chicken) | **PASS** |
| B-binding — I2 renderer binding (`Renderer::set_entity_atlas`, `GlowRenderer` entity texture on TEXTURE0, NEAREST/no-mip, `destroy`) | **FAIL — not implemented** |
| **B overall — I2 (spec §4)** | **FAIL** (binding segment only; the model core it was to bind is sound) |
| **R1 overall** | **FAIL** — one load-bearing missing piece (B-binding). Everything else audited here passes. |

The binding failure is not inferred: `play.rs` itself logs
`BLOCKED-ON-I2 … animal meshes built but not drawn`
(`crates/mc189-game/src/play.rs:1544-1562`) and deliberately drops each built
mesh (`play.rs:1976-1984`). Until B-binding lands, no entity-atlas texture can
be drawn; `draw_mesh` always binds the *block* atlas on TEXTURE0.

## A. I1 — entity atlas

### A1. Frozen signature verbatim — PASS

Spec §3: `pub fn build_entity_atlas(dir:&Path, tile_size:u32) ->
Result<(AtlasImage,AtlasIndex),AtlasError>`. Code
(`crates/mc189-render/src/atlas.rs:286-289`) is identical modulo whitespace and
the fully-qualified `crate::AtlasImage` (the same `AtlasImage` type defined in
`lib.rs:134`). Production caller passes pitch 64 (`play.rs:817`).

### A2. Allowlist exact 5 — PASS

`ENTITY_ATLAS_ALLOWLIST` (`atlas.rs:260-266`) is exactly, sorted:
`entity/chicken`, `entity/cow/cow`, `entity/pig/pig`, `entity/sheep/sheep`,
`entity/sheep/sheep_fur`. This matches the spec §1.5 set
(`entity/chicken`, `entity/pig/pig`, `entity/sheep/sheep`,
`entity/sheep/sheep_fur`, `entity/cow/cow`); `pig_saddle` and all other entity
textures are excluded. `entity_atlas_collects_allowlist_only_at_64x32`
(`atlas.rs:1397`) plants `pig_saddle`/`wolf`/`squid`/`blocks/a` decoys and
asserts none leak, all 5 rects are 64×32, non-overlapping, with transparent
padding below the 32-tall sprite in its 64 cell. Passed.

### A3. Soft-skip semantics — PASS

* Missing prepared dir → missingno-only atlas, all 5 recorded in
  `AtlasIndex::skipped` (`atlas.rs:303-310`, `find_entity_textures_root`
  696-718 falls back to `None`).
* Missing `entity/` dir / textures root → same missingno-only result
  (`collect_category` returns empty for an absent category, `atlas.rs:737-739`;
  missing allowlisted names are collected into `skipped`, 314-318).
* Missing individual files → present sprites kept, missing ones in `skipped`,
  `uv_rect` falls back to `missingno`, `try_uv_rect` is `None`
  (`entity_atlas_missing_files_and_missing_dir_soft_skip`, `atlas.rs:1474`).
* Real-tree test honours `CASCADE_ASSETS` and soft-skips when absent, else
  asserts all 5 names at 64×32 (`atlas.rs:1546-1593`). With the in-repo
  `local-assets/vanilla-1.8.9` tree present it took the present-branch and
  passed.

Boundaries (documented, minor — see Observations): a *present but corrupt*
PNG errors from `decode_sources` (`atlas.rs:278-281` docs state this), and an
existing non-directory `dir` is `InvalidArgument`, not a skip (696-702).

### A4. Oversize Skip-never-Error — PASS (for decodable sprites)

`build_entity_atlas` hard-codes `TooLargePolicy::Skip`
(`atlas.rs:319`); oversize names are merged into `skipped`, sorted+deduped
(320-322), and fall back to `missingno`. `entity_atlas_oversize_is_skipped_never_an_error`
(`atlas.rs:1518`) pushes a 128×32 pig at tile 64 and asserts skip+record, no
error, no `FirstFrame` clipping. Passed. Residual edge: a PNG over the
decoder's 2048px cap (`atlas.rs:100,489-493`) or a corrupt present PNG errors
in `decode_png` before the policy applies — inherited from the mandated reuse
of `decode_png` (§3 "reusing … `decode_png`"); no vanilla entity PNG approaches
this. Minor, not a fail.

### A5. Blocks path bit-identical — PASS

The change vs parent is a pure extraction plus additive code:

* `find_textures_root`: byte-identical to parent (verified by segment diff).
* Decode loop: identical after the `Tile`→`PackTile` rename (segment diff).
* Pack tail (`// +1 cell … missingno` → end): byte-identical to parent
  (segment diff over the whole block, `atlas.rs:902-994`).
* `collect_tiles` was refactored to call a shared `collect_category`
  (`atlas.rs:722-774`): per-category sort+dedup, then the same global
  name/path sort+dedup as the parent. Block/item names are prefix-disjoint,
  and the parent's missing-dir `continue` becomes an early empty return —
  semantically identical output order.
* All pre-existing block tests pass, including
  `stitch_three_tiny_tiles_plus_missingno`, oversize/skip, first-frame,
  discovery layouts, empty-tree missingno (`atlas.rs:1208-1385`), and the
  mesher's `texture_names_exist_in_vanilla_189_blocks`
  (`mesher.rs:2122`; run below: 1 passed).

No block UV, pitch, canvas, or `missingno` behaviour changed
(`AtlasBuilder::build`/`build_atlas_inner` still thread the caller's policy
through the extracted helpers, `atlas.rs:236-253,811-830`).

### A6. NEAREST/no-mip documentation — PASS (documentation; enforcement is B-binding)

Module docs state the deviation explicitly: entity textures are sampled
NEAREST with no mip chain, `AtlasImage` has no mip field, and the renderer
must upload accordingly without `generate_mipmap` (`atlas.rs:42-47`; repeated
in the fn docs, 283-285). The documentation requirement is met; the upload
behaviour it prescribes is missing because the entity texture itself is
missing (B-binding).

**A overall (I1): PASS.**

## B. I2 — model system (`model.rs`, species tables, renderer binding)

### B1. Frozen API fields/signatures — PASS

* `PartBox` (`model.rs:167-177`): `id:u8, offset:[f32;3], size:[f32;3],
  tex_offset:[u16;2], pivot:[f32;3], rotation:[f32;3], mirror:bool,
  layer:u8, texture:&'static str` — verbatim spec §4.
* `PartPose` (`model.rs:184-193`): `head_yaw, head_pitch, leg_swing:[f32;4]
  /*FL,FR,BL,BR*/, wing_roll, graze_pitch, scale` — verbatim.
* `build_part_mesh(parts:&[PartBox], pose:&PartPose,
  rects:&dyn Fn(&str)->Option<[u16;4]>, atlas_w:u32, atlas_h:u32, tex_w:u32,
  tex_h:u32, origin:[f64;3], yaw_deg:f32, hurt:bool) -> Mesh`
  (`model.rs:485-496`) — verbatim, including argument order. The single
  `#[allow(clippy::too_many_arguments)]` is justified by the frozen signature.
* `Vertex` 32B static assert untouched (`lib.rs:315`).

Documented convention (not a silent deviation): for base-rotated parts
(bodies `Rx(-90°)`, painted-front heads `Ry(π)`) `offset` is the pre-rotation
local box and `pivot` the centre — see `model.rs:14-32`. Zero-rotation parts
keep the spec's ground-up min-corner meaning. The world bboxes this produces
are pinned by tests (pig body y 6..14px, `model.rs:1464`).

### B2. Face-UV unfold table vs spec §4 — PASS

Spec table (§4): top `(u+dz,v,dx,dz)`; bottom `(u+dz+dx,v,dx,dz)`;
west `(u,v+dz,dz,dy)`; north `(u+dz,v+dz,dx,dy)`; east `(u+dz+dx,v+dz,dz,dy)`;
south `(u+2dz+dx,v+dz,dx,dy)`. Implementation `face_rects`
(`model.rs:236-248`) matches term-for-term, in the same order.
`unfold_rect` gives `w=2dx+2dz, h=dz+dy` (211-216); `fits_in_texture` checks
the whole unfold inside the texture (220-223).

Independent Python recomputation (spec formula):

| Part | (dx,dy,dz) @ (u,v) | Unfold w=2dx+2dz × h=dz+dy | Extent | ≤64×32 |
|---|---|---|---|---|
| Pig head | (8,8,8) @ (0,0) | 32×16 | x 0..32, y 0..16 | ✓ |
| Pig body | (10,16,8) @ (28,8) | 36×24 | x 28..64, y 8..32 | ✓ |
| Cow body | (12,18,10) @ (18,4) | 44×28 | x 18..62, y 4..32 | ✓ |
| Chicken wing (bonus) | (1,4,6) @ (24,13) | 14×10 | x 24..38, y 13..23 | ✓ |

Every face rect of these parts also fits. The Rust suite asserts the same for
**all** Wave-4 parts (`all_wave4_parts_fit_64x32`, `model.rs:1202`;
`all_pig_sheep_parts_fit_64x32`; `uv_bounds_all_cow_chicken_parts_fit_64x32` —
all passed).

Marker test: `marker_face_uv_table` (`model.rs:1321`) uses a (2,3,4) box at
(10,5) and recovers per-face texel rects top(14,5,2,4), bottom(16,5,2,4),
west(10,9,4,3), north(14,9,2,3), east(16,9,4,3), south(20,9,2,3) from emitted
vertex UVs through the sprite-level half-texel inset + glow vertical flip
(`atlas_uv`, `model.rs:392-416`, matching `mesher::sprite_uv` at
`mesher.rs:616-622`). Passed. Note the test pins face-rect extents; per-corner
orientation is pinned indirectly by `eyes_on_painted_front` (B5) and, as an
audit bonus, I verified all six faces' corner winding is outward:
`cross(v1-v0, v2-v0)` equals each face normal for top/bottom/west/north/east/
south (Python over `FACE_CORNERS`, `model.rs:429-472`) — the in-tree test only
asserts the top face (`model.rs:1307-1317`).

Mirror: east/west rects swap and `u` flips inside those two faces only
(`model.rs:553-561`); `mirror_swaps_east_west_uvs_only` (1530) passes.

### B3. Rotation / pivot math — PASS

Builder order is `Rz·Ry·Rx` (`rot_euler = rot_z(rot_y(rot_x(p)))`,
`model.rs:277-279`) about `part.pivot`, then pose (head group about the
`PART_HEAD` pivot, legs/wings about their own pivots, 316-351), then `scale`,
then entity yaw with the spec formula `wx=lx·cosY−lz·sinY; wz=lx·sinY+lz·cosY`
(597-598).

Hand/Python recomputation of the test corners in
`pivot_rotation_leg_swing_and_head_pitch` (`model.rs:1399`):

* Leg bottom-front corner local (−2,0,2)px, pivot (0,16,0):
  rel (−2,−16,2); `Rx(+90°)`: y′=y·cos−z·sin=−2, z′=y·sin+z·cos=−16 →
  (−2,−2,−16); +pivot = (−2,14,−16)px = (−0.125, 0.875, −1.0) blocks.
  Matches the test's expected corner exactly.
* Head front-top corner (−4,24,8)px, pivot (0,20,0):
  rel (−4,4,8); `Rx(90°)` → (−4,−8,4); +pivot = (−4,12,4)px =
  (−0.25, 0.75, 0.25) blocks. Matches.

Entity-yaw corner (yaw 90°: (1,1,2)→(−2,1,1)) is also pinned
(`model.rs:1605`). All passed.

### B4. Pose helpers — PASS (with a documented, justified deviation)

`model.rs` provides `quadruped_pose` (diagonal gait `sin(phase)·0.65` on
FL/BR, negated FR/BL, 1047-1067) and `chicken_pose` (wing
`sin(tick·0.6)·0.9` only while falling, deterministic 150-tick peck bump of
0.5rad, 1073-1105); `model_cow_chicken.rs` re-exports/pins these
(`cow_pose`, `chicken_pose`, `CHICKEN_FLAP_AMPLITUDE`/`CHICKEN_PECK_PITCH`/
`CHICKEN_PECK_CYCLE_TICKS`, constants cross-checked by tests) and
`model_pig_sheep.rs` provides `pig_sheep_pose`/`pig_sheep_pose_for_state`
plus `GRAZE_PITCH = 0.85`. Tests `pose_helpers_diagonal_gait_and_chicken_flap`,
`leg_swing_diagonal_pairs_from_walk_phase`,
`fall_flap_pose_rotates_wings_only_while_falling`,
`chicken_peck_dips_head_pitch_on_deterministic_cycle`,
`cow_pose_neutral_head_diagonal_gait` all pass; wing roll moves only wings
(`wing_roll_moves_only_wings`).

Deviation: spec §7's `pig_sheep_pose(state:&AnimalRenderState)` is realised as
a primitive-fields helper (+ a `…_for_state` baby-scale convenience), because
the spec's render-crate form cannot name the sim type without an architectural
dependency; `play.rs:838-891` adapts `AnimalRenderState` → pose at the call
site. This is documented in `model_pig_sheep.rs:277-308`. §4 froze only
`PartBox`/`PartPose`/`build_part_mesh`, so this does not break a frozen
signature; R3/R4 should confirm the contract, but it is not an R1 failure.

### B5. Species tables — PASS

Counts: pig 7 (head/snout/body/4 legs), sheep 6 sheared / 8 unsheared
(head/body/4 legs + wool body/head), cow 9 (head/body/4 legs/2 horns/udder),
chicken 8 (body/head/beak/wattle/2 wings/2 legs) —
`species_counts_textures_and_layers` (`model.rs:1175`) and the per-species
tests pass. Textures are exactly the atlas allowlist names
(`TEX_PIG`/`TEX_SHEEP`/`TEX_SHEEP_FUR`/`TEX_COW`/`TEX_CHICKEN`,
`model.rs:147-155`); sheep wool parts are the only `layer=1` parts and the
only `sheep_fur` parts.

Ownership note: spec §7/§8 put the tables in `model_pig_sheep.rs` /
`model_cow_chicken.rs`; the I2 builder landed first carrying identical copies
in `model.rs`. The duplication is explicitly documented in both files and
pinned value-equal by `tables_match_model_rs` in each (passed). Drift risk is
mitigated by test, not eliminated — recorded as an observation.

### B6. Pixel-evidence spot-checks (independent PIL decode) — PASS

Runtime PNGs decoded with Pillow (64×32 each); alpha occupancy per spec face
rect + exact marker pixels, vs the claims in `model.rs:80-101`,
`model_pig_sheep.rs:21-33`, `model_cow_chicken.rs:30-43`:

* **Pig head (8,8,8)@(0,0) / pig snout (4,3,1)@(16,16).** Every pig-head face
  rect is 64/64 opaque; top-face dominant pinks ≈ (236,155,153)/(239,158,156),
  north/orange-pink family ≈ (240,167,165). Eyes are exactly (2,0,1) at the
  claimed (8,11) and (15,11) on the north rect — confirming the painted-front
  rule (north, not south). Pig body (10,16,8)@(28,8): all six faces 100%
  (80/80 top/bottom, 128/128 west/east, 160/160 north/south) — the spec
  candidate (10,10,16) overflow is correctly rejected. Pig snout: all faces
  100% except south 0/12 (attachment), nostrils exactly (145,75,74)@(17,18)
  and (156,81,80)@(20,18) as claimed.
* **Cow head (8,8,6)@(0,0).** All faces 100% (48/48 top/bottom/west/east,
  64/64 north/south); dominant browns (63,48,36)/(53,42,31), grey top
  (161,161,161). Eyes pure black (0,0,0) at (6,9),(13,9) and nostrils
  (0,0,0) at (8,12),(11,12) on the north rect (6,6,8,8) — exactly as claimed;
  the spec's (8,8,8) candidate is correctly rejected.
* Bonus checks: chicken beak top dominant (193,147,67) 6/8 and wattle pure
  red (255,0,0) 8/8 as claimed; sheep core/wool head+body faces all 100%
  under the resolved dims (core head 6,6,8; wool head 6,6,6; both bodies
  8,16,6) — see B7.

No pixel claim spot-checked was contradicted. LOW rows (cow udder placement,
horn tilt, chicken legs/tail absence, sheep 2×6 strip/ears omission) are
labelled LOW in-tree and deferred to the Wave-6 screenshot arbiter per spec
§8's derivation gate — correctly not presented as confirmed.

### B7. Sheep wool layer growth — PASS

Builder (`model.rs:533-545,545`): `layer==1` ⇒ geometry offset−1px and
size+2px per axis, while `face_rects` is computed from the *stored* size
(`tex_dims(part.size)`, 236-237) — i.e. +1px/side geometry with core/texture
UVs, exactly the spec §7 "+2/axis (+1/side)" rule. `sheep_model(sheared)`
omits both wool parts when sheared (`model.rs:807-833`); wool body stored
dims equal core dims on `sheep_fur`, wool head stored (6,6,6) is the fur
texture's own dims (B6 bonus: all faces 100%).

Tests pin the exact geometry: core body px bbox [−4,12,−8]..[4,18,8] vs wool
[−5,11,−9]..[5,19,9] — exactly +1px per side on every axis
(`sheep_wool_overlay_larger_than_body`, `model.rs:1487`; independently,
`wool_overlay_larger_than_core_by_spec_margin` in `model_pig_sheep.rs:442`
flips `layer` 1→0 on the same part and measures the same +1/side growth; both
passed). Sheared model: all `layer==0`, no fur texture (asserted in both).

### B8. Hurt tint + shading constants — PASS

`shade_for` (`model.rs:353-372`): dominant-axis +Y 255, −Y 128, ±Z 204,
±X 153, alpha 255; hurt multiplies RGB by (1.0, 0.3, 0.3) with u8 rounding.
`light=[15,15]` fullbright at emission (610). Tests:
`zero_pose_axis_aligned_and_shading` expects face shades
[255,128,153,204,153,204] with matching normals (1280-1306);
`hurt_tint_present_and_absent` expects top [255,255,255,255] → [255,77,77,255]
(255×0.3=76.5→77) with positions/UVs unchanged (1580). Both passed.

### B9. Renderer binding — FAIL (not implemented)

Spec §4 requires all of: (i) `Renderer::set_entity_atlas(&mut self,
atlas:&AtlasImage)` as a **default no-op** trait method; (ii) `GlowRenderer`
gains `entity_texture: Option<Texture>` uploaded like `set_atlas` but NEAREST
min/mag and **no `generate_mipmap`**; (iii) `draw_mesh` binds the entity
texture on TEXTURE0 iff `layer==Entity` and one is set, else the block atlas,
rebinding every draw so chunk draws are unaffected; (iv) invalid image keeps
the previous texture; (v) `destroy()` deletes the entity texture too.

Evidence of absence:

* `lib.rs`: the `Renderer` trait (`lib.rs:571-614`) has no `set_entity_atlas`;
  `git diff HEAD^ HEAD -- lib.rs` is only the three `pub mod` lines. No default
  method exists to stay non-breaking (existing impls compile unchanged only
  vacuously).
* `glow_renderer.rs`: `git diff HEAD^ HEAD` is empty for this file. The struct
  has only `atlas_texture`/`lightmap_texture` (no entity field, cf. :214);
  `draw_mesh` unconditionally binds `self.atlas_texture` on TEXTURE0
  (868-869) and `draw_gpu_layer` does the same (536-537) regardless of layer;
  `set_atlas` uploads with `LINEAR_MIPMAP_LINEAR` + `generate_mipmap`
  (727-742) — i.e. the current upload path is precisely the mipmapped block
  path the spec forbids for entities; `destroy()` deletes only atlas +
  lightmap (602-607). (`RenderLayer::Entity` does map to alpha_test 0.5 /
  NEAREST min-filter in `apply_layer_state`, :649,662 — pre-existing layer
  state, but with no entity texture to bind it has nothing to act on;
  MAG filter/mipmap completeness remain properties of the block texture.)
* Repo-wide search: `set_entity_atlas`/`entity_texture` occur only in
  comments in `play.rs` (1547,1556,1560) acknowledging the gap.
* Consumer consequence: `play.rs:1544-1562` logs BLOCKED-ON-I2 at load;
  `build_animal_meshes` builds each mesh against the entity atlas indices
  then `drop(mesh)`s it (1976-1984) because submitting it would sample the
  block atlas with entity UVs.

Required fix (spec §4, one place each): add the default no-op
`set_entity_atlas` to the trait; add `entity_texture` to `GlowRenderer` with a
validate-keep-previous NEAREST/no-mipmap upload mirroring `set_atlas`;
in `draw_mesh` bind entity-vs-block on TEXTURE0 by layer on every draw
(`draw_gpu_layer` chunk path unchanged, always block — this is what makes the
rebind leak-proof); delete the entity texture in `destroy()`; then wire the
two already-commented call sites in `play.rs`.

**B overall (I2): FAIL** — model core (B1–B8) passes in full; the renderer
binding half of §4 is entirely absent.

## Tests & clippy (executed by this review)

* `cargo test -p mc189-render --offline` → **64 passed, 0 failed** (expected
  64; 13 atlas + 16 model + 6 model_pig_sheep + 8 model_cow_chicken + 10
  mesher + 7 lib + 4 glow_renderer).
* `cargo test -p mc189-render --offline atlas` → **14 passed** (13
  `atlas::tests::*` incl. the 4 entity-atlas tests + `tests::atlas_validate`).
* `cargo test -p mc189-render --offline texture_names` → **1 passed**
  (`texture_names_exist_in_vanilla_189_blocks`).
* `cargo clippy -p mc189-render --offline --all-targets -- -D warnings` →
  **clean**. The only `allow`s in the audited files are four scoped
  `#[allow(clippy::too_many_arguments)]`: the frozen `build_part_mesh`
  signature (`model.rs:484`) and the three private `pb` table constructors
  (`model.rs:620`, `model_pig_sheep.rs:48`, `model_cow_chicken.rs:69`) which
  mirror `PartBox`'s 9 fields. Each is single-item and justified; no
  crate-level or undocumented suppressions.

## Observations (non-blocking)

1. **M1 (B4):** §7's state-taking `pig_sheep_pose` signature is realised as a
   primitive-fields helper — documented and adapted in `play.rs`; no frozen
   §4 signature is affected. R3/R4 to confirm the contract.
2. **M2 (B5):** Species tables exist twice (`model.rs` + the §7/§8 files),
   pinned equal by `tables_match_model_rs` tests. Acceptable with the pin;
   integrator may later dedupe by re-export.
3. **M3 (A3/A4):** Present-but-corrupt PNGs and PNGs >2048px error in
   `decode_png` before the entity Skip policy / soft-skip can apply;
   documented for corrupt, inherited decoder cap for the rest. No vanilla
   entity texture is affected.
4. **M4 (A3):** An existing non-directory prepared path returns
   `InvalidArgument` rather than soft-skipping — documented caller-error
   boundary (`atlas.rs:696-702`).
5. **M5 (spec wording):** §4's "24 verts / 12 idx per box" is realised as
   24 verts / 36 indices (6 quads × 2 tris × 3) — the only geometrically
   correct reading; tests pin ×24/×36.

## Required actions for PASS

1. Implement B9 (§4 renderer binding) as itemised above; re-review R1
   B-binding + the `play.rs` call sites.
2. (Integrator) Re-run exit-gate live capture once animals can actually be
   drawn — currently impossible via this path by construction.

— Reviewer R1, Wave 4. Read-only audit; only this file written. No commit.
