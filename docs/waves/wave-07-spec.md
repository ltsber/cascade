# Wave 7 (Foundation cont. + first Renderer items) — Spec

- **Wave:** 7 of 100. Plan: `docs/PLAN_100_WAVES.md:68-81` (Waves 7–8 =
  Foundation cont.; 9–18 = Renderer quality). This wave pulls the
  highest-value renderer fixes forward (water streaks/shimmer,
  translucent order, unbounded retention) + closes the W6 carried
  package. Wave 8 sketch: §15.
- **Baseline (verified in tree):** HEAD `9c753c7` (W6 committed), clean.
  W6 gate PASS-WITH-EXCEPTIONS (`wave-06-log.md:8-14`,
  `wave-06-verifier.md` §6): gates exit 0, **849 tests** (render 110,
  sim 275, game 143), cert BLOCKED-EXCEPTION, live PARTIAL-PASS.
- **Read:** `wave-06-log.md` §5/§7, `wave-06-verifier.md` §3/§4,
  `wave-05-log.md` §5/§7, KNOWN_DIFFERENCES #16–#19/#24/#27/#28/#29–32,
  `TODO.md` top queue (fluid :91-99, cert :117-119, streaks :120-121).
- **Frozen decisions:** **(D-a)** Cert reruns PERF-owned,
  attempt-or-labelled (W6 D-d): competitor-free ⇒ certify, else
  INCONCLUSIVE-contended; absent attempt fails §14.4. **(D-b)** `NEAR`
  stays 0.1 (hand swing-peak min-forward ≈0.06 compute, §5.4); depth
  win via `FAR` 1000→400 + overlay offset. **(D-c)** Horse fix
  evidence-gated: no geometry moved to meet the RECALL-LOW table
  without extent evidence (§6). **(D-d)** Entity atlas gutter 0 /
  NEAREST-no-mip unchanged; block atlas gutter 4 + mipped always.
  **(D-e)** Eviction loses edits in evicted chunks (KD; persistence is
  Waves 52–61), margin hysteresis mitigates (§10).
- **Discipline:** 21 roles (§12). No commits; no parallel cargo;
  `CARGO_BUILD_JOBS<=2`, `TMPDIR=/home/ltsber/.cache/mc189-tmp`,
  `--offline`; cap ~6. `play.rs` serialized: I7 (B) → I8 (C).

## 1. Inventory — verified state (only OWED items get briefs)

| # | Item | State / evidence |
|---|---|---|
| 1 | Bound+bare cert reruns | **OWED** — `wave-06-verifier.md` §4.1 package; §3.2 both auditors BLOCKED-BY-COMPETITOR (pids 50795+202963 every poll), RD3 oracle exact, RD6 carried-W5 only. Runbook G4 LANDED. → PERF1/2 |
| 2 | `pose_shot.py` present-delay | **OWED** — captures at ready-match (poll sleeps 0.1/0.4 s :338/:369, `import` :376); W6-T2 ≥19/55 defective stock, delay runner 55/55. → I5 |
| 3 | compare F1 horse palette | **OWED** — `compare_animals.py:88` `horse_brown`; coat 0 = `horse_black` pinned `model_horse_wolf_ocelot.rs:968`. → I5 |
| 4 | compare scene-aware bg | **OWED** — corner-median (:251) pools sky/grass/HUD; W6 masks 94–100% ROI, 15/15 FAIL artefact-proven. → I5 |
| 5 | Horse extent +24%/−26% | **OWED, gated** — extents 20×36×39.84, .56/1.11 vs table .45/1.50 (`compare_animals.py:67`); screenshot side ~1.15 corroborates Rust (W6-T2:213), parts present. → I3 |
| 6 | Fluid flow sim | **OWED** — no flow tick in sim/game [grep]; mesher levels LANDED (`mesher.rs:887-909,980-999`, meta≥8 falling, internal sides culled :1300); 20 Hz site `play.rs:3378`. TODO open. → I4+I8 |
| 7 | Eviction (KD#18) | **OWED** — "no eviction" `play.rs:1994`; `prepared` never pruned [grep]. Primitives exist unused: store `remove_chunk` (world `lib.rs:407`), renderer GPU-delete `glow_renderer.rs:966`. No chunk-enumeration API [TREE]. → I7 |
| 8 | Atlas gutter (KD#16a) | **OWED** — `pack_tiles` pitch=tile_size, neighbours adjacent (`atlas.rs:955-1003`); prod `AtlasBuilder::new(16,4)` (`play.rs:1877`). → I1+I7 |
| 9 | Mip/filter (KD#16b) | **PARTIAL-bug** — upload mips+LINEAR landed (`glow_renderer.rs:796,808`), entity NEAREST landed (:854-871); but `apply_layer_state` flips MIN_FILTER per layer/draw (:710-733), only CutoutMipped mipped. → I2 |
| 10 | Translucent sort (KD#17) | **OWED** — insertion-order loop (`play.rs:3660-3663`); `draw_chunk` interleaves per chunk (`glow_renderer.rs:493-505`). Sole caller: play. → I2+I8 |
| 11 | Fluid double-blend | **OWED** — front+back side quads (`mesher.rs:1328-1361`, pin =10 :1655) under disabled cull (`glow_renderer.rs:750`) → double blend. TODO streaks #1. → I2 |
| 12 | NEAR/FAR depth (KD#19) | **NEAR raise REJECTED; FAR OWED** — `NEAR=0.1/FAR=1000` (`lib.rs:383-385`). Specifier replication of `hand_pose` (`hand.rs:305-345`): swing-peak item min-fwd ≈0.06, arm ≈0.26 (idle 0.72/0.49) → NEAR 0.3 (even 0.2) clips hand. → I2 |
| 13 | Grass overlay 0.002 (KD#19) | **OWED minor** — `mesher.rs:1148-1150`, value unpinned by test (:1671). → I2 (0.005) |
| 14 | Player void guard (KD#19/#27) | **OWED** — no `y<0` handling in play [grep]; sim `OutOfWorld` absolute/no-roll exists (`survival.rs:172,184`). Animal `WalkBounds` loaded-only LANDED W6. → I7 |
| 15 | Rabbit 854 / chestnut 4627 docs | **LANDED** (`model_rabbit_squid_bat.rs:35,49`; `model_horse…:28`) — not re-briefed |
| 16 | Stale ×1.35 line | **OWED doc** — `model_cow_chicken.rs:54-57` "cannot be expressed" false since W6 `head_scale`. → I3 |
| 17 | F2 PENDING-I7 staleness | **OWED docs** — `wave-06-animals.md` :9,25,127,137,154,203-228,267 + tool premise strings. → I5 |
| 18 | Wave-2 addendum G22 | **OWED docs** — `wave-02-log.md:7-11` banner IN PROGRESS, no verifier file (499 lines). → D1 |
| 19 | `tests/animals_wave6.rs` | **OWED** — absent (tests/ = animals + animals_wave5 only); successor LANDED W6. → I6 |
| 20 | KD#28 ridge live | **OWED live only** — `PreyAttack` headless Fixed W6. Bridge → I6, live → T2 |
| 21 | KD#20/#24 other LOW parts | **Skips LANDED W6; verdicts OWED** — no geometry briefs except horse; W7 pose report labels each. Wolf front .73-vs-.5 noted, NOT briefed (KD#31 stays OPEN, §15) |
| 22 | R2-1 docstring | **OWED doc** — `animal_goals.rs:1309,1322` target-loss reset unreachable via scheduler. → I6; other G45 minors → D2 register |

Out of scope: waterlogging, plant/snow replacement, fire, per-block
tick queues (§7 snapshot substitute), per-triangle/entity translucent
sort, death screen, edit persistence, hand retune, wolf KD#31 fix.

## 2. Frozen invariants

- **F1** No Mojang assets committed (public repo; gate keeps
  `check_public_tree.py --history`). **F2** `Vertex` 32 B, `Mesh`/
  `MeshedChunk`, `Renderer` **trait**, `can_despawn` contract,
  `MOB_TABLE`, `move_entity` unchanged; additive only (§3). Block rect
  semantics `[x,y,w,h]` native dims (positions shift by gutter; all
  consumers via rects map); entity rects byte-identical. Fluid meta
  frozen: 8/9 water, 10/11 lava; 0–7 level, 8 falling.
- **F3** No f64-order change (worldgen/noise/player). Fluid sim
  integer-only; sort compares f64 dist² only. **Zero new RNG draws**
  wave-wide (fluid deterministic; void damage absolute → no EPF roll
  `survival.rs:348`; `eat_rng` sequence pinned). **F4** MSRV 1.74, no
  new deps (`Cargo.toml` edits forbidden), no threads; sim gains no
  worldgen/render dep. **F5** Animal RNG + director streams unchanged.
  **F6** Entity NEAREST/no-mip. **F7** Tests assert state/geometry,
  never screenshots. **F8** Species params untouched.

## 3. Frozen cross-agent types

```rust
// I1 atlas.rs (additive): pub const BLOCK_GUTTER: u32 = 4;
//   AtlasBuilder { tile_size, mipmaps, on_too_large, gutter: u32 } // Default/new gutter=0
//   pub fn with_gutter(self, gutter: u32) -> Self
// I2 glow_renderer.rs (additive inherent; trait untouched):
pub fn draw_chunk_opaque(&mut self, pos: ChunkPos)       // Solid+CutoutMipped+Cutout
pub fn draw_chunk_translucent(&mut self, pos: ChunkPos)  // Translucent only
pub fn draw_chunk(&mut self, pos: ChunkPos)              // unchanged
fn min_filter_for_source(src: Texture0Source) -> u32     // Block=>LINEAR_MIPMAP_LINEAR, Entity=>NEAREST
// I2 lib.rs: pub const FAR: f32 = 400.0; // was 1000; NEAR stays 0.1
// I4 sim fluids.rs (NEW + lib.rs line):
pub const WATER_TICK_PERIOD: u64 = 5;  pub const LAVA_TICK_PERIOD: u64 = 30;
pub const FALLING_META: u8 = 8;
pub struct FluidWrite { pub pos: (i32, i32, i32), pub state: BlockState } // AIR=removal
pub fn tick_fluids(access: &dyn Fn(i32,i32,i32)->BlockState,
                   cells: &[(i32,i32,i32)], tick: u64) -> Vec<FluidWrite>
pub fn fluid_family(id: u8) -> Option<u8>  // Some(8)/Some(10); pub fn is_fluid_state(BlockState)->bool
// I7 mc189-world + voxel.rs: ChunkStore::loaded_positions() -> Vec<ChunkPos> (sorted);
//   VoxelWorld::unload_chunk(&mut self, ChunkPos) -> bool
// play.rs helpers (I7/I8): const EVICT_MARGIN: i32 = 2;
//   fn eviction_candidates(&[ChunkPos], ChunkPos, i32) -> Vec<ChunkPos>
//   fn translucent_order(&[ChunkPos], [f64;3]) -> Vec<ChunkPos>
//   const VOID_FALL_Y: f64 = -32.0; fn voidfall_action(f64,bool)->VoidAction // None|Damage|Respawn
```

## 4. I1 — Atlas gutter (owns `atlas.rs` ONLY)

`pack_tiles(tiles, tile_size, skipped, gutter)` (private): pitch =
`tile_size+2*gutter` (checked → `Overflow`); sprite copied at
cell-origin+gutter (FirstFrame clipping as today); rect =
`[x+gutter,y+gutter,copy_w,copy_h]` (semantics unchanged); missingno
likewise. **Edge-extrude** pad ring: L←col0, R←last col, T←row0,
B←last row, corners←corner texel (bounded ring loops). Canvas pow2 as
today. Plumbing: `AtlasBuilder.gutter` (0 default) + `with_gutter()`
threaded via `build_atlas_inner`; `build_atlas()` free fn keeps
gutter 0 (signature frozen); `build_entity_atlas()` passes **0 —
frozen (D-d)**: NEAREST/no-mip ⇒ no bleed mechanism; rect/canvas pins
untouched (comment it). Tests (tile16/gutter4): rects +4 native dims;
canvas pow2 over pitch 24; extrude pixels (edges+corners, non-uniform
tile); missingno extruded; gutter-0 bit-identical (existing tests
unmodified); no rect overlap. **Accept:** `cargo test -p mc189-render
atlas` green incl. entity 43-pins.

## 5. I2 — Renderer core (owns `glow_renderer.rs`, `lib.rs`, `mesher.rs`, +1 test in `hand.rs`)

**5.1 Filter-by-texture:** delete per-draw MIN_FILTER block +
TEXTURE0-switch in `apply_layer_state` (:720-733), rewrite doc
(:688-709). Filters set once at upload via `min_filter_for_source`
(block :796 literal, entity :854-860 literals replaced; keep entity
"no generate_mipmap"). `apply_layer_state` must not touch active unit
(both draw paths already activate TEXTURE0 :590/:1002). Result: block
atlas mipped on every layer; entity NEAREST when bound. Update
`lib.rs:268-277` layer docs. **5.2 Draw split:** extract
`draw_chunk_layers(pos,&[RenderLayer])` (remove/reinsert pattern
unchanged); `draw_chunk`=all layers (identical), new inherent per §3.
**5.3 Mesher:** grass overlay 0.002→**0.005** (:1148-1150+comment);
fluid sides: delete back quad (:1329-1361) — single quad suffices
under global no-cull, duplicate only double-blends; coupling comment
("enabling CULL_FACE must restore back quad, KD#17 residual"); pin
10→6 quads (:1655) with comment. **5.4 Depth:** `FAR` 1000→400 + doc
(hand constraint §1#12; FAR coupling: raising `MAX_STREAM_RADIUS`
must revisit — 400 > worst r6 in-frustum ≈245). No polygon-offset in
W7 (T2 grass label decides follow-up). ONE `hand.rs` test
`hand_forward_extent_guard`: idle/eat min-fwd >0.40, swing-peak >0.0,
values in assert messages (test-only hunk).

## 6. I3 — Horse extent, evidence-gated (owns `model_horse_wolf_ocelot.rs` + doc hunk `model_cow_chicken.rs:54-57`)

Reproduce before-extents via `w6_arbiter_zero_pose_extents_pinned`.
**Permitted:** offsets/pivots/rotations of cranium/neck/muzzle/mane/
ears/tail. **Forbidden:** sizes, tex_offsets, ids/layers/textures,
body+legs, counts, pose fns. Candidates in order (keep iff target
aspect strictly improves and other moves <2% rel.; record
before/after in comments): (a) tail pivot/rotation ±0.2 rad (extend
min-z); (b) mane/ears offsets ≤+4px y (no neck-joint gap); (c) neck/
cranium/muzzle z ≤+3px. **Honest expectation:** side 1.50 needs depth
≈54–60px vs HIGH body ±14 — unreachable in-gate; front needs h≈44
(h≥39 ⇒ within ±15%). Outcome either: shipped subset → update pin +
header (:84-91) before/after, KD#24 annotated front FIXED/side
OPEN-KD (table uncorroborated: Rust 1.11 ≈ screenshot 1.15); or no
defensible move → zero geometry, measurements recorded, same OPEN-KD.
Silent skip fails. Doc hunk: ×1.35 text → "`head_scale` exists (W6)
but carried 1.0 for all species (no arbiter support); uniform 0.5
only". **Accept:** render green; feet/body/leg pins intact; overlay
counts unchanged.

## 7. I4 — Fluid sim pure (owns NEW `sim/fluids.rs` + `lib.rs` line)

Pure compute (reads via `access` only, returns writes; caller
applies ⇒ snapshot semantics). Sorts (x↑,z↑,y↓) dedups, skips
non-fluids. Water when `tick%5==0`, lava `tick%30==0` (RECALL-MED,
frozen). Per cell (source level0; falling spread-level0), targets
AIR-only (+other-fluid §7.5), writes y∈0..255 only, neighbour order
(+x,−x,+z,−z):
- **Falling-ize:** flowing non-source/non-falling, AIR below, no
  same-family above → self := flowing meta8.
- **Down** (beats sideways): AIR below → below := flowing meta8.
- **Settle:** falling, below blocked → flowing meta=min(feeders)≤7
  (default 0). Feeders: above same-family level (falling→0);
  horizontal same-family spread-level+1.
- **Decay:** flowing non-falling, below blocked → meta=expected
  min(feeder) or AIR if none; dying cell doesn't spread. Sources
  never decay.
- **Sideways:** below blocked, surviving cell: AIR neighbours ←
  flowing meta=spread-level+1 (≤7).
- **Interaction (simplified, KD):** target other-fluid →
  lava-into-water obsidian(49,0); water-into-lava stone(1,0)
  (vanilla still/flowing distinctions deferred).
Priority INTERACT<DOWN<SETTLE/DECAY/FALLINGIZE<SIDE via BTreeMap;
output sorted deduped; one step/period by snapshot. Mesher contract
already matches (meta≥8→1.0; level→1−(m+1)/9) — no mesher edit.
Tests (HashMap world): down→settle→sideways 1..7 stops at 7; decay
on source removal; falling-ize at edge; period gating both fluids;
both interactions + down-interaction; one-step/no-chain; determinism;
y=0 guard; priority case. **Accept:** sim fluids tests + clippy green.

## 8. I5 — Tools (owns `pose_shot.py`, `compare_animals.py`, F2 hunks in `wave-06-animals.md`)

**pose_shot:** `--present-delay` float default **1.6** (help cites
W6-T2: ready precedes first present on contended display), slept
after ready-match (:356) before winid phase; replace BLOCKED-ON-I7
strings (:29,:346); self-test asserts default 1.6 + explicit 0.
**compare:** F1 :88 `horse_brown→horse_black`. Replace
`corner_median_bg` with `scene_backgrounds` = median of ROI top-3 /
bottom-3 rows; foreground = dist>24 from **both** (shared helper for
`silhouette`+`palette_match_frac`; key `bg`→`bgs`); update report
wording. `ASPECT_TABLE`/thresholds unchanged. Self-test: existing
uniform synthetics pass; ADD two-tone sky/ground synthetic asserting
mask≈subject (not ROI) + aspect tolerance. **F2:** hunks
:9,25,127,137,154,203-228,267 → landed states (W6 gate ref; captures
via W6-T2 delay runner; stock fix = W7-I5; verdicts →
`wave-07-pose-report.md`); M-3 = verified. **Accept:** both
`--self-test` PASS.

## 9. I6 — `tests/animals_wave6.rs` (owns NEW file + PreyAttack doc hunk `animal_goals.rs:1299-1331`)

Mirror `animals_wave5.rs` patterns (own fixture worlds; production
schedulers; persistence on). ≥10 bridge-API tests: (1) mooshroom
settle/wander 200t flat; (2) tempt 296 closes; (3) breed→baby
Mooshroom+`parent_id`; (4) bowl320→`Stewed{true}`+`Milked` queued;
(5) shears359×3→`MooshroomSheared{false}`×3 stays Mooshroom;
(6) bucket325→`NotApplicable` adult+baby; (7) confined `WalkBounds`
600t centre-in-rect(+0.25 tol, probe-ahead comment)+moved;
(8) None-bounds control exits ≤600t same seed; (9) ridge 3-block:
wolf no damage ≤200t, health full at 200, post-201 cooldown
suppression; flat control kills ≤50t; (10) determinism twins
seeds42/777 600t identical (zero-draw pin stays W6 unit-level).
Doc hunk: target-loss reset = direct-tick only. **Accept:** file
green, sim clippy clean.

## 10. I7 — Play batch 1 (owns `play.rs`, `voxel.rs`, 1 hunk `mc189-world/lib.rs`; after I1)

**World:** `ChunkStore::loaded_positions()` sorted (+test).
`VoxelWorld`: `fluid_cache/fluid_dirty` fields (init dirty),
`unload_chunk` via `ChunkStorage::remove_chunk`, `fluid_cells()`
rebuild-on-dirty scanning loaded chunks ids 8..=11; dirty marked in
load/unload/set_block/set_block_and_relight (I8 consumes cache).
**Eviction** in `rebuild_stream_queues` (:2609) centre/radius-change
path only, order: (1) radius/desired; (2) evict
`eviction_candidates` (Chebyshev > radius+2, `(x,z)` asc): store
unload + `renderer.remove_chunk` + `prepared`/`pending_reprepare`
retain-out; (3) queue rebuild with `retain_pending_reprepare(…,
&dyn Fn(ChunkPos)->bool is_loaded)` (signature+3 tests updated;
doc :1986-2000 rewritten — bound now comes from eviction). Settled
oracle preserved (desired-only vertices :2710; RD3 settle 49/49).
Edit-loss comment at evict fn (D-e). **Void guard:** in 20 Hz loop
after `step_player`: Respawn→pos=[8.5,surface_y,8.5], vel0,
`HealthState::new(20)`, `cascade-void:` log; Damage→`apply_damage(
4.0, OutOfWorld, default, &mut eat_rng)`, health≤0→Respawn same
tick (Creative: Damage never, Respawn at −32 still — documented).
Animal sweep end of `tick_animals`: y<−32 → `hurt(9999)`+log
(existing Died-prune cleans ids). **Gutter:** `load_atlas` builder
`.with_gutter(BLOCK_GUTTER)`; procedural fallback stays gutterless
(KD residual). **Accept:** game green (evict boundary/shrink, retain
predicate, voidfall table incl. zero-draw pin, loaded_positions).

## 11. I8 — Play batch 2 (owns `play.rs`, `voxel.rs`; after I7+I2+I4)

**Fluid hook:** fields `fluid_tick:u64`, `flow_log`
(`CASCADE_FLOW_LOG=1`), `flow_demo` (`CASCADE_FLOW_DEMO=1`). In
20 Hz loop after `tick_animals`: clone `fluid_cells()`, call
`tick_fluids` with store-block closure, apply via `set_block`
grouped by chunk, one `reprepare_block(pos)` per affected chunk.
Log `cascade-flow: tick=N writes=K chunks=M` when writes>0.
Runs in pose mode; frozen under screens (loop gate). **Demo**
(env-gated, in `new()` after centre sync-load; chunk (0,0) only,
`gy=surface_y(12.5,8.5)`): stone basin floor y=gy−1 x11..14 z6..10,
pillar (14,gy..gy+2,8), source (8,0) at (14,gy+3,8); set+reprepare;
log `cascade-flow-demo: basin placed`. **Translucent:** replace
draw loop (:3660) with opaque pass in vec order, then translucent
pass over `translucent_order` (XZ-centre dist² desc, tie (x,z)↑;
centre=cx*16+8). Animals/hand after chunks unchanged. Helper tests:
order/tie/empty/inside-centre. **Accept:** game green; env-off
identical except pass split + eviction (I7).

## 12. R/T/PERF/D/Safety/Verifier (21 roles)

- **R1** I1+I2: gutter/extrude math, gutter-0 identity, entity pins;
  grep: no MIN_FILTER in `apply_layer_state`; draw_chunk compat; FAR
  note; hand-test vs §1#12 values; mesher pins (6 quads, 0.005).
- **R2** I3+I4: horse diff audit (no size/UV/count changes) + before/
  after; fluid rules vs §7 text, mesher-meta cross-read, determinism.
- **R3** I5+I6: own-window-only, delay placement, two-bg synthetics,
  F1/F2 hunks doc-only; tests use real bridge, ≥10 tests.
- **R4** I7+I8: play confinement, env-off pins, evict order +
  oracle reasoning, zero-draw void, one-reprepare-per-chunk batching,
  demo gating, two-pass order.
- **T1:** gates both profiles; ≥**849**+W7-new zero-lost enumerated;
  golden examples 13+10 recount.
- **T2:** adversarial (missing-assets boot, garbage pose env) + live:
  stock 55-shot first pass (defect count; labelled rerun at delay
  2.5 allowed), in-tree `wave-07-pose-report.md` ×15 verdicts incl.
  KD#20/#24 rows, flow-demo pair+log, water/grass close-ups,
  eviction settled lines at walk targets, showcase-III stew/shear +
  natural-screenshot + carried frames (tempt/wolf-tame/ocelot/
  squid/bat-hang/panic/graze/ridge) each PASS-or-LIMIT. Own windows
  only; never touches competitors.
- **PERF1** bound cert: ≥8 min poll for competitor-free+load<2
  (integrator closes windows first; auditors never signal foreign
  pids). Hit ⇒ RD3 certifying 90 s walk (classifier PASS=CERTIFIED)
  + RD3 idle + RD6 spot-check. Miss ⇒ one labelled diagnostic walk
  INCONCLUSIVE-contended + RD3 oracle. + fluid µs/writes diagnostic,
  sort/evict timings.
- **PERF2:** bare strict attempt-or-BLOCKED-labelled; debug rebuild
  (≤2 jobs offline) + 180 s walk iff clean else labelled skip; G5
  attempt-or-labelled; long-session plateau (settled loaded/prepared
  bounded across walk targets + own-pid RSS ≥10 min). >5% explained.
- **D1:** `wave-07-log.md` + **wave-02 G22 addendum** appended (banner
  superseded note; PASS-WITH-WAIVER `a045cfc` — verify via git log;
  harvest in-tree W2 perf/spec/log + PROGRESS/TODO + KD#11/#12;
  unsupplied = SESSION-ONLY-UNRECOVERABLE; banner text untouched).
- **D2:** TODO W7 section + close fluid bullet, refresh cert/streak
  bullets and stale W6 PENDING rows; KD: #16 Fixed (residuals:
  deepest-mip, procedural gutterless), #17 Fixed-chunk-level
  (residuals XZ/intra-chunk/entity order), #18 Fixed (+edit-loss
  residual), #19 grass/void annotated, #24 horse (I3 outcome+table
  doubt), #27 residual, #28 T2 label; NEW #33+ (fluid simplifications,
  hand near-clip compute) numbering in write order; G45 dispositioned.
- **Safety:** public-tree-history, no-assets diff, trait/Cargo/MSRV
  audit. **Verifier:** independent gates, ≥849+W7 recount, §14
  mapping (attempt-or-labelled cert, in-tree pose report), go/no-go;
  integrator countersigns.

## 13. Sequencing

Batch A (≤6 parallel, disjoint): I1∥I2∥I3∥I4∥I5∥I6. Batch B: I7
(needs I1), R1–R3 meanwhile. Batch C: I8 (needs I7+I2+I4), then R4.
Then T1∥T2, PERF1∥PERF2 (window precondition §12), D2, D1, Safety,
Verifier, integrator.

## 14. Exit gate (integrator signs; no self-certification)

1. `gate.sh` 0 both profiles; clippy clean. 2. **≥849+W7-new, zero
lost**; I6 + fluid scenarios green. 3. Live: stock pose run recorded
+ in-tree pose report ×15 (silent skip fails); flow-demo spread
logged+shot; eviction settled lines bounded; stew/shear +
natural-screenshot attempts labelled. 4. R1–R4 PASS-or-fixed; PERF
attempts on record (CERTIFIED or INCONCLUSIVE/BLOCKED-labelled,
never absent); D1/D2/Safety in-tree; public-tree PASS.

## 15. Risks + Wave 8 sketch

Risks: block canvas 512²→1024² (VRAM/upload ×4, PERF startup watch);
mipped cutout alpha dilution at distance (T2 labels); fluid-cache
rebuild scans ≤169 chunks only when dirty (PERF diagnostic); eviction
edit-loss on oscillation (margin+KD); hand near-clip pre-existing
(recorded, §1#12); horse may land OPEN-KD (gate-acceptable); cert may
again be INCONCLUSIVE (gate-passing if labelled, carried by name).
**Wave 8:** close W7 residuals that gate it (horse table correction
if evidence settles; polygon-offset only if T2 grass demands), then
plan Waves 9–18 openers: registry/model join (slabs/stairs/fences/
plants/torch/doors + collision), real grass-overlay element,
cullface-correct meshing (coupled to I2 back-quad note), sky/sun/
moon/stars + clouds, particles (hearts), hand near-clip retune from
§1#12 measurement, generalized fixed-scene screenshot-diff harness.
