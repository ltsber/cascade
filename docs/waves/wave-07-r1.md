# Wave 7 — Reviewer R1 verdict (I1 atlas gutter + I2 renderer core)

- **Role/scope:** R1 per `docs/waves/wave-07-spec.md` §12 ("R1 I1+I2"),
  auditing I1 (§4) and I2 (§5) against the frozen types (§3) and
  invariants (§2). Read-only audit; this file is the only write.
- **Tree audited:** HEAD `40120c8` + the uncommitted Wave-7 batch
  (I1/I2/I3/I4/I5/I6 diffs present; I7's `play.rs` gutter wiring
  landed mid-audit — see note in A6). No commits made.
- **Method:** full read of the changed code in
  `crates/mc189-render/src/{atlas,glow_renderer,lib,mesher}.rs`
  (+ `crates/mc189-game/src/hand.rs` for the §5.4 test), targeted
  greps, independent arithmetic recomputation (python3), and the
  cargo gates below.

## Gate results (this audit, run 2026-12-15)

| Command (env: `CARGO_BUILD_JOBS=2 TMPDIR=/home/ltsber/.cache/mc189-tmp`, `--offline`) | Result |
|---|---|
| `cargo test -p mc189-render` | **115 passed, 0 failed** (baseline 110 per spec §Baseline + 5 new: 3 atlas-gutter + 2 glow; zero lost) |
| `cargo test -p mc189-render atlas::` | 17 passed (incl. all 3 new gutter tests + all entity pins) |
| `cargo test -p mc189-render glow_renderer::` | 9 passed (incl. 2 new: `min_filter_for_source_is_by_texture`, `chunk_pass_layers_partition_chunk_layers`) |
| `cargo clippy -p mc189-render --all-targets -- -D warnings` | **clean** (stricter than required: includes test targets; the doc-indent fix is in and clippy-clean) |

---

## A) I1 — Atlas gutter (`atlas.rs`): **PASS**

### A1. Frozen const + builder API — PASS
`pub const BLOCK_GUTTER: u32 = 4` (`atlas.rs:122`, doc cites D-d);
`AtlasBuilder.gutter` field (`:229`), default 0 in both
`Default` (`:238`) and `new` (`:249`); `pub fn with_gutter(self,
u32) -> Self` (`:262-265`) exactly per §3. Free fn `build_atlas`
keeps its frozen signature and routes through the builder
(`:285-292`), so it stays gutter-0.

### A2. `pack_tiles` pitch math, checked overflow — PASS
Pitch = `tile_size + 2*gutter` computed as
`gutter.checked_mul(2).and_then(|pad| tile_size.checked_add(pad))`
→ `AtlasError::Overflow("gutter pitch overflow")` (`:1068-1071`).
Canvas `cols*pitch`/`rows*pitch` and pixel length are likewise
checked (`:1076-1087`). Test pins the `u32::MAX` gutter →
`Overflow` (`:2110-2114`).

### A3. Extrusion correctness (`extrude_edge_gutter`, `:997-1052`) — PASS
- **Edge/corner replication:** top/bottom strips replicate the
  nearest edge row (`:1024-1029`), left/right the nearest edge
  column (`:1031-1036`), corner blocks the corner texel
  (`:1038-1051`) — exactly §4's L←col0/R←last/T←row0/B←last,
  corners←corner.
- **Sprite texels never overwritten:** every write is strictly
  outside `[x..=right]×[y..=bottom]` (strips at `y-d`, `bottom+d`,
  `x-d`, `right+d`; corners outside both ranges), and reads
  (`get` of edge/corner texels) happen after the copy but the
  written strips never touch the edge texels being read (top/bottom
  writes are in rows `<y`/`>bottom`; left/right writes read column
  `x`/`right` in sprite rows only). Verified by the
  coordinate-encoded test asserting full interior intact
  (`:1967-1971`) plus every gutter texel (`:1973-1997`).
- **Clipped writes:** `put` bounds-checks `gx < canvas_w &&
  gy < canvas_h` (`:1015-1020`). `get` is unclipped but safe by
  construction at both call sites: `x = col*pitch+gutter ≥ gutter`
  (so `x-d`, `y-d ≥ 0`) and `right+gutter ≤ (col+1)*pitch-1 ≤
  raw_w ≤ canvas_w`. This invariant is documented at `:991-995`.
- **Cross-cell disjointness (checked):** a sprite's extrusion stays
  inside its own pitch cell (`[col*pitch, (col+1)*pitch)`), so a
  later cell's left/top extrusion can never overwrite an earlier
  sprite's interior or its own extrusion (previous sprite ends —
  interior and ring — at `≤ col*pitch-1`).

### A4. Rect semantics `[x+gutter, y+gutter, copy_w, copy_h]` — PASS
Copy origin and rect both at cell-origin+gutter (`:1093-1094`,
`:1116-1124`); `copy_w/copy_h` min-clipped to `tile_size`
(FirstFrame behaviour preserved, `:1097-1098`); dims stay native
(only positions shift, §2-F2). Half-texel UV inset over the shifted
rect pinned at `:2022-2032`; no-overlap asserted in both gutter
tests (`:1949-1960`, `:2146-2157`).

### A5. `missingno` padded identically — PASS
Same origin math (`:1133-1135`), same `extrude_edge_gutter` call
(`:1150`), rect `[x, y, size, size]` (`:1151-1159`). Test asserts
all four edges + four corners of the missingno ring
(`:2007-2020`).

### A6. Entity atlas gutter-0 path untouched — PASS
Both `pack_tiles` call sites in `build_entity_atlas` pass literal
`0` with the frozen D-d comment — soft-skip path (`:397-400`) and
main path (`:414-415`). Entity pins all still pass unchanged
(17/17 atlas tests): 43 allowlist, pitch-128 rects
(`entity/bat [0,0,64,64]`, horse_brown `[768,128,128,128]`,
missingno `[128,768,16,16]`, canvas 1024²) at `:1695-1701`.
*Observation (outside R1 ownership):* production wiring now exists
— `play.rs:1887` passes `.with_gutter(BLOCK_GUTTER)` (landed
mid-audit by I7), matching the module doc claim at `atlas.rs:63-64`.

### A7. Gutter-0 bit-identity — PASS (tests exist, run green)
`gutter_canvas_grows_512_to_1024_and_gutter0_is_bit_identical`
(`:2104-2179`) asserts image **and** index equality across all
four construction paths: free fn `build_atlas`, `AtlasBuilder::new`,
`.with_gutter(0)`, and `AtlasBuilder::default()` (`:2166-2178`),
plus `gutter == 0` defaults (`:2106-2108`). With gutter 0,
`extrude_edge_gutter` early-returns (`:1007`) and pitch/origins
reduce to legacy — identity holds by construction, not just by
test. Existing pre-gutter tests (entity pins, stitch, policies)
pass unmodified in the same run.

### A8. Canvas 512→1024 pin — PASS (recomputed independently)
482 synthetic sprites + missingno = **483 cells**;
`ceil_sqrt(483) = 22` (21²=441 < 483 ≤ 484=22²), rows = 22.
Gutter 0: pitch 16 → raw 352 → next_pow2 **512**.
Gutter 4: pitch 24 → raw 528 → next_pow2 **1024** (512 < 528 ≤ 1024).
Spot pins recomputed and matching the test: tile100 (col 12,
row 4) → gutter0 `[192,64,16,16]`, gutter4 `[292,100,16,16]`
(12·24+4=292, 4·24+4=100); missingno idx 482 (col 20, row 21) →
`[320,336,…]` / `[484,508,…]`. Test: `atlas.rs:2116-2145`. ✓

**I1 overall: PASS** (§4 accept met: `cargo test -p mc189-render
atlas` green incl. entity 43-pins).

---

## B) I2 — Renderer core (`glow_renderer.rs` / `lib.rs` / `mesher.rs`): **FAIL** (single missing test; all code items pass)

### B1. Filter-by-texture — PASS
- `fn min_filter_for_source` (§3 signature, private) maps
  Block→`LINEAR_MIPMAP_LINEAR`, Entity→`NEAREST`
  (`glow_renderer.rs:236-241`). Both uploads use it: block
  `set_atlas` (`:834-838`), entity `set_entity_atlas`
  (`:900-904`).
- `apply_layer_state` (`:762-789`) contains **no** `MIN_FILTER`
  mutation and no `active_texture` call — full-function read
  confirms it only sets the alpha uniform, blend, depth
  test/func/mask, and `CULL_FACE` disable. Grep corroborates:
  `TEXTURE_MIN_FILTER` writes exist only at the two uploads
  (`:836`, `:902`) and the lightmap upload (`:953`, its own
  texture, untouched by §5.1). Its rewritten doc (`:750-759`)
  states the filter-by-texture rule; both draw paths activate
  TEXTURE0 before calling it (`draw_gpu_layer :649`,
  `draw_mesh :1046`), as §5.1 requires.
- Entity preserved: `NEAREST` min via the fn + `NEAREST` mag
  (`:892-896`), deliberately no `generate_mipmap` (`:915` + doc
  `:867-870`). Block mips still generated at upload:
  `gl.generate_mipmap` in `set_atlas` (`:849`). Block MAG filter
  stays `NEAREST` (`:829`) — unchanged, per spec.
- `lib.rs` layer docs updated (`:268-275`): mipped on every block
  layer, entity NEAREST/no-mip whenever bound.

### B2. Pass split — PASS
`CHUNK_LAYERS = [Solid, CutoutMipped, Cutout, Translucent]`
(`:173-178`); `OPAQUE_CHUNK_LAYERS = [Solid, CutoutMipped, Cutout]`
(`:186-190`); `TRANSLUCENT_CHUNK_LAYERS = [Translucent]`
(`:194`) — exactly §3. Concatenated they reproduce `CHUNK_LAYERS`
in order, each layer once (pinned by
`chunk_pass_layers_partition_chunk_layers`, `:1333-1370`).
`chunk_layer_index` maps Solid/Entity/Gui→0, CutoutMipped→1,
Cutout→2, Translucent→3 (`:199-206`), matching
`MeshedChunk::layer` bucket order — so excluding Entity/Gui from
both passes is correct: they alias the Solid slot already drawn
by `draw_chunk_opaque` (listing Entity would double-draw slot 0);
the const doc says exactly this (`:180-185`). `draw_chunk`
delegates identically: `draw_chunk_layers(pos, &CHUNK_LAYERS)`
(`:523-525`), sharing the remove/reinsert implementation with
the two new inherent fns (`:535-564`). The `Renderer` trait is
untouched (`lib.rs:590`; no `draw_chunk*` in trait — F2 intact).

### B3. FAR=400 / NEAR=0.1 + doc rationale — PASS
`pub const NEAR: f32 = 0.1` with the §1#12 rationale (swing-peak
item ≈0.06 min-forward, arm ≈0.26; 0.2–0.3 would clip the hand)
(`lib.rs:388-393`); `pub const FAR: f32 = 400.0` with the
required coupling doc — "raising `MAX_STREAM_RADIUS` (play.rs,
currently 6) must revisit — 400 > worst r6 in-frustum ≈245"
(`:394-398`). `MAX_STREAM_RADIUS = 6` verified at
`play.rs:65`, and the effective radius is hard-capped
(`clamp(2,32).min(MAX_STREAM_RADIUS)`, `play.rs:530`), so the
doc's "currently 6" is load-bearing-correct today.

*Worst-case sanity, recomputed:* nominal stream radius
6·16 = 96 blocks → horizontal diagonal 96√2 ≈ **135.8**. Rigorous
corner bound (camera at the far edge of the centre chunk, farthest
loaded chunk (6,6) far corner): Δx,Δz < 112 each → horizontal
< 112√2 ≈ **158.4**. Even the absolute 3D bound including full
world height (Δy < 256): √(112²+112²+256²) ≈ **301.0 < 400**.
The doc's ≈245 corresponds to the max-horizontal case with
Δy ≈ 187 (ordinary terrain heights) — plausible as an
in-frustum figure. Every bound lands well under 400 (margin ≥99
even absolute), so the claim is safe; no doc correction needed.

### B4. Mesher: grass overlay + fluid back-quad — PASS
- **Grass overlay 0.005:** literal `0.005` at all three component
  sites (`mesher.rs:1149-1151`), comment updated (":1135-1138",
  "was 0.002 — depth precision with `FAR` reduced"). Test pin
  (`grass_block_emits_tinted_side_overlay`, `:1660-1679`): east
  overlay at x=9.005, south at z=9.005, and **no** vert remains
  at the old 9.002 planes.
- **Fluid:** `mesh_fluid_block` now emits exactly one outward
  (`front`) quad per side (`:1328-1334`); grep confirms no back
  quad code remains anywhere in `mesher.rs` (only the two
  explanatory comments). Corner heights untouched: `edge()` still
  uses `corner_h(cx,cz)` with the 0.001 inset (`:1311-1325`),
  top/bottom logic unchanged. Count pin updated 10→**6**
  (1 top + 1 bottom + 4 sides) with comment (`:1627-1629`, test
  `water_source_top_height_point_889` still also pins the .889
  height). **CULL_FACE coupling comment present** verbatim in
  substance: "enabling `CULL_FACE` must restore back quad,
  KD#17 residual" (`:1289-1293`).

### B5. §5.4 hand test `hand_forward_extent_guard` — **FAIL (missing)**
Spec §5.4 requires ONE `hand.rs` test (idle/eat min-forward
> 0.40, swing-peak > 0.0, values in assert messages), and §12
lists it in R1's checklist. It does not exist:
- Grep for `hand_forward_extent_guard` / `forward_extent` /
  `extent_guard` / `min_fwd` across `crates/` returns **zero**
  hits (the only occurrence anywhere is the spec itself,
  `wave-07-spec.md:143`).
- `crates/mc189-game/src/hand.rs` is unmodified vs HEAD
  (`git status` clean) and its 15 tests contain no forward-extent
  guard. The nearest existing cover —
  `build_hand_mesh_counts_depths_and_hotbar_layer` asserting
  idle-mesh depth > 0.1 (`hand.rs:1186`) — is weaker than the
  spec's >0.40 idle bound and covers neither eat nor swing-peak.
- The underlying NEAR rationale is itself sound (doc values match
  the spec §1#12 replication), so this is a missing-test
  deliverable, not a code defect. **Remediation:** add the one
  test to `hand.rs` exactly as §5.4 specifies (min forward over
  idle/eat/swing-peak poses; thresholds 0.40/0.40/0.0; measured
  values in assert messages). Expected margins per §1#12
  (idle item ≈0.72, swing-peak item ≈0.06) sit comfortably
  inside those thresholds.

**I2 overall: FAIL** — narrowly, on B5 only. B1–B4 (the entire
renderer/mesher code change) pass, and both required gates are
green (115 render tests, clippy clean). The FAIL stands until
the §5.4 test lands or the integrator formally waives it; it
must not be read as a defect in the shipped I2 code.

---

## Summary

| Item | Verdict |
|---|---|
| I1 atlas gutter (§4) — A1–A8 | **PASS** |
| I2 renderer core (§5) — B1 filter, B2 pass split, B3 FAR/NEAR, B4 mesher | **PASS** |
| I2 §5.4 hand test (B5) | **FAIL — missing** |
| **I1 overall** | **PASS** |
| **I2 overall** | **FAIL (B5 only; one test to add)** |
| Gates: render tests 115/115, clippy `-D warnings` clean | PASS |
