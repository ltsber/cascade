# Wave 3 (Foundation cont.) — Specifier Briefs I1–I8, R1–R4, T1–T2, PERF1–PERF2, D1–D2, Safety, Verifier

Plan: `docs/PLAN_100_WAVES.md` template (21 agents/wave), Waves 1–5 phase.
Base: Wave 2 committed `a045cfc feat(wave2): budgeted streaming, voxel dedupe,
foundation hardening`, gate **PASS-WITH-WAIVER** (host jitter floor, KD#12).
This file is the Specifier's **only** deliverable. No agent commits; no edits
outside owned files. All cargo/live runs: `TMPDIR=/home/ltsber/.cache/mc189-tmp
CARGO_BUILD_JOBS=2 … -j 2 --offline`, one cargo process machine-wide.

## 1. Tree snapshot at spec time (2026-12-14, HEAD `a045cfc`) — re-verify at launch

- `git status`: only ` M docs/PROGRESS.md` (integrator-owned, pre-existing
  1-line change; no agent edits it). Wave-2 gate: **491 run** (log §3).
- `play.rs` (1368 lines, 12 tests): streaming queues/pump `:449-478,614-706`;
  `prepare_chunk_now` `:600-608`; `reprepare_block` (border targets) `:726-746`;
  probe line `:844`, per-window `stream_ms` accumulation `:976-980`, settled
  line `:1039-1047`; walk teleports `:935-950`; capture `grab_cursor` `:425-435`
  (X11: `Locked` no-op + `Confined`), per-frame warp `:903-910`, look apply
  `yaw += m.x * 0.0023` `:911-916` on `pointer.motion()` `:874`; HUD prints
  `pos/yaw/pitch` `:1081-1089`. Wake: L1+L2 landed, L3 rejected (`:509-514`).
- **Bound state:** runbook §8.2 table (`wave-02-fps-runbook.md:483-485`) still
  states the unwavered bound (`max≤60, hitches=0`); KD#12 (`KNOWN_DIFFERENCES
  .md:39`) records the waiver and mandates future bounds budget the floor.
  PERF2 measured the floor: zero-work frames 59.5–61.8 ms, 3/99 idle windows,
  one hitch frame each, in `docs/waves/wave-02-perf2.md` §§3–5. Probe already
  emits `jobs=` + `stream_ms=` per window — classification needs no probe change.
- **+32 mystery:** legacy (`JOBS=0`) intermediate settles read +32 verts vs
  budgeted (326656/303136/276504 at (1,0)/(2,0)/(3,3); spawn + final equal),
  identical `jobs_total` (PERF1 `wave-02-perf1.md:128-137`, T2 legacy err log).
  Mechanism **not** explained in-tree.
- **Live-test residue (session/`/tmp` only, not in-tree):** T2 click scripts
  (`/tmp/opencode/t2w2/run_p2*.sh`) proved spawn break (+32 verts) and place
  (3rd attempt) effects, never a chunk-border edit; RF3 bare log
  (`/tmp/opencode/rf3-bare.log`) shows 19 windows/40 s but carries no window-
  state label. Mouse ~2× observation is session-only (T2). `wave-02-log.md`
  banner still reads IN PROGRESS (committed pre-gate); TODO Wave-2 gate bullet
  (`TODO.md:178-181,235-245`) still PENDING. Gaps G6–G14 (log Appendix) stand.
- Goldens: `tests/golden/seeds.txt` = 11 REGISTRY entries; only the 3 user
  `<slug>_dim0.golden.txt` baselines committed. `GENERATOR_LABEL`
  `default-candidate-wave02` (`golden_capture.rs:155`) frozen. The
  `--user-only` test captures to a temp dir (`:906`) — unaffected by adding files.
- `scripts/gate.sh`: `--release` stage `release-game-help` exists (`:442-480`);
  header admits it is "only lightly exercised" (`:72-73`); never run live.
- `tools/` contains `check_public_tree.py`, `extract_assets.py` only. No
  in-tree fps/border/bare harness (PERF2's lives in `/tmp/opencode/perf2w2/`).

## 2. Frozen invariants (all agents)

1. **FNV spec v1 + ChunkGolden v1 (incl. `GENERATOR_LABEL`) frozen**; FNV wins
   conflicts. No f64-order change in noise/worldgen/sim; no fast-math.
2. **MSRV 1.74** (`is_none_or` forbidden). **Public APIs frozen:**
   `VoxelWorld`/`RayHit`/`raycast`, `Inventory::click`, `Chunk`/`ChunkStore`.
3. **Streaming semantics frozen** (queues/priority/`prepare_chunk_now`, F3
   retain, C2 parse, walk targets); only I5's proven fix + I3's mouse lines may
   touch `play.rs`, serialized (§4). `LOAD_RADIUS`/fog/`REACH`/physics unchanged.
4. No commits/network/sudo/parallel cargo; raw chunk data never committed;
   **no auto mouse-capture**. KD entries never deleted (status annotations only).
5. **Evidence-in-tree rule (new, process fix for G6–G14):** every R/T/PERF/
   Safety/Verifier agent writes its verdict to its owned in-tree report file
   (§§6–8) *before* reporting done. Session-only verdicts do not count.
6. Standard scoped commands per implementer (`cargo test/clippy -p <crate>`,
   `cargo fmt -p <crate>`, diff confined to owned files). Baseline: game 43
   (play 12), worldgen 64+2 ignored (+23 example tests), workspace **491 run**.

## 3. Candidate disposition (verified against tree)

**Kept:** bound restatement (I1 + I7 + PERF validation); border click-test
(I2 harness, T2 executes); mouse sensitivity (I3); +32 verts (I5); bare wake
(I6 script+run, window-state labelled); in-tree evidence harvest (I6-log
addendum is D1's; see §8 — harvest assigned to D1, process fix to all);
`gate.sh --release` live run (Verifier, §8); 8 remaining golden baselines (I4);
fps harness in-tree (I8).

**Cut, with reasons:** atlas-decode mitigation code (centre-only done, residual
0.021–0.024 s; `t_atlas` variance is load/IO — PERF labels it, never gates on
it; async atlas is renderer-wave scope); probe format change for the bound
(`jobs`/`stream_ms` already emitted — reader-side classification instead);
`GENERATOR_LABEL` bump (label names the frozen generator config, unchanged
this wave; bumping invalidates the 3 committed baselines for zero signal);
Wayland sensitivity work (host is X11/`DISPLAY=:0` only — unmeasurable here);
full runbook line-ref rewrite (I1 refreshes sections it touches; PERF executes
the runbook as its test); splash-comment cleanup (no remaining work found in
tree); real-hardware mouse calibration (impossible in-wave — synthetic
measurement + documented factor is the honest ceiling, I3).

## 4. Sequencing (binding)

- **Phase 0 (integrator):** quiescence; §1 re-verify; confirm **no Cascade
  window exists** (`wmctrl -l` snapshot pasted to I6) and none is relaunched
  until I6's bare run finishes — the integrator's relaunch window is closed
  or left untouched-but-labelled for this check; announce cargo queue.
- **Batch A (parallel, disjoint):** I1 (runbook), I2 (`tools/border_click_test.py`),
  I4 (8 golden files), I6-bare (Phase 0.5, before other live runs — no other
  live Cascade run concurrent), I7 (`tools/stream_classify.py`, bound text is
  §5 of this spec = contract), I8 (`tools/fps_harness.py`; live smoke only
  after I6 finishes, never concurrent with I4/I6 live runs).
- **Batch B (serialized on `play.rs`): I5 → I3.** Each lands tests/clippy-green
  before the next starts. I2's live tuning happens in T2, after I3.
- Then **R1–R4 → owner fixes + same-reviewer re-review → T1/T2 → PERF1/PERF2 →
  D1/D2 → Safety → Verifier → integrator rebuild** (plan gate #5).

| Agent | Owns (only) | Notes |
|---|---|---|
| I1 | `docs/waves/wave-02-fps-runbook.md` | bound restatement §5 verbatim |
| I2 | NEW `tools/border_click_test.py` | no game code |
| I3 | `play.rs` mouse lines only (`:403-435,873-916`, test module) | after I5 |
| I4 | NEW 8 files in `crates/mc189-worldgen/tests/golden/` | no code edits |
| I5 | `play.rs` settled block `:1028-1048` (+ gated dump) + pump `:655-706` iff fix proven | first on play.rs |
| I6 | NEW `tools/bare_wake_check.py` (+ its one live run) | Phase 0.5 |
| I7 | NEW `tools/stream_classify.py` | encodes §5 exactly |
| I8 | NEW `tools/fps_harness.py` | port of PERF2 method |

## 5. Restated hitch bound (replaces wave-02-spec §9.3 wording for Waves 3+)

Historical texts are **not** rewritten; runbook §8.2 + KD#12 annotation carry
the new text with a pointer back. Window = one `cascade-stream:` line (120
frames, `play.rs:844`); **w1 excluded**; post-teleport = w2+; *streaming* =
`jobs>0`, *idle* = `jobs=0`. Certifying run: load1 <2.0 before, <3.0 at every
sample during, no competitor cascade/cargo; otherwise **INCONCLUSIVE-contended**
(never PASS/FAIL). Rationale: measured zero-work floor 59.5–61.8 ms (one frame
in 3/99 idle windows, ≈+43–45 ms over the 16.7 ms vsync frame); nominal
streaming frame ≈16.7 + ~14.4 (`stream_ms`/job at w6) ≈31 ms; worst-case stack
≈62+14 ≈76 ms → cap 75 (observed worst stack 71.6, PERF2 walk2 w6). The cap
stays ~4× below legacy straight-cross frames (329–370 ms), so regression
detection is retained. If a future idle control measures floor >65 ms the
integrator re-derives the cap — no silent stretching.

- **Release, budgeted (default jobs=1):** G1 every post-teleport streaming
  window `max_ms ≤ 75`. G2 total streaming-window `hitches>50ms ≤ 2` per run.
  G3 idle windows excluded from G1/G2 but reported (count, worst, hitches);
  idle worst >90 ms at load <3 = HOST-ANOMALY flag (not a streaming FAIL).
  G4 settle oracle unchanged (`vertices_desired`/`at_frame`/`jobs_total`
  sequence; legacy-vs-budgeted equality at final centre — intermediates per
  I5 disposition). G5 legacy validation unchanged (straight crosses ≥200 ms).
  G6 (auditor rule, plan gate #4): `stream_ms_total` to final settle within
  ±5% of the Wave-2 band (5076–5255 ms) or explained.
- **Debug, budgeted:** D1 every streaming window `max_ms ≤ 250`; **no frame
  ≥500 ms in any post-teleport window incl. idle**. D2 settle oracle identical
  to release. (Debug `hitches>50` unbounded — ~116 ms/prepare is expected.)

`tools/stream_classify.py` (I7) encodes G1–G3/D1–D2 exactly; PERF/T2 run it
and hand-check one window per run against the raw line.

## 6. Implementers I1–I8

### I1 — Runbook bound restatement · Owns `docs/waves/wave-02-fps-runbook.md` ONLY
Replace the §8.2 bound table with §5 verbatim (G1–G6/D1–D2 + load rule + floor
rationale paragraph citing PERF2 §§3–5 numbers); refresh stale `PENDING-I1`
tags (§3 env table, §8) and line refs in every section touched; add the
jobs/stream_ms classification note to §5.1 probe semantics; keep the §8.2
edit-immediacy row but point it at `tools/border_click_test.py` (I2, landing
in parallel — name the path, don't describe unlanded behaviour). No other file.
**Accept:** §8.2 text == §5 above (R1 diffs them); no `PENDING-I1` string
remains; PERF1 can execute solely from the runbook (its run is the proof).

### I2 — Border click-test harness · Owns NEW `tools/border_click_test.py` ONLY
Self-contained python3 harness (stdlib + `xdotool`/`wmctrl`/`import` CLI only):
launch release binary (path arg), §4.2 activation, capture click, wait for
settled line (parse stderr thread), then: (a) **control** — break+place at
spawn, assert `vertices~` delta on break and partial reverse on place-back;
(b) **border attempt** — toggle fly (F), timed W-hold east (~0.5 s nominal at
11 blocks/s) staying in spawn chunk, pitch-sweep aiming (relative moves,
≤6 aim attempts/edit), break at the chunk-edge column (`x&15==15`), then
place-back; screenshots per step in `/tmp/opencode/w3border/<label>/`.
Assertions use only existing probe (verts deltas, pending counts returning to
0, settled lines) + screenshots. **No game code change.** Chunk attribution
of the neighbour reprepare stays structural (`reprepare_block` targets,
`play.rs:726-746`) — the harness proves the *effect*, T2's report says so
honestly. Exhausted retries ⇒ `LIMIT` verdict + saved logs (a valid outcome:
closes the item as automation-limit, harness committed for manual reuse).
**Accept:** `python3 tools/border_click_test.py --help` exits 0; one live
control run completes break+place effect detection (T2 re-runs live).

### I3 — Mouse sensitivity X11 · Owns `play.rs` mouse lines ONLY (`:403-435`, `:873-916`, test module), after I5
Measure first, code second. Protocol (logs in `/tmp/opencode/w3mouse/`):
env-gated motion-sum instrument (temporary local edit, removed from final
tree): synthetic `xdotool mousemove_relative --sync` bursts of known pixels
into the captured window → delivered `pointer.motion()` sum vs pixels sent;
A/B with the warp line temporarily disabled (local build only) to exclude
warp contribution; `pixels_per_point` recorded. Note pinned stack facts to
verify, not assume: egui `motion()` accumulates only `MouseMoved` (device
deltas, eframe glow runner), winit X11 emits one `MouseMotion` per XI2 raw
event, warps yield `CursorMoved` only. Decide exactly one outcome:
(a) **code double-counts** → fix confined to owned lines (backend-dependent
constant via existing `wayland_backend()` split or equivalent), pure helper
`look_delta(f32,f32,bool)` + unit pins (X11 factor, Wayland unchanged, pitch
clamp unchanged); (b) **synthetic-only artefact** (delivered ≈2× synthetic
px, warp A/B null) → no behaviour change; update the `:913-914` comment to
state the measured factor + "0.0023 is correct for raw device deltas";
calibration text delivered in I3's report for D2's KD/runbook note;
(c) **ppp scaling** → divide by `ppp` in owned lines + pin. Criterion either
way: measured yaw/pixel consistent (±10%) under the documented model.
**Accept:** factor table (px→motion→yaw, warp on/off, load-labelled) in
report; final diff confined to owned lines; game tests+clippy green.

### I4 — Remaining 8 golden baselines · Owns NEW files in `crates/mc189-worldgen/tests/golden/` ONLY
First prove the 3 committed user files reproduce byte-identical from an
all-11 capture to `/tmp` (diff-empty; any diff = STOP + report, do not
overwrite). Then capture all 11 (`golden_capture --seeds-file … --radius 1`,
no `--user-only`) into `tests/golden/`: exactly 8 new files
(`zero,neg-one,one,i64-min,i64-max,pow53-plus-1,pow48-minus-1,neg-pow48`).
`GENERATOR_LABEL` stays `default-candidate-wave02` (frozen config id, §3).
**Accept:** each new file parses via example tests; capture-twice diff-empty;
`cargo test --offline -j2 -p mc189-worldgen --example golden_capture` green;
FNV files untouched (`git status` proof). Value: edge-seed capture tooling
pinned now; regeneration on worldgen-fit is mechanical per file.

### I5 — Legacy +32 verts investigation · Owns `play.rs` settled block `:1028-1048` (gated dump) + pump `:655-706` ONLY if fix proven; first on play.rs
Add env-gated (`CASCADE_STREAM_DEBUG_VERTS=1`, default off) per-chunk vertex
dump at settled emission: additive `cascade-stream-verts:` lines (chunk,
solid/cutout_mipped/cutout/translucent counts). Run legacy vs budgeted
walks; diff per chunk at all 5 centres → name the culprit chunk(s)/quads.
Then mechanism, hypotheses in order: H1 missed reprepare enqueue (gen-branch
guard `!pending_prepare.contains` `:689` interacting with same-frame drain
ordering); H2 mesher neighbour-section effect (absent vs present-empty
section, fluids/cutout) — render-crate territory: STOP + evidence report if
indicated, integrator tickets it, never expand scope silently; H3 stale
pre-teleport mesh surviving rebuild (check against F3 retain code `:629`).
Fix only an H1-class missed enqueue, inside pump lines, minimal. **Accept:**
per-chunk diff table + named mechanism in report; post-fix legacy-vs-budgeted
`vertices_desired` equal at **all** centres on a live A/B (T2/PERF re-run), or
honest KD-ready writeup (S3, probe-A/B-only impact if legacy-only) if H2.
Gated dump stays (additive lines; Waves 6–15 may use it). Game tests green.

### I6 — Bare-wake clean-desktop check · Owns NEW `tools/bare_wake_check.py` ONLY; executes Phase 0.5
Script: snapshot `wmctrl -l` + `pgrep -x cascade` before/after (embedded in
output); **abort-labelled `BLOCKED-WINDOW-STATE`** if any Cascade window/
process pre-exists; else bare launch (`DISPLAY=:0 CASCADE_FPS_LOG=1`,
release binary, 40 s, **zero xdotool input**), count `cascade-fps` windows,
record load before/during/after. PASS ⇔ ≥5 windows (prior session evidence:
19, RF3 — cited, not sufficient: unlabelled window state, not in-tree).
No game code change in scope: a clean FAIL is reported for the integrator
exception path (L1+L2 best-effort + runbook normative), never self-fixed.
**Accept:** script `--help` exits 0; one labelled run transcript in
`/tmp/opencode/w3bare/` (PASS / FAIL-clean / BLOCKED-WINDOW-STATE).

### I7 — Stream-bound classifier · Owns NEW `tools/stream_classify.py` ONLY
Reads `cascade-stream:` lines (file arg or stdin), drops w1, classifies
streaming/idle, applies §5 (profile `--release|--debug`), prints per-window
table + G1/G2/G3/D1 verdicts + idle telemetry; `--self-test` runs synthetic
cases: idle 61.8 ms excluded (pass), streaming 71.6 pass, streaming 80 fail,
streaming hitches 3 fail, debug idle 500 fail, debug streaming 249 pass.
**Accept:** `--self-test` exits 0; classifies PERF2's walk2 lines (file in
`/tmp/opencode/perf2w2/`) as FAIL-G1/G2-historical-note — i.e. 71.6 ≤75
passes G1 but the run is reported under the *new* bound with its raw numbers
shown (classifier never rewrites history, it just applies current rules).

### I8 — FPS harness in-tree · Owns NEW `tools/fps_harness.py` ONLY
Port PERF2's threaded-reader method (runbook §§4.2/6.1) from
`/tmp/opencode/perf2w2/harness2.py` into a standalone tool: spawn, activation
sequence on atlas line (winid via `xwininfo`, wmctrl/xdotool), loadavg
sampling, timeout bounding, JSON summary + `.err/.out/.load` logs in an
out dir. No game code. Live smoke after I6: activated idle 60 s release —
windows ≥25 post-warm-up, median ≈59–60, labels printed. **Accept:** smoke
transcript produced; harness used by T2/PERF1/PERF2 for all Wave-3 live runs.

## 7. Reviewers R1–R4 (read-only + scoped cargo; verdict → `docs/waves/wave-03-r<n>.md`)

- **R1→I1+I5:** §8.2 text == spec §5 by diff; floor numbers trace to PERF2;
  I5 per-chunk table actually identifies chunk/quads; fix (if any) minimal,
  pump-confined, dump default-off and additive.
- **R2→I2+I3:** harness asserts only probe-observable effects (no overclaim of
  chunk attribution); I3 factor table closes the 2× question (warp A/B shown);
  final play.rs diff confined to mouse lines; Wayland branch untouched.
- **R3→I4+I6:** independently re-capture one new seed file and diff against
  committed; 3 user files untouched byte-identical; I6 window-state labels
  present in transcript, abort path really aborts.
- **R4→I7+I8:** classifier self-test cases + one hand-checked window vs raw
  line; harness activation sequence matches runbook §4.2; I7/I8/I2 owned no
  out-of-scope files anywhere (`git status` audit).

FAIL → ticket to owner → fix in owned files → same reviewer re-reviews.

## 8. Testers, Perf, Docs, Safety, Verifier

- **T1** (→ `wave-03-t1.md`): workspace build/test/clippy `--workspace -j2
  --offline`, `fmt --check`, `gate.sh --quick`; per-crate counts vs §2
  (**≥491 run, zero lost**); enumerate new pins (I3 helper tests if any, I5).
- **T2** (→ `wave-03-t2.md`): border harness live run (effect or honest
  LIMIT); spawn control break/place; restated-bound walks via I8 harness +
  I7 classifier (release ×2 + idle control, load-labelled); legacy-vs-budgeted
  intermediates equality (post-I5); mouse spot-check (known synthetic burst →
  yaw within I3's documented factor); golden capture-twice + corrupted-file
  rejection (temp copy); `-h/-V/--bogus` binary exits; `STREAM_JOBS` garbage.
- **PERF1** (→ `wave-03-perf1.md`): executes runbook as written (I1 is tested
  by this); certifying runs per §5 load rule; classify with I7; idle-median
  vs Wave-2 (59.95); `stream_ms_total` drift check (G6).
- **PERF2** (→ `wave-03-perf2.md`): independent repeat, never averaged with
  PERF1/contended runs; fresh idle-control floor measurement (feeds §5 cap
  sanity); debug walk vs D1; startup progression with `t_atlas`+load+io
  labelled (expected range wide — reported, not gated); worldgen spot-check.
- **D1** (owns `docs/waves/wave-03-log.md` ONLY): wave log per roster; **plus
  Wave-2 closeout addendum appended to `docs/waves/wave-02-log.md`** (append
  section only + banner status flip to CLOSED/PASS-WITH-WAIVER referencing
  `a045cfc`): transcribe R1–R4/RF3/T1/T2/Safety/Verifier verdicts **verbatim
  from integrator-supplied session texts at wave start**; anything not
  supplied is marked `SESSION-ONLY-UNRECOVERABLE` (G13 pre/post table, G14
  transcripts) — never invented. Gaps G6–G12 items not closed by transcription
  are listed as closed-by-addendum or permanently session-only, honestly.
- **D2** (owns `TODO.md` + `KNOWN_DIFFERENCES.md` ONLY): TODO Wave-2 gate
  bullet → closed (PASS-WITH-WAIVER, `a045cfc`); new Wave-3 section; KD#12
  annotation: bound restated (§5 pointer, waiver history retained); new KD
  entries only if evidenced (I3 outcome if user-facing; I5 H2 if unresolved).
  KD#11/#7/#8/#9 unchanged.
- **Safety** (→ `wave-03-safety.md`): `check_public_tree.py --history` PASS;
  scan all diffs incl. new `tools/*.py` (no assets/secrets/network/persisted
  `/tmp` dependence); frozen formats/APIs intact; no agent commits.
- **Verifier** (→ `wave-03-verifier.md`, fixes nothing): **`scripts/gate.sh`
  default AND `scripts/gate.sh --release` live runs** on the settled tree
  (the Wave-2 `--release` stage gap closes here); stage tables verbatim;
  PASS ⇔ both exit 0; go/no-go to integrator.

## 9. Exit gate (all required; integrator signs — no self-certification)

1. `gate.sh` **and** `gate.sh --release` exit 0 (Verifier tables in-tree).
2. Workspace test/clippy/fmt green; **≥491 reconciled, zero lost**.
3. **Restated bound (§5) certified or honestly failed** by PERF1+PERF2 on
   certifying runs (load-labelled, classified by I7); idle telemetry reported.
4. **Border:** effect confirmed (break+place across border, probe-observed)
   or honest automation-LIMIT report — either closes the item in-tree.
5. **Mouse:** factor measured + decided (fix pinned, or documented constant);
   no unresolved 2× folklore.
6. **+32:** mechanism named with per-chunk evidence; all-centre A/B equality
   restored or KD-recorded disposition.
7. **Wake:** I6 clean PASS (≥5/40 s, window-state labelled) or clean FAIL +
   integrator-signed exception. BLOCKED-WINDOW-STATE rolls to Wave 4 labelled.
8. **Goldens:** 11 committed baselines parse/reproduce; FNV untouched.
9. Public-tree/history OK; all R/T/PERF/Safety/Verifier verdicts in-tree
   (owned report files); D1/D2 merged-ready; wave-02 addendum landed.

## 10. Risks & decisions

- **Live-run contention** is the wave's main flake source: one live Cascade at
  a time (I6 first, then I8 smoke, then T2/PERF), load-labelled, `pgrep -x`
  checks; contended runs are repeated, never averaged.
- **Border aiming is the least automatable item** — retry budget + LIMIT
  outcome are spec'd outcomes, not failures of nerve; probe extension was
  considered and cut (§3) unless T2's limit report proves insufficiency.
- **`play.rs` serialization (I5→I3)** is the critical path; Batch A overlaps
  hide it. A fix-round on I5 re-serializes before any I3 follow-up.
- **Decisions:** D-a restated bound replaces (never edits) the §5.6.4 text;
  D-b mouse outcome is measurement-led (fix *or* document, §I3 tree);
  D-c goldens complete to 11 with frozen label; D-d evidence-in-tree rule is
  binding process for every non-implementer role from this wave on.
