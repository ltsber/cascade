# Wave 6 — Tester T1 report (full matrix)

- **Tester:** T1 (Wave 6), independent sequential execution, read-only on
  code; only this file written. No commit.
- **Repo:** `/home/ltsber/minecraft-1.8.9-rust`, HEAD
  `1bdca8048e30cc92c2a9b38e1c8968754be4374c`
  (`docs: wave 6 spec (mooshroom, natural spawning, screenshot arbiter)`).
  Run against that HEAD plus the uncommitted Wave-6 tree (uncommitted
  integrator/implementer changes in `mc189-game/src/play.rs`,
  `mc189-render/src/{atlas,lib,model,model_horse_wolf_ocelot,
  model_rabbit_squid_bat}.rs`, `mc189-sim/src/{animal_cow_chicken,
  animal_goals,animal_sounds,animals,entities,lib}.rs`,
  `mc189-sim/tests/{animals,animals_wave5}.rs`, `docs/PROGRESS.md`;
  untracked new `mc189-render/src/model_mooshroom.rs`,
  `mc189-sim/src/animal_spawn.rs`, `tools/{pose_shot,compare_animals}.py`,
  and the wave-06 docs). This is the tree the integrator is about to commit.
- **Environment for every cargo run:** `CARGO_BUILD_JOBS=2`, `-j 2`,
  `TMPDIR=/home/ltsber/.cache/mc189-tmp`, `--offline`
  (workspace `.cargo/config.toml` also pins `jobs = 2`). Toolchain:
  `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1`.
- **R-files read:** `docs/waves/wave-06-r{1,2,3,4}.md` before stage 1.
  **No `wave-06-t2.md` exists** at write time (checked 11:08 +05:30) —
  counts below are sourced from the R-files, the Wave-5 settled baseline
  (`wave-05-t1.md` post-drift: 803), and the live logs, per brief.
- **Start snapshot (2026-12-15T11:02:22+05:30):** `git status --short` as
  above; latest code mtimes are the new modules/tools
  (`model_mooshroom.rs` 10:19:56, `animal_spawn.rs` 10:32:41,
  `pose_shot.py` 10:27:23, `compare_animals.py` 10:28:19) — all before
  this run. `git status` is byte-identical at write time (11:08) —
  **no code drift during stages 1–8**.
- **Logs:** `/tmp/opencode/wave06-t1/` (`01-fmt.log`,
  `02-test-workspace.log`, `03a-golden_hash.log`, `03b-golden_capture.log`,
  `03c-sim-integration.log`, `04-clippy.log`, `05-build.log`,
  `06a-golden_hash.{out,err}`, `06b-golden_capture.{out,err}` +
  `golden-all/`, `07a-launcher.*`, `07-game*.*`, `07-gamemode.*`,
  `08a-py_compile.log`, `08b-stream_classify.log`,
  `08c-pose_shot.log`, `08d-compare_animals.log`).

## Stage table

| # | Stage | Command (essence) | Result | Exit | Wall time |
|---|---|---|---|---:|---:|
| 1 | Format check | `cargo fmt --all -- --check` | **PASS** — empty log (0 B), zero diff hunks, no offending files | 0 | 9 s |
| 2 | Workspace tests | `cargo test -j 2 --workspace --offline` | **PASS** — **849 passed, 0 failed**, 6 ignored (§2) | 0 | 139 s |
| 3a | Example tests: `golden_hash` | `cargo test -j 2 --offline -p mc189-worldgen --example golden_hash` | **PASS** — 13 passed, 0 failed | 0 | 18 s |
| 3b | Example tests: `golden_capture` | `cargo test -j 2 --offline -p mc189-worldgen --example golden_capture` | **PASS** — 10 passed, 0 failed | 0 | 5 s |
| 3c | Integration forms | `cargo test -j 2 --offline -p mc189-sim --test animals --test animals_wave5` | **PASS** — `animals` **8 passed**, `animals_wave5` **18 passed**, 0 failed (explicit per-target counts; live recount confirms 8+18) | 0 | 1 s |
| 4 | Clippy | `cargo clippy -j 2 --workspace --offline --all-targets -- -D warnings` | **PASS** — clean, zero `warning`/`error` lines (only `Checking …` + `Finished`); incl. the integrator's `model.rs` doc fix | 0 | 40 s |
| 5 | Workspace build | `cargo build -j 2 --workspace --offline` | **PASS** (`mc189-game` recompiled, 51.72 s cargo time) | 0 | 54 s |
| 6a | Golden spot: `golden_hash` | `--seed 3364116392406593341 --radius 0 --csv` (via `cargo run -p mc189-worldgen --example golden_hash`) | **PASS** — stdout `3364116392406593341,0,0,0x0e6321bad54763fd` (+ CSV header), exact match | 0 | <5 s |
| 6b | Golden spot: `golden_capture` all seeds | `--seeds-file …/golden/seeds.txt --radius 1 --out-dir /tmp/opencode/wave06-t1/golden-all`, per-file `cmp` vs committed | **PASS** — 11/11 `*_dim0.golden.txt` byte-identical, none missing/extra | 0 | <5 s |
| 7a | Launcher smoke | `CASCADE_LAUNCHER_SMOKE=1 ./target/debug/cascade-launcher` | **PASS** — `cascade-launcher smoke ok` | 0 | <1 s |
| 7b | Game smokes | `./target/debug/cascade --help` / `-h` / `--version` / `-V` / `--bogus` | **PASS** — help/version exit 0 (usage stdout; `Cascade 0.1.0 (mc189-game skeleton)`), `--bogus` exit 2 | 0/0/0/0/2 | <1 s each |
| 7c | Game `--gamemode bogus` parse path | `./target/debug/cascade --play --gamemode bogus` | **PASS** — exit 2; `error: invalid --gamemode value 'bogus' (expected survival\|creative\|adventure\|spectator)` + usage to stderr | 2 | <1 s |
| 8a | Python compile | `python3 -m py_compile tools/*.py` (8 files; `PYTHONPYCACHEPREFIX` under the cargo TMPDIR cache — no `tools/__pycache__` created) | **PASS** | 0 | <2 s |
| 8b | `stream_classify` self-test | `python3 tools/stream_classify.py --self-test` | **PASS** — `SELF-TEST SUMMARY: 20/20 passed` | 0 | <2 s combined |
| 8c | `pose_shot` self-test | `python3 tools/pose_shot.py --self-test` | **PASS** — 34 PASS, 0 FAIL (`self-test: PASS (0 failure(s))`) | 0 | (combined above) |
| 8d | `compare_animals` self-test | `python3 tools/compare_animals.py --self-test` | **PASS** — 12 PASS, 0 FAIL (`self-test: PASS (0 failure(s))`) | 0 | (combined above) |

**Overall: 8 of 8 stage groups PASS on first execution.** No integrator
fixes are required from T1 scope: fmt is clean (the post-Wave-5-T1 fmt
drift the integrator fixed does not recur), clippy `-D warnings` is clean
workspace-wide including `model.rs`, tests reconcile zero-lost against
the 803 floor (§2), and examples, build, goldens, smokes, and Python
tools (now 8 files incl. the two new Wave-6 tools) all pass.

## 2. Test-count reconciliation — 803 baseline → 849 expected = 849 actual

Wave-5 settled baseline (`wave-05-t1.md` §2, post-drift tree): **803** =
others 321 + render 98 + sim 247 (221 lib + 8 `animals` + 18
`animals_wave5`) + game 137.

Expected-from-R-files for Wave 6 (all counts are live full-suite runs in
the R-files, not filter subsets, except where noted):

- `mc189-render` **110** (R1 §Tests: `cargo test -p mc189-render` →
  "110 passed", lib listed tests; R3 corroborates: `model_mooshroom`
  filter = 5 passed with **105 filtered out**, i.e. total 110
  **including** the 5 mooshroom tests — see the wording note below).
- `mc189-sim` **275** (R2: "275 passed (249 unit + 8 `tests/animals.rs` +
  18 `tests/animals_wave5.rs` + 0 doc)"; R3 recounts identically and
  pins the 12 `animal_spawn` tests **inside** the 249 unit tests,
  237 filtered in the subset run — not 275+12).
- `mc189-game` **143** (R4: `cargo test -p mc189-game` → "143 passed").
- All other crates unchanged from the Wave-5 table (321).

Expected total: 321 + 110 + 275 + 143 = **849**. Actual stage-2 run:
**849 passed, 0 failed** — exact match, zero lost (net +46 over the 803
floor; every crate is ≥ its Wave-5 settled count, the three changed
crates are strictly up).

| Crate | Wave-5 settled | Δ expected (source) | Expected | Actual stage-2 run |
|---|---:|---|---:|---:|
| `mc189-core` | 9 | 0 | 9 | 9 |
| `mc189-java-math` | 9 | 0 | 9 | 9 (0 unit + 9 `random_oracle`) |
| `mc189-nbt` | 4 | 0 | 4 | 4 |
| `mc189-world` | 18 | 0 | 18 | 18 |
| `mc189-worldgen` | 64 | 0 | 64 | 64 (57 unit + 7 `golden_baselines`; 2 ignored) |
| `mc189-protocol47` | 38 | 0 | 38 | 38 |
| `mc189-assets` | 30 | 0 | 30 | 30 (25 unit + 5 `fixture_install`) |
| `cascade-launcher` | 53 | 0 | 53 | 53 (51 unit + 2 `launcher_logic`; 1 ignored) |
| `mc189-render` | 98 | **+12** (→110, R1/R3) | **110** | **110** |
| `mc189-sim` | 247 | **+28** (→275; R2/R3) | **275** | **275** (249 lib + 8 `tests/animals.rs` + 18 `tests/animals_wave5.rs`) |
| `mc189-game` | 137 | **+6** (→143, R4) | **143** | **143** |
| `mc189-gui` | 29 | 0 | 29 | 29 (1 ignored) |
| `mc189-anvil` | 12 | 0 | 12 | 12 (1 ignored) |
| `mc189-registry` | 8 | 0 | 8 | 8 |
| `mc189-testutil` | 20 | 0 | 20 | 20 |
| `mc189-audio` | 27 | 0 | 27 | 27 |
| **Total** | **803** | **+46** | **849** | **849 passed, 0 failed** |

Per-module detail from the stage-2 log (`test … ok` names; R-file counts
in parentheses where R1–R4 state them):

- **Render 110** (R1/R3): atlas 14 + glow_renderer 7 + mesher 11 +
  model 30 + model_cow_chicken 8 + model_horse_wolf_ocelot 11 +
  model_pig_sheep 7 + model_rabbit_squid_bat 9 + model_mooshroom 5
  (new module:
  `cow_geometry_cloned_at_mooshroom_texture`,
  `caps_painted_only_no_mushroom_parts`,
  `mesh_counts_and_zero_pose_bbox`,
  `uv_bounds_all_mooshroom_parts_fit_64x32`,
  `mooshroom_pose_is_cow_pose`) + lib-`tests` 8. Vs Wave-5 buckets
  (atlas 14, glow 7, mesher 11, model 24, cow 8, horse 10, pig 7,
  rabbit 9, lib 8): +6 model, +1 horse_wolf_ocelot, +5 mooshroom (new)
  = **+12**.
- **Sim 275** = 249 lib + 8 + 18 integration (stage 3c recounts 8 and
  18 explicitly as separate targets). Lib: animals 33 + animal_goals 59
  + animal_sounds 9 + animal_pig_sheep 4 + animal_cow_chicken 5 +
  animal_rabbit_squid_bat 4 + animal_horse_wolf_ocelot 5 +
  animal_spawn 12 (new module, R3's folder) (= 131 animal-family) +
  collision 8 + entities 14 + gamemode 7 + inventory 20 + player 13 +
  redstone 19 + survival 37 (= 118 non-animal, identical to Wave 5).
  Vs Wave-5 settled lib 221: animals 25→33 (+8), animal_goals 52→59
  (+7), animal_sounds 8→9 (+1, the mooshroom shear-key test),
  animal_spawn +12 (new) = **+28 lib**, integration files unchanged in
  count (8+18).
- **Game 143** (R4): play 53 + hand 15 + voxel 26 + screens_ui 16 +
  hud 12 + main-`tests` 12 + panorama 6 + panorama_gl 3. Vs Wave-5
  buckets only `play` moves: 47→53 (**+6**), all other buckets
  identical.
- Ignored accounting: 6 cargo-reported (launcher 1, anvil 1, gui 1,
  worldgen 2, + 1 `mc189-render` doc-test ignored) — same convention
  and counts as Wave 5. Example tests (`golden_hash` 13 +
  `golden_capture` 10, stage 3) are outside the 849, as before.

**Wording note on the brief's render shorthand.** The brief's
parenthetical reads "render 110+mooshroom5". Both R1 and R3 state the
render total unambiguously as **110 including** the 5 mooshroom tests
(R3: 5 passed / 105 filtered out of the 110-test lib). T1 tested
against that R-file total: expected 849, actual 849. If "110+5" were
read as additive (115), the expectation would be 854 and there would be
a −5 delta — that reading contradicts both R-files and the live log
(110-test lib binary, exactly the 5 named mooshroom tests inside it),
so T1 reports it as a shorthand ambiguity, not a lost-test delta.
Zero-lost holds under the R-file reading, which is the reading the
brief itself directs ("compute expected from R-files").

## 3. Stage 1 note — fmt clean

`cargo fmt --all -- --check` exits 0 with an empty log (0 B): the
Wave-6 tree (including the new `model_mooshroom.rs` and
`animal_spawn.rs` modules, the modified `tests/animals.rs` /
`tests/animals_wave5.rs`, and the integrator's post-Wave-5-T1 fmt
fixes) is rustfmt-clean. No offending files to list. Contrast Wave-5
T1, whose as-executed tree was also fmt-clean but whose post-drift
`animals_wave5.rs` needed supplementary reruns — no such drift this
wave (see header snapshot).

## 4. Stage 4 note — clippy clean

Official run: exit 0, log contains only `Checking mc189-…` lines and
`Finished` — **zero warning/error lines**, so trivially no new
warnings. This includes `mc189-render` after the integrator's
`model.rs` doc fix (R1 recorded clippy FAIL on 3 pre-existing flagged
lines in `model.rs` at review time; the settled tree is clean under
`-D warnings`). The only two `#[allow(...)]` in `model.rs` are the
pre-existing single-item, comment-justified ones:
`model.rs:608` `#[allow(clippy::too_many_arguments)]` (frozen §4
signature) and `model.rs:761` (table-row constructor mirroring
`PartBox`) — verified by grep; no crate-level suppressions were added
by T1 (read-only).

## 5. Stage 5 note — build

`cargo build` exit 0. `target/debug/cascade` rebuilt (11:07 mtime;
`mc189-game` recompiled). `target/debug/cascade-launcher` kept its
Dec 14 15:47 mtime — cargo fingerprint-fresh (no launcher source
newer); its smoke passes regardless. Example binaries under
`target/debug/examples/` kept older mtimes because stages 3/6 drove
them through `cargo test`/`cargo run`, which recompiled as needed —
their tests and golden outputs pass on the current tree.

## 6. Stage 6 note — golden path

The committed registry is `crates/mc189-worldgen/tests/golden/` — 11
`*_dim0.golden.txt` files + `seeds.txt` (11 seeds: 3 user, 6 synthetic,
2 edge). Recapture was directed to `/tmp/opencode/wave06-t1/golden-all`
(repo read-only). A naive `diff -r` shows only `Only in
…/tests/golden: seeds.txt` (the capture tool writes only the 11 golden
files, never `seeds.txt`); per-file `cmp` of all 11: byte-identical,
no missing/extra golden files. `golden_hash` spot value exact
(`0x0e6321bad54763fd` for seed `3364116392406593341` chunk 0,0 — the
same row the committed `fps-test-cr_dim0.golden.txt` is built from;
generator/elapsed diagnostics go to stderr, stdout stays pure CSV).
Worldgen output is unchanged by Wave 6, as required (F3).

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
`check_public_tree`, `compare_animals` (new), `extract_assets`,
`fps_harness`, `pose_shot` (new), `stream_classify`). `py_compile`
exit 0 with `PYTHONPYCACHEPREFIX=/home/ltsber/.cache/mc189-tmp/pycache-wave06-t1`
(verified: no `tools/__pycache__` created in-tree).
`stream_classify --self-test`: `SELF-TEST SUMMARY: 20/20 passed`, exit
0. `pose_shot --self-test`: **34 PASS, 0 FAIL**, exit 0 (55-shot set,
15 kinds). `compare_animals --self-test`: **12 PASS, 0 FAIL**, exit 0
— all three match the brief's expected counts exactly.

## Discrepancies (root-caused; none hidden)

1. **T2 pending/absent.** `docs/waves/wave-06-t2.md` does not exist at
   write time (checked 11:02 start and 11:08 write). Per the brief,
   expected counts are therefore sourced from R1–R4 + the Wave-5
   settled baseline; T2's adversarial/live evidence is outside T1
   scope regardless, and its absence is not a T1 omission. No docs-only
   mid-run arrival affected any stage (the only new file in the tree
   during the run is this report).
2. **Brief shorthand "render 110+mooshroom5".** Resolved in §2's
   wording note: R1/R3 both give the render total as 110 *including*
   the 5 mooshroom tests (R3's 105-filtered evidence), the live lib
   binary is a 110-test binary containing exactly those 5 tests, and
   849 = 803 + 12 + 28 + 6 exact-matches. No delta to investigate
   beyond the wording.
3. **No count deltas vs R-files.** Unlike Wave 5 (sim 227→229 post-R2
   killer-bunny additions, and the post-stage `animals_wave5.rs`
   drift), every crate's live count this wave matches its R-file
   count exactly on the settled tree (render 110, sim 275 = 249+8+18
   with spawn 12 inside the 249, game 143, others 321), and
   `git status` is identical start-to-finish. Zero-lost vs the 803
   floor holds crate-by-crate.
4. **Pre-existing uncommitted Wave-6 tree.** Stages 1/2/4/5 were run
   against HEAD `1bdca80` + the uncommitted Wave-6 changes (§header)
   — i.e. the tree the integrator is about to commit, including the
   `model.rs` doc fix R1 flagged and the post-Wave-5 fmt fixes. HEAD
   alone (pre-Wave-6) would report the Wave-5 counts. No commit was
   made by T1; this report is the only file T1 wrote (plus cargo
   artefacts under `target/` and logs under `/tmp/opencode/wave06-t1/`).

## Required integrator actions before the Wave-6 gate can go green

**None from T1 scope.** Every stage passes on the settled tree as
found — fmt clean (zero hunks), 849 workspace tests reconciled
zero-lost against the 803 Wave-5 floor (render 110 per R1/R3 incl. the
5 mooshroom tests, sim 275 = 249 lib incl. spawn 12 + 8 + 18
integration per R2/R3, game 143 per R4, all other crates identical),
example tests 13+10, explicit integration forms 8+18, clippy
`-D warnings` clean workspace-wide (including the `model.rs` doc
fix), build, both golden spots (11/11 byte-identical; seed
`3364116392406593341` r0 hash exact), launcher/game/gamemode smokes
with exact exit codes (0/0/0/0/2/2), and the Python tools (8-file
compile, `stream_classify` 20/20, `pose_shot` 34, `compare_animals`
12). The standard gate re-run on the committed tree should confirm
849 / sim 275 as the settled signature.

Open items that belong to other roles and are **not** closed by this
report: the pending T2 adversarial/live evidence, any R-file
conditions/minor findings outstanding at gate time, and PERF items.
The Verifier should re-run `scripts/gate.sh` on the committed tree as
usual.

— Tester T1, Wave 6. Read-only audit; only this file written. No commit.
