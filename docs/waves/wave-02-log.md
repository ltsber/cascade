# Wave 2 (Foundation hardening cont.) — Log

- **Wave:** 2 of 100 (`docs/PLAN_100_WAVES.md`, Waves 1–5 Foundation phase)
- **Spec:** `docs/waves/wave-02-spec.md` (Specifier W2-S1, 293 lines, on disk
  2026-12-14 16:46 IST)
- **Log date:** 2026-12-14 ~18:46 IST · **Author:** Docs Agent D1 (Wave 2)
- **Status at log time: IN PROGRESS — exit gate NOT met.** Remaining open
  items are listed in §5 and §7. Nothing in this log certifies integration;
  that is the Verifier's and then the integrator's independent rebuild
  (plan gate #5). The banner stays **IN PROGRESS until the Verifier** runs
  the full gate on the settled tree (exit item 1, §1).
- **Commits by Wave-2 agents:** none. `git log --oneline -1` is still
  `5e31f3f feat(wave1): foundation — unified workspace, clippy/fmt-zero gate,
  golden baselines`. `git status --short` at log time: modified
  `Cargo.lock`, `crates/mc189-game/src/{main,play,voxel}.rs`,
  `crates/mc189-sim/src/inventory.rs`, `crates/mc189-worldgen/Cargo.toml`,
  `docs/PROGRESS.md` (integrator-owned, pre-existing); untracked
  `crates/mc189-worldgen/examples/golden_capture.rs`,
  `crates/mc189-worldgen/tests/golden/`, `docs/waves/wave-02-{fps-runbook,
  perf1,spec}.md` (+ this log). All Wave-2 work is uncommitted
  working-tree state.

## How to read evidence in this log

| Tag | Meaning |
|---|---|
| `IN-TREE VERIFIED` | D1 read/grepped the file or ran a read-only shell check on 2026-12-14 ~18:46 IST (no cargo run by D1, per brief). |
| `AGENT-REPORTED` | Reported by the named agent, or relayed to D1 in the spawning (integrator) brief for this log. Not independently re-run by D1. |
| `UNVERIFIED` | No authoritative in-tree re-run yet. Cargo-shaped claims are UNVERIFIED by D1 unless a report file in-tree carries them (§4/PERF1); T1's PASS is agent-reported with no T1 file in-tree (GAP G6). |
| `PENDING` | Agent still running / verdict not yet in-tree at log time (T2, PERF2, R1–R4, RF3, D2, Safety, Verifier — any of these may land after this log). |
| `GAP Gn` | Evidence expected on disk was not found in-tree at log time. Wave-1 gaps G1–G3 (on-disk goldens, FPS runbook, PERF numbers) are **closed** by Wave-2 deliverables verified below (I6 §4.3, I8 §2, PERF1 §4); numbering continues at G6. |

Load-bearing input (spec §1 header): Wave 1 committed `5e31f3f`, gate PASS,
470 tests (`docs/PROGRESS.md:16`). The streaming design implemented by I1 is
`docs/waves/wave-01-perf2.md` §5 verbatim, plus Wave-2 clarifications
C1–C5 (spec §3), except C5 which was superseded in-wave (§6, decision 6).

## 1. Wave goal and exit gate

**Goal (spec §9 / plan Waves 1–5 exit): foundation hardening continues** —
streaming budget in `play.rs`, `voxel` dedupe onto `VoxelWorld`, the
count-255 inventory fix, orphan-target cleanup, focus/wake polish, golden
capture complementing the frozen FNV pin, `main.rs` allow audit + `-h/-V`,
and the FPS runbook — with the whole-repo gate still green.

**Exit gate (spec §9, all required; integrator signs — no
self-certification):**

1. `scripts/gate.sh` exit 0 on the settled tree (Verifier owns the run).
2. Workspace test/clippy/fmt green, **≥470 run reconciled, zero lost**
   (actual reconciled count at log time: **491 run**, §3).
3. **Streaming bounds (PERF2 §5.6.4, post-teleport): budgeted release
   `max_ms ≤ 60` and `hitches>50ms = 0`; budgeted debug `max_ms ≤ 250`
   with no frame ≥ 500 ms;** legacy (`CASCADE_STREAM_JOBS=0`) reproduces
   the predicted hitch (validates the probe); A/B settled
   `vertices_desired` equal at (6,3); idle-after-settle `jobs=0` windows.
   At log time PERF1's strict-data reading meets the release `max_ms`
   bound but misses `hitches=0` by single idle-window frames, and the
   debug bound is unproven under load — both verdicts
   **INCONCLUSIVE-contended**, not PASS (§4.1–4.2, GAP G10). Exit item 3
   therefore cannot be signed from in-tree evidence yet.
4. Startup centre-only synchronous fill (PERF2 evidence) — met in PERF1
   measurement (§4.2), subject to PERF2 repeat.
5. Parity: differential/fill pins green; voxel `dead_code` allow gone;
   post-I2 settled == I1 baseline (§4.1, §2/I2).
6. **255:** 128/127 pin green dbg+rel; KD#7 closed — code+pin in-tree
   (§2/I3), KD closure is D2's (still Open in file, §5).
7. Hygiene: 8 orphan `target/` dirs gone, root/`local-assets` intact —
   deletion IN-TREE VERIFIED (§2/I4), KD#9 closure is D2's.
8. Wake: bare PASS **or** integrator-signed exception + runbook normative
   — neither in-tree at log time (GAP G9).
9. Goldens: seeds (11) == REGISTRY, 3 baselines parse/reproduce, FNV
   unchanged (§4.3).
10. CLI/runbook: `-h/-V` → 0, `--bogus` → 2; allow audit merged; runbook
    PERF-run (PERF1 executed it, accelerated §4.2).
11. Public-tree OK; D1/D2 merged-ready; all R/T/PERF verdicts in-tree —
    **not met** (R/T2/PERF2/Safety/Verifier/D2 pending, §2/§5).

Frozen invariants for the whole wave (spec §2): FNV spec v1 and
ChunkGolden v1/`sha256_domain` frozen; no f64-order change in
noise/worldgen/sim, no fast-math — only deliberate behaviour changes are
I3 at `count==255`, I2's two degenerate alignments, I5 wake levers, and
I7 `-h/-V` spellings; MSRV 1.74 (`is_none_or` forbidden); public APIs
frozen (`VoxelWorld`/`RayHit`/`raycast`, `Inventory::click`,
`Chunk`/`ChunkStore`); streaming guardrails (play.rs only for I1, no
threads, no eviction, `LOAD_RADIUS`/fog/`REACH`/physics unchanged); no
commits/network/parallel cargo; no auto mouse-capture on launch.

## 2. Agent roster

Scope/files-owned are from the Specifier briefs (`docs/waves/wave-02-spec.md`
§§3–8). "Evidence pointer" = the in-tree artefact or §3/§4 result.

| Agent | Scope | Files owned | Status at log time | Evidence pointer |
|---|---|---|---|---|
| **W2-S1** Specifier | Per-agent briefs I1–I8, R1–R4, T1–T2, PERF1–PERF2, D1–D2, Safety, Verifier; frozen invariants; tree snapshot §1; clarifications C1–C5 | `docs/waves/wave-02-spec.md` (only deliverable) | **Done** | Spec file on disk (293 lines, mtime 16:46 IST). |
| **I1** Streaming budget | Budgeted pump in `play.rs` per PERF2 §5.4–5.6 + C1–C4: 3 nearest-first queues, priority prepare>generate>reprepare, centre-only startup, `prepare_chunk_now`, `cascade-stream`/`-settled` probe, scripted walk, pure helpers + tests | `crates/mc189-game/src/play.rs` only | **Done (code); execution evidence in PERF1 report** | Fields `play.rs:453-461`; `parse_stream_jobs` `:330-339` (C2), test `:1200-1212`; pump `:655-706`, rebuild `:614-645`, probe line `:844`, settled line `:1039` (PERF1 §2); walk targets `:31-38`, frames `:362-369`. Settled A/B oracle independently reproduced by PERF1 (§4.1). R1/T2 verdicts pending (below). |
| **I2** Voxel dedupe | `play.rs` onto `VoxelWorld` (delete `WorldAdapter`/`raycast_voxel`/`BlockHit`/`light_chunk`); voxel fill := play semantics; adopt `voxel::raycast` wholesale; differential tests; remove voxel allow in `main.rs` | `play.rs`, `voxel.rs`, `main.rs` (voxel-allow lines only) | **Done (code+tests in-tree); R2 verdict pending** | `play.rs:9 use crate::voxel::VoxelWorld`, field `:447`; grep in `crates/mc189-game/src` finds no `WorldAdapter`/`raycast_voxel`/`BlockHit`/`fn light_chunk`/`ensure_chunks` definitions (only a comment at `play.rs:971`). Fill `voxel.rs:73-102`; differential oracle `:247-314`; parity tests `:456-704` (§5 degenerate diffs). `main.rs:20-29`: `mod voxel;` carries no allow. |
| **I3** Inventory 255 fix (KD#7) | `(count+1)/2` → `count.div_ceil(2)` with change-at-255-only comment; remove `manual_div_ceil` allow iff clippy-clean; pins for 255 + sweep 0/1/2/3/254/255 | `crates/mc189-sim/src/inventory.rs` only (KD text = D2) | **Done (code+pin); KD#7 closure pending D2** | `inventory.rs:522-527` (take 128 / remain 127 comment + `div_ceil`); grep: no `manual_div_ceil` allow remains in the file. Pins: `right_pickup_half_ceil_255` `:1268-1277`, `right_pickup_half_ceil_sweep` `:1280-1303`; count-5 test untouched `:1242`. KD#7 still `Open` in `KNOWN_DIFFERENCES.md:25` (§5). |
| **I4** Orphan cleanup | Delete exactly the 8 crate-local `target/` dirs (~3.1 GB); never root `target/`, `local-assets/`, any `src/`; metadata+`--help` before/after | Nothing tracked (8 dir deletions) | **Done (deletion IN-TREE VERIFIED); post-delete smoke pending T2** | D1 `ls` at log time: all 8 `crates/mc189-{anvil,audio,game,gui,registry,render,sim,testutil}/target` absent; root `target/` present. No before/after `du` or metadata transcript in-tree (GAP G14). KD#9 still `Open` in file (§5). |
| **I5** Focus/wake polish | Ladder L0–L3 (baseline → `with_active/visible` → pre-frame `request_repaint` → `ViewportCommand::Focus`); land minimal set reaching ≥5 bare windows/40 s, else best-effort + signed exception; never auto-grab cursor | `play.rs` `run()` + wake lines in `new()`/`update()` only | **Code landed (L1+L2 kept, L3 rejected); bare outcome PENDING T2** | `request_repaint` kick in `new()` `play.rs:501-514`; `with_active(true).with_visible(true)` in `run()` `:1159-1164` with inert-on-X11 comment `:1152-1158`; L3 Focus explicitly rejected `:509-513` (§6). No L0–L3 lever table in-tree and PERF1's runs were all activated — bare PASS/signed exception absent (GAP G9). |
| **I6** Golden capture | Complement (never supersede) FNV pin: new `golden_capture` example (single-part stream freeze, header spec), worldgen dev-dep line, `tests/golden/seeds.txt` (11) + 3 user-seed candidate baselines (radius-1 cross, 5 chunks/file) | New `examples/golden_capture.rs`, worldgen `Cargo.toml` (dev-dep only), new `tests/golden/*` | **Done (artefacts in-tree); R3 recompute / T2 adversarial pending** | Example header spec `golden_capture.rs:1-97` (domains/streams/empty pins `:77-85`); 10 example tests `:660-1018`. `Cargo.toml:15-16` dev-dep. `tests/golden/seeds.txt` 11 entries (3 user + 8 synthetic/edge); 3 `<slug>_dim0.golden.txt` files, `generator default-candidate-wave02` (e.g. `fps-test-cr…:4`). FNV files not in `git status` modified list (untouched). §4.3. |
| **I7** Main audit + `-h/-V` | Rewrite `main.rs` allow policy comment + audit table; keep panorama allows (Waves 26–35), verify voxel allow gone; implement `-h`≡`--help`, `-V`≡`--version` with pure helpers + tests; all other CLI behaviour preserved | `crates/mc189-game/src/main.rs` only | **Done (code+tests); binary proof pending T2** | Policy comment `:8-22`; `mod voxel;` no allow `:28-29`; panorama/panorama_gl allows retained `:23-27`. Helpers `is_help_flag`/`is_version_flag` `:331-339`, wired in `real_main` `:347-354`; USAGE shows both spellings `:47-48`; tests `help_version_flag_aliases` `:488-502`, `usage_shows_both_alias_spellings` `:505-508`. |
| **I8** FPS runbook | Self-contained debug+release build/probe/env/activation/stationary+walk/startup/worldgen procedure; inlined PERF2 §1.2 activation (no `/tmp` dependence); numbers-only reporting | New `docs/waves/wave-02-fps-runbook.md` only | **Done; executed by PERF1** | Runbook on disk (617 lines). Caveat: written before I1 landed the same day, so its §3/§8 streaming rows still carry `PENDING-I1` tags — the runbook itself states "the code wins" (`:32-33`) and PERF1 re-verified the vars in code before use (`wave-02-perf1.md:29-31`). Tag refresh is an R4/D2 follow-up, not a D1 edit. |
| **F3** C5 fix | Fix R1's C5 finding: stop clearing `pending_reprepare` on centre jumps (Chebyshev >1 stranded already-meshed stale chunks); retain + re-sort instead; pin with regression tests | `play.rs` (fix-round scope set by integrator; cf. spec §5 FAIL→ticket flow) | **Reported done; fix IN-TREE VERIFIED; walk jobs-delta-0 AGENT-REPORTED (G13); re-review RF3 pending** | `retain_pending_reprepare` + rationale `play.rs:294-325`; rebuild call site `:626-629` marked "R1 fix, supersedes C5"; regression tests `pending_reprepare_retained_across_multi_chunk_teleport` `:1300-1321` and `pending_reprepare_retain_is_bounded_and_deduped` `:1324-1346`. PERF1 labels its jobs sequence "post-C5-fix actual" (`wave-02-perf1.md:92`). C5 ticket closed in code; KD/TODO transcription pending D2 (§5). |
| **R1** Reviewer (I1+I5) | PERF2 §5 fidelity (queues/priority/`prepare_chunk_now`/startup/C1–C5); probe A/B evidence; helper tests; I5 lever honesty | Read-only (+ scoped cargo) | **PENDING verdict** — its C5 finding is evidenced in-tree (F3 row); final PASS text not in-tree (GAP G7) | Finding artefact: `play.rs:294-325` comment attributes the retain fix to R1. No R1 report file in `docs/waves/` at log time. |
| **R2** Reviewer (I2+I7) | Per-function fate grep; light raw0 + raycast differential; post-I2 settled == I1 baseline; signatures unchanged; clippy without voxel `dead_code`; I7 audit/flag tests | Read-only | **PENDING** | No R2 report in-tree (G7). Artefacts under review are in-tree (§2/I2/I7). |
| **R3** Reviewer (I3+I6) | Hand-derive 255→128/127 + sweep; allow-removal clippy proof; independent recompute of one chunk's 7 SHA hashes from I6 header; seeds==REGISTRY; MSRV audit of all Wave-2 diffs | Read-only | **PENDING** | No R3 report in-tree (G7). |
| **R4** Reviewer (I4+I8) | Deletion exactness; runbook executable as written; I4/I8 owned no out-of-scope files | Read-only | **PENDING** | No R4 report in-tree (G7). PERF1 did execute the runbook (§4.2), which is part — not all — of R4's check. |
| **RF3** Re-reviewer (F3) | Re-review the C5 retain fix + its regression tests (spec §5: FAIL→fix→same-reviewer re-review) | Read-only | **PENDING** | No RF3 verdict in-tree (G7). Fix + tests in-tree (§2/F3). |
| **T1** Tester (full matrix) | Workspace build/test/clippy, `fmt --check`, `gate.sh --quick`, golden + smokes; per-crate counts vs baseline; ≥470 run, zero lost | Independent; fixes nothing | **Done — AGENT-REPORTED PASS** (fmt/test/clippy/build/golden/smokes, via integrator brief to D1); no T1 report file in-tree (GAP G6). D1 grep arithmetic independently reconciles the counts (§3) but is not a test run. | §3: 491 run = 470 + 21 new pins, zero lost. |
| **T2** Tester (streaming/parity/adversarial) | Independent walk A/B vs bounds + I1 oracle; 255 dbg+rel; `-h/-V` binary exits; capture-twice diff + corrupted-golden rejection; FNV/seed42 checks; orphans/root `--help`; gate bad-flag; `STREAM_JOBS` garbage clamps | Independent; fixes nothing | **PENDING** (still running at log time) | Partial evidence only: PERF1 cites T2 logs in `/tmp/opencode/t2w2/` second-hand (`wave-02-perf1.md:120-137` cross-check table). No T2 report in-tree; manual break/place click-test + bare wake check still owed (GAP G8). |
| **PERF1** Perf auditor 1 | Execute I8 runbook: idle medians vs Wave-1, streaming bounds + settle oracle, startup progression, debug spot-check; load-labelled, numbers only | Measure only; report file | **Done** | `docs/waves/wave-02-perf1.md` (217 lines) in-tree; raw logs cited at `/tmp/opencode/perf1w2/` (outside repo). Results §4. |
| **PERF2** Perf auditor 2 | Independent repeat (cold/warm, load-labelled); startup fill evidence; worldgen spot-check unchanged | Measure only | **PENDING** | No `wave-02-perf2.md` in-tree at log time (GAP G10). |
| **D1** Docs (= this log) | This wave log: goal/gate, roster, counts, streaming/perf/golden results, remaining items, decisions, Wave-3 readiness, evidence gaps | `docs/waves/wave-02-log.md` only | **Running (this file)** | — |
| **D2** Docs | `TODO.md` + `KNOWN_DIFFERENCES.md`: KD#7→Fixed, KD#8 voxel part→Fixed (panorama stays Open), KD#9→Fixed, KD#10 unchanged, KD#11+ only if evidenced; TODO Wave-2 section; PROGRESS row drafted in log for integrator | `TODO.md`, `KNOWN_DIFFERENCES.md` only | **PENDING** | At log time KD#7/#8/#9 still read `Status: Open` (`KNOWN_DIFFERENCES.md:25-27`, IN-TREE VERIFIED); `TODO.md` has no Wave-2 section (grep: no matches); `docs/PROGRESS.md` has no Wave-2 row (16 lines, Wave-1 row only). GAP G11. |
| **Safety** auditor | `check_public_tree.py --history` PASS re-run; diff/new-file scan (no assets/secrets/raw dumps/network); formats frozen; API breaks; no agent commits | Read-only | **PENDING** | No safety report in-tree (GAP G12). Gate wires the same check as a stage, but no Wave-2 gate run is in-tree either. |
| **Verifier** | Full `scripts/gate.sh` default mode on settled tree; stage table verbatim; PASS ⇔ exit 0; go/no-go to integrator | Fixes nothing | **PENDING** | Banner stays IN PROGRESS until this lands (§1). |
| Integrator (main agent, not counted as a wave agent) | Quiescence + cargo queue; independent rebuild/retest (plan gate #5); `PROGRESS.md` row; commit decision if gate passes | — | **In progress** | Head still `5e31f3f`; `PROGRESS.md` modified in-tree but contains no Wave-2 row yet. |

## 3. Verified results (test counts)

Sources: (a) **T1 AGENT-REPORTED PASS** — fmt/test/clippy/build/golden/smokes
(via integrator brief to D1; no T1 report file in-tree, GAP G6); (b) D1's
own read-only grep count of `#[test]` attributes in the current tree
(excluding `examples/`), adjusted for real `#[ignore]` attributes and
`#[cfg(target_os)]` tests that do not compile on Linux. D1 ran **no cargo**
(per brief), so the grep reconciliation proves the *inventory* arithmetic,
not execution; execution rests on T1 (agent-reported) pending the
Verifier's gate run.

| Crate (root member) | Run (Linux) | Ignored (real) | D1 spot-check reconciliation | Status |
|---|---:|---:|---|---|
| `mc189-core` | 9 | 0 | 9 `#[test]` — exact | T1 reported PASS; D1 grep ✓ |
| `mc189-java-math` | 9 | 0 | 9 (`tests/random_oracle.rs`) — exact | T1 reported PASS; D1 grep ✓ |
| `mc189-nbt` | 4 | 0 | 4 — exact | T1 reported PASS; D1 grep ✓ |
| `mc189-world` | 18 | 0 | 18 — exact | T1 reported PASS; D1 grep ✓ |
| `mc189-worldgen` | **64** | 2 | 66 `#[test]` in `src/`+`tests/` (59 src + 7 `tests/golden_baselines.rs`); 2 real ignores (`structures.rs:1175,1193`, P0 salt-fit) → 64 run. **Examples separate:** `golden_hash` 13 + `golden_capture` 10 = 23 example tests, not in the 64 | T1 reported PASS (incl. golden); D1 grep ✓ |
| `mc189-protocol47` | 38 | 0 | 38 — exact | T1 reported PASS; D1 grep ✓ |
| `mc189-assets` | 30 | 0 | 30. The one `#[ignore` grep hit is a doc-comment false positive (`tests/fixture_install.rs:21`), not an attribute | T1 reported PASS; D1 grep ✓ |
| `cascade-launcher` | 53 | 1 | 58 `#[test]`; 4 are `#[cfg(target_os = "macos"/"windows")]` in `src/platform.rs` (D1 verified: 2+2) and don't compile on Linux; 1 real ignore (`patch_download.rs:484`) → 53+1 | T1 reported PASS; D1 grep ✓ |
| `mc189-render` | 31 | 0 | 31 — exact | T1 reported PASS; D1 grep ✓ |
| `mc189-sim` | **96** | 0 | 96 — exact (94 Wave-1 + 2 new I3 pins) | T1 reported PASS; D1 grep ✓ |
| `mc189-game` | **43** | 0 | 43 = panorama 6 + panorama_gl 3 + main 11 + voxel 11 + play 12 — exact (24 Wave-1 + 19 new) | T1 reported PASS; D1 grep ✓ |
| `mc189-gui` | 29 | 1 | 30 `#[test]`, 1 real ignore (`font.rs:1013`) → 29+1 | T1 reported PASS; D1 grep ✓ |
| `mc189-anvil` | 12 | 1 | 13 `#[test]`, 1 real ignore (`reader.rs:1471`) → 12+1 | T1 reported PASS; D1 grep ✓ |
| `mc189-registry` | 8 | 0 | 8 — exact | T1 reported PASS; D1 grep ✓ |
| `mc189-testutil` | 20 | 0 | 20 — exact | T1 reported PASS; D1 grep ✓ |
| `mc189-audio` | 27 | 0 | 27 — exact | T1 reported PASS; D1 grep ✓ |
| **Workspace total (16 crates)** | **491 run** | **5 ignored** | 491 = sum of run column (verified arithmetic by D1); 500 test functions accounted = 491 run + 5 ignored + 4 non-Linux-cfg. Example tests (13+10) run only via `--example <name>`, outside the 491 | Execution: T1 AGENT-REPORTED PASS; final: Verifier PENDING |

**Reconciliation note (470 + 21 = 491, zero lost).** Wave-1 gate baseline
is 470 run (`docs/PROGRESS.md:16`). (The Wave-1 log §3 per-crate table sums
to 463 because it lists worldgen src-only at 57; the gate counts the
7 `golden_baselines` integration tests as well — spec §2.7 baseline note —
463 + 7 = 470.) Wave 2 adds exactly 21:

- `mc189-game` **+19**: `play.rs` 0→12 (parse table, sort×2, dedup×2,
  desired-square, neighbours8, queues-pending, reprepare-retain×2,
  walk-frames, walk-height — `play.rs:1199-1367`); `voxel.rs` 6→11
  (+5: normal-air differential, tie-break, start-inside deliberate diff,
  degenerate guards deliberate diff, sky-fill parity — `voxel.rs:456-704`);
  `main.rs` 9→11 (+2: flag aliases, USAGE spellings — `main.rs:488-508`).
- `mc189-sim` **+2**: `right_pickup_half_ceil_255`, `right_pickup_half_ceil_sweep`
  (`inventory.rs:1268-1303`).
- All other crates unchanged; D1's `git diff` grep shows **no removed
  `#[test]`** in any Wave-2-touched file (the Chebyshev/C5 item below is
  a behaviour replacement inside new Wave-2 tests, not a baseline
  retirement — `play.rs` had zero tests at HEAD `5e31f3f`).

Example tests (not in the 491): `golden_hash` 13 (Wave-1, unchanged) +
`golden_capture` 10 (new I6: empty-chunk pins, allocated-section pin,
generated-chunk recompute from header, presence-mask, 11-seed registry,
user-only 3-file capture, seed-override slug, determinism, CLI parse×2 —
`golden_capture.rs:660-1018`).

## 4. Streaming, perf, and golden results

### 4.1 Streaming walk: A/B oracle, bounds data-vs-verdict

All numbers in this subsection are from the in-tree PERF1 report
(`docs/waves/wave-02-perf1.md` §§2,4–5), which executed the I8 runbook
(activated runs, `DISPLAY=:0`, default seed, post-F3 binaries:
release `84d98173c8f1…`, debug `bb1e01b9f971…`, both newer than
`play.rs` mtime 18:16:58 — `wave-02-perf1.md:22-31`). T2's independent
runs are cited there second-hand from `/tmp/opencode/t2w2/` (T2's own
report is still PENDING, GAP G8).

**Settled oracle — exact match (the convergence proof).** Budgeted
(default jobs=1) settled lines, release PERF1 run (`wave-02-perf1.md:94-107`):

| Settle | at_frame | loaded/prepared | vertices_desired | Oracle | jobs_total (cum.) |
|---|---|---|---|---|---|
| spawn (0,0) | 142 | 49/49 | 369012 | 369012 ✓ | 142 |
| (1,0) tp@180 | 205 | 56/56 | 326624 | 326624 ✓ | 168 |
| (2,0) tp@420 | 445 | 63/63 | 303104 | 303104 ✓ | 194 |
| (3,3) tp@660 | 742 | 88/88 | 276472 | 276472 ✓ | 277 |
| (6,3) tp@900 | 967 | 109/109 | 282072 | 282072 ✓ | 345 |

- All five `vertices_desired` equal the brief oracle exactly; final
  loaded/prepared 109/109; tail windows `jobs=0` idle ×2+ ✓.
- **A/B:** legacy (`JOBS=0`) settles synchronously at the teleport frame
  with final-centre `vertices_desired=282072`, equal to budgeted ✓ (the
  §8.2 criterion). PERF1 reports as observed — not as a gate failure —
  that legacy intermediate settles read +32 vertices higher
  (326656/303136/276504) at (1,0)/(2,0)/(3,3); final-centre equality is
  the criterion and it holds (`wave-02-perf1.md:133-137`). R1/PERF2 to
  confirm this reading.
- **Cross-run determinism:** PERF1 release, PERF1 debug, T2 default and
  T2 repeat budgeted runs converge to the identical
  `vertices_desired` sequence, identical `at_frame` sequence
  (142/205/445/742/967) and identical cumulative `jobs_total`
  (142/168/194/277/345) — budgeting changes timing only
  (`wave-02-perf1.md:128-132`). These are the post-F3 (retain) numbers;
  the agent-reported F3 "jobs delta 0" against the pre-fix walk has no
  in-tree pre/post table (GAP G13).
- Settle latencies (jobs=1): straight crosses 25 frames (inside the
  PERF2 §8.2 "explain if >30 frames" note), diagonal-ish 82, multi-chunk
  67 (`wave-02-perf1.md:104-107`).

**Bounds: data vs verdict (contended labels kept).**

| Run (PERF1 report §2/§4) | Load 1-min before→after | Post-teleport worst `max_ms` | Post-tp hitches>50 | Verdict vs §5.6.4 |
|---|---|---|---|---|
| PERF1 release budgeted (`stream_rel`, 43 windows) | 3.20 → 2.41 (io 8.30→8.97) | 55.8 (≤60 ✓) | **1** — window 32, an idle settled window with `jobs=0` (`max_ms=55.8`); every jobs-bearing window ≤44.6 with 0 hitches | **INCONCLUSIVE-contended (not PASS):** `load_before=3.20 ≥ 3` honesty rule; strict `hitches=0` misses by one idle system frame |
| T2 release budgeted (`p1_rel_default`, cited by PERF1) | 1.50 → 2.63 | 53.0 (≤60 ✓) | **2** (w6 teleport window 53.0×1 + w31 idle 51.0×1); teleport maxes 46.1/27.4/53.0/42.3 | Independently clean load label, same single-frame pattern (51–56 ms system excursions in both auditors) |
| T2 release legacy (`JOBS=0`) | 2.31 → 2.08 | 896.9 | 5 (1/tp window + idle) | **Probe validated:** straight crosses 369.9/329.1 ms single frames (≥200 predicted ✓), diagonal 896.9, multi 757.6; w1 drain 2257.9 ms |
| T2 repeat budgeted (overlapped PERF1 idle) | 2.21 → 3.20 | 88.3 | 25 | Competitor-contended both ways — do not use for bounds |
| PERF1 debug budgeted (`stream_dbg`, 70 windows, 180 s) | 7.75 → 11.15 (io 5.88→9.36) | **301.0** (>250 ✗) | 222 (expected: each debug prepare ≈116 ms > 50 ms; debug bound is carried by `max_ms`) | **INCONCLUSIVE-contended:** w8 multi-chunk teleport 301.0 ms under heavy load; "none ≥500" holds ✓; settle identical to release (final `stream_ms_total` 35821.4 vs 5076.2 ms, ~7×); clean re-run owed |

No debug-legacy run and no `JOBS=2` run appear in the PERF1 report, so
the debug half of "legacy validates probe" and the jobs=2 column of the
I1 matrix rest on I1's agent report only (GAP G10). Manual
break/place immediacy (incl. border) has code-path evidence
(immediate unbudgeted `prepare_chunk_now`, `play.rs:600-608,739-744`)
but the manual click-test is still owed by T2 (§5).

### 4.2 PERF1 idle + startup (Wave-1 comparison)

From `wave-02-perf1.md` §§1,3,5 (activated runs; window 1 excluded):

| Metric | Wave-1 reference (PERF2 §5/App.A) | Wave-2 PERF1 | Reading |
|---|---|---|---|
| Idle release median (excl. w1) | 59.9 / 60.0 (PERF2 ×2); 59.6 recomputed (PERF1) | **59.95** (`idle_rel2`, 29 windows/28 excl. w1, mean 59.72, min–max 57.2–60.3, `avg_ms` median 16.69) | **PASS (T1):** inside Wave-1 band, at the 60 Hz vsync ceiling — no settled-state tax from streaming. The overlapping first attempt (`idle_rel`, median 44.1) is labelled CONTENDED (two cascades on 4 cores) and excluded, not averaged |
| Settled idle state | `loaded=49 prepared=49 vertices~=369012` every window | `49/49/369012` every w2+ ✓ (w1 transient 512872 excluded per runbook) | Comparability contract holds |
| Idle debug median | 58.6 (PERF2) | not re-measured (PERF1's debug run was streaming-shaped) | — (PERF2 repeat item) |
| Startup sync term (release) | residual 1.18–1.27 s (sync 49-chunk burst in `PlayApp::new`) | **0.021 s** (t_atlas 0.165 s, t_first 3.253 s, first-window avg 25.56 ms) + budgeted fill to first settle `at_frame=142` (t≈3.735 s) | **PASS (T3):** ~98% collapse; centre-chunk-only sync confirmed. Old residual formula no longer isolates a burst post-I1 (w1 contains the fill: 119 jobs) — reading per runbook §6.2 |
| Straight-cross hitch (legacy, measured in-game for the first time) | predicted ≈284 ms rel / ≈1.94 s dbg single frame (PERF2 §5.3, unmeasured) | T2 legacy0 release single frames 369.9 / 329.1 ms | Prediction validated (same order); probe trustworthy |

### 4.3 Goldens (I6 candidate baselines + frozen FNV)

> **Candidate baselines, NOT vanilla goldens.** The terrain generator is
> unverified vs vanilla 1.8.9 (KD-2b, `KNOWN_DIFFERENCES.md:11`); the I6
> files freeze current candidate output, labelled
> `generator default-candidate-wave02` in every file header. Same
> standing as the Wave-1 FNV candidate hashes (`wave-01-log.md` §4).

| Item | Value / location | Source / status |
|---|---|---|
| FNV spec-v1 pin (frozen, untouched) | domain `mc189-golden-hash-v1`, empty chunk `0xc00e37e738ae6104` (`golden_hash.rs:139` per Wave-1 log §4); seed-42 r2 debug/release diff-empty, SHA `5cf47cac…` (PERF2 Wave-1 §4) | **IN-TREE VERIFIED untouched:** neither `golden_hash.rs` nor `tests/golden_baselines.rs` appears in this wave's `git status` modified list. Re-derivation in Wave 2 is T2's (PENDING); "on conflict FNV wins" (`golden_capture.rs:17-20`) |
| I6 baselines | `crates/mc189-worldgen/tests/golden/{new-world,fps-test-cr,fps-test-world}_dim0.golden.txt` (34/34/37 lines; 5 cross chunks each, `z,x` order, per-section hashes + `presence_mask=0x001f` in the inspected file) | **IN-TREE VERIFIED present**; header example `fps-test-cr_dim0.golden.txt:1-5`. Distinct frozen values per chunk/section (e.g. fps-test-cr (0,0) `terrain_hash=3fa2bfc7…`) — full tables are the files themselves, not transcribed here |
| Seeds registry | `tests/golden/seeds.txt`: 3 user (`new-world -4731273322343239275`, `fps-test-cr 3364116392406593341`, `fps-test-world -3369461037977538742`) + 8 synthetic/edge = 11 lines | **IN-TREE VERIFIED** (`seeds.txt:2-13`); equality with testutil REGISTRY is pinned by example test `committed_seeds_file_is_the_11_entry_registry` (`golden_capture.rs:841`) — execution AGENT-REPORTED via T1 |
| Frozen SHA definition | Single-part streams; domains `mc189/chunk/{terrain,chunk,storage,biome,heightmap,section,features,structures}`; empty features/structures use zero parts; empty-chunk pins for all seven hashes + one allocated-section pin | `golden_capture.rs:24-85` (header is the spec R3 recomputes from) |
| Reproduce / corrupt checks | Deterministic rebuild pinned by example test (`build_golden_is_deterministic`, `:982`); capture-twice external `diff -r` + corrupted-golden rejection (temp copy) | Example-test execution AGENT-REPORTED via T1; external diff/corruption evidence is T2's (PENDING, GAP G8) |

This closes Wave-1 gap **G1** (I6 on-disk deliverables absent at Wave-1
log time): capture tool, seeds file, and 3 baselines now exist in-tree.

## 5. Remaining / known items at log time

| # | Item | Owner | Evidence / status |
|---|---|---|---|
| 1 | **C5 ticket — CLOSED by F3 in code, KD/TODO transcription pending D2.** C5 (clear `pending_reprepare` when Chebyshev(old centre, pc) > 1) was superseded by retain+re-sort after R1 showed clearing strands already-meshed chunks whose borders changed (the rebuild scan only re-queues unmeshed chunks). | F3 done; **D2** to transcribe | Fix + rationale `play.rs:294-325` ("R1 fix, superseding Wave-2 C5" `:295-296`); call site `:626-629`; regression tests `:1300-1346`. No KD entry exists for C5 yet and `TODO.md` has no Wave-2 section — D2 owns the record (GAP G11). The spawning brief's "F3 jobs delta 0 in walk timing" is agent-reported with no in-tree pre/post table (GAP G13); post-fix `jobs_total` sequence is in §4.1 |
| 2 | **KD#7 → Fixed pending D2.** Code fix + pins landed (128/127 at 255, sweep, allow removed); KD file still says `Status: Open` and cites the old `:523-525` manual formula. | I3 done; **D2** | `inventory.rs:522-527,1268-1303`; `KNOWN_DIFFERENCES.md:25` (stale, IN-TREE VERIFIED). D2 brief: Fixed record, entry retained, never deleted |
| 3 | **KD#8 voxel part → Fixed annotation pending D2; panorama part stays Open.** Voxel allow + `manual_range_contains` gone via dedupe; panorama/panorama_gl allows correctly retained until Waves 26–35 wiring. | I2/I7 done; **D2** | `main.rs:8-29`; `KNOWN_DIFFERENCES.md:26` still `Open` (stale for the voxel part) |
| 4 | **Orphan targets deleted; KD#9 → Fixed pending D2.** All 8 dirs absent (D1 `ls`-verified), root `target/` intact; KD file still says `Open` with the pre-deletion `du` table. | I4 done; **D2** | §2/I4. Post-delete `cargo metadata`/`--help` transcript not in-tree (GAP G14) — T2/Verifier smoke owed |
| 5 | **KD#10 unchanged (Wave 61+).** `ChangeGameMode` packet still absent by design; D2 brief explicitly leaves it Open. | D2 (no-op) / Wave 61+ | `KNOWN_DIFFERENCES.md:28` |
| 6 | **Manual click-test pending T2:** break/place (incl. chunk-border) same-frame visibility + edited chunk absent from pending queues next stream line; I5 bare-launch wake check (≥5 windows/40 s bare, or signed exception). | **T2** (then integrator sign-off if exception needed) | Code paths in-tree (`play.rs:600-608,739-744,501-514,1159-1164`); no manual/bare evidence in-tree (GAP G8/G9). PERF1's runs were all activated per runbook §4.2 |
| 7 | **PERF2 pending:** independent repeat (cold/warm, load-labelled), clean-window debug bounds re-run (≤250, none ≥500), release `hitches=0` clean demonstration or honest miss, debug-legacy + jobs=2 matrix cells, idle debug median, worldgen spot-check. | **PERF2** | No `wave-02-perf2.md` in-tree; PERF1 verdicts INCONCLUSIVE-contended (§4.1–4.2, GAP G10) |
| 8 | **Dedupe degenerate raycast diffs — accepted by design.** Normal eye-in-air finite rays agree **exactly** with former play (incl. lowest-axis ties); the only diffs are (a) start-inside-voxel normal: former fixed `[0,1,0]` vs voxel dominant-axis-negated (coincide for downward rays, the only gameplay-adjacent case), and (b) finiteness guards: huge/tiny dir rescaling, NaN origin/dir, non-finite/negative `max_dist`. Each is pinned as DELIBERATE against a transcribed former-play oracle. | I2 done; **R2** to confirm | `voxel.rs:247-314` (oracle), `:456-554` (exact/tie), `:557-597` (start-inside diff), `:600-663` (guard diffs). Sky-fill diff is raw-0-only (hand-made chunks; generated chunks store `effective_top+1`): `:73-102,666-704` |
| 9 | **Chebyshev test retirement reconciliation.** No Wave-1-baseline test was retired: `play.rs` had zero tests at HEAD, and D1's diff grep shows zero removed `#[test]`s. The C5-clear expectation existed only inside I1's first (uncommitted) cut; F3 replaced it with two retain tests (`play.rs:1300,1324`), both counted in play's +12 and in the 470+21 reconciliation (§3). If a C5-clear test ever existed on a working branch, it never entered the T1 baseline, so the count is unaffected either way. | D1 (this note); R1/RF3 to confirm | `git diff` test-removal grep empty (§3); C5 history preserved in comments `play.rs:294-310,1301-1305` |
| 10 | **Runbook PENDING-I1 tags stale.** I8 wrote the runbook before I1 landed; §3/§8 rows still say PENDING-I1 although the vars are in code and PERF1 used them successfully. | R4 / D2 follow-up | `wave-02-fps-runbook.md:23-33,132-134,420-425`; PERF1 re-verification `wave-02-perf1.md:29-31`. Code-wins rule already stated in runbook |
| 11 | **All review/test/safety/verifier verdicts pending** (R1–R4, RF3, T2 final, Safety, Verifier) — exit items 1/3/8/11 cannot be signed. | Respective agents; integrator last | §2 roster; GAPs G7/G8/G12 |

## 6. Decisions log

1. **Streaming queues + budget defaults (I1, PERF2 §5 verbatim + C1–C4).**
   Three deduped nearest-first queues around `stream_center` (ascending
   squared distance, ties `(dz,dx)`, i64 widening, `contains` dedup —
   `play.rs:449-478`); rebuild only on centre change with gen-retain
   **and** prepare-retain to the desired 7×7 (C1, `:614-645`); pump
   priority prepare > generate > reprepare, one job each, **no**
   neighbours-loaded gate (settled meshes converge via the gen-scan
   reprepare enqueue, `:647-706`); startup = synchronous centre chunk
   only + progressive fill (`:523-557`); edits immediate and unbudgeted
   via shared `prepare_chunk_now` (`:600-608`), queue-coherent.
   Budget parse (C2, `:330-339`): None/empty/non-numeric → 1 (default),
   `"0"` → legacy-unlimited drain (A/B baseline, not a user mode),
   `1..=8` as-is, `>8` → 8. Probe counters: per-window max/hitches/jobs/
   stream_ms reset every 120 frames, cumulative totals separate (C3,
   `:468-478`); walk teleports at frames 180/420/660/900 with C4 heights
   (`>0 → h+2.0`, `==0 → 74.0`, `:341-369`). Guardrails held: no threads,
   no eviction, `LOAD_RADIUS`/fog/`REACH`/physics unchanged (spec §2.5).
2. **Voxel-as-owner (I2 dedupe).** `play.rs` owns `world: VoxelWorld`
   (`play.rs:447`); generation/break/place/collision route through
   `load_chunk`/`is_loaded`/`block`/`set_block`; former play-side
   `WorldAdapter`, `raycast_voxel`+`BlockHit`, `light_chunk`,
   `ensure_chunks`, `prepare_chunk_at` deleted (grep-verified absence).
   `voxel::raycast` adopted wholesale; private sky fill aligned to
   former play semantics (`start = raw.min(256)`, no 63-case —
   `voxel.rs:73-102`), the **only** private-API change, flagged for R2.
   Public signatures frozen. Settled behaviour preserved bit-for-bit
   (fill differs only on raw 0, which the generator never stores;
   raycast differs only in the two accepted degenerate classes, §5.8).
3. **`div_ceil` behaviour-change scope (I3, KD#7).** Deliberate,
   documented CHANGE at `count == 255` **only**: old u8 `(count+1)/2`
   overflowed (debug panic / release wrap→`split(0)` no-op); new
   `count.div_ceil(2)` (MSRV 1.73, allowed) takes **128**, leaves
   **127**; counts 0..254 bit-identical. Comment states the scope at
   the call site (`inventory.rs:522-527`), covering pins at 255 and
   sweep 0/1/2/3/254/255 (`:1268-1303`). `#[allow(manual_div_ceil)]`
   removed (grep-verified absent) — clippy-cleanliness execution is
   T1 agent-reported.
4. **L2 repaint mechanism + L3 rejection (I5).** Landed: L1
   `with_active(true).with_visible(true)` kept as intent for supported
   platforms (`play.rs:1159-1164`, comment notes X11-unsupported and
   eframe's hidden-until-first-paint, `:1152-1158`) and L2 pre-frame
   `cc.egui_ctx.request_repaint()` in `new()` (`:501-514`) — the
   in-code comment calls L2 "the load-bearing wake lever" (egui repaint
   callback → event-loop proxy → `request_redraw`, independent of
   expose/focus). **L3 `ViewportCommand::Focus` rejected** in code:
   processed only after first paint, races X11 visibility, steals
   focus, and PERF2's stall persisted with the window already active
   (`:509-513`). No auto cursor capture (capture stays click-only).
   D1 honesty note: no bare-ladder measurement table is in-tree, so
   "L2 works bare" is **UNVERIFIED** pending T2's bare/manual check
   (GAP G9); if bare still fails ≥5 windows/40 s, spec requires
   best-effort L1+L2 (landed) + integrator-signed exception + D2 KD.
5. **`dead_code` policy update — voxel allow removed (I2/I7).**
   `main.rs:8-22` now states: panorama/panorama_gl allows stay (no
   non-test caller until Waves 26–35 menu wiring; extra clippy allows
   cover panorama_gl test-code warnings only, dropped when its owner
   fixes them); "`voxel` needs no allow: live code since the Wave-2
   `play.rs` dedupe, its former `manual_range_contains` allow removed
   with the dedupe (clippy stays clean without it)" — D1 grep confirms
   neither attribute remains on `mod voxel` (`main.rs:28-29`; the only
   `manual_range_contains` hit is the comment itself). Policy shape
   unchanged from Wave 1: allows at `mod` declarations only, hand-
   removed when their condition clears (no `#[expect]` at MSRV 1.74).
6. **C5 superseded by retain (F3/R1) — queue-clearing rejected.**
   Clearing `pending_reprepare` on Chebyshev > 1 centre jumps (adopted
   from PERF2 §5.4.7 as clarification C5) was **wrong**: the rebuild
   prepare-scan only re-queues *unmeshed* chunks, so a cleared entry
   for an already-meshed chunk with a changed border was stranded
   stale forever while `vertices_desired` could still look settled.
   Replacement: retain + re-sort nearest-first (`play.rs:294-325`).
   Bounded, not a leak: entries are added only by the gen path for
   loaded already-meshed neighbours via deduped sorted-insert and
   removed when pumped/dequeued by `prepare_chunk_now`, so the queue
   is always a subset of the loaded-meshed set; settle detection then
   certifies the formerly-dropped reprepares actually executed
   (hence post-fix `jobs_total`, §4.1). Pinned by two regression tests
   (`:1300-1346`).
7. **Goldens complement, never supersede (I6, spec decision D-c).**
   The landed FNV dual pin stays frozen and wins any conflict; the new
   `ChunkGolden` v1 + `sha256_domain` files add per-section hashes,
   `presence_mask`, and the seven fenced hashes Waves 16–25 need.
   New freeze this wave: **single-part streams** (`parts=&[bytes]`),
   zero parts only for empty features/structures
   (`golden_capture.rs:51-70`), with empty-chunk SHA pins in the
   example header/tests so an ambiguous stream would have stopped I6
   rather than baked in (§4.3).
8. **Serialization + scope decisions carried from spec §10:** D-a
   I1→I2→I5 serialized on `play.rs` (I1 walk numbers = I2 parity
   oracle; post-I2 settled equality is evidenced in §4.1 across
   auditors); D-b I7 absorbs CLI `-h/-V`, I8 = runbook only; D-d
   panorama allows stay for Waves 26–35; D-e the 255 fix is a
   documented change, not a preservation fix; D-f no eviction, no
   threads, no fog/`LOAD_RADIUS` changes, no auto-capture — Wave 2
   removes freezes, not features.

## 7. Wave 3 readiness checklist

Readiness means readiness to close Wave 2 and open plan Wave 3 (still
inside the Waves 1–5 Foundation phase, `docs/PLAN_100_WAVES.md:57-62`:
"one command builds/tests the whole repo clean"). Waves 3–5 continue
the remaining foundation items; only after the Waves 1–5 exit is met
does the plan transition to Waves 6–15 Renderer quality
(`PLAN_100_WAVES.md:64-70`: per-chunk GPU hardening, registry/model
join, cullface meshing, transparency, liquids, sky/clouds/fog,
particles, screenshot-diff harness). Wave 3 must not jump the phase
gate, and must carry forward Wave 2's freezes: FNV spec v1,
ChunkGolden v1 single-part stream definition, streaming queue
semantics (incl. C5-superseded retain), `VoxelWorld` as chunk-store
owner, and the never-delete KD rule.

Still required before Wave 3 (all unchecked at log time unless noted):

- [ ] **R1–R4 + RF3 verdicts in-tree** (C5 re-review, dedupe fate,
      255 hand-derivation + SHA recompute + MSRV audit, deletion/
      runbook checks); FAIL → owner fix → same-reviewer re-review.
- [ ] **T2 final report:** independent walk A/B vs §5.6.4 + I1 oracle,
      255 dbg+rel spot-run, `-h/-V`→0 / `--bogus`→2 binary proof,
      capture-twice diff-empty + corrupted-golden rejection, FNV
      empty-hash/seed42 checks, orphans-absent + root `--help`,
      `STREAM_JOBS` garbage clamps — **and the manual click-test**
      (border break/place same-frame) + **I5 bare wake check**.
- [ ] **PERF2 clean repeat:** release `hitches=0` demonstrated in a
      quiet labelled window or honestly ticketed; debug ≤250/none≥500
      clean; debug-legacy + `JOBS=2` cells; debug idle median;
      worldgen spot-check; §4.1's loaded labels carried forward
      (never average contended+clean).
- [ ] **Bounds adjudication:** if clean re-runs still show single
      idle-window 51–56 ms excursions against `hitches=0`, the
      integrator (not the perf agents) decides PASS/exception —
      PERF1's INCONCLUSIVE-contended labels stand until then.
- [ ] **D2 landed:** KD#7→Fixed (128/127 pin), KD#8 voxel→Fixed
      annotation (panorama stays Open), KD#9→Fixed, KD#10 unchanged,
      C5/F3 record + any evidenced KD#11 (I5 remainder if bare fails,
      streaming-fill transients) with severity+pin; `TODO.md` Wave-2
      section; runbook PENDING-I1 tag refresh.
- [ ] **Safety:** public-tree `--history` PASS re-run + diff scan.
- [ ] **Verifier:** full `scripts/gate.sh` exit 0 on the settled tree,
      stage table transcribed; banner flips only then.
- [ ] **I5 disposition:** bare PASS (≥5 windows/40 s) recorded, or
      integrator-signed exception citing L1+L2 best-effort + runbook
      normative — one of the two must be in-tree.
- [ ] **Integrator:** independent rebuild + retest (plan gate #5),
      `PROGRESS.md` Wave-2 row (agents launched cum., gate result,
      headlines), countersign of this log; only then Wave 3 launches.

Already in place (IN-TREE VERIFIED unless noted): spec (W2-S1);
streaming pump + probe + walk (I1) with PERF1-measured settled oracle
equality and startup collapse (§4.1–4.2); voxel dedupe + differential/
fill pins (I2); 255 fix + pins (I3); 8 orphan targets deleted (I4);
L1+L2 wake code with L3 rejected in-code (I5, bare outcome pending);
golden capture tool + seeds + 3 candidate baselines (I6, §4.3);
`-h/-V` helpers/tests + allow audit (I7); runbook executed by PERF1
(I8); C5 retain fix + regression tests (F3); T1-reported full-matrix
PASS with 491-run reconciliation by grep arithmetic (§3).

## Appendix — evidence snapshot (2026-12-14 ~18:46 IST, D1 read-only checks)

- Docs read in full: `docs/waves/wave-02-spec.md`,
  `docs/waves/wave-01-log.md`, `docs/PROGRESS.md`,
  `docs/waves/wave-01-perf2.md` (§5 load-bearing, whole file read),
  `docs/waves/wave-02-perf1.md`, `docs/waves/wave-02-fps-runbook.md`,
  `KNOWN_DIFFERENCES.md` (#7–10 in the Wave-1 table),
  `docs/PLAN_100_WAVES.md` (phases/template), `TODO.md` (Wave-2 grep:
  none). Code read/grepped: `play.rs`, `voxel.rs`, `main.rs`,
  `inventory.rs` (relevant ranges), `golden_capture.rs` (header +
  test inventory), golden `seeds.txt` + one baseline header. No cargo
  run by D1.
- `git log --oneline -1`: `5e31f3f` (unchanged by Wave 2). `git status`:
  7 modified tracked files + 5 untracked entries (header list; this log
  is the 6th untracked addition). `git diff --stat` scope: game
  main/play/voxel, sim inventory, worldgen Cargo.toml, Cargo.lock,
  PROGRESS.md.
- Orphan check: all 8 crate `target/` dirs absent (`ls` errors);
  root `target/` present. Test inventory: per-crate `#[test]` grep
  (§3 table) — 500 functions accounted (491 run + 5 ignored + 4
  non-Linux cfg); examples 13 + 10.
- Evidence gaps found by D1 (Wave-1 G1–G3 closed this wave; G4/G5 were
  Wave-1-scoped and are superseded by the G7/G6 analogues below):
  - **G6** — No T1 report file in-tree: T1 PASS (fmt/test/clippy/build/
    golden/smokes) is AGENT-REPORTED via the integrator brief; D1's
    grep reconciles counts but cannot prove execution.
  - **G7** — No R1/R2/R3/R4/RF3 verdict texts in-tree. R1's C5 finding
    is visible only through F3's in-code attribution; all final
    verdicts PENDING.
  - **G8** — No T2 final report in-tree. T2 evidence available at log
    time is second-hand (PERF1's cross-check table over
    `/tmp/opencode/t2w2/` logs, outside the repo). Manual break/place
    click-test, bare wake check, capture-twice/corruption checks,
    `-h/-V` binary proof all still owed.
  - **G9** — No I5 bare ladder table (L0–L3 windows/40 s, load-labelled)
    in-tree; code comments assert L2 is load-bearing but every
    measured run in-tree used activation. Bare PASS or signed
    exception absent — exit item 8 open.
  - **G10** — No PERF2 wave-02 report in-tree, and PERF1's bounds
    verdicts are INCONCLUSIVE-contended (release: 1 idle hitch >
    50 ms + load_before ≥ 3 in both auditors' cleanest runs; debug:
    301.0 ms > 250 under load 7.75→11.15). Debug-legacy and JOBS=2
    cells absent from the in-tree matrix. Exit item 3 unsigned.
  - **G11** — D2 not landed: KD#7/#8-voxel/#9 still `Open` in
    `KNOWN_DIFFERENCES.md`, no C5 record, no `TODO.md` Wave-2 section,
    no `PROGRESS.md` Wave-2 row (contrary to any assumption that
    Wave-2 reports are summarised there — D1 verified PROGRESS.md is
    16 lines ending at the Wave-1 row).
  - **G12** — No Safety report and no Verifier gate stage table
    in-tree; `gate.sh` exit 0 on the Wave-2 settled tree UNVERIFIED.
    Banner remains IN PROGRESS.
  - **G13** — F3 "jobs delta 0" has no in-tree pre/post-F3 walk table;
    only post-fix `jobs_total` (identical across PERF1/T2 runs,
    §4.1) is evidenced.
  - **G14** — I4's before/after `du` + `cargo metadata`/`--help`
    transcripts not in-tree (deletion itself verified by absence).
  None of these were filled by invention; each is assigned an owner
  in §2/§5/§7.
