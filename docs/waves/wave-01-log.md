# Wave 1 (Foundation & Safety) — Log

- **Wave:** 1 of 100 (`docs/PLAN_100_WAVES.md`, Waves 1–5 Foundation phase)
- **Spec:** `docs/waves/wave-01-spec.md` (Specifier S1, 313 lines, on disk 2026-12-14 15:41 IST)
- **Log date:** 2026-12-14 ~16:06 IST (10:36 UTC) · **Author:** Docs Agent D1
- **Status at log time: IN PROGRESS — exit gate NOT met.** Remaining open items are
  listed in §5 and §7. Nothing in this log certifies integration; that is the
  Verifier's and then the integrator's independent rebuild (plan gate #5).
- **Commits by Wave-1 agents:** none. At log time `git log` HEAD is still
  `b88b742 merge: remote README wording update (generic launcher examples)`
  and `git status --short` shows 53 dirty/untracked entries (modified tracked
  files plus untracked crates/docs/scripts) — all Wave-1 work is uncommitted
  working-tree state.

## How to read evidence in this log

| Tag | Meaning |
|---|---|
| `IN-TREE VERIFIED` | D1 read/grepped the file or ran a read-only shell check on 2026-12-14 ~16:06 IST (no cargo run by D1, per brief). |
| `AGENT-REPORTED` | Reported by the named agent (via its report to the integrator). Not independently re-run by D1. |
| `UNVERIFIED` | No authoritative re-run yet. Almost everything cargo-shaped is UNVERIFIED pending T1 (full matrix) and V1 (final gate). |
| `GAP Gn` | Evidence expected on disk was not found in-tree at log time. |

Load-bearing context (spec §1, `IN-TREE VERIFIED` as a statement in
`docs/waves/wave-01-spec.md:11-16,33-37`): at spec time most Wave-1 items had
*already landed* in the working tree from concurrent pre-plan/batch-1 agents
(H3/RM1/RH1-era fixes, clippy-render, golden-harness, gate.sh). Every Wave-1
brief was therefore verify-first/idempotent. Where this log says an
implementer is "done", it means *verified/residue-fixed*, not necessarily
"written from scratch by Wave 1". Pre-plan agents (P1–P5, H1–H3, M1, RP1–RP5,
RH1/RM1/RH2) are excluded from the 100-wave/2,100-agent counts
(`docs/PLAN_100_WAVES.md:4-5`, `docs/PROGRESS.md:7-11`).

Naming note: the spec (§§4–8) uses template names P1/P2 (perf), S1 (safety),
V1 (verifier). The agents actually launched use PERF1/PERF2, a named Safety
agent, and a Verifier. This log follows the launched names; spec equivalents
are noted where relevant.

## 1. Wave goal and exit gate

**Goal (spec §1 header / plan Waves 1–5 exit): one command builds/tests the
whole repo clean** — concretely `scripts/gate.sh` exits 0.

**Exit gate (spec §9, all required):**

1. `scripts/gate.sh` exit 0 (all stages PASS/SKIP; fallback SKIP explained).
   Gate stages in-tree (`scripts/gate.sh` header, IN-TREE VERIFIED):
   preflight → fmt → fmt-fallback → build → test → clippy → test-fallback →
   clippy-fallback → public-tree (`tools/check_public_tree.py --history`) →
   smoke-launcher → smoke-game (`--help`/`--version`, no display) →
   optional `--release` release-game-help. Exit 0 = every stage PASS or SKIP,
   1 = a stage FAIL, 2 = usage/setup error. Jobs clamped ≤2, `TMPDIR` default
   `/home/ltsber/.cache/mc189-tmp`, every network-capable cargo call
   `--offline`.
2. `cargo test --workspace` green (16 crates); clippy `-D warnings` clean
   workspace-wide; `cargo fmt --all --check` clean.
3. 16/16 workspace members, 0 TEMP `[workspace]` tables, 0 crate-local
   `Cargo.lock`, **0 orphan crate-local `target/` dirs** — still open, §5.
4. `tests/golden/seeds.txt` + 3 candidate baselines parse and reproduce
   byte-identically; `golden_hash` candidate hashes unchanged vs Wave-1 start
   — on-disk baselines are a GAP at log time, §4.
5. PERF1/PERF2 release-FPS + worldgen baselines recorded (numbers only) —
   numbers not in-tree at log time, §2/G3.
6. Public-tree `--history` OK; D1 log + D2 TODO/KNOWN_DIFFERENCES updates
   merged-ready; R1–R4 + T1–T2 PASS (or fixed + re-reviewed/re-tested).

Frozen invariants for the whole wave (spec §2): no behaviour change except
I7's already-landed glow texture-unit fix (documented intentional rendering
change); f64 operation order in noise/worldgen/sim never changes, no
fast-math; MSRV `rust-version = 1.74`; public APIs frozen; candidate golden
hashes bit-identical pre/post Wave 1; hashes/seeds committed, raw chunk/world
data never committed; no commits, no network, one cargo process machine-wide.

## 2. Agent roster

Scope/files-owned are from the Specifier briefs (`docs/waves/wave-01-spec.md`
§§4–8). "Evidence pointer" = test counts from §3 or the in-tree artefact.

| Agent | Scope | Files owned | Status at log time | Evidence pointer |
|---|---|---|---|---|
| **S1** Specifier | Per-agent briefs I1–I8, R1–R4, T1–T2, P1–P2, D1–D2, S1-safety, V1; frozen invariants; tree snapshot §1 | `docs/waves/wave-01-spec.md` (only deliverable) | **Done** | Spec file on disk (313 lines). Snapshot at 2026-12-14 ~15:37 IST. |
| **I1** Workspace playable path | Verify root members + inheritance for render/sim/game; delete their orphan targets after metadata succeeds | Root `Cargo.toml` (3 member lines, Batch B), `crates/mc189-{render,sim,game}/Cargo.toml`, deletion rights to their `target/` dirs | **Done (verify); orphan deletion still open** (§5) | 16/16 members IN-TREE VERIFIED (§3 note). Orphan `target/` dirs still present at 16:06 (`du`: game 1.3G, render 1.1G, sim 148M). |
| **I2** Workspace rest + splash wiring | Same for gui/anvil/registry/testutil/audio; verify `pub mod splash;` + `mc189-java-math` dep in gui | Root `Cargo.toml` (5 member lines, after I1), 5 crate manifests, `crates/mc189-gui/src/lib.rs` (splash verify only), 5 orphan `target/` deletions | **Done (verify); orphan deletion still open** (§5) | `mc189-gui/src/lib.rs:15 pub mod splash;` and `crates/mc189-gui/Cargo.toml:11 mc189-java-math` IN-TREE VERIFIED. Remaining orphan dirs: anvil 84M, audio 114M, gui 217M, registry 20M, testutil 57M (`du` 16:06). |
| **I3** Clippy-zero render | Re-run clippy `-D warnings --all-targets`; fix only residuals (expected fmt hunks in `mesher.rs`) | `crates/mc189-render/src/mesher.rs`, `atlas.rs` | **Reported done; UNVERIFIED pending T1** | Reported test count: render 31 run (§3). Spec §1 already measured render clippy PASS pre-spec; known-fixed hex regroupings listed spec §I3 — R2 to diff values. |
| **I4** Clippy-zero gui | Fix `splash.rs` elided-lifetime lint; verify derivable `Default`s; fmt `font.rs` | `crates/mc189-gui/src/{screens,font,splash}.rs` | **Reported done; lifetime fix IN-TREE VERIFIED** | `splash.rs` now `pub fn pick<'a>(…) -> Option<&'a str>` and `pub fn pick_seeded(splashes: &[String], seed: i64) -> Option<&str>` (no explicit `<'a>` on `pick_seeded`). Reported count: gui 29 run + 1 ignored (§3). |
| **I5** Sim sweep + confirm-zero rest | 7× `map_or(false,…)`→`is_some_and` in `entities.rs`; inventory ceil/ single-match; survival NaN-safe negation; `redstone.rs` fmt; confirm-zero clippy on core/world/worldgen/protocol47/assets/nbt/java-math/launcher | `crates/mc189-sim/src/{entities,inventory,survival,redstone}.rs`; warning-fix rights in the 8 confirm-zero crates' `src/**` (only if a lint fires) | **Reported done; one deviation IN-TREE (below); UNVERIFIED pending T1/R3** | Reported count: sim 94 run (§3). Deviation: at `crates/mc189-sim/src/inventory.rs:523-525` the manual `(existing.count + 1) / 2` was kept (not `div_ceil`) with an in-tree comment acknowledging u8 overflow at `count == 255` — see §5 latent-bug item. R3/T1 must adjudicate vs the spec-I5 `div_ceil` plan. |
| **I6** Golden harness completion | New testutil-format capture example; `seeds.txt` (11 entries); 3 user-seed candidate baselines, radius-1 cross at origin, dim 0 | **New** `crates/mc189-worldgen/examples/golden_capture.rs`, `crates/mc189-worldgen/Cargo.toml` (dev-dep line only), **new** `tests/golden/seeds.txt`, **new** `tests/golden/<slug>_dim0.golden.txt` | **Reported done to integrator; IN-TREE GAP G1** — none of the I6 on-disk deliverables exist at log time (no `tests/` dir, no `golden_capture.rs`). The FNV harness that does exist (`examples/golden_hash.rs`, mtime 16:04) is the pre-existing/concurrent-owner file the spec told I6 not to edit (spec §1.34, §I6). See §4. | Empty-hash pin IN-TREE VERIFIED (`golden_hash.rs:139`). 3-seed chunk hashes: agent-reported, not in-tree (§4). |
| **I7** Integrator fixes verify + fmt | Verify WAYLAND_SOCKET, glow TEXTURE0 fix (both callers), game `mod` declarations; apply game fmt residue; game clippy after I5 | `crates/mc189-game/src/{play,main}.rs`, `crates/mc189-render/src/glow_renderer.rs` | **Reported done; `mod` declarations IN-TREE VERIFIED** | `crates/mc189-game/src/main.rs:21-28`: `mod panorama; mod panorama_gl; mod play; mod voxel;` present (with the §6 dead_code policy comment at :8-20). Reported count: game 24 run (§3). |
| **I8** Gate audit + FPS runbook | Audit/harden `scripts/gate.sh` against spec checklist; write release-FPS runbook (no measurement by I8) | `scripts/gate.sh`, **new** `docs/waves/wave-01-fps-runbook.md` | **Partial: gate present, runbook GAP G2** | `scripts/gate.sh` on disk (23,257 B, mtime 15:44; stage/exit contract IN-TREE VERIFIED from header). `docs/waves/` contains only `wave-01-spec.md` (+ this log) at log time — runbook not found. Reported count: n/a (script/docs). |
| **I9** Remedial implementer | Remedial fixes assigned by integrator after first review round (scope set outside the spec file; the fix-round `dead_code` allows in `mc189-game/src/main.rs:12-20` are consistent with this round having touched game module declarations) | As assigned by integrator remedial brief (not recorded in repo docs at log time — GAP G4) | **Launched; reported complete. UNVERIFIED pending R9/T1** | No separate artefact; evidence is downstream (R9 review, T1 matrix) — neither in-tree yet. |
| **R1** Reviewer (I1+I2) | 16 members == 16 dirs; zero TEMP tables/locks/profiles; inheritance; root lock current; Batch-B serialization; orphan deletions were orphans only | Read-only (+ scoped cargo in queue) | **Done — golden aspect PASS per brief** (3-seed candidate baselines recorded from I6/R1, §4); unification verdict reported to integrator, **text not transcribed in-tree (GAP G4)** | §4 baselines; §3 member/lock checks IN-TREE VERIFIED by D1 independent of R1. |
| **R2** Reviewer (I3+I4) | Independent clippy re-run; hex values numerically identical; derivable defaults equal; `is_some_and` equivalence; manual `VideoOptions`/`Options` Defaults untouched | Read-only | **Launched; reported complete. Verdict text not in-tree (G4); UNVERIFIED pending V1** | Reported counts: render 31, gui 29+1 (§3). |
| **R3** Reviewer (I5+I6) | Sim proofs incl. `div_ceil` edges 0..65 and NaN equivalence; **MSRV audit (no `is_none_or`, no post-1.74 APIs in Wave-1 diffs)**; golden hash definition byte-for-byte; determinism; `golden_hash.rs` untouched | Read-only | **Launched; reported complete. Verdict text not in-tree (G4); UNVERIFIED pending V1** | Reported count: sim 94 (§3). Note the inventory deviation at `inventory.rs:523-525` (§2/I5, §5) is exactly an R3 adjudication item. |
| **R4** Reviewer (I7+I8) | 4 I7 verifications line-by-line (incl. TEXTURE1 restore in both caller paths); gate.sh audit re-run; `--quick` in a cargo-free window; runbook executable as written | Read-only | **Launched; reported complete. Verdict text not in-tree (G4)** — runbook absence (G2) may affect R4's runbook check | `scripts/gate.sh` on disk; game `mod` decls verified (§2/I7). |
| **R9** Remedial reviewer | Reviews the remedial round (I9/F1/F2 fixes) | Read-only | **Launched; verdict not in-tree at log time (G4)** | F2's items still open at log time (§5) mean R9's final verdict cannot predate them. |
| **PERF1** Perf auditor (= spec P1) | Execute I8 runbook: debug vs release `cascade` FPS baseline, `CASCADE_FPS_LOG=1`, default seed 3364116392406593341, radius 3, ≥5 probe lines/condition, medians; worldgen timing spot-checks | Measure only; no code edits. Numbers to wave log | **Launched; reported complete. Baseline numbers NOT in-tree at log time (GAP G3)** — exit item 5 cannot be checked from the repo alone | No FPS numbers are recorded in any in-tree doc at log time. Pre-Wave-1 reference point only: debug ≈4 FPS (`docs/PROGRESS.md:8`, spec §1.36). |
| **F1** Fix agent | Integrator-assigned fix round (first fix agent; scope in integrator brief, not in repo docs) | As assigned (not recorded in-tree — G4) | **Launched; reported complete. UNVERIFIED pending T1/V1** | Downstream evidence only (T1/V1), not yet in-tree. |
| **F2** Fix agent | Remaining fix items: (a) `golden_hash.rs` fmt hunk, (b) splash stale comment | `crates/mc189-worldgen/examples/golden_hash.rs`, splash-comment location per brief (D1 did not pinpoint the exact hunk in-tree — G5) | **RUNNING / PENDING at log time** — both items still open (§5) | `golden_hash.rs` mtime 16:04 IST, minutes before this log — consistent with active work. |
| **D1** Docs (= this log) | This wave log: goal/gate, roster, results, goldens, remaining items, decisions, Wave-2 readiness | `docs/waves/wave-01-log.md` only | **Running (this file)** | — |
| **D2** Docs | Update `TODO.md`, `KNOWN_DIFFERENCES.md` (repo-root files); draft PROGRESS wave-log row for integrator (PROGRESS.md is integrator-owned) | `TODO.md`, `KNOWN_DIFFERENCES.md` | **Pending** (§7) | At log time `TODO.md`/`KNOWN_DIFFERENCES.md` still carry pre-Wave-1 content (e.g. KD-2b tracked, no Wave-1 closure entries found by grep). |
| **Safety auditor** (= spec S1) | `check_public_tree.py --history` must pass; scan Wave-1 diff/new files for forbidden tracked paths, raw world dumps in goldens, secrets, network calls in `gate.sh`; confirm formats/APIs unchanged | Read-only | **Pending** (§7) | Gate wires the same check as a stage; no safety report in-tree at log time. |
| **Verifier** (= spec V1) | Full `scripts/gate.sh` end-to-end on settled tree; stage table verbatim; PASS requires exit 0; go/no-go for Wave 2 | Fixes nothing; reports to integrator | **Pending** (§7) | — |
| Integrator (main agent, not counted as a wave agent) | Phase-0 quiescence + re-verify snapshot; cargo queue; independent rebuild/retest (plan gate #5); PROGRESS.md wave-log row; countersign this log | — | **In progress** | `docs/PROGRESS.md:13-16` wave-log row still reads "in progress". |

**Planned but not launched at log time** (spec §6–7 roles; needed for exit,
§7): **T1** (full-build matrix), **T2** (smoke + goldens + adversarial),
**PERF2** (independent repeat + worldgen timing). Per the brief for this log
they are still outstanding, not done.

## 3. Verified results (per-crate test counts)

Source: **agent reports** (I1–I5/I7 implementer reports as relayed to D1).
D1 ran **no cargo** (per brief). The column "D1 spot-check" is a read-only
grep count of `#[test]` attributes in the current tree (excluding
`examples/`), adjusted for real `#[ignore]` attributes and `#[cfg(target_os)]`
tests that do not compile on Linux — it reconciles every reported count, but
a grep count is **not** a test run. Every row is therefore **UNVERIFIED
pending T1** (and finally V1), however well the arithmetic reconciles.

| Crate (root member) | Reported run | Reported ignored | D1 spot-check reconciliation | Status |
|---|---:|---:|---|---|
| `mc189-core` | 9 | 0 | 9 `#[test]` in `src/` — exact | UNVERIFIED (T1) |
| `mc189-java-math` | 9 | 0 | 9 — exact | UNVERIFIED (T1) |
| `mc189-nbt` | 4 | 0 | 4 — exact | UNVERIFIED (T1) |
| `mc189-world` | 18 | 0 | 18 — exact | UNVERIFIED (T1) |
| `mc189-worldgen` | 57 | 2 | `src/` has 59 `#[test]`; 2 real ignores (`structures.rs:1175,1193`, P0 salt-fit goldens) → 57 run. Plus 13 tests in `examples/golden_hash.rs` that only run via `--example golden_hash`/`--examples` (per that file's own docs) — not in the 57 | UNVERIFIED (T1) |
| `mc189-protocol47` | 38 | 0 | 38 — exact | UNVERIFIED (T1) |
| `mc189-assets` | 30 | 0 | 30 `#[test]` (25 `src/` + 5 `tests/fixture_install.rs`). A `#[ignore]` grep hit in that file is a doc-comment false positive (`tests/fixture_install.rs:21`), not an attribute | UNVERIFIED (T1) |
| `cascade-launcher` | 53 | 1 | 58 `#[test]` (56 `src/` + 2 `tests/launcher_logic.rs`); 4 are `#[cfg(target_os = "macos"/"windows")]` in `src/platform.rs` and don't compile on Linux; 1 real ignore (`patch_download.rs:484`, needs a reachable patch server) → 53 run + 1 ignored on Linux | UNVERIFIED (T1) |
| `mc189-render` | 31 | 0 | 31 — exact | UNVERIFIED (T1) |
| `mc189-sim` | 94 | 0 | 94 — exact | UNVERIFIED (T1) |
| `mc189-game` | 24 | 0 | 24 — exact | UNVERIFIED (T1) |
| `mc189-gui` | 29 | 1 | 30 `#[test]`, 1 real `#[ignore]` → 29+1 | UNVERIFIED (T1) |
| `mc189-anvil` | 12 | 1 | 13 `#[test]`, 1 real `#[ignore]` → 12+1 | UNVERIFIED (T1) |
| `mc189-registry` | 8 | 0 | 8 — exact | UNVERIFIED (T1) |
| `mc189-testutil` | 20 | 0 | 20 — exact | UNVERIFIED (T1) |
| `mc189-audio` | 27 | 0 | 27 — exact | UNVERIFIED (T1) |
| **Total (16 crates)** | **463 run** | **5 ignored** | 463 = sum of reported column (verified arithmetic by D1); 468 accounted test functions excl. `golden_hash` example tests | **UNVERIFIED (T1/V1)** |

Other workspace facts **IN-TREE VERIFIED by D1 at ~16:06 IST** (read-only):

- Root `Cargo.toml` `[workspace] members` lists exactly 16 crates
  (core, java-math, nbt, worldgen, world, assets, cascade-launcher,
  protocol47, render, sim, game, gui, anvil, registry, testutil, audio);
  `[workspace.package]` = edition 2021, license MIT, `rust-version = "1.74"`.
- `grep '^\[workspace\]$' crates/*/Cargo.toml` → **none** (0 TEMP tables;
  the only `[workspace]` hit is the root manifest itself). All 16 crate
  manifests contain `workspace = true` inheritance references.
- `crates/*/Cargo.lock` → **none**. Root `Cargo.lock` present at repo root.
- Orphan crate-local `target/` dirs: **8 remain** (see §5) — exit item 3
  ("0 orphan targets") is **not** met at log time.
- `scripts/gate.sh` exists and is executable; no authoritative gate run is
  recorded in-tree at log time (V1 pending), so "clippy/fmt/tests clean" for
  the workspace as a whole is **UNVERIFIED**, crate-reported counts aside.

## 4. Golden candidate baselines (CANDIDATE — not vanilla)

> **Candidate baselines, NOT vanilla goldens.** The terrain generator is
> unverified vs vanilla 1.8.9 (KD-2b, `KNOWN_DIFFERENCES.md:11`); every hash
> below freezes *current candidate output* so later changes are detected
> bit-for-bit. Source of truth in-tree: `crates/mc189-worldgen/examples/golden_hash.rs:8-15`
> ("These values are NOT vanilla goldens and must never be cited as 1.8.9
> behaviour until a differential harness compares…"). Hash spec v1:
> FNV-1a 64 over domain `mc189-golden-hash-v1` + blocks (y,z,x; id,meta) +
> biomes + heightmap (`golden_hash.rs:84-110`).

| Item | Value | Source / status |
|---|---|---|
| Empty chunk (`Chunk::new(0,0)`, all-air) | `0xc00e37e738ae6104` (`0xc00e_37e7_38ae_6104`) | **IN-TREE VERIFIED**: pinned `EMPTY_CHUNK_HASH` at `golden_hash.rs:139`, asserted at `:849-850`, cross-checked by the original author with an independent Python reimplementation (file doc :133-138). |
| User seed `new-world` = `-4731273322343239275`, chunk (0,0) | **NOT IN-TREE (GAP G1)** | Seed identity IN-TREE VERIFIED (user seed registry: `crates/mc189-testutil/src/seeds.rs:6,321-323,341`). The chunk-(0,0) hash value itself is recorded only in the I6/R1 agent reports relayed to D1; it appears in no repo file at log time. D1 did not run cargo to re-derive it. **T2 must re-derive and pin it** (documented CLI: `golden_hash --seeds -4731273322343239275 --radius 0 --csv`, `golden_hash.rs:70`). |
| User seed `fps-test-cr` = `3364116392406593341` (also the game default seed), chunk (0,0) | **NOT IN-TREE (GAP G1)** | Same as above. Seed verified at `seeds.rs:7,347`; spec §1.36 confirms it is the `play.rs` default seed. |
| User seed `fps-test-world` = `-3369461037977538742`, chunk (0,0) | **NOT IN-TREE (GAP G1)** | Same as above. Seed verified at `seeds.rs:8,351`. |

What is **not** on disk at log time (all IN-TREE VERIFIED absences):
`tests/golden/seeds.txt`, any `tests/golden/<slug>_dim0.golden.txt`-baseline
files, and `crates/mc189-worldgen/examples/golden_capture.rs` (I6's planned
testutil-`ChunkGolden`-format capture, spec §I6). The testutil library itself
is complete (`golden.rs` ChunkGolden v1, `seeds.rs` 11-seed registry incl.
the 3 user seeds, `sha256.rs`, `temp.rs` — per spec §1.33) but unused for
on-disk baselines so far. Exit item 4 therefore cannot be signed from the
repo at log time; this is the single largest evidence gap in Wave 1.

## 5. Known remaining gate items at log time

| # | Item | Owner | Evidence / status |
|---|---|---|---|
| 1 | `golden_hash.rs` fmt hunk | **F2** | Still open. File actively edited at log time (mtime 16:04 IST). Until `cargo fmt` is applied there, `cargo fmt --all --check` (exit item 2) stay at risk for this file. UNVERIFIED by cargo (D1 ran none). |
| 2 | Splash stale comment | **F2** | Still open per brief. D1 did not pinpoint the exact hunk in-tree (GAP G5). Candidates D1 noted while reading (not confirmed as *the* hunk): `crates/mc189-gui/src/lib.rs` module doc still describes the crate as providing only the font layer while `pub mod screens; pub mod splash;` now also exist; and `splash.rs:3-5` says "359 CRLF lines" vs `docs/HOME_SCREEN_SPEC.md` §3.3 "359 lines by splitlines() (358 by wc -l), 358 unique". F2/integrator to confirm which text is stale. |
| 3 | Count-255 inventory latent bug | Documented, separate ticket (not a Wave-1 fix) | **IN-TREE VERIFIED**: `crates/mc189-sim/src/inventory.rs:523-525` — manual `(existing.count + 1) / 2` with comment "at count == 255, count + 1 overflows u8 (debug panic / release wrap)". Reachable when a stack with `count == 255` is right-click split with an empty cursor. Logged here so Wave 2+ does not rediscover it; fix belongs to sim-mechanics work. (Deviation vs spec-I5 `div_ceil` plan — see §2/I5.) |
| 4 | Orphan crate-local `target/` dirs (~3.1 GB) | I1/I2 verify done; deletion still outstanding (integrator/safety to execute after root build confirmed) | **IN-TREE VERIFIED** by `du` at 16:06 IST: anvil 84M, audio 114M, game 1.3G, gui 217M, registry 20M, render 1.1G, sim 148M, testutil 57M. Blocks exit item 3. |
| 5 | `ChangeGameMode` packet missing from protocol47 | Found by pre-plan RM1 (`docs/PROGRESS.md:10`); **for Wave 61+** (multiplayer phase), not Wave 1 | **IN-TREE VERIFIED absence**: grep for `ChangeGameMode`/`change_game_mode` across `mc189-protocol47`, `mc189-sim`, `mc189-game` sources returns no packet definition. Recorded so the packet is not re-"discovered" as a Wave-1 defect. |
| 6 | (D1-added) I6 on-disk golden deliverables absent | I6 (reported) / T2 to re-derive + pin | §4/G1. Blocks exit item 4 sign-off from repo evidence. |
| 7 | (D1-added) FPS runbook absent; PERF numbers absent | I8 / PERF1+PERF2 | §2 G2/G3. Blocks exit item 5 sign-off from repo evidence. |

## 6. Decisions log

1. **Workspace unification approach.** All 16 crates are root-workspace
   members; every crate manifest inherits `edition`/`license`/`rust-version`
   via `*.workspace = true` from root `[workspace.package]` (2021 / MIT /
   1.74); TEMP per-crate `[workspace]` tables and crate-local `Cargo.lock`
   files are gone (0 found, §3); a single root `Cargo.lock` governs; no
   crate-local `[profile.*]` remains (root profile governs). Unified in two
   serialized batches (I1 playable-path lines, then I2 the rest) so the root
   manifest was never edited concurrently. Orphan `target/` deletion was
   deliberately *not* rushed: it waits until the root build is confirmed
   without them, and is still outstanding (§5.4).
2. **`dead_code` allow policy (at module declarations only).** IN-TREE
   VERIFIED at `crates/mc189-game/src/main.rs:8-20`. `#[allow(dead_code)]`
   sits on the `mod panorama;`, `mod panorama_gl;`, and `mod voxel;`
   declarations only — never inside those modules. **Removal conditions:**
   drop the panorama/panorama_gl allows when the main-menu wiring lands
   (Waves 26–35, per `docs/HOME_SCREEN_SPEC.md` §6.3 app-shell plan); drop
   the voxel allow when `play.rs` dedupes onto `VoxelWorld` (mechanics
   waves). The extra clippy allows on those two `mod`s
   (`needless_range_loop`, `field_reassign_with_default`,
   `manual_range_contains`) cover pre-existing test-code warnings in files
   the fix round did not own; drop them when those files' owners fix the
   test code. Rationale: modules are kept exercised by tests in the interim,
   and a future caller landing without removing the allow is a review catch,
   not silent rot — see decision 3 for why the compiler cannot enforce this
   automatically at MSRV 1.74.
3. **MSRV 1.74 lint/API constraints.** Root `rust-version = "1.74"`
   (IN-TREE VERIFIED parse, §3) is binding even though the local toolchain
   is newer: local passes ≠ MSRV-safe (spec §2.2). Allowed in Wave-1 fixes:
   `is_some_and` (1.70), unsigned `div_ceil` (1.73), `#[derive(Default)]` +
   `#[default]` (1.62). Forbidden: `is_none_or` (1.82) — the atlas
   `map_or(true, …)` sites (spec §I3: `atlas.rs` :359/:655 at spec time)
   must stay manual. **`#[expect]` is unavailable** (stabilized in Rust
   1.81; does not exist at 1.74), so temporary allowances must be `#[allow]`
   placed precisely (decision 2) and removed by hand when their condition
   clears — there is no `expect` to auto-warn when dead code revives.
   R3's MSRV audit is the enforcement point; its verdict text is GAP G4.
4. **Bit-identical optimization rule.** No Wave-1 (or later) optimization may
   change outputs: f64 operation order in noise/worldgen/sim never changes,
   no fast-math, and `golden_hash` FNV-1a candidate hashes must be
   bit-identical pre/post wave (`docs/PLAN_100_WAVES.md:41`, spec §2.1/§7).
   Perf auditors record numbers; any regression >5% must be explained or
   reverted. The sole intentional behaviour change in Wave 1 is I7's
   already-landed glow `apply_layer_state` TEXTURE0 fix (atlas MIN_FILTER
   applied on TEXTURE0 in both callers; lightmap keeps upload-time LINEAR) —
   a documented rendering correction, not an optimization. Expected Wave-1
   perf delta ≈ 0 except that filter correction (spec §7/P1).

## 7. Wave 2 readiness checklist

Readiness here means readiness to close Wave 1 and open plan Wave 2 (still
inside the Waves 1–5 Foundation phase). **Not** the pre-plan "Wave 2"
(H1–H3/M1 menu/gamemode agents in `docs/PROGRESS.md:10`) — that is a
different, earlier sequence whose work is already in the tree.

Still required before Wave 2 (all unchecked at log time unless noted):

- [ ] **F2** lands the `golden_hash.rs` fmt hunk and the splash-comment fix (§5.1–2).
- [ ] **T1** full matrix: workspace build/test (per-crate counts vs §3), clippy
      `-D warnings` workspace-wide, `cargo fmt --all --check`, `gate.sh --quick`.
      Any failure → defect ticket to the owning agent; T1 fixes nothing.
- [ ] **T2** smoke + goldens + adversarial: launcher smoke, `cascade
      --help/--version`, panorama/splash seeded vectors, `golden_hash
      --self-check` + `--empty-hash == 0xc00e37e738ae6104`, golden_capture
      twice → `diff -r` empty, baselines re-parse, gate unknown-flag exit 2,
      `check_public_tree.py --history`, corrupted-golden rejection (temp copy).
- [ ] **G1 closed:** 3 user-seed chunk-(0,0) candidate hashes re-derived,
      pinned in-tree (baselines and/or this log amended), labelled CANDIDATE.
- [ ] **PERF2** independent repeat of PERF1 (cold/warm variance) + worldgen
      timing (seed 42 radius 1; 3 user seeds radius 0; debug vs release;
      hashes identical across profiles). PERF1 numbers transcribed into the
      log (G3) and I8's runbook present (G2) so PERF2 can execute it as written.
- [ ] **Safety** (spec S1): public-tree `--history` PASS; no forbidden tracked
      paths/raw dumps/secrets/network in Wave-1 diff; formats frozen.
- [ ] **Verifier** (spec V1): full `scripts/gate.sh` on the settled tree,
      exit 0, stage table attached verbatim; go/no-go for Wave 2.
- [ ] **D2**: `TODO.md`/`KNOWN_DIFFERENCES.md` Wave-1 closures with evidence
      pointers (candidate goldens never upgraded to "vanilla"; MSRV note;
      texture-unit fix entry); PROGRESS.md wave-log row drafted for integrator.
- [ ] **Orphan `target/` dirs deleted** (§5.4) after root build confirmed
      without them (closes exit item 3).
- [ ] **Integrator** independent rebuild + retest (plan gate #5) and countersign
      of this log; only then Wave 2 launches.

Already in place (IN-TREE VERIFIED): spec (§2/S1), 16/16 unification with zero
TEMP tables/locks (§3), `scripts/gate.sh` on disk with the exit-0/1/2 contract,
`golden_hash` self-check harness with pinned empty hash (§4), splash wiring in
gui (§2/I2), game module declarations (§2/I7).

## Appendix — evidence snapshot (2026-12-14 ~16:06 IST, D1 read-only checks)

- Docs read in full: `docs/PLAN_100_WAVES.md`, `docs/PROGRESS.md`,
  `docs/waves/wave-01-spec.md`, `docs/HOME_SCREEN_SPEC.md` (688 lines;
  headings §§1–9 — provenance/legal model, panorama, logo+splash (§3.3:
  `texts/splashes.txt` is the real splash source), buttons/widgets, layout
  metrics, implementation plan, §7 screenshot-diff acceptance, verification
  commands, legal note). Home-screen *implementation* is Waves 26–35 work;
  Wave 1 touches it only via splash wiring (I2/I4) and the game `mod`
  declarations (I7). No home-screen behaviour is claimed by this log.
- `git log --oneline -1`: `b88b742` (unchanged by Wave 1). `git status`: 53
  entries (28 tracked files modified in `git diff --stat` scope + untracked
  crate dirs/docs/scripts listed in §2 artefacts).
- `du -sh crates/*/target`: anvil 84M, audio 114M, game 1.3G, gui 217M,
  registry 20M, render 1.1G, sim 148M, testutil 57M (~3.1 GB total).
- File mtimes: `gate.sh` 15:44, `wave-01-spec.md` 15:41, `splash.rs` 15:59,
  `golden_hash.rs` 16:04 (F2 still active at log time).
- Evidence gaps found by D1: **G1** I6 on-disk goldens + 3-seed chunk hashes
  absent (§4); **G2** `wave-01-fps-runbook.md` absent (§2/I8); **G3** PERF1
  numbers absent (§2/PERF1); **G4** R2/R3/R4/R9 verdict texts and I9/F1 scopes
  not recorded in-tree (§2); **G5** exact splash stale-comment hunk not
  pinpointed (§5.2). None of these were filled by invention; each is assigned
  an owner above.
