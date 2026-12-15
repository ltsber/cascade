# Wave 7 — Tester T1 report (full matrix)

- **Tester:** T1 (Wave 7), independent sequential execution, read-only on
  code; only this file written. No commit.
- **Repo:** `/home/ltsber/minecraft-1.8.9-rust`, HEAD
  `40120c8` (`docs: wave 5/6 rows + agent count 131`, on W6 `9c753c7`).
  Run against that HEAD plus the uncommitted Wave-7 tree (modified:
  `mc189-game/src/{hand,play,voxel}.rs`,
  `mc189-render/src/{atlas,glow_renderer,lib,mesher,model_cow_chicken,model_horse_wolf_ocelot}.rs`,
  `mc189-sim/src/{animal_goals,lib}.rs`, `mc189-world/src/lib.rs`,
  `docs/PROGRESS.md`, `docs/waves/wave-06-animals.md`,
  `tools/{compare_animals,pose_shot}.py`; untracked:
  `mc189-sim/src/fluids.rs`, `mc189-sim/tests/animals_wave6.rs`,
  `docs/waves/wave-07-{r1,r2,r3,r4,spec}.md`, pre-existing
  `tools/__pycache__/`). This is the tree the integrator is about to commit.
- **Environment for every cargo run:** `CARGO_BUILD_JOBS=2`, `-j 2`,
  `TMPDIR=/home/ltsber/.cache/mc189-tmp`, `--offline`
  (workspace `.cargo/config.toml` also pins `jobs = 2`). Toolchain:
  `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1`.
- **R-files read:** `docs/waves/wave-07-r{1,2,3,4}.md` + spec before
  stage 1. **No `wave-07-t2.md` exists** at write time (checked
  14:23 +05:30) — counts below are sourced from R1–R4 and the Wave-6
  settled baseline (`wave-06-t1.md` §2: 849).
- **Start snapshot (2026-12-15T14:14:18+05:30):** `git status --short`
  as in header; `crates/mc189-game/src/play.rs` mtime
  `2026-12-15 13:53:56.706303336 +0530` (250462 B),
  `crates/mc189-render/src/glow_renderer.rs` mtime
  `2026-12-15 13:37:08.810347296 +0530` (55509 B) — the brief's
  `play.rs`/`glow_renderer.rs` paths are these crate-prefixed paths.
- **End snapshot (2026-12-15T14:23:29+05:30, before writing this file):**
  `git status --short` byte-identical to start (`diff` clean); both
  mtimes/sizes above unchanged — **no concurrent code edits during
  stages 1–8**. The only new tree file after the end snapshot completes
  is this report itself.
- **Logs:** `/tmp/opencode/wave07-t1/` (`01-fmt.log`,
  `02-test-workspace.log`, `03a-golden_hash.log`,
  `03b-golden_capture.log`, `03c1-animals.log`,
  `03c2-animals_wave5.log`, `03c3-animals_wave6.log`, `04-clippy.log`,
  `05-build.log`, `06a-golden_hash.{out,err}`,
  `06b-golden_capture.{out,err}` + `golden-all/`, `07a-launcher.*`,
  `07-game*.*`, `07-gamemode.*`, `08a-py_compile.log`,
  `08b-stream_classify.log`, `08c-pose_shot.log`,
  `08d-compare_animals.log`, `git-status-{start,end}.txt`).

## Stage table

| # | Stage | Command (essence) | Result | Exit | Wall time |
|---|---|---|---|---:|---:|
| 1 | Format check | `cargo fmt --all -- --check` | **PASS** — empty log (0 B), zero diff hunks, no offending files | 0 | 6 s |
| 2 | Workspace tests | `cargo test -j 2 --workspace --offline` | **PASS** — **897 passed, 0 failed**, 6 ignored (§2) | 0 | 199 s |
| 3a | Example tests: `golden_hash` | `cargo test -j 2 --offline -p mc189-worldgen --example golden_hash` | **PASS** — 13 passed, 0 failed | 0 | 33 s |
| 3b | Example tests: `golden_capture` | `cargo test -j 2 --offline -p mc189-worldgen --example golden_capture` | **PASS** — 10 passed, 0 failed | 0 | 14 s |
| 3c1 | Integration: `animals` | `cargo test -j 2 --offline -p mc189-sim --test animals` | **PASS** — 8 passed, 0 failed | 0 | 18 s |
| 3c2 | Integration: `animals_wave5` | `cargo test -j 2 --offline -p mc189-sim --test animals_wave5` | **PASS** — 18 passed, 0 failed | 0 | 25 s |
| 3c3 | Integration: `animals_wave6` | `cargo test -j 2 --offline -p mc189-sim --test animals_wave6` | **PASS** — 11 passed, 0 failed | 0 | 4 s |
| 4 | Clippy | `cargo clippy -j 2 --workspace --offline --all-targets -- -D warnings` | **PASS** — clean, zero `warning`/`error` lines (8-line log: `Checking …` + `Finished`); `model.rs` justified allows only (§4) | 0 | 63 s |
| 5 | Workspace build | `cargo build -j 2 --workspace --offline` | **PASS** (`mc189-game` recompiled, 72 s cargo time) | 0 | 75 s |
| 6a | Golden spot: `golden_hash` | `--seed 3364116392406593341 --radius 0 --csv` (via `cargo run -p mc189-worldgen --example golden_hash`) | **PASS** — stdout `3364116392406593341,0,0,0x0e6321bad54763fd` (+ CSV header), exact match | 0 | 8 s |
| 6b | Golden spot: `golden_capture` all seeds | `--seeds-file …/golden/seeds.txt --radius 1 --out-dir /tmp/opencode/wave07-t1/golden-all`, per-file `cmp` vs committed | **PASS** — 11/11 `*_dim0.golden.txt` byte-identical, none missing/extra | 0 | <5 s |
| 7a | Launcher smoke | `CASCADE_LAUNCHER_SMOKE=1 ./target/debug/cascade-launcher` | **PASS** — `cascade-launcher smoke ok` | 0 | <1 s |
| 7b | Game smokes | `./target/debug/cascade --help` / `-h` / `--version` / `-V` / `--bogus` | **PASS** — help/version exit 0 (usage stdout; `Cascade 0.1.0 (mc189-game skeleton)`), `--bogus` exit 2 | 0/0/0/0/2 | <1 s each |
| 7c | Game `--gamemode bogus` parse path | `./target/debug/cascade --play --gamemode bogus` | **PASS** — exit 2; `error: invalid --gamemode value 'bogus' (expected survival\|creative\|adventure\|spectator)` + usage to stderr | 2 | <1 s |
| 8a | Python compile | `python3 -m py_compile tools/*.py` (8 files; `PYTHONPYCACHEPREFIX=/tmp/opencode/wave07-t1/pycache` — no new `tools/__pycache__` created by T1; the pre-existing untracked dir from the start snapshot is untouched) | **PASS** | 0 | <2 s combined |
| 8b | `stream_classify` self-test | `python3 tools/stream_classify.py --self-test` | **PASS** — `SELF-TEST SUMMARY: 20/20 passed` | 0 | (combined above) |
| 8c | `pose_shot` self-test | `python3 tools/pose_shot.py --self-test` | **PASS** — 40 PASS, 0 FAIL (`self-test: PASS (0 failure(s))`; incl. 6 new present-delay checks) | 0 | (combined above) |
| 8d | `compare_animals` self-test | `python3 tools/compare_animals.py --self-test` | **PASS** — 18 PASS, 0 FAIL (`self-test: PASS (0 failure(s))`; incl. two-bg + F1 black-coat synthetics) | 0 | (combined above) |

**Overall: 8 of 8 stage groups PASS on first execution.** No integrator
fixes are required from T1 scope: fmt is clean, clippy `-D warnings` is
clean workspace-wide including `model.rs`, tests reconcile zero-lost
against the 849 floor (897 = 849 + 48 Wave-7 additions, §2), and
examples, build, goldens, smokes, and Python tools (pose_shot now 40,
compare_animals now 18) all pass.

## 2. Test-count reconciliation — 849 baseline → 897 expected = 897 actual

Wave-6 settled baseline (`wave-06-t1.md` §2): **849** =
others 321 + render 110 + sim 275 (249 lib + 8 `animals` + 18
`animals_wave5`) + game 143.

Expected-from-R-files for Wave 7 (all counts are live full-suite/-crate
runs in the R-files):

- `mc189-render` **115** (R1 §Gates: `cargo test -p mc189-render` →
  "115 passed"; baseline 110 + **5 new**: 3 atlas-gutter
  (`gutter4_extrudes_edges_corners_and_missingno_tile16`,
  `gutter4_two_color_ring_is_edge_replication_and_dims_match_gutter0`,
  `gutter_canvas_grows_512_to_1024_and_gutter0_is_bit_identical`) + 2
  glow (`min_filter_for_source_is_by_texture`,
  `chunk_pass_layers_partition_chunk_layers`) — all five present and
  `ok` in the stage-2 log). R2's horse extent work updated existing
  pins, added no test.
- `mc189-sim` **303** (R2 §Gates: lib 266 = 249 pre-existing + 17
  `fluids`; integration 8 + 18 + 11 = 37; total 303. The brief's
  "275+fluids 17 +animals_wave6 11" resolves exactly to this:
  275 + 17 + 11 = 303). All 17 `fluids::tests::*` names present in the
  stage-2 log; stage 3c recounts 8 / 18 / 11 as separate targets.
- `mc189-game` **157** (R4 §Gates: `cargo test -p mc189-game` →
  "157 passed"; baseline 143 + **14**: 13 I7/I8-new — 9 `play`
  (`eviction_candidates_margin_boundary_and_sort`,
  `eviction_candidates_shrink_and_empty`,
  `retain_pending_reprepare_prunes_unloaded_entries`,
  `translucent_order_back_to_front_ties_and_centre`,
  `voidfall_action_table`, `void_damage_is_absolute_and_draws_no_rng`,
  `fluid_step_applies_writes_and_gates_water_period`,
  `fluid_step_drops_writes_into_unloaded_chunks`,
  `flow_demo_basin_placement`) + 4 `voxel` (`fluid_cells_*` ×3 +
  `unload_chunk_evicts_and_remarks_fluid_dirty`) — plus
  **1** `hand::tests::hand_forward_extent_guard` (R1-B5's missing
  §5.4 test, since landed; present and `ok` in the stage-2 log) = +14.
  The brief's "game 157" is this total, not 143+157).
- `mc189-world` **19** (+1: `tests::loaded_positions_sorted_by_x_then_z`,
  the I7 world hunk's pin — R4 §Gates ran it separately as 1 passed;
  present and `ok` in the stage-2 log). This is the one addition
  outside the brief's render/sim/game shorthand; without it the
  expectation would be 896 and the stage-2 total would show an
  unexplained +1. With it, exact.
- All other crates unchanged from the Wave-6 table.

Expected total: 849 + 5 (render) + 28 (sim) + 14 (game) + 1 (world)
= **897**. Actual stage-2 run: **897 passed, 0 failed** — exact match,
zero lost (net +48 over the 849 floor; every crate ≥ its Wave-6 settled
count, the four changed crates strictly up).

| Crate | Wave-6 settled | Δ expected (source) | Expected | Actual stage-2 run |
|---|---:|---|---:|---:|
| `mc189-core` | 9 | 0 | 9 | 9 |
| `mc189-java-math` | 9 | 0 | 9 | 9 (0 unit + 9 `random_oracle`) |
| `mc189-nbt` | 4 | 0 | 4 | 4 |
| `mc189-world` | 18 | **+1** (→19, R4 `loaded_positions`) | **19** | **19** |
| `mc189-worldgen` | 64 | 0 | 64 | 64 (57 unit + 7 `golden_baselines`; 2 ignored) |
| `mc189-protocol47` | 38 | 0 | 38 | 38 |
| `mc189-assets` | 30 | 0 | 30 | 30 (25 unit + 5 `fixture_install`) |
| `cascade-launcher` | 53 | 0 | 53 | 53 (51 unit + 2 `launcher_logic`; 1 ignored) |
| `mc189-render` | 110 | **+5** (→115; R1 gates) | **115** | **115** |
| `mc189-sim` | 275 | **+28** (→303; R2 gates: +17 fluids lib, +11 `animals_wave6`) | **303** | **303** (266 lib + 8 + 18 + 11) |
| `mc189-game` | 143 | **+14** (→157; R4 gates: +13 I7/I8, +1 hand guard) | **157** | **157** |
| `mc189-gui` | 29 | 0 | 29 | 29 (1 ignored) |
| `mc189-anvil` | 12 | 0 | 12 | 12 (1 ignored) |
| `mc189-registry` | 8 | 0 | 8 | 8 |
| `mc189-testutil` | 20 | 0 | 20 | 20 |
| `mc189-audio` | 27 | 0 | 27 | 27 |
| **Total** | **849** | **+48** | **897** | **897 passed, 0 failed** |

Per-module detail from the stage-2 log (`test … ok` names; R-file
counts in parentheses where R1–R4 state them):

- **Render 115** (R1): atlas 17 (14 + 3 gutter) + glow_renderer 9
  (7 + 2) + mesher 11 + model 30 + model_cow_chicken 8 +
  model_horse_wolf_ocelot 11 + model_pig_sheep 7 +
  model_rabbit_squid_bat 9 + model_mooshroom 5 + lib-`tests` 8.
  Vs Wave-6 buckets: atlas +3, glow_renderer +2 = **+5**.
- **Sim 303** = 266 lib + 8 + 18 + 11 integration (stage 3c recounts
  8, 18, 11 explicitly as separate targets). Lib: animals 33 +
  animal_goals 59 + animal_sounds 9 + animal_pig_sheep 4 +
  animal_cow_chicken 5 + animal_rabbit_squid_bat 4 +
  animal_horse_wolf_ocelot 5 + animal_spawn 12 (= 131 animal-family,
  identical to Wave 6) + collision 8 + entities 14 + gamemode 7 +
  inventory 20 + player 13 + redstone 19 + survival 37 (= 118
  non-animal, identical) + fluids 17 (new module, R2) = **266**.
- **Game 157** (R4): play 62 (53 + 9 new) + hand 16 (15 + 1 guard) +
  voxel 30 (26 + 4 new) + screens_ui 16 + hud 12 + main-`tests` 12 +
  panorama 6 + panorama_gl 3 = **157**.
- Ignored accounting: 6 cargo-reported (launcher 1, anvil 1, gui 1,
  worldgen 2, + 1 `mc189-render` doc-test ignored) — same convention
  and counts as Wave 6. Example tests (`golden_hash` 13 +
  `golden_capture` 10, stage 3) are outside the 897, as before.

**Brief-shorthand resolutions.** (i) "render 115" is the R1 total
(110 + 5), confirmed. (ii) "sim 275+fluids 17 +animals_wave6 11"
= 303, confirmed against R2's explicit 266-lib + 37-integration
split. (iii) "game 157" is the R4 total (143 + 14), confirmed.
(iv) The brief's shorthand omits the +1 `mc189-world`
`loaded_positions` test (R4 extra gate) — included above from the
R-file; the arithmetic closes exactly only with it. No delta remains
unexplained; zero-lost vs 849 holds crate-by-crate.

## 3. Stage 1 note — fmt clean

`cargo fmt --all -- --check` exits 0 with an empty log (0 B): the
Wave-7 tree (atlas gutter, glow pass split, mesher 0.005/back-quad,
fluids sim + play/voxel integration, horse extent moves, hand guard
test) is rustfmt-clean. No offending files to list.

## 4. Stage 4 note — clippy clean

Official run: exit 0, log is 8 lines of `Checking mc189-…` +
`Finished dev` — **zero warning/error lines**. The only two
`#[allow(...)]` in `model.rs` are the pre-existing single-item,
comment-justified ones, verified by grep at the settled tree:
`model.rs:608` `#[allow(clippy::too_many_arguments)]` (frozen spec
signature) and `model.rs:761` (table-row constructor mirroring
`PartBox`) — no new suppressions anywhere in the Wave-7 hunks
(R1/R2/R3/R4 each recorded per-crate clippy clean; this is the
workspace-wide confirmation).

## 5. Stage 5 note — build

`cargo build` exit 0. `target/debug/cascade` rebuilt (14:22 mtime;
`mc189-game` recompiled, 72 s cargo time).
`target/debug/cascade-launcher` kept its Dec 14 15:47 mtime — cargo
fingerprint-fresh (no launcher source newer); its smoke passes
regardless. Example binaries under `target/debug/examples/` (14:15
mtimes) were driven through `cargo test`/`cargo run` in stages 3/6,
which recompiled as needed — their tests and golden outputs pass on
the current tree.

## 6. Stage 6 note — golden path

The committed registry is `crates/mc189-worldgen/tests/golden/` — 11
`*_dim0.golden.txt` files + `seeds.txt` (11 seeds: 3 user, 6
synthetic, 2 edge). Recapture was directed to
`/tmp/opencode/wave07-t1/golden-all` (repo read-only). A naive
`diff -r` shows only `Only in …/tests/golden: seeds.txt` (the capture
tool writes only the 11 golden files, never `seeds.txt`); per-file
`cmp` of all 11: byte-identical, no missing/extra golden files.
`golden_hash` spot value exact (`0x0e6321bad54763fd` for seed
`3364116392406593341` chunk 0,0 — the same row the committed
`fps-test-cr_dim0.golden.txt` is built from; generator/elapsed
diagnostics go to stderr, stdout stays pure CSV). Worldgen output is
unchanged by Wave 7, as required.

## 7. Stage 7 note — smokes

Launcher smoke prints `cascade-launcher smoke ok`, exit 0. Game binary
is `target/debug/cascade`. `--help`/`-h`: usage to stdout, exit 0.
`--version`/`-V`: `Cascade 0.1.0 (mc189-game skeleton)`, exit 0.
`--bogus`: `error: unknown command '--bogus'` + usage to stderr, exit
2. Gamemode: `--gamemode` is parsed only as a `--play` sub-argument —
`--play --gamemode bogus` gives the targeted parse error
`invalid --gamemode value 'bogus' (expected
survival|creative|adventure|spectator)`, exit 2, before any window
launch.

## 8. Stage 8 note — Python tools

`tools/*.py` = 8 files (`bare_wake_check`, `border_click_test`,
`check_public_tree`, `compare_animals`, `extract_assets`,
`fps_harness`, `pose_shot`, `stream_classify`). `py_compile` exit 0
with `PYTHONPYCACHEPREFIX=/tmp/opencode/wave07-t1/pycache` (no new
in-tree `__pycache__` files created by T1; the untracked
`tools/__pycache__/` present at the start snapshot is pre-existing).
`stream_classify --self-test`: `SELF-TEST SUMMARY: 20/20 passed`, exit
0. `pose_shot --self-test`: **40 PASS, 0 FAIL**, exit 0 (34 Wave-6
checks + 6 new present-delay checks per R3-A1). `compare_animals
--self-test`: **18 PASS, 0 FAIL**, exit 0 (12 Wave-6 checks + 6 new:
scene-backgrounds ×4 + F1 horse ×2 per R3-A2) — all three match the
brief's expected counts exactly. No live-shot invocation was made in
this stage (self-tests only, per brief).

## Discrepancies (root-caused; none hidden)

1. **T2 pending/absent.** `docs/waves/wave-07-t2.md` does not exist at
   write time (checked 14:23 +05:30). Per the brief, expected counts
   are sourced from R1–R4 + the Wave-6 settled baseline; T2's
   adversarial/live evidence is outside T1 scope regardless, and its
   absence is not a T1 omission. No docs-only mid-run arrival affected
   any stage (the only new file in the tree during the run is this
   report; no `wave-07-t*.md` existed at the end snapshot).
2. **R1-B5 closed since review.** R1 graded I2 FAIL solely for the
   missing §5.4 `hand_forward_extent_guard` test. That test is now in
   tree (`hand.rs`, counted in game 157) and passes in stage 2 — the
   R1 FAIL is resolved on the settled tree; T1 records it as closed,
   not carried.
3. **R3 B-rabbit noted, not a T1 delta.** R3 recorded rabbit hop-count
   assertions absent from `animals_wave6.rs` (present and passing in
   `animals_wave5.rs`). Stage 3c2 confirms `animals_wave5` 18/18
   including `rabbit_hop_arc_airborne_phases_and_displacement`, and
   the stage-2 log shows it `ok`. Integrator ruling on whether a
   wave6-file hop test is additionally required belongs to the gate,
   not to T1 counts.
4. **R4 live-evidence limits carried, not T1 failures.** R4 found
   live eviction and live void unobserved in surviving logs (unit-
   proven only) and the atlas canvas size unlogged in play. T1's
   smokes/exit-code scope does not exercise live eviction/void either;
   those remain T2/PERF items per R4 §Overall. Nothing in stages 1–8
   contradicts R4's code-level PASS items.
5. **No count deltas vs R-files.** Every crate's live count this wave
   matches its R-file count exactly on the settled tree (render 115,
   sim 303 = 266+8+18+11, game 157, world 19, others 303), and
   `git status` + both watched mtimes (`play.rs` 13:53:56,
   `glow_renderer.rs` 13:37:08) are identical start-to-finish.
   Zero-lost vs the 849 floor holds crate-by-crate.
6. **Pre-existing uncommitted Wave-7 tree.** Stages 1/2/4/5 were run
   against HEAD `40120c8` + the uncommitted Wave-7 changes (§header)
   — i.e. the tree the integrator is about to commit, including the
   post-R1 hand guard test. HEAD alone (pre-Wave-7) would report the
   Wave-6 counts. No commit was made by T1; this report is the only
   file T1 wrote (plus cargo artefacts under `target/` and logs under
   `/tmp/opencode/wave07-t1/`).

## Required integrator actions before the Wave-7 gate can go green

**None from T1 scope.** Every stage passes on the settled tree as
found — fmt clean (zero hunks), 897 workspace tests reconciled
zero-lost against the 849 Wave-6 floor (render 115 = 110 + 5 per R1,
sim 303 = 266 lib incl. 17 fluids + 8 + 18 + 11 integration per R2/R3,
game 157 = 143 + 13 I7/I8 + 1 hand guard per R4/R1, world 19 = 18 + 1
`loaded_positions` per R4, all other crates identical), example tests
13+10, explicit integration forms 8+18+11, clippy `-D warnings` clean
workspace-wide (including the two justified `model.rs` allows),
build, both golden spots (11/11 byte-identical; seed
`3364116392406593341` r0 hash exact), launcher/game/gamemode smokes
with exact exit codes (0/0/0/0/2/2), and the Python tools (8-file
compile, `stream_classify` 20/20, `pose_shot` 40, `compare_animals`
18). The standard gate re-run on the committed tree should confirm
897 / sim 303 / render 115 / game 157 as the settled signature.

Open items that belong to other roles and are **not** closed by this
report: the pending T2 adversarial/live evidence (incl. R4's live
eviction/void observations), any R-file conditions/minor findings
outstanding at gate time (R1-B5 is closed per Discrepancy 2; R2-A2b
comment slip, R3 B-rabbit ruling, R4 minors 2–5 stand as recorded),
and PERF items. The Verifier should re-run `scripts/gate.sh` on the
committed tree as usual.

— Tester T1, Wave 7. Read-only audit; only this file written. No commit.
