# Wave 3 — T2 Live Verification Report

Tester T2 (Wave 3). Independent live verification only; no code edits, no
commit. Only this report was written in-tree. No cargo build was run by T2.

Spec basis: `docs/waves/wave-03-spec.md` §T2 and §5 (restated bound),
`docs/waves/wave-03-r2.md` gate notes (border `--mouse-factor 1.0`, HUD
`x∈[15,16)` confirmation, control place-back completeness),
`tools/border_click_test.py` / `tools/bare_wake_check.py` headers, and
`docs/waves/wave-02-fps-runbook.md` §4.2.

## Verdict summary

| Item | T2 verdict | Load / window label |
|---|---|---|
| 1. Border rerun (east) | **PASS-border** (T2 HUD-adjudicated) | start load1 2.23 (<3.5); competitor Cascades present, pid-isolated, untouched |
| 1b. Spawn control break | **PASS** (+32 verts, hole screenshot) | as above |
| 1c. Spawn control place-back | **LIMIT-no-effect** (4 attempts, no verts restore; hole persists) | as above |
| 2. Bare, certifying (strict) | **BLOCKED-WINDOW-STATE** (exit 2; honest, expected with pre-existing windows) | competitors pid 566205 + 732770 present; not launched |
| 2b. Bare diagnostic `--allow-competitor` (extra, non-certifying) | tool PASS, 12 windows/40 s, **`certifying_clean_desktop=False`** | COMPETITOR-PRESENT, loads 3.18→max 3.22 |
| 3a. Release walk 90 s + classify | **INCONCLUSIVE-contended** (classifier exit 2); raw bound clauses FAIL if load ignored | before 3.80, during max 5.16, competitor-present |
| 3b. Debug walk 180 s + classify | **INCONCLUSIVE-contended** (classifier exit 2); raw D1 FAIL if load ignored | before 3.94, during max 4.46, competitor-present |
| 3c. Settled oracle (both walks) | **PASS — exact equality** at all 5 centres | verts + at_frame + jobs_total identical release vs debug |
| 4. Mouse spot-check (100 px) | **PASS** (yaw 0.0°→13.2°, ≈0.230 rad) | pid-isolated own window; load before 3.38 |

No certifying PASS is claimed for bare or for the bound walks: both are
invalidated as certifying runs by competitor Cascade processes (§5:
"no competitor cascade/cargo") and by load1 thresholds, independent of
their raw numbers. Those raw numbers are reported verbatim below.

## Binaries / rebuild decision (recorded, no rebuild)

- Release: `target/release/cascade`, size 7107344,
  mtime 2026-12-14 20:37:34 +05:30,
  sha256 `6559e6d60bfaed6693d62148bc3623ae86520fb33b51d894b3a460465e13e681`.
- Debug: `target/debug/cascade`, size 98749240,
  mtime 2026-12-14 20:56:17 +05:30,
  sha256 `026ebd4a9fa891a1d92c60e817064930c632c080ae46d748eb4363f8695a100f`.
- Sources: `crates/mc189-game/src/play.rs` mtime 2026-12-14 20:21:58 +05:30;
  `crates/mc189-render/src/glow_renderer.rs` mtime 2026-12-14 20:34:20 +05:30.
- Both binaries are newer than both sources (`binary_stale_vs_play_rs=False`
  in the border summary; same conclusion for glow_renderer.rs). Per brief
  (rebuild release only if stale vs play.rs/glow_renderer.rs mtimes), **no
  rebuild was performed**; T2 ran no cargo at all (so the jobs≤2 / offline /
  TMPDIR constraints were not exercised needlessly).

## Desktop state (throughout)

Two pre-existing Cascade windows existed before every T2 run and were
**never touched, activated, raised, clicked, or killed**:

- user window pid 566205, winid `0x05e00003` (old build, per brief)
- integrator window pid 732770, winid `0x06200003` (fixed build, per brief)

Verified by `wmctrl -l -p` / `pgrep -ax cascade` before and after each run;
both pids were still alive after the final mouse run and after the bare
diagnostic (`preexisting_pids_still_alive_after: {566205: True, 732770: True}`
in the walk/bare summaries). Every T2 window was resolved strictly by
pid-match (`wmctrl -l -p` pid == spawned child pid); no elimination-only or
name-only fallback was used. Own windows reused winid `0x06600003` on this
desktop (each run's own distinct child pid, recorded per task).

---

## Task 1 — Border rerun (quiet-preferring, east, mouse-factor 1.0)

Command (as briefed):

```
DISPLAY=:0 python3 tools/border_click_test.py --label t2 --timeout 180 --mouse-factor 1.0
```

Evidence: `/tmp/opencode/w3border/t2/` (`summary.json`, `steps.txt`,
`game.err`, `game.out`, 21 screenshots), console
`/tmp/opencode/w3t2/border-t2.log`. Tool exit 0,
tool verdict `PASS-border-exercised`, duration 116.3 s.

Load label: start `2.23 4.09 5.83` (load1 2.23 < 3.5, satisfying the
brief's quiet-preferring gate at launch; no wait/retry was needed);
end `2.94 3.77 5.51`. Own child pid 746965, winid `0x06600003`
(pid-resolved; windows_before/after both list 566205 + 732770).
Capture: precapture crosshair bright frac 0.1 → captured 1.0 (attempt 1).
Spawn settle: `loaded=49 prepared=49 vertices_desired=369012`
(jobs_total 142), baseline verts 369012.

### T2 HUD adjudication (screenshots read directly by T2)

- **Border candidate b1 aim** (`b1_aim.png`): HUD reads
  `pos: 15.1 72.8 8.5`, `yaw 0.0 pitch 78.0 | fly: ON`,
  `block: Grass Block (id 2, slot 5)`, `chunks: 49`.
  **x = 15.1 ∈ [15,16)** — the east edge column (`floor(15.1)=15`,
  `15&15==15`). This is the R2 gate-note confirmation.
- **b1 break** (`b1_postbreak.png`): same HUD pos 15.1/72.8/8.5; a hole is
  visible at the crosshair. Probe: verts 369044 → **369060 (+16)**,
  `pending_after=0`, `loaded_at_attempt_end=49`, `confounded=false`.
- **b1 place-back** (`b1_postplace1.png`): same HUD pos; hole filled.
  Probe: verts 369060 → **369044 (−16, exact_restore=true)**.
- Pre-border attempt b0 (`b0_aim.png`: pos **14.0**/72.8/8.5, pitch 79.1)
  is *not* the edge column and was correctly treated by the tool as a
  non-edge attempt: break +24 (369044→369068), place −24 exact restore.
  This shows the effect detection was not indiscriminately passing.

**Task 1 verdict: PASS-border.** Break at HUD-confirmed x∈[15,16) plus
place-back are both evidenced by verts deltas *and* screenshots, with
pending returning to 0 and loaded pinned at 49 (no chunk-cross confound:
all deltas ≤32, far below the harness's 1000 confound threshold).
Honesty caveat retained from I2/R2: the probe proves the *effect*;
neighbour-chunk reprepare attribution (`reprepare_block`, play.rs
x&15==15 → chunk (x+1,z)) is structural, not probe-observed. T2 does not
claim chunk attribution from the probe.

### Control (spawn) assessment

- Aim (`03_control_aim.png`): pos 8.5/70.0/8.5, yaw 0.0, pitch 79.1.
- Break: verts 369012 → **369044 (+32)**, `pending_after=0`;
  `control_postbreak.png` shows the hole (player y drops 70.0→69.0).
  **Control break: PASS.**
- Place-back attempts 1–4: `verts_after=null, effect=false` every time;
  verts stay 369044 in `game.err` for the rest of the run;
  `control_postplace4.png` (pos 8.5/69.0/8.5, pitch 51.8) still shows the
  open hole. **Control place-back: LIMIT-no-effect in this run.**
  Note the same place mechanic *did* work twice in fly mode at the border
  (exact restores), and Wave-2 T2 previously proved place mechanics, so
  this is recorded as a rerun completeness limit (R2 gate note 4), not as
  a proven game defect. The border PASS does not depend on the control
  place-back (tool verdict requires control break + border break/place;
  T2 adjudicates the border item on its own HUD+probe evidence).

## Task 2 — Bare wake, certifying (strict, default)

Command (as briefed, no `--allow-competitor` for the certifying claim):

```
DISPLAY=:0 python3 tools/bare_wake_check.py --label t2cert
```

Result: **exit 2, `BLOCKED-WINDOW-STATE`** — aborted before launch
(`child_pid: None`), verdict_reason verbatim:
"pre-existing Cascade window/process present and --allow-competitor not
given (spec-strict abort, not launched)". Snapshot BEFORE listed both
competitors: pid 566205 winid `0x5e00003` and pid 732770 winid
`0x6200003`, both "Cascade (1.8.9 playable slice)" (sources wmctrl -l,
wmctrl -l -p, xwininfo). Load before: `[2.91, 3.68, 5.42]`.
`competitor_present: True`, `certifying_clean_desktop: False`.
Evidence: `/tmp/opencode/w3bare/20261214T210120_t2cert_{transcript.txt,summary.json,err.stamped,out.stamped}`,
console `/tmp/opencode/w3t2/bare-cert.log`.

**Task 2 verdict: BLOCKED-WINDOW-STATE (acceptable honest outcome per
brief).** A certifying PASS (≥5 windows, no competitor) was impossible
without touching the protected pre-existing windows, which T2 did not do.

### Optional diagnostic extra (explicitly non-certifying)

```
DISPLAY=:0 python3 tools/bare_wake_check.py --label t2diag --allow-competitor
```

Tool exit 0, tool verdict PASS with 12 `cascade-fps` windows in 40 s
(first window t=5.568 s, fps 24.8), `window_state: COMPETITOR-PRESENT`,
own window distinguished (new winid + pid-match `0x6600003`, child pid
763691, repeated at every snapshot), but
**`certifying_clean_desktop: False`** and loads before 3.18 / during max
3.22 / after 3.20. Labelled **diagnostic only**; it is not used for any
certifying claim. Evidence:
`/tmp/opencode/w3bare/20261214T210958_t2diag_{transcript.txt,summary.json,err.stamped,out.stamped}`,
console `/tmp/opencode/w3t2/bare-diag.log`. Both pre-existing pids still
alive after.

## Task 3 — Bound walks under the restated bound (§5)

Both walks used `tools/fps_harness.py` in walk mode (which sets
`CASCADE_STREAM_BUDGET=1 CASCADE_STREAM_WALK=1 CASCADE_FPS_LOG=1
CASCADE_STREAM_JOBS=1` and performs the runbook §4.2 activation on the
pid-resolved own window only), then `tools/stream_classify.py` with the
measured loads. Classifier verdicts are quoted verbatim; the no-load
re-classifications are diagnostic only (bound clauses ignoring load).

### 3a. Release walk, 90 s

Command:

```
DISPLAY=:0 python3 tools/fps_harness.py --mode walk --timeout 90 --jobs 1 \
  --stream-budget --label t2relwalk --out-dir /tmp/opencode/w3t2/relwalk \
  --json /tmp/opencode/w3t2/relwalk.json
python3 tools/stream_classify.py --profile release --load1 5.16 --load1-before 3.8 <err>
```

Harness: exit 0 (22 fps windows, 21 excl. w1), child pid 753825,
winid `0x6600003` pid-match. Labels:
`['COMPETITOR-PRESENT', 'CONTENDED-load-before>=2', 'CONTENDED-load-during>=3']`,
`certifying_eligible=False` reasons: competitor cascade present,
`load1_before=3.8>=2.0`, `max_load1_during=5.16>=3.0`.
Loads: before `[3.80, 3.73, 5.21]`, during max **5.16**, after `[3.69, 3.80, 5.11]`.

Classifier (load-labelled, exit 2) verbatim verdict lines:

```
G1: FAIL - streaming worst 114.6 ms > 75 ms cap; windows over cap: w2,w4,w6,w8
G2: FAIL - streaming hitches>50ms total=44 > 2/run budget (in w2,w4,w6,w7,w8,w9)
G3: UNKNOWN-LOAD - idle count=15, worst=100.2 ms, hitches>50ms=71 (excluded from G1/G2); idle worst >90 ms but load<3 not confirmed (load1=5.16) - HOST-ANOMALY requires load<3; still excluded, not a FAIL
VERDICT: INCONCLUSIVE-contended
```

Windows: total 22, streaming post-w1 6 (worst 114.6 ms, 44 hitches),
idle post-w1 15 (worst 100.2 ms). Hand-check w2 against the raw line:
`cascade-stream: frames=120 max_ms=114.6 hitches>50ms=17 jobs=49 stream_ms=1324.7`
— matches the classifier row exactly.
Diagnostic no-load classification of the same file: `VERDICT: FAIL` (exit 1)
on G1/G2 alone — reported only to show the raw clauses, **not** a
certifying FAIL, because the load-labelled verdict governs.
Evidence: `/tmp/opencode/w3t2/relwalk/20261214T210324_t2relwalk_{err,transcript.txt,summary.json,load}`,
`/tmp/opencode/w3t2/relwalk.json`, classifier outputs
`/tmp/opencode/w3t2/relwalk-classify.txt` (load-labelled) and
`/tmp/opencode/w3t2/relwalk-classify-noload.txt` (diagnostic).

**Release walk verdict: INCONCLUSIVE-contended** (not certifying PASS,
not certifying FAIL).

### 3b. Debug walk, 180 s

Command:

```
DISPLAY=:0 python3 tools/fps_harness.py --binary target/debug/cascade \
  --mode walk --timeout 180 --jobs 1 --stream-budget --label t2dbgwalk \
  --out-dir /tmp/opencode/w3t2/dbgwalk --json /tmp/opencode/w3t2/dbgwalk.json
python3 tools/stream_classify.py --profile debug --load1 4.46 --load1-before 3.94 <err>
```

Harness: exit 0 (34 fps windows, 33 excl. w1). Same labels as release
(`COMPETITOR-PRESENT`, `CONTENDED-load-before>=2`, `CONTENDED-load-during>=3`,
`certifying_eligible=False`). Loads: before `[3.94, 3.85, 5.09]`,
during max **4.46**, after `[3.66, 3.82, 4.86]`.

Classifier (load-labelled, exit 2) verbatim verdict lines:

```
D1: FAIL - streaming over 250 ms cap: w2,w4,w6,w8 (worst 433.6 ms)
VERDICT: INCONCLUSIVE-contended
```

Windows: total 34, streaming post-w1 6 (worst 433.6 ms, 255 hitches>50 —
unbounded in debug by D-clause), idle post-w1 27 (worst 133.0 ms; no
post-w1 window ≥500 ms, so the D1 ≥500 ms arm is not triggered).
Hand-check w2: raw `max_ms=413.9 hitches>50ms=53 jobs=49 stream_ms=8105.9`
matches the classifier row. Diagnostic no-load classification:
`VERDICT: FAIL` (exit 1) on D1 alone — again diagnostic only.
Evidence: `/tmp/opencode/w3t2/dbgwalk/20261214T210520_t2dbgwalk_{err,transcript.txt,summary.json,load}`,
`/tmp/opencode/w3t2/dbgwalk.json`, classifier outputs
`/tmp/opencode/w3t2/dbgwalk-classify.txt` and
`/tmp/opencode/w3t2/dbgwalk-classify-noload.txt`.

**Debug walk verdict: INCONCLUSIVE-contended** (not certifying).

### 3c. Settled oracle equality (release vs debug)

Both walks emitted the identical settled sequence (verts, at_frame,
jobs_total). Final `jobs_total` actual = **345** in both profiles.

| centre (loaded) | at_frame | vertices_desired | jobs_total | release stream_ms_total | debug stream_ms_total |
|---|---|---|---|---|---|
| 49 | 142 | **369012** | 142 | 3968.1 | 20593.8 |
| 56 | 205 | **326624** | 168 | 4723.2 | 24954.7 |
| 63 | 445 | **303104** | 194 | 5205.3 | 28879.2 |
| 88 | 742 | **276472** | 277 | 6525.7 | 40016.1 |
| 109 | 967 | **282072** | 345 | 7734.0 | 49599.1 |

The verts sequence `369012/326624/303104/276472/282072` matches the
briefed oracle exactly at every centre in both profiles, and the
intermediates agree release-vs-debug (the post-I5 all-centre equality
T2 was asked to re-run). `stream_ms_total` is load/profile-dependent
(release final 7734.0 ms under contention is outside the Wave-2 band;
per §5 G6 that comparison is only meaningful on a certifying run, so
T2 records the number without a G6 claim).

**Settled oracle verdict: PASS (exact equality, both profiles).**

## Task 4 — Mouse spot-check (100 px sent)

Method: T2's own pid-resolved window (script
`/tmp/opencode/w3t2/mouse_check.py`, evidence `/tmp/opencode/w3t2/mouse/`,
console `/tmp/opencode/w3t2/mouse-console.log`). Launch
`target/release/cascade` (child pid 762724), resolve winid `0x06600003`
strictly by pid-match, activate only that window, centre-click to
capture (crosshair bright frac 1.0, active window verified == ours
before the move), screenshot, then send exactly 100 px as 4×25 px
`xdotool mousemove_relative --sync` bursts (the border tool's proven
stride), screenshot again. Loads: before `3.38 3.74 4.76`, after
`3.15 3.67 4.72` (contended label; the factor measurement is
load-independent at HUD rounding precision, see below).

HUD readings (read directly by T2 from the screenshots):

- Before (`02_yaw_before.png`): `pos: 8.5 70.0 8.5`, **`yaw 0.0 pitch 0.0`**,
  chunks 49.
- After 100 px (`03_yaw_after_100px.png`): pos unchanged, **`yaw 13.2 pitch 0.0`**.
- Settle re-shot (`04_yaw_after_settle.png`): yaw still **13.2** (stable,
  no drift).

Measured: Δyaw = 13.2° = **0.2304 rad** for 100 px sent.
Expected post-I3: 100 × 0.0023 = 0.230 rad = 13.18°, which rounds to
13.2° at the HUD's 0.1° display precision. Agreement is within HUD
rounding (≈0.02°, ≈0.0004 rad). This independently confirms the
`--mouse-factor 1.0` used for Task 1 (net 0.0023 rad/sent-px on X11)
and is consistent with R2/I3's factor table; alone it does not
re-prove I3's full warp A/B, which T2 did not repeat.

**Task 4 verdict: PASS.**

## Closing limits (honest labels)

- Border item: closed by T2 as **PASS-border** on HUD+probe evidence;
  neighbour attribution remains structural (I2 honesty rule). Control
  place-back remains **LIMIT-no-effect** in this run specifically.
- Bare wake: **certifying claim BLOCKED-WINDOW-STATE** (rolls forward);
  the competitor-present diagnostic produced 12 windows but is
  explicitly non-certifying.
- Bound walks: **INCONCLUSIVE-contended** in both profiles under §5's
  load rule (and competitor-present), with settled-oracle equality
  **PASS**. Raw clause failures (release G1/G2, debug D1) are recorded
  verbatim from the classifier but are not certifying verdicts.
- Mouse: **PASS** spot-check at the documented post-I3 factor.
- Pre-existing Cascades 566205 and 732770 were never touched and were
  alive at the end of T2's session; every T2 window was pid-resolved.
  No code was edited and nothing was committed by T2
  (`git status` after T2: only pre-existing `M docs/PROGRESS.md` and
  untracked `docs/waves/wave-03-t1.md` from another agent, plus this
  report).
