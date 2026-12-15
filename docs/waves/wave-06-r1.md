# Wave 6 — R1 review (I1 atlas + I2 model core)

Reviewer **R1** (spec `docs/waves/wave-06-spec.md` §R1/§I1/§I2 + §3.4).
Scope: independent audit of I1 (`crates/mc189-render/src/atlas.rs`) and I2
(`crates/mc189-render/src/model.rs` §3.4 model core) against the working
tree at `HEAD 1bdca80` (Wave-6 spec commit; all W6 code uncommitted).
Read-only audit; this file is the only write. No commit made.

Environment for cargo runs: `CARGO_BUILD_JOBS=2`,
`TMPDIR=/home/ltsber/.cache/mc189-tmp`, `--offline`
(rustc 1.99.1). File hashes at audit time:
`atlas.rs 4ccf25a6…c60f`, `model.rs 7e917978…965` (sha256,64-hex prefixes
recorded verbatim in the audit session).

## Verdict summary

| Item | Verdict |
|---|---|
| I1 — Atlas mooshroom (§4) | **PASS** |
| I2 — Model core (§3.4/§5) | **PASS** |
| Render test suite (`cargo test -p mc189-render`) | **PASS** (110 passed) |
| Render clippy gate (`cargo clippy -p mc189-render --all-targets -- -D warnings`) | **FAIL** — 3 errors, all in I6-owned `model_horse_wolf_ocelot.rs:39-41`, none in `atlas.rs`/`model.rs` (see §Gate) |

Per-item detail below. Two non-blocking notes (no verdict change):
N1 (I2 test strength, §B5) and N2 (`fits_in_texture` representatives, §B6).

---

## A. I1 — Atlas (`atlas.rs`, spec §4)

### A1. Allowlist = 43, strictly sorted, mooshroom at sorted position — PASS

- Parsed `ENTITY_ATLAS_ALLOWLIST` (`atlas.rs:275-319`) mechanically:
  **count 43, 43 unique, strictly ascending** (`windows(2).all(|w| w[0] < w[1])`,
  also asserted in-tree at `atlas.rs:1545-1546`).
- `"entity/cow/mooshroom"` is at **index 7** (0-based), immediately after
  `"entity/cow/cow"` (index 6,`atlas.rs:282`) and before
  `"entity/horse/armor/horse_armor_diamond"` (`atlas.rs:284`) — exactly the
  spec §4 insertion point ("sorted (after `entity/cow/cow`)").
- The in-tree frozen-list assertion (`atlas.rs:1497-1544`) was updated to
  the same 43-entry list with the same position; diff (`git --no-pager diff
  HEAD -- atlas.rs`, 215 lines) shows the single production-code addition
  is this one allowlist line.

### A2. On-disk mooshroom texture is 64×32 (IHDR) — PASS

- Runtime tree file `local-assets/vanilla-1.8.9/assets/minecraft/textures/entity/cow/mooshroom.png`
  exists (1391 bytes, uncommitted local assets — F1 respected, nothing embedded).
- Independent IHDR parse (struct unpack of first chunk): signature OK,
  first chunk `IHDR` len 13, **64×32, bit-depth 8, colour-type 6 (RGBA),
  interlace 0**. Matches the allowlist doc claim (`atlas.rs:271-273`).
- Bonus recount vs spec §1.3 (PIL, this audit): mooshroom **1637 opaque px**,
  cow **1637 opaque px**, **alpha-diff 0 px** — identical to the §1.3
  ground-truth numbers. The real-tree atlas test (`entity_atlas_real_tree_soft_skips_when_absent`,
  `atlas.rs:1731-1789`) ran against this tree in the suite below and passed
  its real-tree branch: all 43 rects present, `skipped` empty, mooshroom
  rect dims `[64,32]` via `expected_entity_dims` (`atlas.rs:1457-1465`,
  else-branch). So the real 64×32 file is exercised end-to-end, not only
  the synthetic writer.

### A3. Canvas stays 1024² with 44 cells — PASS

Recomputed packing independently (audit script, from the parsed allowlist):

- cells = 43 sprites + 1 synthesized `missingno` = **44** (`pack_tiles`,
  `atlas.rs:961` — `tiles.len() + 1`).
- `cols = ceil_sqrt(44) = 7` (36 < 44 ≤ 49); `rows = ceil(44/7) = 7`.
- raw = 7×128 = **896×896**; `next_pow2(896) = 1024` → canvas **1024×1024**.

Identical canvas to W5 (42+1=43 cells → also 7×7 → 1024²), as spec §1.2
predicted. Pinned in-tree at `atlas.rs:1553-1557` and `:1776-1778`
(`ceil_sqrt(44)==7`, `(1024,1024)`, pixels `1024*1024*4`).

### A4. Synthetic-test rects — mooshroom `[0,128,64,32]` verified by grid math — PASS

Packing rule (`pack_tiles`, `atlas.rs:979-982`): tiles in sorted order,
cell `i` at `((i % cols) * tile, (i / cols) * tile)`, `missingno` last;
rect keeps native sprite dims.

- Mooshroom sorted index **7** → col `7 % 7 = 0`, row `7 / 7 = 1` →
  origin `(0*128, 1*128) = (0,128)`. Synthetic writer gives non-horse,
  non-bat sprites 64×32 (`expected_entity_dims`) → rect **`[0,128,64,32]`**.
  The test claim at `atlas.rs:1573` is therefore arithmetically exact —
  not merely self-consistent.
- Downstream shifts in the same test were correctly recomputed in the
  diff: `entity/horse/horse_brown` index 12→13 → `[640,128,…]`→`[768,128,128,128]`
  (`atlas.rs:1574-1577`, pixel probes moved to 768 at `:1604-1605`);
  `missingno` index 42→43 → `[0,768,16,16]`→`[128,768,16,16]` (`:1578`).
  Both match my recomputation. Non-overlap is asserted pairwise
  (`:1583-1594`), creeper/block leakage asserted absent (`:1579-1582`),
  and the block path on the same tree still yields only `blocks/a` +
  `missingno` (`:1619-1622`).

### A5. Soft-skip counts = 41 — PASS

All three synthetic soft-skip tests were updated 40→41 with the correct
arithmetic (43 allowlisted − 2 packed):

- missing-files (`atlas.rs:1625-1673`): chicken+pig present →
  `skipped.len() == 41` (`:1638`), explicitly contains
  `entity/cow/mooshroom` (`:1640`); wholly-missing/empty trees still
  soft-skip all **43** with missingno-only rects (`:1654-1667`).
- oversize (`:1675-1701`): oversize pig skipped + 40 absent → **41** (`:1692`).
- pitch-128 horse (`:1703-1729`): 2 packed, 1 oversize → **41** recorded
  (`:1722-1723`, comment arithmetic correct).
- Real-tree absent branch asserts **43** skipped (`:1765`); signature,
  `Skip` policy and `build_entity_atlas` body are unchanged (only the
  doc count 42→43 at `atlas.rs:325`; the body already iterated the
  const dynamically, so the count flows from A1).

### A6. Block path bit-identical (diff-empty outside allowlist/tests/docs) — PASS

Full `git diff HEAD -- atlas.rs` read hunk-by-hunk (8 hunks):
module docs (`:32-46`), allowlist doc + the one const line (`:262-283`),
`build_entity_atlas` doc count (`:325`), and `#[cfg(test)]` hunks only.
**No hunk touches** `build_atlas`/`AtlasBuilder`/`decode_png`/
`collect_*`/`decode_sources`/`pack_tiles` or any signature/policy.
The entity path shares `pack_tiles` with blocks, and that shared code is
byte-unchanged; the only behavioural delta on the entity side is the
43rd allowlist entry. Block-path tests (`stitch_three_tiny_tiles_plus_missingno`
etc.) pass in the suite below, and the synthetic entity test's own
block-path assertion (A4) passes.

**I1 overall: PASS.**

---

## B. I2 — Model core (`model.rs`, spec §3.4/§5)

Diff inventory first (`git diff HEAD -- model.rs`, 432 lines, 10 hunks):
module docs, `PART_MUSHROOM_*` consts, `TEX_MOOSHROOM`, `PartPose.head_scale`
(+Default), `pose_point` head-scale stage, `head_scale: 1.0` in
`quadruped_pose`/`chicken_pose`, and appended `#[cfg(test)]` tests
(`model.rs:2283-2588`). No other builder logic, part table, or frozen
signature is touched. ✓ scope confinement.

### B1. `PART_MUSHROOM_1..3` = 29,30,31 frozen append — PASS

`model.rs:202-206`: `PART_MUSHROOM_1 = 29`, `_2 = 30`, `_3 = 31`, appended
immediately after `PART_COLLAR = 28` (`:198`) — no renumbering of ids
0..28. Pinned by `wave6_mushroom_ids_texture_and_head_group_are_frozen`
(`:2283-…`, asserts `PART_COLLAR == 28` too). Grep over `mc189-render/src`
shows no competing definition of these ids anywhere else.

### B2. Caps are not head-group and carry no leg slot — PASS

- `is_head_group` (`model.rs:370-384`) matches only
  HEAD/SNOUT/HORN_L/HORN_R/BEAK/WATTLE/WOOL_HEAD/EAR_L/EAR_R/MANE —
  **29–31 absent** (verified by source parse and by the `:2292-2295` asserts).
- `leg_index` (`model.rs:386-400`) returns `None` for 29–31 (also not
  wing/tail), so in `pose_point` (`:454-465`) a mushroom part takes the
  identity-local branch, and in `pose_dir` (`:408-422`) the identity
  direction branch. Its base rotation still applies about its own pivot
  in the builder (before `pose_point`), and the all-parts `body_pitch`
  stage (`:466-474`) still applies — i.e. body-attached exactly as §3.4
  requires. Pinned by `mushroom_part_rotation_about_own_pivot` (`:2510-…`):
  own-pivot Rx(+90°) box lands at y[18,22] (a head/body-pivot rotation
  would land elsewhere), head yaw/pitch/`head_scale=2.0` leave cap+body
  slices bit-identical, and `body_pitch=π` still flips the cap about the
  body pivot. ✓

### B3. `TEX_MOOSHROOM` exact string — PASS

`model.rs:218`: `pub const TEX_MOOSHROOM: &str = "entity/cow/mooshroom";`
— byte-identical to the atlas allowlist entry (A1) and to the §3.4
frozen literal (no `.png` suffix, matching atlas sprite naming).
Asserted at `:2288`.

### B4. `head_scale` field, Default 1.0, helpers emit 1.0 — PASS

- Field appended last in `PartPose` (`model.rs:266-270`, after
  `tail_wag`); `Default` sets `head_scale: 1.0` (`:284`).
- `quadruped_pose` emits `head_scale: 1.0` (`:1209`); `chicken_pose`
  emits `head_scale: 1.0` (`:1250`). Pinned by
  `wave6_head_scale_defaults_to_one_in_pose_and_helpers` (`:2327-2331`).
- Cross-checked every other render-crate pose helper: pig/sheep
  (`model_pig_sheep.rs:295,308`), cow/chicken
  (`model_cow_chicken.rs:340,358`), horse/wolf/ocelot
  (`model_horse_wolf_ocelot.rs:490,681,829`) all delegate to
  `quadruped_pose`/`chicken_pose`; rabbit/squid/bat poses
  (`model_rabbit_squid_bat.rs:540-548,573-577,603-607`) build on
  `..PartPose::default()`; `mooshroom_pose` goes through the cow pose.
  So the whole crate inherits 1.0 — no literal site was missed (the
  full suite compiles, which would have caught any exhaustive-literal
  omission).

### B5. Builder stage: head-group only, about `PART_HEAD` pivot, before yaw/pitch; exact-1.0 skip — PASS (note N1)

Read `pose_point` (`model.rs:424-475`) against the pre-W6 line in the diff:

```rust
// old:  let r = rot_y(rot_x(sub(p, head_pivot), head_pitch), pose.head_yaw);
// new:  let head_scale = if pose.head_scale.is_finite() && pose.head_scale > 0.0
//           { pose.head_scale } else { 1.0 };
//       let rel = sub(p, head_pivot);
//       let rel = if head_scale != 1.0 { [rel[0]*s, rel[1]*s, rel[2]*s] } else { rel };
//       let r = rot_y(rot_x(rel, head_pitch), pose.head_yaw);
```

- **Head-group only:** the stage sits inside `if is_head_group(part.id)`
  (`:432`); every other part is untouched by `head_scale` (its only
  remaining stage is `body_pitch`, unchanged).
- **About the `PART_HEAD` pivot:** `head_pivot` is the first
  `PART_HEAD` part's pivot from `build_part_mesh` (`:621-625`, the same
  pivot source the pre-existing yaw/pitch used; `[0,0,0]` fallback only
  for head-less meshes, pre-existing behaviour). Scale is applied to
  `sub(p, head_pivot)`, then `add(head_pivot, …)` after rotation.
- **Before yaw/pitch:** literally before
  `rot_y(rot_x(rel, head_pitch), pose.head_yaw)`, where the caller's
  `head_pitch` arg is already `head_pitch + graze_pitch`
  (`build_part_mesh:634`). (Analytic aside: a uniform scale commutes
  with rotation about the same pivot, so the order is structurally
  honoured but numerically unobservable — the pitched-corner assert in
  `head_scale_shrinks_and_grows_only_head_group_about_head_pivot`
  (`:2403-…`, scale 0.5 then Rx(π/2): rel(−4,4,8)→(−2,−4,2)+pivot =
  (−2,16,2)px = (−0.125, 1.0, 0.125) blocks ✓) would pass either way;
  no action.)
- **Skip-exact-1.0 ⇒ bit-identical:** at exactly 1.0 the `else { rel }`
  branch performs **no arithmetic at all** (not even `*1.0`), and the
  subsequent `rot_y(rot_x(rel,…))` + `add` are the identical expressions
  the old code evaluated on the identical `sub(p, head_pivot)` value.
  The claim therefore holds by construction from the diff, independent
  of any test. Normals: `pose_dir` does not apply `head_scale` (correct
  — uniform scale rotates no direction), pinned by the same test.
- **Note N1 (test strength, non-blocking):**
  `head_scale_one_is_bit_identical_to_wave5_meshes` (`:2334-…`) compares
  default-vs-explicit-1.0 meshes **within the new code** (posed and
  zero-pose, pig/sheep/cow/chicken) — there is no stored W5 golden
  byte-string in-tree, so the test alone is self-referential. The
  W5-equivalence proof rests on the skip-branch diff inspection above,
  which this audit performed. Acceptable; a golden-hash pin would be
  stronger but is not required by §5 wording beyond what landed.

### B6. Guards: non-finite / ≤0 ⇒ 1.0 — PASS (note N2)

Guard (`model.rs:437-441`): `is_finite() && > 0.0` else `1.0`. This maps
NaN, +∞, −∞, `0.0`, `−0.0`, and all negatives to 1.0 (then skipped per
B5). `head_scale_guards_fall_back_to_one` (`:2373-…`) iterates exactly
`[NaN, +INF, −INF, 0.0, −0.0, −0.5, −1.0]` and asserts full mesh equality
with the base pose — passes. 
**Note N2:** the §5 `fits_in_texture` check for mushroom ids
(`:2298-2323`) uses representative synthetic cap boxes
(size [4,2,4] at (28,4)/(36,4)/(44,4), unfolds `[x,4,16,6]`, last
44+16=60 ≤ 64 ✓) — a type-level fit check, not shipped parts; the
shipped mooshroom table is I5's (caps gated ∅ under §8.1, R3's purview,
not R1's). Within I2's §5 test list this satisfies the letter.

**I2 overall: PASS.**

---

## Gate runs (this audit, jobs≤2 / TMPDIR / offline)

```text
$ CARGO_BUILD_JOBS=2 TMPDIR=/home/ltsber/.cache/mc189-tmp \
    cargo test --offline -p mc189-render
test result: ok. 110 passed; 0 failed; 0 ignored   (lib, 110 listed tests)
             0 passed; 0 failed; 1 ignored         (doc/other target)
```

110 ≥ the 109+ expectation. Filtered rerun
(`--lib -- entity_atlas wave6 head_scale mushroom`): **14 passed, 0 failed**,
covering the 5 atlas entity tests, the 6 Wave-6 model tests
(`wave6_mushroom_ids…`, `wave6_head_scale_defaults…`,
`head_scale_one_is_bit_identical…`, `head_scale_guards…`,
`head_scale_shrinks_and_grows…`, `mushroom_part_rotation…`), I5's
`caps_painted_only_no_mushroom_parts`, and the name-filter spillover
tests — all green, including the real-tree branch (A2).

```text
$ cargo clippy --offline -p mc189-render --all-targets -- -D warnings
error: doc list item without indentation   (clippy::doc_lazy_continuation)
  --> crates/mc189-render/src/model_horse_wolf_ocelot.rs:39:5
  --> crates/mc189-render/src/model_horse_wolf_ocelot.rs:40:5
  --> crates/mc189-render/src/model_horse_wolf_ocelot.rs:41:5
error: could not compile `mc189-render` (lib) due to 3 previous errors
EXIT=101
```

### Clippy attribution (why I1/I2 still PASS)

- All 3 errors are in **`model_horse_wolf_ocelot.rs`** (I6 Batch-C2
  file, spec §9.5/§11.4 doc hunks), lines 39–41 — the saddle-bullet
  continuation lines (`state-only (spec §9.1/§9.3)…`). `git show HEAD:`
  the same file shows the identical continuation text pre-W6 (I6's
  §11.4 correction rewrapped the bullet's first lines, shifting the
  flagged lines +2; the flagged indent is unchanged from HEAD). So the
  lint fires on this toolchain (rustc/clippy 1.99.1,
  `doc_lazy_continuation` under `-D warnings`) regardless of I1/I2.
- Re-run with only that one lint allowed,
  `cargo clippy … -- -D warnings -A clippy::doc_lazy_continuation`:
  **EXIT=0, clean** — i.e. once the single I6-file doc-lint site is
  excluded, the entire render crate (including `atlas.rs` and
  `model.rs` with all W6 I1/I2 hunks) is `-D warnings` clean. No other
  warning hides behind the 3 errors (clippy reports all lints in the
  crate in one pass before failing; the scoped rerun confirms).
- Fix is a 3-line indent in the I6-owned file (indent lines 39–41 by
  two spaces, per clippy's own help) — **not** in R1's I1/I2 files, and
  this audit is read-only, so it is left to I6/I8/integrator. Until
  fixed, spec §14.1's clippy exit gate cannot pass on this toolchain;
  that is a gate FAIL attributable outside R1 scope, recorded here so
  the integrator does not mistake a green R1 for a green gate.

---

## Overall verdicts

- **I1 (atlas mooshroom): PASS** — 43 sorted allowlist with mooshroom at
  index 7, on-disk 64×32 IHDR verified (1637px alpha-identical recount),
  44 cells → 1024² canvas unchanged, synthetic rect `[0,128,64,32]`
  recomputed exact, soft-skip 41s correct, block path diff-empty.
- **I2 (model core): PASS** — ids 29–31 frozen append, not head-group,
  no leg slot, `TEX_MOOSHROOM` exact, `head_scale` default/helpers 1.0,
  head-group-only pre-yaw/pitch scaling about the `PART_HEAD` pivot with
  exact-1.0 skip (bit-identical by diff construction), NaN/≤0 guards
  pinned. Notes N1/N2 non-blocking.
- **Gate: tests PASS (110), clippy FAIL** — solely the 3 pre-existing
  `doc_lazy_continuation` lints in I6's `model_horse_wolf_ocelot.rs:39-41`;
  scoped rerun proves `atlas.rs`+`model.rs` clean. Integrator: apply the
  2-space indent (I6/I8-owned) before signing §14.1.
