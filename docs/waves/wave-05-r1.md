# Wave 5 — Reviewer R1 (I1 entity atlas pitch-128 + I2 model.rs pose extensions)

Repo: `/home/ltsber/minecraft-1.8.9-rust` @ HEAD `d924ce5` + uncommitted
Wave-5 tree. Scope read first: `docs/waves/wave-05-spec.md` §R1 (§12), §I1 (§4),
§I2 (§5). Audit method: read-only code inspection; independent Python
recomputation (allowlist set/sort vs spec §1.3, canvas arithmetic, real-tree
IHDR dims for all 42 names); `git diff HEAD` / `git show HEAD:` segment diffs
for the blocks path, frozen signatures, and the Wave-4 zero-pose claim; live
test/clippy runs (`CARGO_BUILD_JOBS=2 TMPDIR=/home/ltsber/.cache/mc189-tmp
cargo … --offline`). No code was modified by this review; this file is the
only write. No commit.

## Verdict summary

| Item | Verdict |
|---|---|
| A — I1 entity atlas pitch 128 (`atlas.rs::build_entity_atlas`, `ENTITY_ATLAS_ALLOWLIST`) | **PASS** |
| B — I2 model core extensions (`model.rs`: `PartPose.body_pitch`/`tail_wag`, part ids 16–28, tentacle slots, layer≥2, head-group ears/mane) | **PASS** |
| **R1 overall** | **PASS** |

One reporting discrepancy, not a finding: the brief expected the `atlas`
filter to run 16 tests; it runs **17** (see Tests & clippy). The extra test is
an I5 cross-check whose name matches the filter — a superset, nothing missing.

## A. I1 — entity atlas (`crates/mc189-render/src/atlas.rs`)

### A1. Allowlist exact 42, sorted, `pig_saddle` in, `mooshroom` out — PASS

`ENTITY_ATLAS_ALLOWLIST` (`atlas.rs:270-313`) holds 42 names. Independent
Python parse of the const: count = 42, strictly sorted (`names == sorted(names)`,
no duplicates), `entity/pig/pig_saddle` present (:297), no `mooshroom` entry.
Set-equality against the spec §1.3 enumeration (W4 five — chicken, cow/cow,
pig/pig, sheep/sheep, sheep/sheep_fur — plus the 37 Wave-5: 8 rabbit, 7 horse
coats, donkey/mule, skeleton/zombie, 4 markings, 3 armor, wolf×3+collar,
cat×4, squid, bat, pig_saddle): **exact match, zero missing, zero extra**.

Independent real-tree check: all 42 files exist under
`local-assets/vanilla-1.8.9/assets/minecraft/textures/` at native dims
(horse family 128×128, bat 64×64, everything else 64×32 — IHDR read directly);
`entity/cow/mooshroom.png` exists on disk but is correctly excluded.

Test pin: `entity_atlas_collects_allowlist_only_at_pitch_128`
(`atlas.rs:1462-1609`) asserts the const equals a frozen literal 42-list,
`len == 42`, strict-sorted windows (:1537-1538), plants `cow/mooshroom` +
`creeper/creeper` + `blocks/a` decoys and asserts none leak into the entity
atlas (:1565-1568). Passed.

### A2. `build_entity_atlas` signature unchanged — PASS

`pub fn build_entity_atlas(dir: &Path, tile_size: u32) ->
Result<(crate::AtlasImage, AtlasIndex), AtlasError>` (`atlas.rs:338-341`) is
identical to HEAD (`git show HEAD:atlas.rs:286-289`) modulo line breaks. The
Wave-5 change to this function is docs + the allowlist const only (A6); the
body (soft-skip → collect+filter → `decode_sources(Skip)` → `pack_tiles`,
:342-376) is byte-identical to HEAD. Production pitch-128 call site is I7's
(spec §4) — outside R1 scope.

### A3. Canvas 1024×1024 for 43 cells at pitch 128 — PASS

Packing (`pack_tiles`, `atlas.rs:954-965`): `cells = tiles + 1` (missingno last),
`cols = ceil_sqrt(cells)`, `rows = ceil(cells/cols)`, raw = cols×pitch, canvas =
next-pow2. Independent recomputation: 42+1 = 43 cells → cols 7, rows 7 →
raw 896×896 → pow2 **1024×1024**. Test asserts exactly this
(`atlas.rs:1543-1545`, plus real-tree :1758-1760). Rects keep native sprite
dims (`copy_w`/`copy_h`, :979-995): bat `[0,0,64,64]`, horse_brown (sorted
index 12 → col 5, row 1) `[640,128,128,128]`, missingno (index 42 → col 0,
row 6) `[0,768,16,16]` (:1559-1564); 128×128 horse fills its cell, padding of
64×32 sprites stays transparent (:1585-1602). No two rects overlap (:1570-1580).

### A4. Oversize Skip-never-Error — PASS (for decodable sprites)

`build_entity_atlas` hard-codes `TooLargePolicy::Skip` (:371) — never `Error`,
never `FirstFrame`; oversize names merge into `skipped`, sorted+deduped
(:366-374), and lookups fall back to `missingno`. Tests:
`entity_atlas_oversize_is_skipped_never_an_error` (128×32 pig at pitch 64
skipped+recorded, `atlas.rs:1661-1686`) and
`entity_atlas_pitch128_horse_fits_and_bigger_is_skipped` (128×128 fits pitch
128 exactly; 129×128 skipped+recorded, :1689-1714). Both passed.

### A5. Soft-skip semantics — PASS

* No textures root / no entity dir: `find_entity_textures_root` returns `None`
  (`atlas.rs:748-770`) → missingno-only atlas with all 42 recorded in
  `skipped` (:355-362). Root found but `entity/` absent:
  `collect_category` returns empty (:789-791) → all 42 missing → same result.
* Missing individual files: present sprites kept, missing in `skipped`,
  `uv_rect` falls back to `missingno`, `try_uv_rect` is `None`
  (`entity_atlas_missing_files_and_missing_dir_soft_skip`, :1612-1658 — 2
  present, 40 skipped incl. `pig_saddle`/`horse_brown`; wholly missing dir
  and empty tree both missingno-only at 128 pitch).
* Real-tree test soft-skips when the tree is absent, else asserts all 42 at
  native dims with empty `skipped` (:1717-1771) — on this machine it took the
  present-branch and passed (consistent with the independent IHDR check, A1).

Documented boundaries (fn docs :324-329): `tile_size == 0` or `> u16::MAX` is
`InvalidArgument` (:342-351); an existing non-directory `dir` is
`InvalidArgument` (:749-754); a *present but corrupt* PNG (or one over the
decoder's 2048px cap, :107,541-545) errors in `decode_png` before the policy
applies — inherited W4 behaviour, see Observation O3.

### A6. Blocks path bit-identical — PASS

`git diff HEAD -- atlas.rs` production hunks are only: module docs
(:24-47), the allowlist const + its docs (:259-313), and fn docs (:315-337).
Zero changed lines in `build_atlas` (:253-260), `AtlasBuilder`,
`build_atlas_inner` (:863-882), `find_textures_root`, `collect_tiles` /
`collect_category`, `decode_sources` (:899-944), or `pack_tiles` (:949-1046).
The entity test additionally asserts the blocks path on the same tree yields
only `blocks/a` + `missingno` (:1604-1608). All pre-existing block-atlas
tests pass in the full suite (Tests & clippy). BLOCK UV/layout unchanged.

### A7. Per-mesh tex dims claim — PASS

`build_part_mesh` carries single per-call `tex_w`/`tex_h` params
(`model.rs:563-574`, tex dims at :569-570); `atlas_uv` divides texel coords by
them (:491-492) and the builder passes them through (:703). Mixed sprite sizes
are therefore per-mesh (one species per mesh: horse 128×128, bat 64×64,
others 64×32) with no builder signature change — the spec §4 claim holds.
`fits_in_texture(part, tex_w, tex_h)` (:274-277) is the matching gate.

**A overall (I1): PASS.**

## B. I2 — model core extensions (`crates/mc189-render/src/model.rs`)

### B1. `PartPose` additive fields, defaults 0 — PASS

`PartPose` (:230-245) appends `body_pitch: f32` and `tail_wag: f32` after the
six Wave-4 fields (diff vs HEAD: pure append, no reordering/removal).
`Default` (:247-260) sets both to `0.0` (scale 1.0 as before). New part ids are
appended consts at the frozen values (:164-189): `PART_TAIL=16`,
`PART_EAR_LEFT=17`, `PART_EAR_RIGHT=18`, `PART_MANE=19`,
`PART_TENTACLE_0..=7 = 20..=27`, `PART_COLLAR=28` — spec §5 verbatim.

### B2. Builders unchanged signature — PASS

`build_part_mesh` (:563-574) is identical to HEAD (:485-496) including
`tex_w`/`tex_h` and argument order; the single
`#[allow(clippy::too_many_arguments)]` (:562, "frozen spec §4 signature") is
the pre-existing justified allow. `quadruped_pose(walk_phase, head_yaw,
head_pitch, graze_pitch, scale)` (:1142-1164) and `chicken_pose(walk_phase,
head_yaw, head_pitch, falling, tick, scale)` (:1170-1204) keep their HEAD
signatures; their literals gain only `body_pitch: 0.0, tail_wag: 0.0`
(:1161-1162, :1201-1202). Test `wave5_pose_fields_default_zero_in_pose_and_helpers`
(:1892-1903) pins Default + both helpers at 0. Passed.

### B3. `body_pitch` semantics — PASS

Pivot: first `PART_BODY` part via `iter().find(...)` (:582-586), falling back
to the feet origin `[0,0,0]` when a mesh carries no body part (documented
:580-581; see Observation O2). Points: `pose_point` applies the part-local pose
first, then — only when `finite_or_zero(body_pitch) != 0.0` —
`Rx(body_pitch)` about the body pivot (:420-428). Directions: the same guarded
`Rx` after `pose_dir` (:656-662), so shading/normals stay consistent with
positions. Both stages run before `scale`/entity yaw (:687-698) — i.e. Rx
about the first PART_BODY pivot, applied to all parts, after part-local pose,
before scale/yaw, exactly spec §5.

Tests: `body_pitch_pi_flips_all_parts_about_body_pivot` (:1906-1949) — body
bbox y10..14/z0..4 → y6..10/z−4..0 about (0,10,0), top normal flips to −Y, and
the leg part flips too (all-parts semantics);
`body_pitch_applies_after_tail_wag` (:1994-2026) pins composition order
(local Ry, then body Rx). Both passed.

### B4. Skipped at 0.0 → Wave-4 zero-pose bit-identical — PASS

Both body stages are copy-through at exactly 0.0: `pose_point` returns `local`
unchanged (:423-428) and `n_model = n_local` (:658-662); `finite_or_zero`
also maps NaN/∞ to 0, so non-finite input takes the same skipped path. The
`git diff HEAD` builder hunks are limited to: the (dead-at-zero) body-pivot
lookup, the `local` rename in `pose_point`, the guarded stages, the private
`pose_point` call-site arg, and new branches keyed to new ids (`PART_TAIL`,
tentacles 20–27, ears/mane 17–19) that no Wave-4 part table contains. No
Wave-4 arithmetic changed. Therefore Wave-4 species meshes — zero pose, and
in fact any pose with the new fields at their 0 defaults (both helpers emit
0) — are bit-identical to Wave 4. Nuance: new tail parts route through
`rot_y(tail_wag)` even at 0 (identity) — new-id behaviour only, no W4 impact
(Observation O4). All Wave-4 model tests pass within the 24-test model module.

### B5. `tail_wag` only `PART_TAIL` — PASS

`pose_dir` (:381-395): head-group → leg/tentacle → wings → `PART_TAIL`
`rot_y(tail_wag)` (:390-391), else identity. `pose_point` routes tail parts
through `pose_dir` about their own pivot (:408-416: `part.pivot +
pose_dir(sub(p, part.pivot))`); `leg_index(PART_TAIL) == None` (:2033) and the
tail is not head-group, so no other stage claims it. Test
`tail_wag_rotates_only_tail_parts_about_own_pivot` (:1952-1991): Ry(π/2) about
tail pivot (0,10,−6) moves the tail bbox to x[−8,0] while the body slice's
positions are bit-identical. Passed. (The all-parts `body_pitch` stage still
applies afterwards by design — B3 test.)

### B6. Tentacle `leg_index` mapping `(id−20)%4` — PASS

`leg_index` (:359-373) maps tentacles explicitly 0|4→0, 1|5→1, 2|6→2, 3|7→3 —
arithmetically `(id−20)%4` for ids 20–27. `pose_dir` applies
`Rx(leg_swing[(id−20)%4])` (:384-385) and `pose_point` rotates about the
tentacle's own pivot via the `leg_index.is_some()` branch (:408-416).
Test `tentacle_slots_share_leg_swing_in_staggered_pairs` (:2029-2075) asserts
the formula for all 8 ids and that slot-0 swing (Rx π/2) moves tentacles 0
and 4 identically while leaving 1,2,3,5,6,7 untouched. Passed.

### B7. `layer>=2` no-growth pinned — PASS

Builder grow condition (:622): `let grow = if part.layer == 1 { 1.0 } else {
0.0 }` — byte-identical to HEAD (:534). Geometry offset/size derive from
`grow` (:623-632); face UV rects always come from the *stored* size
(`face_rects(part)` :633 via `tex_dims(part.size)`, :290-302), independent of
layer. Hence layer 0 and layer≥2 share identical geometry with stored-size
UVs; only layer 1 grows (+1px/side). Module docs pin this (:57-64).

Test `layer2_overlay_geometry_equals_layer0_and_layer1_grows` (:2078-2130)
asserts *full Mesh equality* for layer 2 and layer 3 vs layer 0 (positions,
normals, colours, UVs, indices), geometry equality under a different overlay
texture name, identical head-pitch tracking, and layer-1 bbox growth of
exactly 1px per side per axis. Read directly + passed.

### B8. Head-group extension: ears/mane only — PASS

`is_head_group` (:343-357) = the seven Wave-4 ids (HEAD, SNOUT, HORN_LEFT,
HORN_RIGHT, BEAK, WATTLE, WOOL_HEAD) plus exactly `PART_EAR_LEFT`,
`PART_EAR_RIGHT`, `PART_MANE` — the HEAD diff adds precisely those three
lines. Tail (16), tentacles (20–27), collar (28) and body are excluded.
Tests: `wave5_part_ids_and_head_group_are_frozen` (:1870-1889) pins id values
and membership both ways; `ears_and_mane_follow_head_pitch` (:2174-2232)
shows ear+mane slices riding the head pivot under Rx(π/2) while the body
slice is unchanged. Both passed. Head-group precedence in `pose_dir`/
`pose_point` is unchanged (checked first, :382, :405), so ears/mane inherit
`Ry(head_yaw)·Rx(head_pitch+graze_pitch)` about the PART_HEAD pivot.

**B overall (I2): PASS.**

## Tests & clippy (executed by this review)

Environment: `CARGO_BUILD_JOBS=2 TMPDIR=/home/ltsber/.cache/mc189-tmp`, `--offline`.

* `cargo test -p mc189-render atlas --offline` → **17 passed, 0 failed**
  (81 filtered out). Brief expected 16; observed 17 = 14 `atlas::tests::*`
  + `tests::atlas_validate` + `tests::renderer_set_entity_atlas_default_is_noop`
  + `model_rabbit_squid_bat::tests::species_texture_names_in_entity_atlas_allowlist`
  (I5's allowlist cross-check, matched by the name filter). Superset — no
  expected test missing.
* `cargo test -p mc189-render --offline` → **98 passed, 0 failed** (matches
  expectation; doc-tests 0 passed / 1 ignored). Breakdown: atlas 14,
  glow_renderer 7, mesher 11, model 24, model_cow_chicken 8,
  model_horse_wolf_ocelot 10, model_pig_sheep 7, model_rabbit_squid_bat 9,
  lib tests 8 = 98. Includes all Wave-5 I2 tests (B1–B8 above) and the
  real-tree entity test taking its present-branch (A5).
* `cargo clippy -p mc189-render --offline --all-targets -- -D warnings` →
  **clean, exit 0** (verified with pipefail on rerun). In `model.rs` the only
  allows are two single-item `#[allow(clippy::too_many_arguments)]`: the
  frozen `build_part_mesh` signature (:562) and the private `pb` table
  constructor mirroring `PartBox`'s 9 fields (:715) — both pre-existing
  shapes, each comment-justified; no crate-level suppressions.

## Observations (non-blocking)

1. **O1 (test count):** `atlas` filter runs 17, not the brief's 16 — extra
   I5 test (`species_texture_names_in_entity_atlas_allowlist`) matches by
   name. Reporting only; full-suite count 98 matches the brief exactly.
2. **O2 (B3):** `body_pitch` falls back to the feet origin when a mesh has no
   `PART_BODY` part (`model.rs:78,580-586`). Spec §5 phrases the pivot as
   "the PART_BODY pivot"; the fallback is documented and every real species
   mesh carries a body part, so behaviour on real meshes is as specified.
3. **O3 (A4/A5):** A present-but-corrupt PNG, or one over the decoder's
   2048px cap, errors in `decode_png` before Skip/soft-skip can apply —
   inherited Wave-4 decoder contract, documented at `atlas.rs:324-329`. The
   independent IHDR sweep confirms no vanilla allowlisted sprite is affected.
4. **O4 (B4/B5):** New tail parts route through `rot_y(tail_wag)` even at
   wag 0 (exact identity). Wave-4 part sets contain no tail parts, so the
   Wave-4 bit-identical claim is unaffected.

## Required actions for PASS

None. R1 items A (I1) and B (I2) both pass as specified; integrator may
proceed. (Production pitch-128 call site and per-kind tex mapping remain
I7's, per spec §4 — not an R1 finding.)

— Reviewer R1, Wave 5. Read-only audit; only this file written. No commit.
