# Wave 4 — Tester T1 report (full matrix)

- **Tester:** T1 (Wave 4), independent sequential execution, read-only on
  code; only this file written. No commit.
- **Repo:** `/home/ltsber/minecraft-1.8.9-rust`, HEAD
  `d7a8f491a516e1306b44e0e596e04046f8a2feb3`
  (`feat(wave3-fix+wave4): swim/eat/hand/HUD/settings, animal framework+models`).
- **Environment for every cargo run:** `CARGO_BUILD_JOBS=2`, `-j 2`,
  `TMPDIR=/home/ltsber/.cache/mc189-tmp`, `--offline`.
  Toolchain seen by clippy: `rustc 1.99.1 (58cf8f9c3 2026-10-13)`.
- **R-files read first:** `docs/waves/wave-04-r{1,2,3,4}.md` (counts sourced
  in §2 below); Wave-3 baseline from `docs/waves/wave-03-t1.md` (494).
- **Start snapshot (2026-12-15T07:02:39+05:30):** `git status --short` =
  5 modified (`KNOWN_DIFFERENCES.md`, `TODO.md`,
  `crates/mc189-game/src/play.rs`, `crates/mc189-render/src/glow_renderer.rs`,
  `crates/mc189-render/src/lib.rs` — the uncommitted FIXBIND renderer-binding
  + play wiring) + 5 untracked (`docs/waves/wave-04-{log,r1,r2,r3,r4}.md`).
  `play.rs` 06:51:34 / 147,068 B, `glow_renderer.rs` 06:49:22 / 50,531 B,
  `lib.rs` 06:46:27 / 31,616 B — identical at end of run (no drift in those
  files; the one drift event is §Discrepancies #4).
- **Logs:** `/tmp/opencode/wave04-t1/` (`01-fmt.log`, `02-test-workspace.log`,
  `03a/03b-*.log`, `04-clippy.log`, `04b/04c/04d-*.log`, `05-build.log`,
  `06a/06b-*`, `07-*`, `08a/08b-*`, plus post-drift reruns `01b`, `02b`, `02c`).

## Stage table

| # | Stage | Command (essence) | Result | Exit | Wall time |
|---|---|---|---|---:|---:|
| 1 | Format check | `cargo fmt --all -- --check` | **FAIL** — 17 diff hunks in 4 files (see §3) | 1 | 3 s |
| 2 | Workspace tests | `cargo test -j 2 --workspace --offline` | **PASS** — 685 passed, 0 failed at stage-2 snapshot; 693 on post-drift rerun (§2, §Discrepancies #4) | 0 | 83 s (post-drift rerun 57 s) |
| 3a | Example tests: `golden_hash` | `cargo test -j 2 --offline -p mc189-worldgen --example golden_hash` | **PASS** — 13 passed, 0 failed | 0 | 5 s combined (3a+3b) |
| 3b | Example tests: `golden_capture` | `cargo test -j 2 --offline -p mc189-worldgen --example golden_capture` | **PASS** — 10 passed, 0 failed | 0 | (combined above) |
| 4 | Clippy | `cargo clippy -j 2 --workspace --offline --all-targets -- -D warnings` | **FAIL** — 2 errors, both in `mc189-anvil/examples/seed_compare.rs` (§4); all other targets clean on supplementary runs | 101 | 40 s |
| 5 | Workspace build | `cargo build -j 2 --workspace --offline` | **PASS** | 0 | 41 s (cargo 33.72 s) |
| 6a | Golden spot: `golden_hash` | seed `3364116392406593341`, `--radius 0 --csv` | **PASS** — `3364116392406593341,0,0,0x0e6321bad54763fd`, exact match | 0 | 32 s |
| 6b | Golden spot: `golden_capture` all seeds | `--seeds-file …/golden/seeds.txt --radius 1 --out-dir /tmp/opencode/wave04-t1/golden-all`, per-file diff + sha256 vs committed | **PASS** — 11/11 `*_dim0.golden.txt` byte-identical, none missing/extra | 0 | 7 s |
| 7a | Launcher smoke | `CASCADE_LAUNCHER_SMOKE=1 ./target/debug/cascade-launcher` | **PASS** — `cascade-launcher smoke ok` | 0 | <1 s |
| 7b | Game smokes | `./target/debug/cascade --help` / `-h` / `--version` / `-V` / `--bogus` | **PASS** — help/version exit 0 (usage stdout; `Cascade 0.1.0 (mc189-game skeleton)`), `--bogus` exit 2 | 0/0/0/0/2 | <1 s each |
| 7c | Game `--gamemode bogus` parse path (SETTINGS-WIRE arg) | `./target/debug/cascade --play --gamemode bogus` (canonical form); literal `./target/debug/cascade --gamemode bogus` also run | **PASS** — both exit 2; canonical form errors `invalid --gamemode value 'bogus' (expected survival|creative|adventure|spectator)` + usage to stderr; literal form errors `unknown command '--gamemode'` (it is a `--play` sub-arg, `main.rs:63,360-368`) | 2 / 2 | <1 s each |
| 8a | Python compile | `python3 -m py_compile tools/*.py` (6 files; `PYTHONPYCACHEPREFIX` redirected under the cargo TMPDIR cache so the repo stays read-only — no `tools/__pycache__` created) | **PASS** | 0 | 4 s combined (8a+8b) |
| 8b | `stream_classify` self-test | `python3 tools/stream_classify.py --self-test` | **PASS** — `SELF-TEST SUMMARY: 20/20 passed` | 0 | (combined above) |

**Overall: 6 of 8 stage groups PASS. Stages 1 (fmt) and 4 (clippy) FAIL.**
Both failures are root-caused below to committed-HEAD files in the combined
Wave-3-fix+Wave-4 commit `d7a8f49` — neither is in the uncommitted FIXBIND
files, and neither was fixed by T1 (read-only brief). Tests, examples,
build, goldens, smokes, and Python tools all pass; zero tests lost (§2).

## 2. Test-count reconciliation — 494 baseline → 685 expected/run, 693 end-tree

Wave-3 baseline: 494 (`wave-03-t1.md` §2). Expected-from-R-files:

- `mc189-render` **64** pre-FIXBIND (R1 §Tests live run; R3 commands table)
  **+ 4 FIXBIND** = **68**. The +4, verified against the uncommitted diff
  (`git diff HEAD` on `glow_renderer.rs`/`lib.rs`/`play.rs` adds exactly
  these test fns and removes none):
  `glow_renderer::tests::texture0_source_entity_only_when_set`,
  `texture0_source_chunk_layers_always_block`,
  `texture0_source_block_after_entity_sequence` (3, cf. R4 §Tests), and
  `tests::renderer_set_entity_atlas_default_is_noop` (lib, 1).
- `mc189-sim` **169** (R2 commands evidence; R3 full-suite run).
- `mc189-game` **127** (R4 §Tests full run).
- All other crates unchanged from the Wave-3 table (321 excl. the three
  above; arithmetic: 494 − 31 render − 96 sim − 46 game = 321).

Expected stage-2 total: 321 + 68 + 169 + 127 = **685**. Actual stage-2 run:
**685 passed, 0 failed** — exact match, zero lost. End-tree total after the
mid-run concurrent landing (§Discrepancies #4): **693** (sim +8).

| Crate | Wave-3 run | Δ expected (source) | Expected | Actual stage-2 run | Actual end-tree (post-drift rerun) |
|---|---:|---|---:|---:|---:|
| `mc189-core` | 9 | 0 | 9 | 9 | 9 |
| `mc189-java-math` | 9 | 0 | 9 | 9 (0 unit + 9 `random_oracle`) | 9 |
| `mc189-nbt` | 4 | 0 | 4 | 4 | 4 |
| `mc189-world` | 18 | 0 | 18 | 18 | 18 |
| `mc189-worldgen` | 64 | 0 | 64 | 64 (57 unit + 7 `golden_baselines`; 2 ignored) | 64 |
| `mc189-protocol47` | 38 | 0 | 38 | 38 | 38 |
| `mc189-assets` | 30 | 0 | 30 | 30 (25 unit + 5 `fixture_install`) | 30 |
| `cascade-launcher` | 53 | 0 | 53 | 53 (51 unit + 2 `launcher_logic`; 1 ignored) | 53 |
| `mc189-render` | 31 | +33 Wave-4 (→64, R1/R3) +4 FIXBIND | **68** | **68** | 68 |
| `mc189-sim` | 96 | +73 (→169, R2/R3) | **169** | **169** | **177** (169 unit + 8 `tests/animals.rs`, landed 07:06) |
| `mc189-game` | 46 | +81 (→127, R4) | **127** | **127** | 127 |
| `mc189-gui` | 29 | 0 | 29 | 29 (1 ignored) | 29 |
| `mc189-anvil` | 12 | 0 | 12 | 12 (1 ignored) | 12 |
| `mc189-registry` | 8 | 0 | 8 | 8 | 8 |
| `mc189-testutil` | 20 | 0 | 20 | 20 | 20 |
| `mc189-audio` | 27 | 0 | 27 | 27 | 27 |
| **Total** | **494** | **+191** | **685** | **685 passed, 0 failed** | **693 passed, 0 failed** |

Per-module detail from the stage-2 log (`test … ok` names):

- Render 68 = atlas 13 + model 15 + model_pig_sheep 6 + model_cow_chicken 8
  + mesher 11 + lib-`tests` 8 + glow_renderer 7. Removing the 4 FIXBIND
  tests gives the R1/R3 pre-bind 64 exactly (atlas 13, pig 6, cow 8, lib 7,
  glow 4, and model+mesher 26). R1's prose breakdown said
  “16 model + 10 mesher”; the log shows 15+11 — a one-test bucket swap in
  the prose, sum unchanged, and the FIXBIND diff touches neither module
  and removes no test fn. No test lost (§Discrepancies #3).
- Sim 169 = animals 14 + animal_goals 25 + animal_pig_sheep 3 +
  animal_cow_chicken 5 + animal_sounds 4 (= 51 animal-family, R2/R3
  counts intact) + collision 8 + entities 14 + gamemode 7 + inventory 20 +
  player 13 + redstone 19 + survival 37. The non-animal remainder is
  118 vs Wave-3's sim 96 (+22 net in the same combined commit; R2/R3
  source the 169 total directly from live runs).
- Game 127 = play 37 + voxel 26 + hand 15 + screens_ui 16 + hud 12 +
  main-`tests` 12 + panorama 6 + panorama_gl 3. Vs Wave-3 buckets
  (play 15, main 11, voxel 11, panorama 6, panorama_gl 3): +22/+1/+15
  and new hand/hud/screens buckets 15/12/16 = +81 total.
- Ignored accounting (both runs): 5 non-doc ignored (launcher 1, anvil 1,
  gui 1, worldgen 2) + 1 `mc189-render` doc-test ignored (`mesher.rs:6`) =
  6 cargo-reported, same convention as Wave 3. Example tests
  (`golden_hash` 13 + `golden_capture` 10, stage 3) are outside the
  685/693, as before.

## 3. Stage 1 failure detail — fmt (exit 1)

17 hunks in 4 files (`01-fmt.log`; identical list on the post-drift rerun
`01b-fmt-postdrift.log`, so the concurrently landed `tests/animals.rs` is
fmt-clean and adds no hunks):

| File | Hunks at lines |
|---|---|
| `crates/mc189-anvil/examples/seed_compare.rs` | 107, 224, 261, 270, 294, 509 (6) |
| `crates/mc189-sim/src/survival.rs` | 621, 633, 678, 814, 967, 1703, 1914, 1936, 2001 (9) |
| `crates/mc189-sim/src/inventory.rs` | 1666 (1) |
| `crates/mc189-sim/src/lib.rs` | 11 (1 — `pub mod animal_pig_sheep;` ordering) |

All four files are clean in `git status` (committed at HEAD `d7a8f49`);
`seed_compare.rs` does not exist at the Wave-3 baseline `b6d67c2`
(524 insertions in `d7a8f49`). None of the FIXBIND working-tree files
(`play.rs`, `glow_renderer.rs`, render `lib.rs`) appears in the diff —
FIXBIND itself is fmt-clean. Root cause: the combined commit landed
unformatted code; `cargo fmt` was apparently not run/gated on it. T1 fixed
nothing (read-only).

## 4. Stage 4 failure detail — clippy (exit 101), and “no NEW warnings” check

Official run (`04-clippy.log`): exit 101 with exactly 2 errors, both in the
example target `mc189-anvil` (`seed_compare`):

1. `clippy::incompatible_msrv` at `seed_compare.rs:443` —
   `peak.is_none_or(...)` is stable since 1.82.0, workspace MSRV is 1.74.0
   (`Cargo.toml` `rust-version`), `-D warnings` promotes it to an error.
2. `clippy::unnecessary_sort_by` at `seed_compare.rs:511` —
   `peaks.sort_by(|a, b| b.0.cmp(&a.0))`, suggests
   `sort_by_key(|a| Reverse(a.0))`.

Root cause / newness: `seed_compare.rs` is new in `d7a8f49` (absent at
`b6d67c2`, unmodified in the working tree) — so this workspace-clippy
failure is **new since the Wave-3 baseline** (Wave-3 T1 clippy passed),
but it is **not** from the uncommitted FIXBIND changes. The R1/R3/R4
scoped clippy runs (`-p mc189-render/-p mc189-sim/-p mc189-game`) could not
see it; only a workspace `--all-targets` run does.

“No other/new warnings” verification (supplementary, after the official
run):

- `cargo clippy -j 2 --workspace --exclude mc189-anvil --offline
  --all-targets -- -D warnings` (`04b`): **exit 0, clean**.
- `cargo clippy -j 2 -p mc189-anvil --offline --lib --tests -- -D warnings`
  (`04c`): **exit 0** — anvil lib/tests clean; only its example fails.
- `cargo clippy -j 2 -p mc189-sim --offline --all-targets -- -D warnings`
  post-drift (`04d`, includes the landed `tests/animals.rs`): **exit 0**.

So the sole workspace-clippy blocker is the `seed_compare` example target.
FIXBIND introduces no new warnings, and the `model.rs` allows are exactly
the four scoped, justified `#[allow(clippy::too_many_arguments)]` from
R3 §C3, unchanged: `model.rs:484` (`build_part_mesh`, frozen §4 signature),
`model.rs:620` and `model_pig_sheep.rs:48` and `model_cow_chicken.rs:69`
(private `pb` table-row constructors). No allows were added in
`glow_renderer.rs` or render `lib.rs`.

## 5. Stage 5 note — build

`cargo build` exit 0. Debug `cascade` rebuilt (FIXBIND `play.rs` mtime
06:51 is newer than the prior binary; binary mtime at smoke time
07:07). `target/debug/cascade-launcher` kept its Dec 14 15:47 mtime —
cargo fingerprint-fresh (no launcher source newer); its Phase-7 smoke
passes regardless.

## 6. Stage 6 note — golden path

The brief's `tests/golden/` is crate-relative shorthand: the committed
registry is `crates/mc189-worldgen/tests/golden/` — 11
`*_dim0.golden.txt` files + `seeds.txt` (11 seeds: 3 user, 6 synthetic,
2 edge). Recapture was directed to `/tmp/opencode/wave04-t1/golden-all`
(repo read-only). A naive `diff -r` shows only `Only in …/tests/golden:
seeds.txt` (the capture tool writes only the 11 golden files, never
`seeds.txt`); per-file `diff -q` and sha256 comparison of all 11 files:
identical, no missing/extra golden files. `golden_hash` spot value exact
(`0x0e6321bad54763fd`).

## 7. Stage 7 note — smokes

Launcher smoke prints `cascade-launcher smoke ok`, exit 0. Game binary is
`target/debug/cascade`. `--help`/`-h`: usage to stdout, exit 0.
`--version`/`-V`: `Cascade 0.1.0 (mc189-game skeleton)`, exit 0.
`--bogus`: `error: unknown command '--bogus'` + usage to stderr, exit 2.
Gamemode (SETTINGS-WIRE): `--gamemode` is parsed only as a `--play`
sub-argument (`main.rs:63`, `parse_play_args`/`parse_gamemode_arg`
`main.rs:319-373`) — `--play --gamemode bogus` gives the targeted parse
error `invalid --gamemode value 'bogus' (expected
survival|creative|adventure|spectator)`, exit 2, before any window launch.
The literal `--gamemode bogus` (no `--play`) also exits 2 but via the
unknown-command path; both are recorded in the stage table so the parse
path is evidenced, not just the exit code.

## 8. Stage 8 note — Python tools

`tools/*.py` = 6 files (`bare_wake_check`, `border_click_test`,
`check_public_tree`, `extract_assets`, `fps_harness`, `stream_classify`).
`py_compile` exit 0 with `PYTHONPYCACHEPREFIX` under
`/home/ltsber/.cache/mc189-tmp/pycache-wave04-t1` (verified: no
`tools/__pycache__` created in-tree). `stream_classify --self-test`:
`SELF-TEST SUMMARY: 20/20 passed`, exit 0.

## Discrepancies (root-caused; none hidden)

1. **Stage 1 fmt FAIL.** Four HEAD-committed files unformatted (§3);
   FIXBIND files clean. Fix is integrator-side (`cargo fmt`), out of T1
   read-only scope.
2. **Stage 4 clippy FAIL, expectation was clean.** Two errors in the
   `seed_compare` example, new in `d7a8f49` (§4). Everything else —
   including all FIXBIND code and the post-drift sim integration tests —
   is `-D warnings`-clean on supplementary runs, so there are no other
   new warnings. `cargo fmt` alone will not fix this stage: the
   `is_none_or` MSRV error and the `sort_by` lint need code edits in
   `seed_compare.rs` (or a scoped, justified allow — not recommended for
   the MSRV item, which is a real 1.74-compatibility break).
3. **R1 render bucket prose off by one (model 16/mesher 10 vs actual
   15/11).** Sum 64 identical before and after; FIXBIND diff removes no
   test function in any module. Zero-lost holds; noted so the integrator
   does not chase a phantom lost model test.
4. **Concurrent tree drift during the run.** `crates/mc189-sim/tests/
   animals.rs` (18,339 B, 8 `#[test]`s) was created at 07:06:17, between
   the stage-2 workspace run (07:03-ish, sim = 169 unit only) and stages
   5–7 (a `Blocking waiting for file lock on build directory` line at the
   head of the stage-4 log is consistent with that other agent's cargo
   runs). Mtime and `git status` were stable from 07:06:17 through the
   end (07:11+). Handling: stage-2 headline stays the run as executed
   (685); supplementary post-drift reruns are labelled as such —
   `cargo test -p mc189-sim` = 169+8 passed (`02b`), full workspace rerun
   = 693 passed, 0 failed (`02c`), fmt rerun unchanged at 17 hunks
   (`01b`), sim clippy clean (`04d`). Zero-lost holds in both snapshots;
   the +8 is purely additive. This also closes R2's B13 “Batch-C file
   missing” condition at the test-count level (scenario adequacy remains
   T2/R2's call, not T1's).
5. **Pre-existing uncommitted FIXBIND tree.** Stages 1/2/4/5 were run
   against `d7a8f49` + uncommitted `play.rs`/`glow_renderer.rs`/render
   `lib.rs` (plus doc edits to `KNOWN_DIFFERENCES.md`/`TODO.md`). HEAD
   alone (pre-FIXBIND) would report render 64 and animals undrawn per
   R1/R4; the counts above are for the tree as found, which is the tree
   the integrator is about to commit. No commit was made by T1.
6. **`--gamemode bogus` form.** See §7: exit 2 either way, but only the
   `--play --gamemode bogus` form exercises the SETTINGS-WIRE parse path;
   both exits/messages recorded.

## Required integrator actions before the Wave-4 gate can go green

1. `cargo fmt --all` (fixes stage 1's 17 hunks in the 4 files of §3).
2. Fix `seed_compare.rs:443` (`is_none_or` → MSRV-1.74-compatible form)
   and `:511` (`sort_by` → `sort_by_key` + `Reverse`) so workspace clippy
   `--all-targets -D warnings` passes (stage 4). Re-run stages 1+4 after.
3. Commit the FIXBIND working-tree changes and the landed
   `crates/mc189-sim/tests/animals.rs` (counts in §2 assume both).

Everything else in T1 scope passed on first execution: 685→693 workspace
tests reconciled zero-lost against the 494 baseline + R-file expectations,
example tests 13+10, build, both golden spots (11/11 byte-identical),
launcher/game/gamemode smokes with exact exit codes, and the Python tools
(6-file compile, 20/20 self-test).

— Tester T1, Wave 4. Read-only audit; only this file written. No commit.
