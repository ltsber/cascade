# Wave 3 — PERF2 independent repeat report (Perf Auditor 2)

- **Role:** Perf Auditor 2 of Wave 3, independent repeat measurement. Mission:
  certify (or honestly fail to certify) the **restated bound**
  (`docs/waves/wave-03-spec.md` §5, runbook §8.2) under the §5 certifying-run
  rule, classified exclusively with the in-tree
  `tools/stream_classify.py`. **This file is the only in-tree deliverable.
  No code edits, no commit.** Scratch logs are outside the repo in
  `/tmp/opencode/perf2w3/` (`poll-load.txt`, `relwalk*`, `idle*`, each with
  harness `.err/.out/.load/_summary.json/_transcript.txt` + classifier
  `.txt`).
- **Certification verdict (up front, plainly):**

  > **BLOCKED-BY-COMPETITOR — NOT CERTIFIED.**
  > In a ~10-minute poll (21:28:55–21:39:00 IST, 31 polls) a
  > competitor-free + load1<2 window **never occurred**: the two
  > pre-existing Cascade processes 566205 and 732770 were present at every
  > poll, even during the final three polls when load1 fell below 2.
  > Spec §5 requires *“no competitor cascade/cargo”* for a certifying run;
  > otherwise the run is **INCONCLUSIVE-contended (never PASS/FAIL)**.
  > Per the blocked branch instruction, exactly ONE labelled-competitor
  > diagnostic release walk plus an idle floor control were then run.
  > Both are INCONCLUSIVE-contended at the §5 gate (the release walk also
  > on load-during; the idle control also on load-before/during). Their
  > raw classifier clauses are quoted verbatim below (release raw G1/G2
  > FAIL; idle G3 UNKNOWN-LOAD). **PASS is claimed nowhere for the bound,
  > and no certifying PASS or FAIL is claimed from either diagnostic.**
  > Settle-oracle correctness (G4) is exact in the release walk and is
  > reported as such — it is not bound certification. No debug walk was
  > run: that branch requires a competitor-free window, which never
  > occurred.

## 0. Bound being certified (spec §5 / runbook §8.2, restated)

Window = one `cascade-stream:` line (120 frames); **w1 excluded**;
post-teleport = w2+; *streaming* = `jobs>0`, *idle* = `jobs=0`.
Certifying run: **load1 <2.0 before, <3.0 at every sample during, no
competitor cascade/cargo**; otherwise INCONCLUSIVE-contended.

- **Release, budgeted (default jobs=1):** G1 every post-teleport streaming
  window `max_ms ≤ 75`. G2 streaming-window `hitches>50ms ≤ 2` per run.
  G3 idle windows excluded from G1/G2 but reported; idle worst `>90 ms` at
  load `<3` = HOST-ANOMALY (not a streaming FAIL). G4 settle oracle.
  G5 legacy validation. G6 `stream_ms_total` to final settle within ±5%
  of the Wave-2 band (5076–5255 ms) or explained.
- **Debug, budgeted:** D1 every streaming window `max_ms ≤ 250`; no frame
  `≥500 ms` in any post-teleport window incl. idle. D2 settle oracle
  identical to release. (Debug `hitches>50` unbounded.)

The classifier encodes G1–G3/D1 plus the load rule (`--load1` = max
during, `--load1-before`); G4/G5/G6/D2 are hand-checked here. It cannot
see competitors, so the §5 competitor condition is applied separately
for each run's gate verdict. Classifier self-test before the walks:
**20/20 passed** (`SELF-TEST SUMMARY: 20/20 passed`, `SELF-TEST: PASS`,
exit 0).

## 1. Preconditions

### 1.1 Host, tree, binaries — no rebuild

Host `asus`, 4 cores, X11, repo `/home/ltsber/minecraft-1.8.9-rust`,
HEAD `b6d67c2f09af6dd8ef56172cb29139f7f88598a6`. Same HEAD and same
binary hashes as PERF1. Staleness check (binary mtime vs newest source
mtime): **both binaries postdate both sources, so no rebuild was
performed**; no cargo invocation was needed, so jobs≤2/TMPDIR/--offline
were not exercised:

| Path | Size (B) | mtime (+05:30) | sha256 |
|---|---|---|---|
| `target/release/cascade` | 7,107,344 | 2026-12-14 20:37:34 | `6559e6d60bfaed6693d62148bc3623ae86520fb33b51d894b3a460465e13e681` |
| `target/debug/cascade` (not run; blocked branch) | 98,749,240 | 2026-12-14 20:56:17 | `026ebd4a9fa891a1d92c60e817064930c632c080ae46d748eb4363f8695a100f` |
| `crates/mc189-game/src/play.rs` | 58,593 | 2026-12-14 20:21:58 | `53f469e102816ce92166a86ddd312beed811418e91c4ea78144e1eab3323e0a1` |
| `crates/mc189-render/src/glow_renderer.rs` | 40,732 | 2026-12-14 20:34:20 | `8b5b8c057e94b6586068a30c4cc38f0225f1c3e91de907d0618099670710f2f8` |

Real atlas in every run (`atlas built from local-assets/vanilla-1.8.9`),
cwd = repo root, default seed (bare invocation), jobs=1 explicit for
both runs. Pre-existing tree state (not PERF2's): `M docs/PROGRESS.md`,
untracked `wave-03-perf1.md`/`wave-03-t1.md`/`wave-03-t2.md` at session
start.

### 1.2 Competitors — present throughout (never touched)

Two pre-existing Cascade processes/windows were present at **every**
poll and before/after both runs, identified in polls and in the
harness pre-snapshots strictly by their pid↔winid pairs
(`wmctrl -l -p`):

- pid **566205**, winid `0x05e00003`, `Cascade (1.8.9 playable slice)`
- pid **732770**, winid `0x06200003`, `Cascade (1.8.9 playable slice)`

They were **never activated, raised, clicked, or signalled**, and both
were still alive after each run
(`preexisting_pids_still_alive_after: {566205: True, 732770: True}` in
both harness JSONs). No `cargo` process was observed at any poll or
pre/post check.

**Activation-resolution disclosure (not relabelled):** the in-tree
harness tries pid-match first. In both of this auditor's runs it
returned `pid_candidates=[]` and resolved the own window by
elimination-single-new-winid: the single new winid `0x6600003` against
the pre-launch snapshot `pre_winids=["0x5e00003","0x6200003"]` (the two
competitor winids). Every `wmctrl`/`xdotool` command in both runs was
issued only against `0x6600003` (command lists in the harness JSONs);
no command touched either competitor winid. I therefore do **not**
claim literal pid-match resolution of the own winid (the JSON says
elimination); competitor identification was by exact pid↔winid pair
throughout. No PASS rests on this distinction — certification is
BLOCKED regardless, because the competitors were present.

### 1.3 Poll for a competitor-free + load1<2 window — never occurred (31 polls, 605 s)

Polled every 20 s from 21:28:55 for up to ~10 min, recording
`/proc/loadavg`, io pressure, `pgrep -a -x cascade/cargo`, and
`wmctrl -l -p` Cascade lines (`/tmp/opencode/perf2w3/poll-load.txt`).
Stop condition was competitor-free (no `cascade` pid at all) **and**
load1<2.0. Competitors 566205+732770 and no cargo at **every** poll:

```
21:28:55 poll-00 elapsed=0s    load1=12.04 io_some_avg10=35.28  cascade=566205,732770 cargo=none
21:29:15 poll-01 elapsed=20s   load1=12.18 io_some_avg10=18.62  cascade=566205,732770 cargo=none
21:29:35 poll-02 elapsed=40s   load1=12.36 io_some_avg10=11.49  cascade=566205,732770 cargo=none
21:29:55 poll-03 elapsed=60s   load1=12.14 io_some_avg10=10.02  cascade=566205,732770 cargo=none
21:30:16 poll-04 elapsed=81s   load1=11.64 io_some_avg10=9.51   cascade=566205,732770 cargo=none
21:30:36 poll-05 elapsed=101s  load1=12.25 io_some_avg10=10.55  cascade=566205,732770 cargo=none
21:30:56 poll-06 elapsed=121s  load1=12.12 io_some_avg10=9.54   cascade=566205,732770 cargo=none
21:31:16 poll-07 elapsed=141s  load1=11.17 io_some_avg10=9.47   cascade=566205,732770 cargo=none
21:31:36 poll-08 elapsed=161s  load1=11.59 io_some_avg10=11.73  cascade=566205,732770 cargo=none
21:31:56 poll-09 elapsed=181s  load1=12.54 io_some_avg10=10.47  cascade=566205,732770 cargo=none
21:32:17 poll-10 elapsed=202s  load1=12.72 io_some_avg10=9.89   cascade=566205,732770 cargo=none
21:32:37 poll-11 elapsed=222s  load1=12.06 io_some_avg10=9.38   cascade=566205,732770 cargo=none
21:32:57 poll-12 elapsed=242s  load1=15.47 io_some_avg10=16.16  cascade=566205,732770 cargo=none
21:33:17 poll-13 elapsed=262s  load1=17.37 io_some_avg10=30.04  cascade=566205,732770 cargo=none
21:33:38 poll-14 elapsed=283s  load1=17.18 io_some_avg10=60.64  cascade=566205,732770 cargo=none
21:33:59 poll-15 elapsed=303s  load1=17.87 io_some_avg10=22.30  cascade=566205,732770 cargo=none
21:34:19 poll-16 elapsed=324s  load1=15.70 io_some_avg10=11.15  cascade=566205,732770 cargo=none
21:34:39 poll-17 elapsed=344s  load1=14.80 io_some_avg10=9.52   cascade=566205,732770 cargo=none
21:34:59 poll-18 elapsed=364s  load1=13.88 io_some_avg10=9.33   cascade=566205,732770 cargo=none
21:35:19 poll-19 elapsed=384s  load1=11.97 io_some_avg10=9.45   cascade=566205,732770 cargo=none
21:35:39 poll-20 elapsed=404s  load1=12.61 io_some_avg10=9.58   cascade=566205,732770 cargo=none
21:36:00 poll-21 elapsed=425s  load1=11.85 io_some_avg10=9.00   cascade=566205,732770 cargo=none
21:36:20 poll-22 elapsed=445s  load1=10.24 io_some_avg10=7.65   cascade=566205,732770 cargo=none
21:36:40 poll-23 elapsed=465s  load1=7.39  io_some_avg10=1.03   cascade=566205,732770 cargo=none
21:37:00 poll-24 elapsed=485s  load1=5.59  io_some_avg10=0.42   cascade=566205,732770 cargo=none
21:37:20 poll-25 elapsed=505s  load1=4.23  io_some_avg10=0.41   cascade=566205,732770 cargo=none
21:37:40 poll-26 elapsed=525s  load1=3.11  io_some_avg10=3.11   cascade=566205,732770 cargo=none
21:38:00 poll-27 elapsed=545s  load1=2.29  io_some_avg10=0.42   cascade=566205,732770 cargo=none
21:38:20 poll-28 elapsed=565s  load1=1.64  io_some_avg10=0.32   cascade=566205,732770 cargo=none
21:38:40 poll-29 elapsed=585s  load1=1.54  io_some_avg10=0.09   cascade=566205,732770 cargo=none
21:39:00 poll-30 elapsed=605s  load1=1.17  io_some_avg10=0.17   cascade=566205,732770 cargo=none
```

**Poll recorded: 31 polls (00–30) over 605 s.** Load1 first fell below
2.0 only at poll-28 (1.64), poll-29 (1.54), poll-30 (1.17) — but both
competitors were still present in all three, so the joint
competitor-free + load1<2 condition **never occurred**. The deadline
branch therefore applies (§2–§3): one labelled-competitor diagnostic
release walk + idle floor control, certification
**BLOCKED-BY-COMPETITOR**. The diagnostic release walk was launched
immediately after the poll (harness before-sample load1 1.07), expressly
as a non-certifying diagnostic — the §5 gate verdict expected for it is
INCONCLUSIVE-contended by the competitor rule irrespective of its load
samples.

## 2. Release walk 90 s — labelled-competitor diagnostic (the only release walk)

Command (runbook §4.2 activation via in-tree harness; own winid only,
see §1.2 disclosure; `BUDGET+WALK+FPS_LOG`, jobs=1):

```
DISPLAY=:0 python3 tools/fps_harness.py --mode walk --timeout 90 --jobs 1 \
  --stream-budget --label perf2relwalk \
  --out-dir /tmp/opencode/perf2w3/relwalk --json /tmp/opencode/perf2w3/relwalk.json
python3 tools/stream_classify.py --profile release \
  --load1 4.71 --load1-before 1.07 <relwalk.err>
```

Harness: exit 0, child pid 808114, own winid `0x6600003` resolved by
elimination-single-new-winid (`pid_candidates=[]`,
`new_candidates=["0x6600003"]`, `pre_winids=["0x5e00003","0x6200003"]`),
24 `cascade-fps` windows. Labels:
`['COMPETITOR-PRESENT', 'CONTENDED-load-during>=3']`,
`certifying_eligible=False` reasons `['competitor cascade present',
'max_load1_during=4.71>=3.0']`. Loads: before `[1.07, 6.66, 6.72]`
(**<2 ✓**), during max **4.71** over 19 samples every 5 s (breached ≥3
from during[7]=3.05 onward, **<3 at every sample ✗**), after
`[4.43, 6.28, 6.57]`. FPS excl. w1 (informational, competitor-present):
median 36.0, mean 35.67, min–max 31.4–40.6, n=23 — not comparable to
the clean ~59.95 ceiling (Wave-2 PERF1) precisely because two other
cascades were rendering.

Classifier output **verbatim** (exit 2):

```
stream_classify: profile=release source=/tmp/opencode/perf2w3/relwalk/20261214T213913_perf2relwalk.err
load: load1=4.71, load1-before=1.07
load: INCONCLUSIVE-contended - load1=4.71 >= 3 (spec section 5: <3.0 at every sample during)
windows: total=24 excluded_w1=1 streaming_post_w1=6 idle_post_w1=17 malformed_stream_lines=0

 win class         frames    max_ms hitches>50ms   jobs  stream_ms  notes
   1 excluded-w1      120    1340.0           14    119     2286.2  excluded-w1
   2 streaming        120      74.4            3     49      822.6
   3 idle             120      45.4            0        0        0.2
   4 streaming        120      60.0            3     26      442.7
   5 idle             120      56.2            1        0        0.3
   6 streaming        120      76.4            4     60     1023.0  G1>75
   7 streaming        120      96.4            4     23      354.7  G1>75
   8 streaming        120     119.9            5     60      983.7  G1>75
   9 streaming        120      93.4           11        8      223.6  G1>75
  10 idle             120      72.6            5        0        0.2
  11 idle             120      51.4            1        0        0.2
  12 idle             120      57.4            1        0        0.2
  13 idle             120      70.7            3        0        0.2
  14 idle             120      76.4            4        0        0.3
  15 idle             120      60.9            1        0        0.4
  16 idle             120      63.8            1        0        0.2
  17 idle             120      59.4            2        0        0.2
  18 idle             120      60.4            4        0        0.3
  19 idle             120      62.1            1        0        0.2
  20 idle             120      70.6            2        0        0.2
  21 idle             120      68.1            2        0        0.2
  22 idle             120      74.1            3        0        0.2
  23 idle             120      70.2            3        0        0.2
  24 idle             120      69.2            3        0        0.2

streaming (w2+, jobs>0): count=6, worst=119.9 ms, hitches>50ms=30
idle (w2+, jobs=0): count=17, worst=76.4 ms, hitches>50ms=37

G1: FAIL - streaming worst 119.9 ms > 75 ms cap; windows over cap: w6,w7,w8,w9
G2: FAIL - streaming hitches>50ms total=30 > 2/run budget (in w2,w4,w6,w7,w8,w9)
G3: PASS - idle count=17, worst=76.4 ms, hitches>50ms=37 (excluded from G1/G2)
D1: NOT-APPLICABLE - debug clause; profile=release
G4/G5/G6/D2: NOT-EVALUATED - settle/cross-run oracles, outside the G1-G3/D1 stream-window clauses encoded here
VERDICT: INCONCLUSIVE-contended
```

Hand-check: classifier w8 (`119.9 / 5 / 60 / 983.7`) == raw
`cascade-stream: frames=120 max_ms=119.9 hitches>50ms=5 jobs=60 stream_ms=983.7 pending_gen=0 pending_prep=0 pending_reprep=8 loaded=109 prepared=109` ✓.

**§5 gate verdict for this run: INCONCLUSIVE-contended (competitor-
present, and load-during 4.71 ≥3 — the expectation stated before the
run in §1.3), not certifying FAIL and not PASS.** The raw breaches are
recorded plainly above (G1 worst 119.9 ms w8, over cap in w6/w7/w8/w9;
G2 total 30) as a labelled-competitor diagnostic: under three rendering
cascades plus load ≥3 they cannot be attributed to the budgeted
streaming path, and by the §5 competitor rule they cannot certify
either bound outcome. No PASS is claimed from this competitor run.

### Settled oracle (release) — exact

| centre (loaded) | at_frame | vertices_desired | jobs_total (cum.) | stream_ms_total |
|---|---|---|---|---|
| 49 | 142 | **369012** | 142 | 2641.1 |
| 56 | 205 | **326624** | 168 | 3108.7 |
| 63 | 445 | **303104** | 194 | 3551.6 |
| 88 | 742 | **276472** | 277 | 4929.4 |
| 109 | 967 | **282072** | 345 | 6136.7 |

All `vertices_desired`, `at_frame`, and `jobs_total` match the Wave-2
oracle (and PERF1's Wave-3 walk) **exactly** (G4 settle correctness ✓,
load-independent). **G6:** final `stream_ms_total=6136.7 ms` is +16.8%
above the Wave-2 band top (5255 ms) / +20.9% above its bottom — outside
±5%, **explained** by the competitor-present, load-breached diagnostic
conditions above (own-window FPS ~36 vs the clean ~60 ceiling; io
`some avg10` ~1.99 before → ~15 during). Per §5 G6 the drift check is
only meaningful on a certifying run, so no G6 PASS/FAIL is claimed.

### Startup residual (from this release run; runbook §6.1)

| Term | Value |
|---|---|
| t_atlas (spawn → atlas line) | **3.403 s** (atlas: `local-assets/vanilla-1.8.9`) |
| activation t_rel | 4.417 s (winid `0x6600003`, elimination; see §1.2) |
| t_first (spawn → first `cascade-fps:`) | **10.705 s** |
| First-window avg_ms (w1) | 60.71 ms (120 frames = 7.285 s; w1: 119 jobs, max 1340.0 ms, excluded) |
| **residual = t_first − t_atlas − 120·avg_ms/1000** | **10.705 − 3.403 − 7.285 = 0.017 s** |
| First settled line | t=11.381 s, `at_frame=142 … vertices_desired=369012 jobs_total=142 stream_ms_total=2641.1` |

Residual **0.017 s** vs Wave-2's 0.021–0.024 s (−0.004 to −0.007 s) and
PERF1 Wave-3's 0.018 s (−0.001 s): agreement within a few ms, under the
runbook §6.2 post-streaming reading (w1 contains the budgeted fill;
residual no longer isolates a sync burst, settled-at-142 is the fill
evidence). `t_atlas=3.403 s` is well above the clean 0.15–0.5 s band:
IO luck under labelled load (io `some avg10` rising ~2→~16 during the
run with two competitor cascades active); reported with its label, not
headlined (§6.2).

## 3. Idle floor control 60 s (no walk) — labelled-competitor diagnostic

Command:

```
DISPLAY=:0 python3 tools/fps_harness.py --mode idle --timeout 60 --jobs 1 \
  --stream-budget --label perf2idle \
  --out-dir /tmp/opencode/perf2w3/idle --json /tmp/opencode/perf2w3/idle.json
python3 tools/stream_classify.py --profile release \
  --load1 5.1 --load1-before 4.15 <idle.err>
```

Harness: exit 0, child pid 811113, own winid `0x6600003` resolved by
elimination-single-new-winid (`pid_candidates=[]`,
`new_candidates=["0x6600003"]` vs pre_winids
`["0x5e00003","0x6200003"]` — see §1.2), foreign windows
untouched/alive after. Labels:
`['COMPETITOR-PRESENT', 'CONTENDED-load-before>=2', 'CONTENDED-load-during>=3']`,
`certifying_eligible=False` reasons `['competitor cascade present',
'load1_before=4.15>=2.0', 'max_load1_during=5.1>=3.0']`. Loads: before
`[4.15, 6.07, 6.49]`, during max **5.10** over 13 samples, after
`[4.30, 5.80, 6.38]`. FPS excl. w1: median **36.4**, mean 36.23,
min–max 34.5–37.7, n=16, every w2+ window `49/49/369012` — *not*
comparable to Wave-2's clean idle median 59.95 for the reason in §1.2;
the settled-state comparability fields themselves hold exactly.
Spawn settle: only settled line `at_frame=142 … vertices_desired=369012
jobs_total=142` ✓.

Classifier output **verbatim** (exit 2):

```
stream_classify: profile=release source=/tmp/opencode/perf2w3/idle/20261214T214112_perf2idle.err
load: load1=5.1, load1-before=4.15
load: INCONCLUSIVE-contended - load1=5.1 >= 3 (spec section 5: <3.0 at every sample during); load1-before=4.15 >= 2 (spec section 5: <2.0 before)
windows: total=17 excluded_w1=1 streaming_post_w1=1 idle_post_w1=15 malformed_stream_lines=0

 win class         frames    max_ms hitches>50ms   jobs  stream_ms  notes
   1 excluded-w1      120     154.4           11    119     2303.1  excluded-w1
   2 streaming        120      82.6            3     23      384.6  G1>75
   3 idle             120      72.4            3        0        0.2
   4 idle             120      52.4            2        0        0.2
   5 idle             120      67.6            3        0        0.3
   6 idle             120      76.8            3        0        0.2
   7 idle             120      62.3            1        0        0.3
   8 idle             120      66.4            1        0        0.2
   9 idle             120      64.5            3        0        0.2
  10 idle             120      65.9            5        0        0.3
  11 idle             120      60.1            2        0        0.2
  12 idle             120      70.0            2        0        0.3
  13 idle             120     101.4            2        0        0.2
  14 idle             120      48.2            0        0        0.2
  15 idle             120      69.3            2        0        0.2
  16 idle             120      65.7            1        0        0.2
  17 idle             120      79.6            3        0        0.3

streaming (w2+, jobs>0): count=1, worst=82.6 ms, hitches>50ms=3
idle (w2+, jobs=0): count=15, worst=101.4 ms, hitches>50ms=33

G1: FAIL - streaming worst 82.6 ms > 75 ms cap; windows over cap: w2
G2: FAIL - streaming hitches>50ms total=3 > 2/run budget (in w2)
G3: UNKNOWN-LOAD - idle count=15, worst=101.4 ms, hitches>50ms=33 (excluded from G1/G2); idle worst >90 ms but load<3 not confirmed (load1=5.1) - HOST-ANOMALY requires load<3; still excluded, not a FAIL
D1: NOT-APPLICABLE - debug clause; profile=release
G4/G5/G6/D2: NOT-EVALUATED - settle/cross-run oracles, outside the G1-G3/D1 stream-window clauses encoded here
VERDICT: INCONCLUSIVE-contended
```

Hand-check: classifier idle w13 (`101.4 / 2 / 0 / 0.2`) == raw
`cascade-stream: frames=120 max_ms=101.4 hitches>50ms=2 jobs=0 stream_ms=0.2 pending_gen=0 pending_prep=0 pending_reprep=0 loaded=49 prepared=49` ✓.

**Idle-window report (the control's purpose):** the settled zero-work
population is w3–w17 (**15 idle windows, all `jobs=0`, `stream_ms≈0.2`**):
worst **101.4 ms** (w13), 33 hitch frames total, 10/15 windows `>65 ms`,
1/15 `>90 ms`, min 48.2 ms (w14). **HOST-ANOMALY (G3): NOT flagged** —
classifier G3 is `UNKNOWN-LOAD`: the >90 ms window occurred at
load1-during max 5.1, and G3's HOST-ANOMALY arm requires load <3, which
is not confirmed here. This is therefore **not a clean floor
measurement** and does not trigger §5's “floor >65 ms ⇒ integrator
re-derives the cap” clause as a clean finding: load-before 4.15 ≥2,
load-during 5.1 ≥3, and two competitor cascades rendering throughout
(own FPS median 36.4 vs the clean ~60 ceiling) inflate the idle maxima.
The elevated idle windows are reported above with their contended label
for the integrator to weigh; nothing here revises Wave-2's clean floor
(59.5–61.8 ms in 3/99 idle windows, PERF2 §§3–5). Note also the
classifier's G1/G2 FAIL rows fire on w2 alone, the spawn-fill tail
(`jobs=23`), not a teleport window — in an idle control that reading is
mechanical; the control's evidence is the idle population + G3.

**§5 gate verdict: INCONCLUSIVE-contended** (competitor + load-before
+ load-during). No debug walk was run: the debug branch is conditioned
on a competitor-free window with load staying <3, and the
competitor-free window never occurred (§1.3).

## 4. Certification logic

| Run | load1 before (<2?) | load1 during max (<3?) | Competitor cascade? | Classifier verdict (verbatim, §2/§3) | §5 gate verdict |
|---|---|---|---|---|---|
| release walk 90 s (diagnostic, attempt 1 of 1) | 1.07 ✓ | 4.71 ✗ | **YES — 566205, 732770** | `VERDICT: INCONCLUSIVE-contended` (exit 2; raw G1/G2 FAIL, G3 PASS) | **INCONCLUSIVE-contended — not certified** |
| idle control 60 s (diagnostic) | 4.15 ✗ | 5.10 ✗ | **YES — 566205, 732770** | `VERDICT: INCONCLUSIVE-contended` (exit 2; G3 UNKNOWN-LOAD, no HOST-ANOMALY) | **INCONCLUSIVE-contended — not certified** |
| debug walk 180 s | — | — | — | not run (blocked branch; requires competitor-free window) | — |

Release-attempt accounting: **exactly 1** diagnostic release walk (plus
the 1 idle control the blocked branch prescribes). No retry was made:
the blocking condition is the persistent presence of competitors
566205+732770 at all 31 polls and around both runs, not a transient
spike a retry could escape, and any further competitor run could not
become certifying. G5 (legacy straight-cross ≥200 ms) was not in this
auditor's run list; it is **not evaluated** here and no claim is made
on it. G4 settle equality above is the hand-checked oracle.

## 5. Bottom line

1. **Certification verdict: BLOCKED-BY-COMPETITOR.** Exact conditions:
   (a) polls 21:28:55–21:39:00 (31 polls, 605 s) — competitors
   566205 (`0x05e00003`) + 732770 (`0x06200003`) present at **every**
   poll, cargo absent at every poll, load1<2 only at the final three
   polls (1.64/1.54/1.17) **with competitors still present**, so no
   competitor-free + load1<2 window ever occurred; (b) both diagnostic
   runs then ran with the same pair present before/during/after
   (alive-after True/True), release additionally breaching
   load-during (4.71 ≥3) and idle additionally breaching load-before
   (4.15 ≥2) and load-during (5.10 ≥3). Under spec §5's certifying
   definition (load <2 before, <3 during, **no competitor
   cascade/cargo**) neither run is certifying, and “otherwise
   INCONCLUSIVE-contended (never PASS/FAIL)” governs both. **The
   restated bound is NOT certified by PERF2 in Wave 3, and no PASS is
   claimed from any competitor run.**
2. **What the diagnostics show:** settle correctness is exact (G4
   oracle identical at all five centres; idle settled-state fields
   hold); startup residual 0.017 s agrees with PERF1-Wave3's 0.018 s
   and Wave-2's 0.021–0.024 s within a few ms; under competitor +
   load contention the raw windows breach the caps by wide margins
   (release streaming worst 119.9 ms/30 hitches, idle worst 76.4 ms;
   idle control idle worst 101.4 ms — G3 UNKNOWN-LOAD, not
   HOST-ANOMALY, because load<3 was not confirmed) while own-window
   FPS halves (~36 vs ~60 ceiling) — the signature of three cascades
   sharing one 4-core HDD host, not a measurement of the budgeted
   path alone.
3. **To certify**, the integrator needs a competitor-free window (the
   two pre-existing Cascades closed by their owners — this auditor may
   not touch them): poll to competitor-free + load1 <2.0 as in §1.3,
   then one 90 s release walk + classifier (PASS only on a certifying
   run with classifier PASS), an idle control, and a debug walk if
   load stays <3. Until such a run exists, Wave-3 gate item 3
   (“restated bound certified under §5”) must be recorded for PERF2 as
   **BLOCKED-BY-COMPETITOR**, standing independently (never averaged
   with PERF1's contended diagnostics).

Evidence: `/tmp/opencode/perf2w3/poll-load.txt`,
`relwalk-classify.txt` + `relwalk.json` +
`relwalk/20261214T213913_perf2relwalk.*`,
`idle-classify.txt` + `idle.json` +
`idle/20261214T214112_perf2idle.*`. No code was edited and nothing was
committed by PERF2; the only in-tree write is this report.
