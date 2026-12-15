# Wave 3 — Tester T1 report (full matrix)

- **Tester:** T1 (Wave 3), independent execution, read-only except this report.
  No source edits, no commit.
- **Repo:** `/home/ltsber/minecraft-1.8.9-rust`, branch `main`,
  HEAD `b6d67c2f09af6dd8ef56172cb29139f7f88598a6`
  (`feat(wave3): runbook restatement, harness tools, mouse fix, depth-mask fix`).
- **Environment for every cargo run:** `TMPDIR=/home/ltsber/.cache/mc189-tmp`,
  `CARGO_BUILD_JOBS=2` / `-j 2`, `--offline`.
- **Start snapshot (and unchanged at end):** `git status` showed exactly one
  pre-existing modification, ` M docs/PROGRESS.md` (agent count 64→65 /
  repo-public note; not made by T1, unchanged during this run).
  Source mtimes at start and end were identical:
  `crates/mc189-game/src/play.rs` 2026-12-14 20:21:58.971 +0530 (58,593 B),
  `crates/mc189-render/src/glow_renderer.rs` 2026-12-14 20:34:20.915 +0530
  (40,732 B). No tree drift during the run; the tip tree is the
  history-rewritten/published tree named in the brief.

## Stage table

| # | Stage | Command (essence) | Result | Exit | Wall time |
|---|---|---|---|---:|---:|
| 1 | Format check | `cargo fmt --all -- --check` | **PASS** — no diff output | 0 | 8.9 s |
| 2 | Workspace tests | `cargo test -j 2 --workspace --offline` | **PASS** — 494 passed, 0 failed (see reconciliation) | 0 | 189 s (cargo compile 2m10s + tests) |
| 3a | Example tests: `golden_hash` | `cargo test -j 2 --offline -p mc189-worldgen --example golden_hash` | **PASS** — 13 passed, 0 failed | 0 | 8 s |
| 3b | Example tests: `golden_capture` | `cargo test -j 2 --offline -p mc189-worldgen --example golden_capture` | **PASS** — 10 passed, 0 failed | 0 | 2 s |
| 4 | Clippy | `cargo clippy -j 2 --workspace --offline --all-targets -- -D warnings` | **PASS** — no warnings | 0 | 27 s |
| 5 | Workspace build | `cargo build -j 2 --workspace --offline` | **PASS** (`mc189-game` recompiled; launcher fingerprint fresh, see §5) | 0 | 41 s |
| 6a | Golden spot: `golden_hash` | seed `3364116392406593341`, `--radius 0 --csv` | **PASS** — `3364116392406593341,0,0,0x0e6321bad54763fd`, exact match | 0 | 8 s |
| 6b | Golden spot: `golden_capture --user-only` | `--seeds-file …/golden/seeds.txt --user-only --radius 1 --out-dir /tmp/opencode/golden-user` | **PASS** — 3/3 files byte-identical to committed | 0 | 2 s |
| 6c | Golden spot: `golden_capture` all seeds | same, no `--user-only`, `--out-dir /tmp/opencode/golden-all` | **PASS** — 11/11 files byte-identical to committed, none missing/extra | 0 | 6 s |
| 7a | Launcher smoke | `CASCADE_LAUNCHER_SMOKE=1 ./target/debug/cascade-launcher` | **PASS** — `cascade-launcher smoke ok` | 0 | <1 s |
| 7b | Game smokes | `./target/debug/cascade --help` / `-h` / `--version` / `-V` / `--bogus` | **PASS** — help/version exit 0 (usage to stdout; version `Cascade 0.1.0 (mc189-game skeleton)`), `--bogus` exit 2 (`error: unknown command '--bogus'` + usage to stderr) | 0/0/0/0/2 | <1 s each |
| 8a | `stream_classify` self-test | `python3 tools/stream_classify.py --self-test` | **PASS** — `SELF-TEST SUMMARY: 20/20 passed` | 0 | 1 s |
| 8b | Python compile | `python3 -m py_compile tools/*.py` (6 files; `PYTHONPYCACHEPREFIX` redirected to the cargo TMPDIR cache so the repo stays read-only — no `tools/__pycache__` created) | **PASS** | 0 | 1 s |
| 8c | Tool `--help` exits | `python3 tools/{border_click_test,bare_wake_check,fps_harness,stream_classify}.py --help` | **PASS** — all four exit 0, usage on stdout (39/37/50/24 lines) | 0 ×4 | <1 s each |

**Overall: 8/8 stages PASS, 0 FAIL.** No discrepancy required a code fix;
T1 fixed nothing (per brief) and no fix was needed for any stage.

## Stage 2 reconciliation — 494 expected, 494 run, zero lost

Baseline: Wave-2 reconciled table (`docs/waves/wave-02-log.md` §3, 491 run).
Wave-3 change: `mc189-game` +3 `look_delta` pins only
(`look_delta_x11_halves_duplicated_motion`, `look_delta_wayland_unchanged`,
`look_delta_zero_and_unclamped`, `crates/mc189-game/src/play.rs:1418-1449`).
Expected: 491 + 3 = **494** (game 46, sim 96, worldgen 64, others unchanged).

| Crate | Wave-2 run | Wave-3 Δ | Expected | Actual run (this run) | Δ vs expected |
|---|---:|---:|---:|---:|---:|
| `mc189-core` | 9 | 0 | 9 | 9 | 0 |
| `mc189-java-math` | 9 | 0 | 9 | 9 (0 unit + 9 `random_oracle`) | 0 |
| `mc189-nbt` | 4 | 0 | 4 | 4 | 0 |
| `mc189-world` | 18 | 0 | 18 | 18 | 0 |
| `mc189-worldgen` | 64 | 0 | 64 | 64 (57 unit + 7 `golden_baselines`; 2 ignored) | 0 |
| `mc189-protocol47` | 38 | 0 | 38 | 38 | 0 |
| `mc189-assets` | 30 | 0 | 30 | 30 (25 unit + 5 `fixture_install`) | 0 |
| `cascade-launcher` | 53 | 0 | 53 | 53 (51 unit + 2 `launcher_logic`; 1 ignored) | 0 |
| `mc189-render` | 31 | 0 | 31 | 31 | 0 |
| `mc189-sim` | 96 | 0 | 96 | 96 | 0 |
| `mc189-game` | 43 | +3 | **46** | **46** (play 15 = 12+3, main 11, voxel 11, panorama 6, panorama_gl 3) | 0 |
| `mc189-gui` | 29 | 0 | 29 | 29 | 0 |
| `mc189-anvil` | 12 | 0 | 12 | 12 | 0 |
| `mc189-registry` | 8 | 0 | 8 | 8 | 0 |
| `mc189-testutil` | 20 | 0 | 20 | 20 | 0 |
| `mc189-audio` | 27 | 0 | 27 | 27 | 0 |
| **Total** | **491** | **+3** | **494** | **494 passed, 0 failed** | **0** |

Ignored accounting: cargo reported 6 ignored in total, of which 5 are the
non-doc-test ignores in the Wave-2 table (launcher 1, anvil 1, gui 1,
worldgen 2) and 1 is the `mc189-render` doc-test
(`mesher.rs` line 6), which the Wave-2 491/5 accounting does not count.
494 passed excludes doc-tests (0 passed), matching the baseline convention.
Example tests (13 + 10) are outside the 494, as in Wave 2.

## Stage 5 note — release binary freshness

- Debug build (§5) rebuilt `mc189-game` and finished in 41 s, exit 0.
  `target/debug/cascade-launcher` kept its 2026-12-14 15:47:51 mtime
  because cargo judged it fresh: the newest launcher source is 15:44:12,
  older than the binary, and no launcher source is newer than it.
- Release game binary exists and was **not** rebuilt by T1 (brief: record
  freshness only):
  `target/release/cascade`, 7,107,344 B, mtime 2026-12-14 20:37:34.158 +0530,
  sha256 `6559e6d60bfaed6693d62148bc3623ae86520fb33b51d894b3a460465e13e681`
  (identical at start and end of this run).
- Freshness vs sources: release mtime is **after** both Wave-3 source edits —
  `glow_renderer.rs` (depth-mask fix) 20:34:20.915 and `play.rs` (`look_delta`)
  20:21:58.971 — and **no file under `crates/` is newer than the release
  binary**. The release binary is therefore consistent with having been
  built from the current tree including the depth fix. This is
  mtime/fingerprint evidence only; visual A/B verification of the depth
  fix remains GLITCHINV's (out of T1 scope), as does T2's live testing.

## Stage 6 note — golden path

The brief's `tests/golden/` is crate-relative shorthand: the committed
registry is `crates/mc189-worldgen/tests/golden/`, containing 11
`*_dim0.golden.txt` files plus `seeds.txt` (11 seeds: 3 `kind=user`,
6 synthetic, 2 edge). Generation was directed to `/tmp/opencode/golden-user`
and `/tmp/opencode/golden-all` (repo read-only); `diff` against the committed
files showed byte-identical content for all 3 user files and all 11 files,
with no missing or extra files in either direction.

## Discrepancies (all non-failures, root-caused)

1. **Ignored-count framing (6 vs 5).** Root cause: accounting scope — the
   extra ignored test is a doc-test (`mc189-render` `mesher.rs:6`) that the
   Wave-2 491-run/5-ignored table excludes. Non-doc ignored = 5, as expected.
   No test lost.
2. **Golden directory path shorthand.** Root cause: brief abbreviated
   `crates/mc189-worldgen/tests/golden/` as `tests/golden/`. Content compared
   is the committed 11-file set; all identical.
3. **Pre-existing dirty file.** `docs/PROGRESS.md` was modified before T1
   started and remained the sole `git status` entry at the end (same 1-line
   diff). Root cause: parallel integrator/bookkeeping edit predating this
   run; T1 touched no tracked file other than writing this report.
   `play.rs`/`glow_renderer.rs` mtimes were identical at start and end,
   ruling out concurrent source drift during testing.
4. **Old-looking debug-launcher timestamp.** Root cause: cargo fingerprint
   freshness (sources older than binary); stage-5 build exit 0 confirms it.
   Not staleness.

No other discrepancies: every expected exit code, count, hash, golden file,
self-test case (20/20), and `--help` exit matched the brief exactly.
