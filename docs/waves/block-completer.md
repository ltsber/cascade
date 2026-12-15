# Block completer-verifier — INTERIM CHECKPOINT (STOP directive)

- **Status: INTERIM** — written under user STOP directive (save progress, stop).
  Verification work below is complete (B1–B8 all executed); only this
  checkpoint write remains. No further cargo was run after B8 supplementary.
- **Repo:** `/home/ltsber/minecraft-1.8.9-rust`, HEAD `40120c8` + uncommitted
  Wave-7/block tree. No commit by verifier. **No code edits by verifier —
  zero trivial fixes made** (only this file written). Logs:
  `/tmp/opencode/block-completer/` (B1…B8-supplementary). Env for all cargo:
  `TMPDIR=/home/ltsber/.cache/mc189-tmp CARGO_BUILD_JOBS=2`, `-j 2`, `--offline`.
- **Concurrent edits (timestamps, +05:30):** other agents were active
  throughout. `crates/mc189-game/src/play.rs`: 15:22:33 (285694 B) →
  15:39:14 (290993) → 16:10:04 (290974) → 16:39:04 (291244).
  `crates/mc189-render/src/glow_renderer.rs`: 13:37:08 (55509) → 15:38:22
  (56752), stable after. Beyond the brief's two files, a worldgen agent was
  also editing `crates/mc189-worldgen/src/biome.rs` (unmodified at 15:27
  start → 16:07:50, 16:09:29, 16:26:54, 16:36:36, 16:40:24…) and
  `noise.rs` (15:53:57). Glow/play files were never edited by verifier.

## Per-item verdicts (exact counts)

| Item | Verdict | Exact result |
|---|---|---|
| B1 registry `blocks.rs` | **VERIFIED-PASS** | `cargo test -p mc189-registry`: **16 passed, 0 failed** (8 pre-existing + 8 new `property_tests`). Spot pins present in-file: stone 1500 milli/drop cobble item 4 (`spot_hardness_and_blast_pins` blocks.rs:4292, `iconic_drop_rules`:4350), grass 600→dirt, obsidian 50000/1200000 harvest lvl 3 (:4332), bedrock −1000 unbreakable, diamond ore drop item 264, `coverage_198_indexed_by_block_id`:4273 (0..=197 == BLOCKS len, parallel-table assert), barrier `BLOCKS[166].name=="barrier"`:4453. |
| B2 `block_models.rs` | **VERIFIED-PASS** | `cargo test -p mc189-render block_models`: **15 passed, 0 failed**, 122 filtered ⇒ render unit total **137** at run time. Reconciles: 115 (Wave-7 T1) + 15 block_models + 7 mesher `model_*` (B3, already in tree) = 137. Real-tree smoke present: `real_tree_smoke_counts_and_spots` block_models.rs:2526 (soft-skips only if no assets; ran ~73 s suite and passed here). |
| B3 mesher `mesh_chunk_with_models` | **VERIFIED-PASS** (parity indirect — see note) | `cargo test -p mc189-render mesher`: **21 passed, 0 failed**, 116 filtered (21 = 18 `mesher::tests::*` + 2 block_models tests named `*mesher*` + 1 glow test named `*mesher*`; 21+116=137 ✓). Present+passing: slab `model_slab_half_height_and_side_culling`, stairs, fence, torch, grass-face/cullface `model_grass_faces_textures_and_cullface`, `model_fallbacks_preserved`, `model_real_tree_smoke`. Entry point mesher.rs:1982; `mesh_chunk` delegates `None` at :1972. **Note:** no dedicated byte-equality "None == old cube" assert exists; parity evidence is structural (delegation :1972 + pre-B3 cube tests passing through `mesh_chunk` + `model_fallbacks_preserved` None/empty-set cases). Glow TODO not held against B3 per brief. |
| B4 `breaking.rs` | **VERIFIED-PASS** | `cargo test -p mc189-sim breaking`: **25 passed, 0 failed** (271 filtered ⇒ sim lib 296 ✓). Pins: `hand_on_stone_150_ticks_no_drop` breaking.rs:1126, `wooden_pickaxe_on_stone_23_ticks_drops_cobble`:1154, `creative_instant_first_tick_no_drops_no_tool_damage`:1301 (+ bedrock creative-instant :1274). |
| B5 `particles.rs` (mc189-game) | **VERIFIED-PASS** (after 1 suspect rerun) | 1st attempt: compile FAILED in `mc189-worldgen/src/biome.rs:1597` E0308 — **CONCURRENT-EDIT-SUSPECT** (biome mtime 16:07:50 during 16:05–16:08 run; other agent fixed it 16:09:29 by adding `b.layers`). Rerun after pause: `cargo test -p mc189-game particles`: **12 passed, 0 failed**, 162 filtered (game unit total 174 ✓). Play call sites exist: `#[path="particles.rs"] mod particles` play.rs:13, update :4005, `spawn_burst` insta-break :4534 + timed-complete :4702, crack overlay build/draw :4849–4855, particle mesh draw :4858–4863. |
| B6 pick/give (`play.rs`) | **VERIFIED-PASS** | `cargo test -p mc189-game pick`: **4 passed, 0 failed** (2 new `pick_block_*` — creative replace :5830, survival/adventure/spectator refusal :5873 — plus 2 pre-existing `pick_animal_*`). Supplementary (env-parse test name doesn't match `pick` filter): `give_block` filter **1 passed** (`give_block_parse_table_and_apply`:5918; `parse_give_block` play.rs:489, env `CASCADE_GIVE_BLOCK` applied :3113–3123). No mid-edit compile break on B6 snapshots. |
| B7 sim changes | **VERIFIED-PASS** (own suite; cross-module regression flagged in B8) | `cargo test -p mc189-sim`: **333 passed, 0 failed** = 296 lib (266 Wave-7 + 25 breaking + 4 animals + 1 spawn-density) + 8 + 18 + 11 integration. Pins present+passing: spawn-cap floor `effective_cap` animal_spawn.rs:485 + `small_radius_density_rd2_rd3_rd6`:1446 (cap test updated :1211), graze pending-changes `sheep_graze_converts_grass_to_dirt_via_pending_changes` animals.rs:2764 (+ stone control :2812), egg lifecycle `chicken_egg_dropped_item_lifecycle`:2835, void despawn `animal_over_void_despawns_within_n_ticks`:2885 (guard animals.rs:1556). |
| B8 full workspace | **FAIL** | Prescribed `cargo test --workspace --offline -j 2` run twice (1st aborted by server restart mid-compile ~16:27; 2nd post-restart + prescribed rerun after pause 16:36–16:39). Both completed runs identical: **mc189-game 172 passed, 2 failed** (below), cargo fail-fast stopped before later crates. Supplementary `--no-fail-fast` for unreached crates only (gui/java-math/nbt/protocol47/testutil/world/worldgen): all pass except worldgen goldens (below). Assembled tally in §B8. |

## B8 failures (root-caused, deterministic in both runs)

1. `play::tests::showcase_spawn_installs_schedulers_persistence_and_wanders`
   — panic play.rs:6365 `unwrap()` on None. Root cause: **B7 void guard**
   (sim animals.rs:1556 removes airborne y<0 even when persistent). A
   showcase animal wandering off the 16×16 test platform (offsets ±5 from
   centre, e.g. cow z=13.5, platform edge z=16) falls and is removed within
   200 ticks ⇒ `animals.get(id)` is None. `ANIMAL_SPAWNS` verified identical
   at HEAD — not a concurrent play edit. This test passed at Wave-7 T1
   (pre-B7). Real B7 cross-module regression.
2. `voxel::tests::load_chunk_generates_once_and_is_idempotent` — panic
   voxel.rs:812 `left: 11, right: 0` (sky_light at heightmap cell).
   Root cause: **concurrent worldgen edits** (biome.rs/noise.rs, post-T1;
   worldgen was unmodified in Wave-7 T1 tree). Test premise (seed-42 column
   = 18-deep water ⇒ sky saturates to 0) no longer holds under changed
   terrain (~2-deep water ⇒ 11). voxel.rs itself untouched since 13:53.
3. Supplementary worldgen `golden_baselines`: **2 passed, 5 failed** — all
   5 seed candidate-baseline mismatches (e.g. seed 3364116392406593341
   computed `0xef51a258a647d7c4` vs pinned `0x0e6321bad54763fd`), same
   concurrent worldgen cause. Worldgen unit tests themselves: 71 passed,
   2 ignored.

## B8 assembled tally vs Wave-7 T1 baseline 897

Prescribed workspace run (before fail-fast stop): launcher 53p/1i,
anvil 12p/1i, assets 30p, audio 27p, core 9p, game 172p/**2f** ⇒ subtotal
**303 passed, 2 failed, 2 ignored**.
Supplementary (unreached crates): gui 29p/1i, java-math 9p, nbt 4p,
protocol47 38p, testutil 20p, world 19p, worldgen 73p/**5f**/2i ⇒
**192 passed, 5 failed, 3 ignored**.
Standalone earlier today (same tree, not re-run): registry 16p (B1),
render 137p unit (B2/B3 filtered arithmetic), sim 333p (B7).

**Assembled total: 981 passed, 7 failed, 5 ignored (993 tests run,
excl. doc-tests)** vs Wave-7 baseline **897 passed, 0 failed, 6 ignored**:
+84 passed (block items +77 expected: registry +8, render +22, sim +30,
game +17; worldgen net +9 passed from +16 new unit tests minus 5 golden
failures; game −2 from the 2 failures above ⇒ arithmetic closes exactly),
+7 failed. All B1–B7 files/tests are present in tree — **no missing-file
INCOMPLETE items** (sole absence: dedicated byte-parity assert for B3,
noted above).

## Remaining items

- None of B1–B7 remain unverified. B8 is complete as **FAIL** with the
  assembled tally above (prescribed command itself truncates at mc189-game
  on failure; tally completion used the labelled supplementary run).
- Open for integrator (not verifier edits): (a) B7 void-guard vs showcase
  test — exempt persistent showcase animals, bound the test platform, or
  accept new behaviour and update the test; (b) voxel seed-42 premise +
  5 worldgen golden baselines — reconcile with the concurrent worldgen
  agent's terrain changes (biome.rs still being edited at stop, 16:40:24).
- Logs: `/tmp/opencode/block-completer/B{1,2,3,4,5,5-particles-rerun,6-pick,6-give_block-suppl,7-sim-full,8-workspace-rerun,8-workspace-rerun2,8-supplementary}.log`.

— Completer-verifier (interim checkpoint per STOP directive). No commit.
