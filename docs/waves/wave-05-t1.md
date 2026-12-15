# Wave 5 — Tester T1 report (full matrix)

- **Tester:** T1 (Wave 5), independent sequential execution, read-only on
  code; only this file written. No commit.
- **Repo:** `/home/ltsber/minecraft-1.8.9-rust`, HEAD
  `d924ce5ba5e1f91e3e176eb129cfe70490ada347`
  (`docs: wave 4 gate signature PASS-WITH-EXCEPTIONS, progress rows`).
- **Environment for every cargo run:** `CARGO_BUILD_JOBS=2`, `-j 2`,
  `TMPDIR=/home/ltsber/.cache/mc189-tmp`, `--offline`. Toolchain:
  `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1`.
- **R-files read:** `docs/waves/wave-05-r{1,2,3}.md` before stage 1;
  `wave-05-r4.md` landed mid-run (docs-only, see Discrepancies #1) and was
  read before this report was written. **No `wave-05-t2.md` exists** at
  write time (checked 09:09) — counts below are sourced from the R-files,
  the Wave-4 baseline (`wave-04-t1.md`, end-tree 693), and the live logs.
- **Start snapshot (2026-12-15T09:03:24+05:30):** `git status --short` =
  13 modified (Wave-5 tree: `mc189-game/src/play.rs`,
  `mc189-render/src/{atlas,lib,model,model_pig_sheep}.rs`,
  `mc189-sim/src/{animal_cow_chicken,animal_goals,animal_pig_sheep,
  animal_sounds,animals,entities,lib}.rs`, `docs/PROGRESS.md`) + untracked
  new modules (`model_horse_wolf_ocelot.rs`, `model_rabbit_squid_bat.rs`,
  `animal_horse_wolf_ocelot.rs`, `animal_rabbit_squid_bat.rs`) + the
  wave-05 docs. All code mtimes ≤ 09:00:24, i.e. before this run started,
  and identical through stage 8 — **no code drift during stages 1–8**
  (the only mid-stage arrival is the R4 report file itself). A second
  drift event landed *after* stage 8, while this report was being
  written: `crates/mc189-sim/tests/animals_wave5.rs` (created 09:09:51).
  It is handled as labelled post-drift supplementary runs (§2.1,
  Discrepancies #1/#3), mirroring the Wave-4 T1 precedent — the stage
  headlines below are the runs as executed on the start snapshot.
- **Logs:** `/tmp/opencode/wave05-t1/` (`01-fmt.log`, `02-test-workspace.log`,
  `03a/03b-*.log`, `04-clippy.log`, `05-build.log`, `06a-*`, `06b-*` +
  `golden-all/`, `07-*`, `08a/08b-*`, plus post-drift supplementary
  `01b-fmt-postdrift.log`, `02b-test-sim-postdrift.log`,
  `04b-clippy-sim-postdrift.log`, plus second-round `01c`/`02c`/`04c`
  after the file author's lint fix at 09:11:42).

## Stage table

| # | Stage | Command (essence) | Result | Exit | Wall time |
|---|---|---|---|---:|---:|
| 1 | Format check | `cargo fmt --all -- --check` | **PASS** — empty log, zero diff hunks | 0 | 3 s |
| 2 | Workspace tests | `cargo test -j 2 --workspace --offline` | **PASS** — **785 passed, 0 failed**, 6 ignored (§2) | 0 | 104 s |
| 3a | Example tests: `golden_hash` | `cargo test -j 2 --offline -p mc189-worldgen --example golden_hash` | **PASS** — 13 passed, 0 failed | 0 | 19 s combined (3a+3b) |
| 3b | Example tests: `golden_capture` | `cargo test -j 2 --offline -p mc189-worldgen --example golden_capture` | **PASS** — 10 passed, 0 failed | 0 | (combined above) |
| 4 | Clippy | `cargo clippy -j 2 --workspace --offline --all-targets -- -D warnings` | **PASS** — clean, zero warning/error lines in log (§4) | 0 | 38 s |
| 5 | Workspace build | `cargo build -j 2 --workspace --offline` | **PASS** (`mc189-game` recompiled, 42.29 s cargo time) | 0 | 44 s |
| 6a | Golden spot: `golden_hash` | seed `3364116392406593341`, `--radius 0 --csv` | **PASS** — `3364116392406593341,0,0,0x0e6321bad54763fd`, exact match | 0 | 6 s |
| 6b | Golden spot: `golden_capture` all seeds | `--seeds-file …/golden/seeds.txt --radius 1 --out-dir /tmp/opencode/wave05-t1/golden-all`, per-file `cmp` vs committed | **PASS** — 11/11 `*_dim0.golden.txt` byte-identical, none missing/extra | 0 | 5 s |
| 7a | Launcher smoke | `CASCADE_LAUNCHER_SMOKE=1 ./target/debug/cascade-launcher` | **PASS** — `cascade-launcher smoke ok` | 0 | <1 s |
| 7b | Game smokes | `./target/debug/cascade --help` / `-h` / `--version` / `-V` / `--bogus` | **PASS** — help/version exit 0 (usage stdout; `Cascade 0.1.0 (mc189-game skeleton)`), `--bogus` exit 2 | 0/0/0/0/2 | <1 s each |
| 7c | Game `--gamemode bogus` parse path | `./target/debug/cascade --play --gamemode bogus` (canonical); literal `--gamemode bogus` also run | **PASS** — both exit 2; canonical errors `invalid --gamemode value 'bogus' (expected survival\|creative\|adventure\|spectator)` + usage to stderr; literal errors `unknown command '--gamemode'` | 2 / 2 | <1 s each |
| 8a | Python compile | `python3 -m py_compile tools/*.py` (6 files; `PYTHONPYCACHEPREFIX` redirected under the cargo TMPDIR cache — no `tools/__pycache__` created) | **PASS** | 0 | 2 s combined (8a+8b) |
| 8b | `stream_classify` self-test | `python3 tools/stream_classify.py --self-test` | **PASS** — `SELF-TEST SUMMARY: 20/20 passed` | 0 | (combined above) |

**Overall: 8 of 8 stage groups PASS (as executed, start snapshot).** No
integrator fixes are required from T1 scope for that snapshot: fmt and
clippy (the two Wave-4 T1 failures) are both clean, tests reconcile
zero-lost against the 693 floor (§2), and examples, build, goldens,
smokes, and Python tools all pass on first execution.

**Post-drift supplementary (after stage 8, §Discrepancies #1/#3):**
`animals_wave5.rs` landed at 09:09:51, after the stages above.
Supplementary reruns on that file's snapshots: fmt **PASS** (`01b`), sim
tests **PASS — 247** (221 + 8 + 18, `02b`),
sim clippy first **FAIL** (`04b`, exit 101) — one
`clippy::if_same_then_else` lint at `animals_wave5.rs:107` in the
just-landed file. The file's author fixed that lint at 09:11:42
(merged fixture branches, 41,411 B); T1 then re-ran all three
supplementary checks on the fixed version — fmt **PASS** (`01c`), sim
tests **PASS — 247** (`02c`), sim clippy **PASS** (`04c`) — with the
file stable 09:11:42→09:12:10 across the reruns. Remaining step is
the standard gate re-run on the settled, committed tree (confirm sim
247 / workspace 803 if the file's 18 tests are unchanged then).

## 2. Test-count reconciliation — 693 baseline → 785 expected = 785 actual

Wave-4 baseline (end-tree, `wave-04-t1.md` §2): **693** = others 321 +
render 68 + sim 177 (169 lib + 8 integration) + game 127.

Expected-from-R-files for Wave 5:

- `mc189-render` **98** (R1 §Tests & clippy, live full-suite run).
- `mc189-sim` **219 lib + 8 integration = 227 at R2 review time**, then
  **+2 killer-bunny tests landed after R2** (§2.1) → **229**.
- `mc189-game` **137** (R4 execution evidence: independent
  `cargo test -p mc189-game` = 137 passed, "matches the expected
  full-game count"; `animal` filter = 9 passed / 128 filtered).
- All other crates unchanged from the Wave-4 table (321).

Expected total: 321 + 98 + 229 + 137 = **785**. Actual stage-2 run:
**785 passed, 0 failed** — exact match, zero lost (net +92 over the 693
floor; every crate is ≥ its Wave-4 count, the three changed crates are
strictly up).

| Crate | Wave-4 end-tree | Δ expected (source) | Expected | Actual stage-2 run |
|---|---:|---|---:|---:|
| `mc189-core` | 9 | 0 | 9 | 9 |
| `mc189-java-math` | 9 | 0 | 9 | 9 (0 unit + 9 `random_oracle`) |
| `mc189-nbt` | 4 | 0 | 4 | 4 |
| `mc189-world` | 18 | 0 | 18 | 18 |
| `mc189-worldgen` | 64 | 0 | 64 | 64 (57 unit + 7 `golden_baselines`; 2 ignored) |
| `mc189-protocol47` | 38 | 0 | 38 | 38 |
| `mc189-assets` | 30 | 0 | 30 | 30 (25 unit + 5 `fixture_install`) |
| `cascade-launcher` | 53 | 0 | 53 | 53 (51 unit + 2 `launcher_logic`; 1 ignored) |
| `mc189-render` | 68 | **+30** (→98, R1) | **98** | **98** |
| `mc189-sim` | 177 | **+52** (→229; R2 219+8, +2 killer post-R2) | **229** | **229** (221 lib + 8 `tests/animals.rs`) |
| `mc189-game` | 127 | **+10** (→137, R4) | **137** | **137** |
| `mc189-gui` | 29 | 0 | 29 | 29 (1 ignored) |
| `mc189-anvil` | 12 | 0 | 12 | 12 (1 ignored) |
| `mc189-registry` | 8 | 0 | 8 | 8 |
| `mc189-testutil` | 20 | 0 | 20 | 20 |
| `mc189-audio` | 27 | 0 | 27 | 27 |
| **Total** | **693** | **+92** | **785** | **785 passed, 0 failed** |

Per-module detail from the stage-2 log (`test … ok` names; R-file counts
in parentheses where R1–R4 state them):

- **Render 98** (R1): atlas 14 + glow_renderer 7 + mesher 11 + model 24 +
  model_cow_chicken 8 + model_horse_wolf_ocelot 10 + model_pig_sheep 7 +
  model_rabbit_squid_bat 9 + lib-`tests` 8. Vs Wave-4 buckets (atlas 13,
  model 15, pig_sheep 6, glow 7, mesher 11, cow 8, lib 8): +1 atlas, +9
  model, +1 pig_sheep, +10 horse/wolf/ocelot (new module), +9
  rabbit/squid/bat (new module) = **+30**. R3's independent subtotal
  agrees: 9 I5 + 10 I6 render tests green.
- **Sim 229** = 221 lib + 8 integration. Lib: animals 25 + animal_goals 52
  + animal_sounds 8 + animal_pig_sheep 4 + animal_cow_chicken 5 +
  animal_rabbit_squid_bat 4 + animal_horse_wolf_ocelot 5 (= 103
  animal-family) + collision 8 + entities 14 + gamemode 7 + inventory 20 +
  player 13 + redstone 19 + survival 37 (= 118 non-animal, identical to
  Wave 4). Vs Wave-4 end-tree 177: lib +52, all inside the animal family —
  animals 14→25 (+11), animal_goals 25→52 (+27), animal_sounds 4→8 (+4),
  animal_pig_sheep 3→4 (+1), new rabbit/squid/bat 4, new horse/wolf/ocelot
  5. The 8 integration tests in the stage-2 run are the Wave-4
  `tests/animals.rs` file, unmodified in the Wave-5 tree. Post-drift,
  the R2-C1 file `tests/animals_wave5.rs` (18 tests) landed after
  stage 2; the supplementary sim run (`02b`) reports 221 + 8 + 18 = **247
  passed**, i.e. a workspace-equivalent **803** (785 + 18) on the settled
  tree — see Discrepancies #3.
- **Game 137** (R4): play 47 + hand 15 + voxel 26 + screens_ui 16 + hud 12
  + main-`tests` 12 + panorama 6 + panorama_gl 3. Vs Wave-4 buckets only
  `play` moves: 37→47 (**+10**). The `git diff HEAD` on `play.rs` adds
  exactly these 10 test fns and removes none:
  `animal_variant_markings_parse_table`,
  `animal2_spawn_plan_shape_variants_and_clamps`,
  `showcase2_spawn_installs_schedulers_persistence_named_and_bat_height`,
  `held_item_for_interact_table`,
  `apply_interact_outcome_consume_milk_shear_rules`,
  `pick_animal_from_entries_nearest_reach_and_miss`,
  `pick_animal_world_wrapper_hit_miss_and_dead_skip`,
  `animal_kind_count_suffix_counts_tracked_ids`,
  `render_scale_continuous_growth`,
  `build_animal_mesh_wave5_kinds_and_state_arms`.
- Ignored accounting: 6 cargo-reported (launcher 1, anvil 1, gui 1,
  worldgen 2, + 1 `mc189-render` doc-test ignored at `mesher.rs:6`) —
  same convention and counts as Wave 4. Example tests (`golden_hash` 13 +
  `golden_capture` 10, stage 3) are outside the 785, as before.

### 2.1 The one delta vs an R-file count: sim 227 (R2) → 229 actual

R2's live run reported `mc189-sim` lib = **219** (incl. 50 `animal_goals`)
+ 8 integration = 227, explicitly "no `animals_wave5.rs` target to add".
The actual lib count is **221** (52 `animal_goals`). The +2 is fully
accounted for by two killer-bunny test fns present in the stage-2 log and
absent from R2's named-test list:

- `animal_goals::tests::killer_bunny_attack_engages_only_with_flag_and_target_no_rng`
- `animal_goals::tests::scheduler_rabbit_killer_bunny_at_index_2_normal_rabbit_never`

Corroborating evidence this is a post-R2 **addition**, not a recount
error: the rabbit HopMove scheduler test is now named
`scheduler_rabbit_hopmove_at_index_8` (R2 pinned index 7) — consistent
with an attack goal inserted at index 2 shifting HopMove by one, i.e. the
R2 condition C2 rabbit-row amendment landing in code after R2 reviewed.
R4 independently corroborates the 221 lib total: its
`cargo test -p mc189-sim animal_sounds` run reports 8 passed with
**213 filtered out in the lib binary** (221 − 8). Whether C2 is now
*adequately* resolved is R2/R4/T2's judgement (R4 A1 verifies the killer
plan/named wiring); for T1 the count delta is explained, additive, and
zero-lost holds in both snapshots (227 at R2 time → 229 end-tree).

**Post-drift sim count (supplementary, labelled):** after stage 8,
`tests/animals_wave5.rs` appeared (created 09:09:51, 18 `#[test]`s;
edited repeatedly until the author's lint fix at 09:11:42, 41,411 B,
stable thereafter through the 09:12 reruns). Supplementary
`cargo test -p mc189-sim` (`02b` on the 40,691 B snapshot, repeated as
`02c` on the fixed version) = **221 + 8 + 18 = 247 passed, 0 failed**
both times. Headline stage-2
numbers above deliberately stay as executed (785 / sim 229, start
snapshot without that file), exactly as Wave-4 T1 labelled its
post-drift 685→693 reruns. Expected settled-tree totals, if the file's
18 tests survive its author's edits unchanged: sim **247**, workspace
**803** (= 693 floor + 92 Wave-5-as-executed + 18). The integrator must
confirm the count on the settled file before signing the gate — T1 did
not re-run the full workspace post-drift because the file was still
moving under another agent.

## 3. Stage 1 note — fmt

`cargo fmt --all -- --check` exits 0 with an empty log: the Wave-5 tree
(including the four new model/sim modules and the `play.rs` diff) is
rustfmt-clean. The 17-hunk failure recorded by Wave-4 T1 (in
`seed_compare.rs`, `survival.rs`, `inventory.rs`, sim `lib.rs` at commit
`d7a8f49`) does not recur in this tree (HEAD `d924ce5` includes the
Wave-4 `feat(wave4)` commit `a537e99`).

## 4. Stage 4 note — clippy clean; allows verified

Official run: exit 0, log contains only `Checking …` lines and
`Finished` — **zero warnings**, so trivially no new warnings.
(Post-drift note: the first supplementary sim-only clippy rerun `04b`
on the just-landed `animals_wave5.rs` failed with one
`clippy::if_same_then_else` error at `animals_wave5.rs:107` — that file
did not exist during the official run. The author fixed it at 09:11:42
and rerun `04c` passes; see Discrepancies #3.) The Wave-4
T1 workspace failure (2 errors in `mc189-anvil/examples/seed_compare.rs`:
MSRV `is_none_or`, `unnecessary_sort_by`) is gone in this tree
(`sort_by_key(Reverse)` at `seed_compare.rs:530`, no `is_none_or`).

Allow audit (the brief's "model.rs allows justified" check): there are no
crate-level `#![allow(...)]` suppressions in `mc189-render`,
`mc189-sim`, or `mc189-game`. In `model.rs` the only two allows are the
pre-existing single-item, comment-justified ones R1 verified:
`model.rs:562` `#[allow(clippy::too_many_arguments)]` (frozen §4
`build_part_mesh` signature) and `model.rs:715` (private `pb` table-row
constructor mirroring `PartBox`). The new Wave-5 model modules follow the
identical pattern, each single-item with an inline justification:
`model_pig_sheep.rs:49`, `model_cow_chicken.rs:69`,
`model_horse_wolf_ocelot.rs:89` (`pb` constructors), `:634` (`wolf_pose`
pose-input bundle), `model_rabbit_squid_bat.rs:160` (`pb`). No other
lint is suppressed anywhere in the new render code, and with `-D warnings`
passing, every allow present is load-bearing and justified on its face.

## 5. Stage 5 note — build

`cargo build` exit 0. `target/debug/cascade` rebuilt (09:07 mtime;
`mc189-game` recompiled). `target/debug/cascade-launcher` kept its
Dec 14 15:47 mtime — cargo fingerprint-fresh (no launcher source newer);
its smoke passes regardless.

## 6. Stage 6 note — golden path

The committed registry is `crates/mc189-worldgen/tests/golden/` — 11
`*_dim0.golden.txt` files + `seeds.txt` (11 seeds: 3 user, 6 synthetic,
2 edge). Recapture was directed to `/tmp/opencode/wave05-t1/golden-all`
(repo read-only). A naive `diff -r` shows only `Only in …/tests/golden:
seeds.txt` (the capture tool writes only the 11 golden files, never
`seeds.txt`); per-file `cmp` of all 11: byte-identical, no missing/extra
golden files. `golden_hash` spot value exact (`0x0e6321bad54763fd` for
seed `3364116392406593341` chunk 0,0 — the same row the committed
`fps-test-cr_dim0.golden.txt` is built from). Worldgen output is
unchanged by Wave 5, as required (F3).

## 7. Stage 7 note — smokes

Launcher smoke prints `cascade-launcher smoke ok`, exit 0. Game binary is
`target/debug/cascade`. `--help`/`-h`: usage to stdout, exit 0.
`--version`/`-V`: `Cascade 0.1.0 (mc189-game skeleton)`, exit 0.
`--bogus`: `error: unknown command '--bogus'` + usage to stderr, exit 2.
Gamemode: `--gamemode` is parsed only as a `--play` sub-argument —
`--play --gamemode bogus` gives the targeted parse error
`invalid --gamemode value 'bogus' (expected
survival|creative|adventure|spectator)`, exit 2, before any window
launch. The literal `--gamemode bogus` (no `--play`) also exits 2 via the
unknown-command path; both exits/messages are recorded so the parse path
is evidenced, not just the exit code.

## 8. Stage 8 note — Python tools

`tools/*.py` = 6 files (`bare_wake_check`, `border_click_test`,
`check_public_tree`, `extract_assets`, `fps_harness`, `stream_classify`).
`py_compile` exit 0 with `PYTHONPYCACHEPREFIX` under
`/home/ltsber/.cache/mc189-tmp/pycache-wave05-t1` (verified: no
`tools/__pycache__` created in-tree). `stream_classify --self-test`:
`SELF-TEST SUMMARY: 20/20 passed`, exit 0.

## Discrepancies (root-caused; none hidden)

1. **R4 landed mid-run; T2 still absent.** At T1 start only
   `wave-05-r{1,2,3}.md` existed; `wave-05-r4.md` appeared in the tree
   during stages 2–5 (first seen in the 09:08 status check) and
   `wave-05-t2.md` has not appeared at all (checked again at write time,
   09:09+). Handling: R4 was read in full before writing this report and
   is used as a corroborating source (game 137; sim lib 221 via its
   213-filtered sounds run). This is a **docs-only** mid-run arrival:
   every pre-existing code file's mtime/size through stage 8 is
   identical to the start snapshot (latest such mtime `animal_goals.rs`
   09:00:24, before the 09:03:24 start), and `git status` code entries
   are unchanged. All stage results stand as executed. (A second,
   post-stage drift event — the new `tests/animals_wave5.rs` at
   09:09:51 — is Discrepancy #3; it does not affect any stage run above
   except as labelled supplementary reruns.) The brief's instruction to source expected counts from
   "R1–R4/T2 files" is therefore satisfied for R1–R4; the missing T2
   file is noted here so the integrator does not treat its absence as a
   T1 omission — T2's adversarial/live evidence is outside T1 scope
   regardless.
2. **Sim count is 229, not R2's 227.** Explained in §2.1: two
   killer-bunny `animal_goals` tests (and the HopMove index 7→8 shift)
   landed after R2's review run. Additive only; zero-lost holds against
   both the 693 floor and R2's snapshot.
3. **Post-stage drift: R2-C1 file `tests/animals_wave5.rs` landed after
   stage 2, and currently fails sim clippy.** Timeline (all
   2026-12-15 +05:30): snapshot absent through stage 8 (09:08); created
   09:09:51 (40,813 B) while this report was being written; edited again
   09:10:19 (40,691 B) and 09:10:35 (41,445 B) — another agent is
   actively working on it. Supplementary reruns on those snapshots:
   fmt **PASS** (`01b`, clean); `cargo test -p mc189-sim` (`02b`) =
   221 + 8 + **18 passed** (`animals_wave5.rs`) = 247, workspace-
   equivalent 803; `cargo clippy -p mc189-sim --all-targets -D warnings`
   (`04b`) = **FAIL, exit 101** — exactly one error,
   `clippy::if_same_then_else` at `animals_wave5.rs:107` (identical
   `BlockState::new(BlockId(1), 0)` branches), on the 41,445 B version.
   Resolution (same morning, by the file's author): at 09:11:42 the
   fixture branches were merged (41,411 B); T1's second supplementary
   round on that version — fmt **PASS** (`01c`), sim tests **PASS 247**
   (`02c`), sim clippy **PASS** (`04c`) — all pass, with the file's
   mtime/size stable across 09:11:42→09:12:10. Consequences: (a) the
   as-executed stage-4 workspace clippy PASS still does not by itself
   cover this file (it landed after stage 4), but the sim-scoped
   post-drift clippy rerun covers it on the fixed version; (b) settled
   sim/workspace counts are 247/803 *iff* the file's 18 tests are
   unchanged at commit time — T1 did not re-run the full workspace
   post-drift because the file was still moving during the first
   supplementary round; (c) scenario adequacy vs §7.3 and formal C1
   closure remain R2/T2/Verifier calls. Required before commit: the
   standard gate re-run (stages 1/2/4 or `gate.sh`) on the settled,
   committed tree, confirming 247/803.
4. **Pre-existing uncommitted Wave-5 tree.** Stages 1/2/4/5 were run
   against HEAD `d924ce5` + the uncommitted Wave-5 changes (13 modified
   files + 4 new source modules + wave-05 docs, §header) — i.e. the tree
   the integrator is about to commit, including the I7 `play.rs`
   integration R4 audits, the post-R2 killer-bunny test additions, and
   (post-stage, Discrepancy #3) the new `tests/animals_wave5.rs`.
   HEAD alone (pre-Wave-5) would report the Wave-4 counts. No commit was
   made by T1; this report is the only file T1 wrote (plus cargo
   artefacts under `target/` and logs under `/tmp/opencode/wave05-t1/`).
5. **`--gamemode bogus` form.** See §7: exit 2 either way, but only the
   `--play --gamemode bogus` form exercises the targeted parse path;
   both exits/messages recorded.

## Required integrator actions before the Wave-5 gate can go green

**One required action (post-drift file only, standard form):** re-run
stages 1/2/4 (or `gate.sh`) on the settled, committed tree and confirm
the expected settled counts (sim 247 = 221 + 8 + 18; workspace 803) —
the as-executed stage runs predate `tests/animals_wave5.rs`.
(T1's supplementary evidence: first round `01b` fmt PASS / `02b` sim
247 PASS / `04b` clippy FAIL on the `if_same_then_else` lint at
`animals_wave5.rs:107`; the author fixed that lint at 09:11:42 and
T1's second round `01c`/`02c`/`04c` passes fmt, sim 247, and sim
clippy on the fixed 41,411 B version.)

Otherwise **none from T1 scope**: every stage passes on the
start-snapshot tree as found — fmt clean, 785 workspace tests
reconciled zero-lost against the 693 Wave-4 floor (render 98 per R1,
sim 229 = R2's 227 + 2 post-R2 killer tests, game 137 per R4, all other
crates identical), example tests 13+10, clippy `-D warnings` clean
workspace-wide (including the former `seed_compare` example blocker),
build, both golden spots (11/11 byte-identical), launcher/game/gamemode
smokes with exact exit codes, and the Python tools (6-file compile,
20/20 self-test).

Open items that belong to other roles and are **not** closed by this
report: R2 conditions C1–C4 as dispositions (C1 file landed post-stage
and passes T1's second-round supplementary fmt/test/clippy at the
09:12 snapshot per Discrepancy #3, adequacy still open; C2
killer-row amendment now present in code per §2.1, adequacy for
R2/R4/T2 to confirm), R3's two LOW documentation corrections (rabbit
coverage 854/44, chestnut alpha wording), R4's minor findings
R4-1/R4-2, the missing T2 adversarial/live evidence, and PERF1/PERF2.
The Verifier should re-run `scripts/gate.sh` on the committed tree as
usual.

— Tester T1, Wave 5. Read-only audit; only this file written. No commit.
