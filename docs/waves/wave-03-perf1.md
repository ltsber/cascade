# Wave 3 — PERF1 certification report (Perf Auditor 1, independent)

- **Role:** Perf Auditor 1 of Wave 3. Mission: certifying runs under the
  **restated bound** (`docs/waves/wave-03-spec.md` §5, runbook §8.2), classified
  exclusively with the in-tree classifier `tools/stream_classify.py` (no
  thresholds re-derived). **This file is the only in-tree deliverable. No code
  edits, no commit.** Scratch/harness logs are outside the repo in
  `/tmp/opencode/perf1w3/` (`poll-load.txt`, `relwalk*`, `idle*`, `dbgwalk*`,
  each with harness `.err/.out/.load/_summary.json/_transcript.txt` +
  classifier output `.txt`).
- **Certification verdict (up front, plainly):**

  > **INCONCLUSIVE-contended — NOT CERTIFIED.**
  > No run in this report is a certifying run under spec §5, because two
  > pre-existing competitor Cascade processes/windows were present before,
  > during, and after every run (and at every poll). Spec §5 requires
  > *“no competitor cascade/cargo”* for a certifying run and otherwise
  > **INCONCLUSIVE-contended (never PASS/FAIL)**. The release walk's raw,
  > load-arg classifier verdict is **FAIL** (exit 1) and its debug walk's raw
  > D1 clause is **FAIL**, but neither is a *certifying* FAIL for the same
  > competitor reason; the idle control is **INCONCLUSIVE-contended** already
  > on load args. Classifier verdicts are quoted verbatim below per run; the
  > §5 gate verdict (applying the competitor condition the classifier cannot
  > see) is stated separately for each run. PASS is claimed nowhere for the
  > bound. Settle-oracle correctness (G4/D2) is exact in both profiles and is
  > reported as such — it is not bound certification.

## 0. Bound being certified (spec §5 / runbook §8.2, restated)

Window = one `cascade-stream:` line (120 frames); **w1 excluded**;
post-teleport = w2+; *streaming* = `jobs>0`, *idle* = `jobs=0`.
Certifying run: **load1 <2.0 before, <3.0 at every sample during, no
competitor cascade/cargo**; otherwise INCONCLUSIVE-contended.

- **Release, budgeted (default jobs=1):** G1 every post-teleport streaming
  window `max_ms ≤ 75`. G2 streaming-window `hitches>50ms ≤ 2` per run.
  G3 idle windows excluded from G1/G2 but reported; idle worst `>90 ms` at
  load `<3` = HOST-ANOMALY (not a streaming FAIL). G4 settle oracle
  (`vertices_desired`/`at_frame`/`jobs_total`; final-centre legacy equality).
  G5 legacy validation. G6 `stream_ms_total` to final settle within ±5% of
  the Wave-2 band (5076–5255 ms) or explained.
- **Debug, budgeted:** D1 every streaming window `max_ms ≤ 250`; no frame
  `≥500 ms` in any post-teleport window incl. idle. D2 settle oracle identical
  to release. (Debug `hitches>50` unbounded.)

The classifier encodes G1–G3/D1 plus the load rule (`--load1` = max during,
`--load1-before`); G4/G5/G6/D2 are hand-checked here against the settled
lines. Classifier self-test run before the walks: **20/20 passed**
(`SELF-TEST SUMMARY: 20/20 passed`, `SELF-TEST: PASS`, exit 0).

## 1. Preconditions

### 1.1 Host, tree, binaries — no rebuild

Host `asus`, 4 cores, X11, `DISPLAY=:0` forced, 60 Hz panel, repo
`/home/ltsber/minecraft-1.8.9-rust`, HEAD `b6d67c2f09af6dd8ef56172cb29139f7f88598a6`
(both binaries postdate both sources ⇒ **no rebuild performed**; no cargo
invocation was needed, so jobs≤2/TMPDIR/--offline were not exercised):

| Path | Size (B) | mtime (+05:30) | sha256 |
|---|---|---|---|
| `target/release/cascade` | 7,107,344 | 2026-12-14 20:37:34 | `6559e6d60bfaed6693d62148bc3623ae86520fb33b51d894b3a460465e13e681` |
| `target/debug/cascade` | 98,749,240 | 2026-12-14 20:56:17 | `026ebd4a9fa891a1d92c60e817064930c632c080ae46d748eb4363f8695a100f` |
| `crates/mc189-game/src/play.rs` | 58,593 | 2026-12-14 20:21:58 | — |
| `crates/mc189-render/src/glow_renderer.rs` | 40,732 | 2026-12-14 20:34:20 | — |

Real atlas in every run (`atlas built from local-assets/vanilla-1.8.9`), cwd =
repo root, default seed (bare invocation), jobs=1 explicit for every walk/idle.

### 1.2 Competitors — present throughout (never touched)

Two pre-existing Cascade processes/windows (the same pair documented in
`docs/waves/wave-03-t2.md` as the user + integrator windows) were present at
**every** check — poll start/end, and before/after each of the three runs —
and were **never activated, raised, clicked, or signalled**:

- pid **566205**, winid `0x05e00003`, `Cascade (1.8.9 playable slice)`
- pid **732770**, winid `0x06200003`, `Cascade (1.8.9 playable slice)`

Both were still alive after the final debug run
(`preexisting_pids_still_alive_after: {566205: True, 732770: True}` in every
harness JSON). At 21:23 `ps` showed them `Rl` at 20.0% / 22.3% CPU
(lifetime `%CPU`); at 21:26:26, 19.9% / 22.3%. They are actively rendering,
not dormant placeholders — consistent with this session's own-window FPS
reading ~35–36 instead of the ~60 ceiling (see §3). **No `cargo` process**
was observed at any poll/pre/post check
(`pgrep -a -x cargo` → none throughout §2). Every own window was resolved
uniquely (pid-match for release/idle; single-new-winid elimination for debug,
§5) and `wmctrl`/`xdotool` were issued only against that winid
(`0x6600003`); no run needed the indistinguishable-abort path.

### 1.3 Load wait — poll until load1 <2.0 (step 1)

Polled every 20 s from 21:12:56, recording `/proc/loadavg`, io pressure,
`pgrep -a -x cascade/cargo`, and `wmctrl -l -p` Cascade lines
(`/tmp/opencode/perf1w3/poll-load.txt`). Competitors 566205+732770 and no
cargo at **every** poll. Load1 series (loadavg 1/5/15 in file):

```
21:12:56 poll-start            4.30 3.84 4.57   io_some_avg10=17.51
21:13:17 poll-01 (+20s)        4.02 3.81 4.54   io=13.27
21:13:37 poll-02 (+40s)        3.50 3.70 4.49   io=10.09
21:13:57 poll-03 (+60s)        2.94 3.56 4.43   io=10.16
21:14:17 poll-04 (+80s)        2.47 3.41 4.36   io=9.61
21:14:37 poll-05 (+100s)       3.39 3.55 4.38   io=9.53
21:14:57 poll-06 (+120s)       3.28 3.51 4.35   io=9.23
21:15:18 poll-07 (+140s)       3.26 3.50 4.33   io=8.62
21:15:38 poll-08 (+160s)       3.15 3.46 4.30   io=9.16
21:15:58 poll-09 (+180s)       2.88 3.38 4.25   io=8.77
21:16:18 poll-10 (+200s)       2.95 3.37 4.23   io=9.46
21:16:38 poll-11 (+220s)       3.16 3.39 4.22   io=9.34
21:16:58 poll-12 (+240s)       2.82 3.30 4.17   io=9.37
21:17:19 poll-13 (+260s)       2.31 3.15 4.10   io=9.71
21:17:39 poll-14 (+280s)       2.60 3.15 4.08   io=9.50
21:17:59 poll-15 (+300s)       2.41 3.08 4.04   io=9.64
21:18:19 poll-16 (+320s)       2.34 3.02 4.00   io=9.27
21:18:39 poll-17 (+340s)       2.40 2.99 3.96   io=9.78
21:18:59 poll-18 (+360s)       2.48 2.97 3.94   io=9.38
21:19:20 poll-19 (+380s)       2.68 2.99 3.92   io=9.32
21:19:40 poll-20 (+400s)       2.65 2.96 3.89   io=9.68
21:20:00 poll-21 (+420s)       1.96 2.78 3.81   io=1.57
```

**Wait recorded: 21 × 20 s = 420 s** until load1 first fell below 2.0
(1.96 at poll-21; harness's own before-sample seconds later read 1.80).
The release walk was launched immediately in that window. Competitor
presence never cleared during the wait, so from this point every run below
is a **labelled-competitor diagnostic**, non-certifying regardless of its
load samples.

## 2. Release walk 90 s — attempt 1 (the only release attempt)

Command (runbook §4.2 activation via in-tree harness, pid-resolved own
window only; `BUDGET+WALK+FPS_LOG`, jobs=1):

```
DISPLAY=:0 python3 tools/fps_harness.py --mode walk --timeout 90 --jobs 1 \
  --stream-budget --label perf1relwalk \
  --out-dir /tmp/opencode/perf1w3/relwalk --json /tmp/opencode/perf1w3/relwalk.json
python3 tools/stream_classify.py --profile release \
  --load1 2.4 --load1-before 1.8 <relwalk.err>
```

Harness: exit 0, child pid 778738, own winid `0x6600003` **pid-match**
(`pid_candidates=["0x6600003"]`, pre_winids `[0x5e00003, 0x6200003]` — the
two foreign windows listed, never touched), 24 `cascade-fps` windows.
Labels: `['COMPETITOR-PRESENT']`,
`certifying_eligible=False reasons=['competitor cascade present']`.
Loads: before `[1.80, 2.74, 3.79]` (**<2 ✓**), during max **2.40** over
19 samples every 5 s (**<3 at every sample ✓**), after `[2.21, 2.65, 3.66]`.
FPS excl. w1 (informational, competitor-present): median 35.4, mean 35.17,
min–max 31.4–39.0, n=23 — not comparable to the clean ~59.95 ceiling
(Wave-2 PERF1) precisely because two other cascades were rendering.

Classifier output **verbatim** (exit 1):

```
stream_classify: profile=release source=/tmp/opencode/perf1w3/relwalk/20261214T212005_perf1relwalk.err
load: load1=2.4, load1-before=1.8
windows: total=24 excluded_w1=1 streaming_post_w1=6 idle_post_w1=17 malformed_stream_lines=0

 win class         frames    max_ms hitches>50ms   jobs  stream_ms  notes
   1 excluded-w1      120    1342.2           14    119     2451.5  excluded-w1
   2 streaming        120      65.3            5     49      891.0
   3 idle             120      72.4            3      0        0.2
   4 streaming        120      69.5            4     26      498.5
   5 idle             120      75.2            2      0        0.3
   6 streaming        120      82.1            7     60     1083.9  G1>75
   7 streaming        120      81.7            2     23      389.5  G1>75
   8 streaming        120      81.1            5     60     1056.2  G1>75
   9 streaming        120     100.0            7      8      161.6  G1>75
  10 idle             120      66.4            1      0        0.2
  11 idle             120      63.3            2      0        0.3
  12 idle             120      55.5            3      0        0.2
  13 idle             120      58.4            2      0        0.5
  14 idle             120      82.3            3      0        0.2
  15 idle             120      82.2            4      0        0.2
  16 idle             120      80.3            4      0        0.2
  17 idle             120      83.7            4      0        0.2
  18 idle             120      63.6            2      0        0.2
  19 idle             120      59.8            3      0        0.2
  20 idle             120      60.4            5      0        0.3
  21 idle             120      62.5            2      0        0.3
  22 idle             120      64.8            4      0        0.3
  23 idle             120      50.5            1      0        0.2
  24 idle             120      83.3            3      0        0.2

streaming (w2+, jobs>0): count=6, worst=100.0 ms, hitches>50ms=30
idle (w2+, jobs=0): count=17, worst=83.7 ms, hitches>50ms=48

G1: FAIL - streaming worst 100.0 ms > 75 ms cap; windows over cap: w6,w7,w8,w9
G2: FAIL - streaming hitches>50ms total=30 > 2/run budget (in w2,w4,w6,w7,w8,w9)
G3: PASS - idle count=17, worst=83.7 ms, hitches>50ms=48 (excluded from G1/G2)
D1: NOT-APPLICABLE - debug clause; profile=release
G4/G5/G6/D2: NOT-EVALUATED - settle/cross-run oracles, outside the G1-G3/D1 stream-window clauses encoded here
VERDICT: FAIL
```

Hand-check (one window vs raw line, per spec): classifier w6
(`82.1 / 7 / 60 / 1083.9`) == raw
`cascade-stream: frames=120 max_ms=82.1 hitches>50ms=7 jobs=60 stream_ms=1083.9 pending_gen=0 pending_prep=0 pending_reprep=23 loaded=88 prepared=88` ✓.

**§5 gate verdict for this run: INCONCLUSIVE-contended (competitor-present),
not certifying FAIL and not PASS.** Load conditions *were* met
(1.80 before, ≤2.40 during), so the classifier's FAIL is its load-conclusive
reading; but spec §5's certifying definition also requires no competitor
cascade, and two were present throughout. The breaches are recorded plainly
above (G1 worst 100.0 ms w9; G2 total 30) as a labelled-competitor
diagnostic — under three rendering cascades on 4 cores they cannot be
attributed to the budgeted streaming path, and they cannot certify either
bound outcome.

### Settled oracle (release) — exact

| centre (loaded) | at_frame | vertices_desired | jobs_total (cum.) | stream_ms_total |
|---|---|---|---|---|
| 49 | 142 | **369012** | 142 | 2923.2 |
| 56 | 205 | **326624** | 168 | 3342.5 |
| 63 | 445 | **303104** | 194 | 3841.2 |
| 88 | 742 | **276472** | 277 | 5314.7 |
| 109 | 967 | **282072** | 345 | 6532.5 |

All `vertices_desired`, `at_frame`, and `jobs_total` match the Wave-2 oracle
(PERF2 §2.5 / PERF1 §2) **exactly** (G4 settle correctness ✓, load-independent).
**G6:** final `stream_ms_total=6532.5 ms` is +24.3% above the Wave-2 band top
(5255 ms) / +28.7% above its bottom — outside ±5%, **explained** by the
competitor-present diagnostic conditions above (three cascades rendering;
own-window FPS ~35 vs the clean ~60 ceiling; io `some avg10` 1.05 before →
15.7 after). Per §5 G6 the drift check is only meaningful on a certifying
run, so no G6 PASS/FAIL is claimed from this number.

### Startup (from this run 1, runbook §6.1)

| Term | Value |
|---|---|
| t_atlas (spawn → atlas line) | **1.045 s** (atlas: `local-assets/vanilla-1.8.9`) |
| activation t_rel | 1.663 s (winid `0x6600003`, pid-match) |
| t_first (spawn → first `cascade-fps:`) | **8.383 s** |
| First-window avg_ms (w1) | 61.0 ms (120 frames = 7.320 s; w1: 119 jobs, max 1342.2 ms, excluded) |
| **residual = t_first − t_atlas − 120·avg_ms/1000** | **8.383 − 1.045 − 7.320 = 0.018 s** |
| First settled line | t=9.16 s, `at_frame=142 … vertices_desired=369012 jobs_total=142 stream_ms_total=2923.2` |

Residual 0.018 s agrees with Wave-2's 0.021 s (PERF1) / 0.024 s (PERF2 walk1)
within 6 ms — the post-streaming reading applies (runbook §6.2: w1 contains
the budgeted fill; residual no longer isolates a sync burst, settled-at-142
is the fill evidence). `t_atlas=1.045 s` is above the clean 0.15–0.5 s band:
IO luck under loadlabel io avg10 rising 1.05→15.66 during the run with two
competitor cascades active; reported with its label, not headlined (§6.2).

## 3. Idle control 60 s (no walk) — competitor diagnostic

Command:

```
DISPLAY=:0 python3 tools/fps_harness.py --mode idle --timeout 60 --jobs 1 \
  --stream-budget --label perf1idle \
  --out-dir /tmp/opencode/perf1w3/idle --json /tmp/opencode/perf1w3/idle.json
python3 tools/stream_classify.py --profile release \
  --load1 2.8 --load1-before 2.39 <idle.err>
```

Harness: exit 0, child pid 781362, own winid `0x6600003` pid-match, foreign
windows untouched/alive after. Labels:
`['COMPETITOR-PRESENT', 'CONTENDED-load-before>=2']`,
`certifying_eligible=False` (competitor present; `load1_before=2.39>=2.0`).
Loads: before `[2.39, 2.67, 3.65]`, during max **2.80** (<3 ✓ at every
sample), after `[2.62, 2.67, 3.59]`. FPS excl. w1: median **36.3**, mean
36.23, min–max 35.1–37.1, n=16, every w2+ window `49/49/369012` — *not*
comparable to Wave-2's clean idle median 59.95 (PERF1 §1) for the reason in
§1.2; the settled-state comparability fields themselves hold exactly.
Spawn settle: only settled line `at_frame=142 … vertices_desired=369012
jobs_total=142` ✓.

Classifier output **verbatim** (exit 2):

```
stream_classify: profile=release source=/tmp/opencode/perf1w3/idle/20261214T212150_perf1idle.err
load: load1=2.8, load1-before=2.39
load: INCONCLUSIVE-contended - load1-before=2.39 >= 2 (spec section 5: <2.0 before)
windows: total=17 excluded_w1=1 streaming_post_w1=1 idle_post_w1=15 malformed_stream_lines=0

 win class         frames    max_ms hitches>50ms   jobs  stream_ms  notes
   1 excluded-w1      120     137.9           18    119     2604.6  excluded-w1
   2 streaming        120     110.1            5     23      488.5  G1>75
   3 idle             120      65.9            5      0        0.2
   4 idle             120      62.7            4      0        0.2
   5 idle             120      55.4            2      0        0.2
   6 idle             120      76.7            4      0        0.2
   7 idle             120      63.1            3      0        0.2
   8 idle             120      81.8            2      0        0.2
   9 idle             120      73.9            3      0        0.3
  10 idle             120      71.5            4      0        0.2
  11 idle             120      74.8            3      0        0.2
  12 idle             120      65.9            6      0        0.2
  13 idle             120      68.7            4      0        0.2
  14 idle             120      60.9            2      0        0.2
  15 idle             120      63.7            3      0        0.2
  16 idle             120      57.1            2      0        0.2
  17 idle             120      58.7            3      0        0.2

streaming (w2+, jobs>0): count=1, worst=110.1 ms, hitches>50ms=5
idle (w2+, jobs=0): count=15, worst=81.8 ms, hitches>50ms=50

G1: FAIL - streaming worst 110.1 ms > 75 ms cap; windows over cap: w2
G2: FAIL - streaming hitches>50ms total=5 > 2/run budget (in w2)
G3: PASS - idle count=15, worst=81.8 ms, hitches>50ms=50 (excluded from G1/G2)
D1: NOT-APPLICABLE - debug clause; profile=release
G4/G5/G6/D2: NOT-EVALUATED - settle/cross-run oracles, outside the G1-G3/D1 stream-window clauses encoded here
VERDICT: INCONCLUSIVE-contended
```

**Idle-window report (the control's purpose):** the settled zero-work
population is w3–w17 (**15 idle windows, all `jobs=0`, `stream_ms≈0.2`**):
worst **81.8 ms** (w8), 50 hitch frames total, every idle window `>50 ms`
(min 55.4 ms, w5), 8/15 windows `>65 ms`. **HOST-ANOMALY (G3): NO** — idle
worst 81.8 ms ≤ 90 ms, classifier G3 PASS. Two honest caveats, stated rather
than hidden: (a) this is **not a clean floor measurement** — load-before
2.39 ≥2 and two competitor cascades were rendering throughout (own FPS
median 36.3 vs the clean ~60 ceiling), so the elevated idle maxima are
competitor-inflated and this control does **not** trigger §5's
“floor >65 ms ⇒ integrator re-derives the cap” clause as a clean finding —
the >65 ms windows are reported above for the integrator to weigh, with
their contended label attached; (b) the classifier's G1/G2 FAIL rows above
fire on w2 alone, which is the spawn-fill tail (`jobs=23`), not a teleport
window — in an idle control that clause reading is mechanical, and the
control's evidence is the idle population + G3, as briefed. (Wave-2's clean
floor was 59.5–61.8 ms in 3/99 idle windows, PERF2 §§3–5; nothing here
revises it.)

**§5 gate verdict: INCONCLUSIVE-contended** (load-before + competitor).

## 4. Debug walk 180 s — run as labelled diagnostic

Pre-run check (21:23:08): load1 **2.84** (<3), competitors 566205+732770
present, no cargo. Since load1 <3 at launch, the debug walk was run (mission
step 4) as a labelled-competitor diagnostic; its own samples then breached
both load thresholds, and the classifier verdict below governs:

```
DISPLAY=:0 python3 tools/fps_harness.py --binary target/debug/cascade \
  --mode walk --timeout 180 --jobs 1 --stream-budget \
  --label perf1dbgwalk --out-dir /tmp/opencode/perf1w3/dbgwalk \
  --json /tmp/opencode/perf1w3/dbgwalk.json
python3 tools/stream_classify.py --profile debug \
  --load1 3.73 --load1-before 2.86 <dbgwalk.err>
```

Harness: exit 0, child pid 783551, own winid `0x6600003` resolved by
**elimination-single-new-winid** (`pid_candidates=[]`,
`new_candidates=["0x6600003"]` vs pre_winids `[0x5e00003, 0x6200003]` —
uniquely distinguishable; only that winid was activated, foreign windows
untouched and alive after), 34 windows. Labels:
`['COMPETITOR-PRESENT', 'CONTENDED-load-before>=2', 'CONTENDED-load-during>=3']`,
`certifying_eligible=False`. Loads: before `[2.86, 2.73, 3.59]`, during max
**3.73** (breached ≥3 from sample during[2] onward in stretches), after
`[3.67, 3.02, 3.54]`.

Classifier output **verbatim** (exit 2):

```
stream_classify: profile=debug source=/tmp/opencode/perf1w3/dbgwalk/20261214T212316_perf1dbgwalk.err
load: load1=3.73, load1-before=2.86
load: INCONCLUSIVE-contended - load1=3.73 >= 3 (spec section 5: <3.0 at every sample during); load1-before=2.86 >= 2 (spec section 5: <2.0 before)
windows: total=34 excluded_w1=1 streaming_post_w1=6 idle_post_w1=27 malformed_stream_lines=0

 win class         frames    max_ms hitches>50ms   jobs  stream_ms  notes
   1 excluded-w1      120     546.1          120    119    17140.0  excluded-w1
   2 streaming        120     362.2           52     49     7542.8  D1>250
   3 idle             120      73.4            5      0        0.5
   4 streaming        120     346.3           29     26     3887.3  D1>250
   5 idle             120      61.3            3      0        1.9
   6 streaming        120     345.9           63     60     8172.3  D1>250
   7 streaming        120     286.1           31     23     3157.1  D1>250
   8 streaming        120     407.9           66     60     8269.2  D1>250
   9 streaming        120     217.2           15      8     1293.6
  10 idle             120      88.4            9      0        0.5
  11 idle             120      70.4            5      0        0.4
  12 idle             120      68.4            6      0        0.6
  13 idle             120      82.9            8      0        0.5
  14 idle             120     153.2           10      0        0.5
  15 idle             120      76.1            6      0        0.4
  16 idle             120      78.6            8      0        0.4
  17 idle             120      57.5            4      0        0.4
  18 idle             120      81.2            4      0        0.5
  19 idle             120     106.8            8      0        0.4
  20 idle             120      79.6            3      0        0.5
  21 idle             120     85.3            9      0        0.5
  22 idle             120      78.7            6      0        0.4
  23 idle             120      88.6            6      0        0.5
  24 idle             120      81.5            9      0        0.7
  25 idle             120      72.7            4      0        0.4
  26 idle             120      74.1            9      0        0.4
  27 idle             120      79.0            7      0        0.4
  28 idle             120      82.4            9      0        0.4
  29 idle             120      79.5            7      0        0.5
  30 idle             120      70.3            6      0        0.5
  31 idle             120      83.5            6      0        0.5
  32 idle             120      92.5           10      0        0.4
  33 idle             120      88.0            5      0        0.4
  34 idle             120      94.6            9      0        0.5

streaming (w2+, jobs>0): count=6, worst=407.9 ms, hitches>50ms=256
idle (w2+, jobs=0): count=27, worst=153.2 ms, hitches>50ms=181

G1: NOT-APPLICABLE - release clause; profile=debug (debug hitches>50 unbounded)
G2: NOT-APPLICABLE - release clause; profile=debug (debug hitches>50 unbounded)
G3: NOT-APPLICABLE - release clause; idle telemetry reported above, D1 no->=500 rule applies to idle windows
D1: FAIL - streaming over 250 ms cap: w2,w4,w6,w7,w8 (worst 407.9 ms)
G4/G5/G6/D2: NOT-EVALUATED - settle/cross-run oracles, outside the G1-G3/D1 stream-window clauses encoded here
VERDICT: INCONCLUSIVE-contended
```

Hand-check: classifier w8 (`407.9 / 66 / 60 / 8269.2`) == raw
`cascade-stream: frames=120 max_ms=407.9 hitches>50ms=66 jobs=60 stream_ms=8269.2 pending_gen=0 pending_prep=0 pending_reprep=8 loaded=109 prepared=109` ✓.
Raw D1 reading (diagnostic only): streaming worst 407.9 ms over the 250 ms
cap in w2/w4/w6/w7/w8; the **≥500 ms arm is not triggered** post-w1 (worst
any-window 407.9 ms; worst idle 153.2 ms, w14).

**§5 gate verdict: INCONCLUSIVE-contended** (competitor + load-before 2.86
≥2 + load-during max 3.73 ≥3) — not a certifying D1 PASS or FAIL.

Debug settled oracle — **identical to release** (D2 ✓):

| centre (loaded) | at_frame | vertices_desired | jobs_total | release stream_ms_total | debug stream_ms_total |
|---|---|---|---|---|---|
| 49 | 142 | **369012** | 142 | 2923.2 | 20789.9 |
| 56 | 205 | **326624** | 168 | 3342.5 | 24682.6 |
| 63 | 445 | **303104** | 194 | 3841.2 | 28570.3 |
| 88 | 742 | **276472** | 277 | 5314.7 | 39901.5 |
| 109 | 967 | **282072** | 345 | 6532.5 | 49464.2 |

## 5. Release-attempt accounting + certification logic

- **Release attempts: exactly 1** (the §2 walk). No second attempt was made:
  the brief permits a retry only when the first attempt was
  contender-invalidated by a *transient spike*; this attempt's load samples
  never spiked (1.80 before, ≤2.40 during) — its invalidation is the
  **persistent** presence of competitors 566205+732770, verified present at
  every poll (21:12–21:20) and before/after every run, and still present
  with load1 4.41 at the post-debug decision check (21:26:26). A retry under
  identical conditions could not become certifying and would be
  rerun-shopping; 1 ≤ 2-attempt cap, both conditions reported.
- G5 (legacy straight-cross ≥200 ms) was not in this auditor's run list
  (steps 2–4 are budgeted runs); it is **not evaluated** here and no claim is
  made on it. G4/D2 settle equality above is the hand-checked oracle.

| Run | load1 before (<2?) | load1 during max (<3?) | Competitor cascade? | Classifier verdict (verbatim, §4) | §5 certification verdict |
|---|---|---|---|---|---|
| release walk 90 s (attempt 1) | 1.80 ✓ | 2.40 ✓ | **YES — 566205, 732770** | `VERDICT: FAIL` (exit 1; G1/G2 FAIL, G3 PASS) | **INCONCLUSIVE-contended — not certified** |
| idle control 60 s | 2.39 ✗ | 2.80 ✓ | **YES — 566205, 732770** | `VERDICT: INCONCLUSIVE-contended` (exit 2; G3 PASS, no HOST-ANOMALY) | **INCONCLUSIVE-contended — not certified** |
| debug walk 180 s | 2.86 ✗ | 3.73 ✗ | **YES — 566205, 732770** | `VERDICT: INCONCLUSIVE-contended` (exit 2; raw D1 FAIL diagnostic) | **INCONCLUSIVE-contended — not certified** |

## 6. Bottom line

1. **The restated bound is NOT certified by PERF1 in Wave 3.** PASS requires
   classifier `VERDICT: PASS` on a competitor-free, load-clean run; no run
   here met the competitor condition (pre-existing user/integrator Cascades
   566205 `0x05e00003` + 732770 `0x06200003` throughout, never touched), so
   per spec §5 every run is INCONCLUSIVE-contended for certification —
   stated plainly, with the raw classifier FAILs (release G1/G2; debug D1
   diagnostic) reported verbatim rather than laundered into a PASS or a
   certifying FAIL.
2. **What the diagnostics do show:** settle correctness is exact and
   profile-independent (G4/D2 oracle identical at all five centres in
   release and debug, §2/§4 tables; startup residual 0.018 s agrees with
   Wave-2's 0.021–0.024 s); under competitor contention the raw windows
   breach the restated caps by wide margins (release streaming worst
   100.0 ms/30 hitches; debug streaming worst 407.9 ms) while idle windows
   stay ≤90 ms (worst 81.8 ms idle control / 83.7 ms walk — no HOST-ANOMALY),
   and own-window FPS halves (~35 vs ~60 ceiling) — the signature of three
   cascades sharing one 4-core HDD host, not a measurement of the budgeted
   path alone.
3. **To certify**, the integrator needs a competitor-free window (the two
   pre-existing Cascades closed by their owners — this auditor may not touch
   them): poll to load1 <2.0 as in §1.3, then one 90 s release walk +
   classifier. Until such a run exists, Wave-3 gate item 3 (“restated bound
   certified under §5”) must be recorded for PERF1 as **honestly failed to
   certify / INCONCLUSIVE-contended**, with PERF2's independent result
   standing separately (never averaged with these contended diagnostics).

Evidence: `/tmp/opencode/perf1w3/poll-load.txt`,
`relwalk{,-console}.txt` + `relwalk.json` + `relwalk/20261214T212005_perf1relwalk.*`,
`idle-classify.txt` + `idle.json` + `idle/20261214T212150_perf1idle.*`,
`dbgwalk-classify.txt` + `dbgwalk.json` +
`dbgwalk/20261214T212316_perf1dbgwalk.*`. No code was edited and nothing was
committed by PERF1; the only in-tree write is this report.
