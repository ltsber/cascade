# Wave 5 — PERF1 independent certification report (Perf Auditor 1)

- **Role:** Perf Auditor 1 of Wave 5, independent certification
  measurement. Mission: attempt certification of the restated bound
  (`docs/waves/wave-02-fps-runbook.md` §8.2, restating wave-03-spec §5;
  bound + pin rule referenced by `docs/waves/wave-05-spec.md` §11.2 and
  §PERF1/PERF2 row), classified exclusively with the in-tree
  `tools/stream_classify.py`, with render distance pinned to 3 so the
  settled oracle is comparable to the Wave-2/3 radius-3 table
  (PERF2-W4 method, `docs/waves/wave-04-perf2.md` §1.2/§6). **This file
  is the only in-tree write. No code edits, no commit.** Scratch logs
  are outside the repo in `/tmp/opencode/perf1w5/` (`poll-load.txt`,
  `poll.py`, `classifier-selftest.txt`, `settings-rd3.json`, and per-run
  `rd3walk/ rd3idle/ rd3anim/ r6idle/` with harness
  `.err/.out/.load/_summary.json/_transcript.txt` +
  `*-harness.txt`, `*.json`, `*-classify.txt`).
- **Certification verdict (up front, plainly):**

  > **BLOCKED-BY-COMPETITOR — NOT-CERTIFIED.**
  > In a 483 s poll (09:24:39–09:32:43 IST, 25 polls) a
  > competitor-free + load1<2 window **never occurred**: two foreign
  > Cascade processes, pids **50795** and **202963**, were present at
  > **every** poll (cargo never present); load1<2 held only at polls
  > 23–24 (1.85, 1.33) with both competitors still present. No
  > certifying run was therefore made. The blocked-branch runs below
  > (one labelled RD=3 diagnostic walk 90 s + RD=3 idle control 60 s,
  > one RD=3 `CASCADE_SPAWN_ANIMALS2=1` idle 60 s, plus one
  > default-settings radius-6 idle spot-check 60 s) all ran with both
  > competitors present before, during and after. All four classify
  > `VERDICT: INCONCLUSIVE-contended` (exit 2) verbatim, and the §5
  > gate verdict is likewise INCONCLUSIVE-contended regardless of the
  > raw clause bits, because a competitor was present (the classifier
  > cannot see competitors). **CERTIFIED/PASS is claimed nowhere for
  > the bound. Debug walk was not run (§6).**
  >
  > What this session *does* establish, cleanly: **the RD=3 pin works
  > and the radius-3 oracle is reproduced exactly on the current
  > (Wave-5) tree** — walk settles all five oracle centres with exact
  > `at_frame`/`vertices_desired`/`jobs_total`
  > (`142/49/369012/142 … 967/109/282072/345`, §2.1), as do all three
  > RD=3 idle settles (`142/49/369012/142`). And the default-settings
  > (rd 12 → radius 6) idle settle is reproduced exactly:
  > `at_frame=502 loaded=169 vertices_desired=1137728 jobs_total=502`
  > (§5). Animal delta (contended, §4): idle FPS median excl. w1
  > 25.10 (no animals) → 24.75 (`ANIMALS2`), **Δ −0.35 FPS (−1.4%)** —
  > no >5% regression visible, no clean cost proven, hitch attribution
  > to animal tick/mesh **INCONCLUSIVE** (no µs probe exists in-tree).

## 0. Bound being certified (runbook §8.2 / wave-03-spec §5 restated)

Window = one `cascade-stream:` line (120 frames); **w1 excluded**;
post-teleport = w2+; *streaming* = `jobs>0`, *idle* = `jobs=0`.
Certifying run: **load1 <2.0 before, <3.0 at every sample during, no
competitor cascade/cargo**; otherwise **INCONCLUSIVE-contended
(never PASS/FAIL)**.

- **Release, budgeted (default jobs=1):** G1 every post-teleport
  streaming window `max_ms ≤ 75`. G2 streaming-window `hitches>50ms ≤ 2`
  per run. G3 idle windows excluded from G1/G2 but reported; idle
  worst `>90 ms` at load `<3` = HOST-ANOMALY (not a streaming FAIL).
  G4 settle oracle. G5 legacy validation. G6 `stream_ms_total` to
  final settle within ±5% of the Wave-2 band (5076–5255 ms) or
  explained.
- **Debug, budgeted:** D1 every streaming window `max_ms ≤ 250`; no
  frame `≥500 ms` in any post-teleport window incl. idle. D2 settle
  oracle identical to release. (Debug `hitches>50` unbounded.)

The classifier encodes G1–G3/D1 plus the load rule (`--load1` = max
during, `--load1-before`); G4/G5/G6/D2 are hand-checked here. It
cannot see competitors, so the §5 competitor condition is applied
separately for each run's gate verdict. Classifier self-test before
the runs: **20/20 passed** (`SELF-TEST SUMMARY: 20/20 passed`,
`SELF-TEST: PASS`, exit 0; `/tmp/opencode/perf1w5/classifier-selftest.txt`).

Discrepancy noted (evidence over brief wording): the brief says
"runbook §8.2 as updated by W3-I1", but in-tree at session start the
runbook §8.2 G4 bullet is still the old unparameterized wording
(`wave-02-fps-runbook.md:531-535`: "G4 settle oracle unchanged…") and
the runbook is not among the modified files — the radius
parameterization is Wave-5 I8's task (`wave-05-spec.md` §11.2), not yet
landed. This audit therefore applies the §11.2 / PERF2-W4 §6 rule as
instructed by the task: r=3 oracle judged only on RD-pinned-to-3 runs;
r=6 settle judged only against the r=6 row. (Wave-05-spec §5 in the
current file is the I2 model-core section; the restated bound itself
lives in runbook §8.2.)

## 1. Preconditions

### 1.1 Host, tree, binaries — no rebuild

Host `asus`, repo `/home/ltsber/minecraft-1.8.9-rust`,
HEAD `d924ce5ba5e1f91e3e176eb129cfe70490ada347`. Staleness check
(binary mtimes vs `play.rs`/`glow_renderer.rs` mtimes, per brief:
rebuild release only if stale): **both binaries postdate both
sources, so no rebuild was performed and cargo was never invoked**
(`CARGO_BUILD_JOBS<=2`, `TMPDIR=/home/ltsber/.cache/mc189-tmp`,
`--offline` therefore not exercised — no cargo invocation was needed;
`TMPDIR` was set on every harness run):

| Path | Size (B) | mtime (+05:30) | sha256 |
|---|---|---|---|
| `target/release/cascade` | 7,581,272 | 2026-12-15 08:45:15 | `217d566be21e1eef9ddab9600ba72724c70ff16461daa37964093c063b8321f0` |
| `target/debug/cascade` (not run; §6) | 102,418,504 | 2026-12-15 09:07:59 | `352c9dc603ceb90a0d7acfc55f0819f35bd82073af496d0de4135ff1983c8b61` |
| `crates/mc189-game/src/play.rs` | 190,097 | 2026-12-15 08:43:23 | `232f438ce364a9c043b84f4c0c79eb97d21bd0843878459684d2eb59142978d3` |
| `crates/mc189-render/src/glow_renderer.rs` | 50,531 | 2026-12-15 06:49:22 | `3d00c972d9a05ee03cf3d4231af67ac50cae1d6d6f759a2bdb6c06da5bfa08f6` |

Release mtime (08:45:15) > `play.rs` (08:43:23) > `glow_renderer.rs`;
harness JSONs agree (`binary_older_than_play_rs: False` in all four
runs). Real atlas in every run (`atlas built from
local-assets/vanilla-1.8.9`), cwd = repo root, default seed (bare
invocation), jobs=1 explicit for all runs. Pre-existing tree state
(not PERF1-W5's; verified unchanged at session end, §7): modified
`play.rs`, render `atlas.rs`/`lib.rs`/`model.rs`/`model_pig_sheep.rs`,
sim `animal_cow_chicken.rs`/`animal_goals.rs`/`animal_pig_sheep.rs`/
`animal_sounds.rs`/`animals.rs`/`entities.rs`/`lib.rs`,
`docs/PROGRESS.md`; untracked Wave-5 new model/animal files,
`tests/animals_wave5.rs`, and `wave-05-{r1,r2,r3,r4,spec,t1,t2}.md`.

### 1.2 RD=3 pin — method, verification, restore (byte-identical absent state)

Method = PERF2-W4 (§1.2 of wave-04-perf2.md), re-verified in current
code: default `render_distance = 12` (`screens_ui.rs:1272`); startup
reads `$HOME/.config/cascade/settings.json` then
`./cascade-settings.json`, printing `cascade play: settings loaded
from <path>` (`play.rs:471`); `settings_from_file` overwrites every
field (missing keys zero before `clamp()` — a minimal
`{"render_distance":3}` file is therefore **not** equivalent, e.g.
`max_framerate` 0 → 10); streaming radius
`effective_stream_radius(rd) = rd.clamp(2,32).min(6)`
(`play.rs:519-520`). Current `GameSettings::default()`
(`screens_ui.rs:1268-1303`) still matches the PERF2-W4 pin file's
fields.

**Pin file:** full-defaults file = the PERF2-W4 scratch file copied
to `/tmp/opencode/perf1w5/settings-rd3.json`, sha256
`083fe5a9927faf868cc588f15a49b8e650318aa40c0ca3a3dd3a96151da9e23a`
(941 B, `"render_distance": 3`, all other fields at default).

**Preserve/restore:** at session start `~/.config/cascade/` did not
exist and no `./cascade-settings.json` existed (checked). The pin was
installed only for the three RD=3 runs (`mkdir -p
~/.config/cascade`, copy; sha256 `083fe5a9…` re-verified before the
walk and idle runs and after the animal run), and **removed after the
last RD=3 run** (file deleted, directory removed — the exact absent
state restored, verified 09:37:15 and again at session end, §7). The
file's sha256 was unchanged after every RD=3 run (the game only saves
on a settings change while a screen is open; no save occurred).
`./cascade-settings.json` was absent before, during and after.

**Verification that rd 3 actually loaded** (two routes): (a) line 5 of
the `.err` of all three RD=3 runs is
`cascade play: settings loaded from /home/ltsber/.config/cascade/settings.json`
(and count 0 in the radius-6 run's `.err`, which had no file);
(b) settled state itself: RD=3 settles `loaded=49 …
vertices_desired=369012`, every RD=3 window `49/49/369012`, vs
radius-6 `169/1137728` (§5).

### 1.3 Competitors — present throughout (never touched)

Two pre-existing Cascade processes were present at every poll and
before/during/after all four runs:

- pid **50795**, winid `0x05600003`, started Tue Dec 15 07:01:47,
  `./target/release/cascade` (the Wave-4 blocker window);
- pid **202963**, winid `0x05a00003`, started Tue Dec 15 08:26:53,
  `./target/release/cascade` (new since Wave 4).

Neither was **ever activated, raised, clicked, or signalled** — no
`wmctrl`/`xdotool` command was ever issued against `0x05600003` or
`0x05a00003` (command lists in the harness JSONs show only own winid
`0x5e00003`). No competitor `cargo` appeared at any poll or run.

**Activation-resolution disclosure:** in all four runs the harness
returned `pid_candidates=[]` and resolved the own window
(`0x5e00003`; child pids 323081 / 325722 / 327495 / 329547) by
elimination-single-new-winid against the pre-launch snapshot
`pre_winids=["0x5600003","0x5a00003"]`. I.e. pid-match was tried
first and produced no candidate at resolve time; the single-new-winid
elimination is the harness's designed runbook-§4.2 fallback, and every
activation command was issued only against `0x5e00003`. I do **not**
claim literal pid-match resolution. No PASS rests on this —
certification is BLOCKED regardless, because competitors were present
throughout.

### 1.4 Poll for a competitor-free + load1<2 window — never occurred (25 polls, 483 s)

Polled every ~20 s from 09:24:39 for up to ~8 min, recording
`/proc/loadavg`, io pressure, `pgrep -a -x cascade/cargo`, and
`wmctrl -l -p` Cascade lines (`/tmp/opencode/perf1w5/poll-load.txt`,
script `/tmp/opencode/perf1w5/poll.py`; competitor-free defined as no
foreign cascade pid/window — we had launched none yet). Result
(50795 + 202963 present at every poll; cargo never present):

```
09:24:39 poll-00 elapsed=0s   load1=3.69 cascade=50795,202963 cargo=none
09:25:00 poll-01 elapsed=20s  load1=3.13 cascade=50795,202963 cargo=none
09:25:20 poll-02 elapsed=40s  load1=2.75 cascade=50795,202963 cargo=none
09:25:40 poll-03 elapsed=60s  load1=3.12 cascade=50795,202963 cargo=none
09:26:00 poll-04 elapsed=80s  load1=3.23 cascade=50795,202963 cargo=none
09:26:20 poll-05 elapsed=100s load1=3.15 cascade=50795,202963 cargo=none
09:26:40 poll-06 elapsed=120s load1=3.23 cascade=50795,202963 cargo=none
09:27:00 poll-07 elapsed=140s load1=2.80 cascade=50795,202963 cargo=none
09:27:21 poll-08 elapsed=161s load1=2.95 cascade=50795,202963 cargo=none
09:27:41 poll-09 elapsed=181s load1=3.42 cascade=50795,202963 cargo=none
09:28:01 poll-10 elapsed=201s load1=3.44 cascade=50795,202963 cargo=none
09:28:21 poll-11 elapsed=221s load1=3.09 cascade=50795,202963 cargo=none
09:28:41 poll-12 elapsed=241s load1=3.20 cascade=50795,202963 cargo=none
09:29:01 poll-13 elapsed=261s load1=2.97 cascade=50795,202963 cargo=none
09:29:21 poll-14 elapsed=281s load1=2.81 cascade=50795,202963 cargo=none
09:29:41 poll-15 elapsed=302s load1=2.45 cascade=50795,202963 cargo=none
09:30:02 poll-16 elapsed=322s load1=2.77 cascade=50795,202963 cargo=none
09:30:22 poll-17 elapsed=342s load1=2.76 cascade=50795,202963 cargo=none
09:30:42 poll-18 elapsed=362s load1=2.95 cascade=50795,202963 cargo=none
09:31:02 poll-19 elapsed=382s load1=3.13 cascade=50795,202963 cargo=none
09:31:22 poll-20 elapsed=402s load1=3.15 cascade=50795,202963 cargo=none
09:31:42 poll-21 elapsed=422s load1=3.49 cascade=50795,202963 cargo=none
09:32:02 poll-22 elapsed=443s load1=2.50 cascade=50795,202963 cargo=none
09:32:22 poll-23 elapsed=463s load1=1.85 cascade=50795,202963 cargo=none
09:32:43 poll-24 elapsed=483s load1=1.33 cascade=50795,202963 cargo=none
POLL-END elapsed=483s no competitor-free+load1<2 window
```

**Poll recorded: 25 polls over 483 s.** Load1 range 1.33–3.69 (io
`some avg10` 20.42 → 0.22 by poll-24 — the competitors went IO-quiet
late in the poll, but both processes/windows persisted), and
load1<2 held only at polls 23–24 **with both competitors still
present**, so the joint competitor-free + load1<2 condition **never
occurred**. The blocked branch therefore applies (§2–§5): no
certifying attempt was made or claimed; exactly ONE
labelled-competitor RD=3 diagnostic walk (§2) + RD=3 idle control
(§3, doubling as the no-animals baseline for §4) + RD=3 animals idle
(§4) + default-settings radius-6 idle spot-check (§5, after pin
restore) were run.

## 2. RD=3 pinned diagnostic walk 90 s — the one labelled diagnostic

Pin installed and verified per §1.2 immediately before (sha256
`083fe5a9…`, `render_distance: 3`, all other fields at default).

Command (runbook §8.2 scripted walk via in-tree harness, own winid
only per §1.3; `BUDGET+WALK+FPS_LOG`, jobs=1, animal env unset):

```
TMPDIR=/home/ltsber/.cache/mc189-tmp DISPLAY=:0 python3 tools/fps_harness.py \
  --mode walk --timeout 90 --jobs 1 --stream-budget \
  --label perf1w5rd3walk \
  --out-dir /tmp/opencode/perf1w5/rd3walk --json /tmp/opencode/perf1w5/rd3walk.json
python3 tools/stream_classify.py --profile release \
  --load1 3.04 --load1-before 0.95 <rd3walk.err>
```

Harness: exit 0, child pid 323081, own winid `0x5e00003` by
elimination-single-new-winid, 17 `cascade-fps` windows. Labels:
`['COMPETITOR-PRESENT', 'CONTENDED-load-during>=3']`,
`certifying_eligible=False` reasons
`['competitor cascade present', 'max_load1_during=3.04>=3.0']`.
Loads: before **0.95** (<2 ✓), during max **3.04** over 19 samples
every 5 s (≥3 ✗), after `[2.88, 2.74, 3.95]`. Stderr line 5:
`settings loaded from …` ✓. FPS excl. w1 (informational,
competitor-present): median 24.65, mean 24.5625, min–max
22.6–26.7, n=16. Startup: t_atlas 0.908 s, t_first 9.234 s, w1
avg_ms 68.30 → residual = 9.234 − 0.908 − 120·68.30/1000 =
**0.130 s** (runbook §6.2 caveat — w1 contains the budgeted
radius-3 fill; first settled line at t=10.2 s is the fill evidence).

Classifier output **verbatim** (exit 2):

```
stream_classify: profile=release source=/tmp/opencode/perf1w5/rd3walk/20261215T093306_perf1w5rd3walk.err
load: load1=3.04, load1-before=0.95
load: INCONCLUSIVE-contended - load1=3.04 >= 3 (spec section 5: <3.0 at every sample during)
windows: total=17 excluded_w1=1 streaming_post_w1=6 idle_post_w1=10 malformed_stream_lines=0

 win class         frames    max_ms hitches>50ms   jobs  stream_ms  notes
   1 excluded-w1      120    1307.1           35    119     2231.9  excluded-w1
   2 streaming        120      71.5           21     49      857.4
   3 idle             120      81.6           12      0        0.2
   4 streaming        120      92.1           16     26      534.3  G1>75
   5 idle             120     107.7           10      0        0.2
   6 streaming        120      68.8           34     60     1176.7
   7 streaming        120      96.5           20     23      360.0  G1>75
   8 streaming        120      70.4           30     60     1099.1
   9 streaming        120      74.0           17      8      148.8
  10 idle             120      66.9           11      0        0.2
  11 idle             120      74.3           14      0        0.2
  12 idle             120      65.8           11      0        0.2
  13 idle             120      69.3           19      0        0.2
  14 idle             120      70.1            9      0        0.2
  15 idle             120      67.9           19      0        0.2
  16 idle             120      59.9           12      0        0.3
  17 idle             120     101.0           13      0        0.3

streaming (w2+, jobs>0): count=6, worst=96.5 ms, hitches>50ms=138
idle (w2+, jobs=0): count=10, worst=107.7 ms, hitches>50ms=130

G1: FAIL - streaming worst 96.5 ms > 75 ms cap; windows over cap: w4,w7
G2: FAIL - streaming hitches>50ms total=138 > 2/run budget (in w2,w4,w6,w7,w8,w9)
G3: UNKNOWN-LOAD - idle count=10, worst=107.7 ms, hitches>50ms=130 (excluded from G1/G2); idle worst >90 ms but load<3 not confirmed (load1=3.04) - HOST-ANOMALY requires load<3; still excluded, not a FAIL
D1: NOT-APPLICABLE - debug clause; profile=release
G4/G5/G6/D2: NOT-EVALUATED - settle/cross-run oracles, outside the G1-G3/D1 stream-window clauses encoded here
VERDICT: INCONCLUSIVE-contended
```

Hand-checks: classifier w4 (`92.1 / 16 / 26 / 534.3`) == raw
`cascade-stream: frames=120 max_ms=92.1 hitches>50ms=16 jobs=26 stream_ms=534.3 pending_gen=0 pending_prep=0 pending_reprep=0 loaded=63 prepared=63` ✓;
w7 (`96.5 / 20 / 23 / 360.0`) == raw w7 line ✓ (`loaded=88`);
w2 (`71.5 / 21 / 49 / 857.4`) == raw w2 ✓.

**§5 gate verdict: INCONCLUSIVE-contended (two competitors present +
load-during 3.04 ≥3), not certifying FAIL and not PASS.** The raw
breaches (G1 worst 96.5 ms in w7, w4 92.1 ms; G2 total 138) are a
labelled-competitor diagnostic only, under triple rendering (own FPS
median 24.65 vs the ~60 clean ceiling). Idle population w3,w5,w10–w17
(10 windows, all `jobs=0`): worst 107.7 ms; raw G3 is UNKNOWN-LOAD in
the classifier because load<3 is not confirmed (3.04) — no
HOST-ANOMALY is claimable, and none is claimed.

### 2.1 Settled vs radius-3 oracle — EXACT match, all five centres

Actual settled lines in this walk (verbatim, all 5):

```
cascade-stream-settled: at_frame=142 loaded=49 prepared=49 vertices_desired=369012 jobs_total=142 stream_ms_total=2635.1
cascade-stream-settled: at_frame=205 loaded=56 prepared=56 vertices_desired=326624 jobs_total=168 stream_ms_total=3089.2
cascade-stream-settled: at_frame=445 loaded=63 prepared=63 vertices_desired=303104 jobs_total=194 stream_ms_total=3623.7
cascade-stream-settled: at_frame=742 loaded=88 prepared=88 vertices_desired=276472 jobs_total=277 stream_ms_total=5160.6
cascade-stream-settled: at_frame=967 loaded=109 prepared=109 vertices_desired=282072 jobs_total=345 stream_ms_total=6408.4
```

| Centre (teleport order) | Oracle (loaded/at_frame/vertices_desired/jobs_total) | This run (RD=3 walk) | Match |
|---|---|---|---|
| spawn (0,0) | 49 / 142 / 369012 / 142 | 49 / 142 / 369012 / 142 | ✓ exact |
| (1,0) | 56 / 205 / 326624 / 168 | 56 / 205 / 326624 / 168 | ✓ exact |
| (2,0) | 63 / 445 / 303104 / 194 | 63 / 445 / 303104 / 194 | ✓ exact |
| (3,3) | 88 / 742 / 276472 / 277 | 88 / 742 / 276472 / 277 | ✓ exact |
| (6,3) final | 109 / 967 / 282072 / 345 | 109 / 967 / 282072 / 345 | ✓ exact |

**G4-settle-identity at r=3: reproduced exactly on the current
Wave-5 tree** (all five rows) — under a competitor-present,
over-load-threshold run, which makes the identity *more* informative,
not less: frame/job accounting is host-load-independent. This is
oracle correctness, **not** bound certification. G6: final
`stream_ms_total=6408.4 ms` vs the Wave-2 band 5076–5255 ms is
+21.9% above the band top (+26.2% above the bottom) — **explained**:
two competitors rendering throughout (own median FPS 24.65) inflates
wall-clock stream time while job/frame accounting stays exact (table
above); the band is an r=3 figure and this run is not certifying in
any case.

## 3. RD=3 idle control 60 s (pin, no walk, no animals) — diagnostic + §4 baseline

Command:

```
TMPDIR=/home/ltsber/.cache/mc189-tmp DISPLAY=:0 python3 tools/fps_harness.py \
  --mode idle --timeout 60 --jobs 1 --stream-budget \
  --label perf1w5rd3idle \
  --out-dir /tmp/opencode/perf1w5/rd3idle --json /tmp/opencode/perf1w5/rd3idle.json
python3 tools/stream_classify.py --profile release \
  --load1 3.04 --load1-before 3.04 <rd3idle.err>
```

Harness: exit 0, child pid 325722, own winid `0x5e00003` by
elimination, both competitors alive after. Labels:
`['COMPETITOR-PRESENT', 'CONTENDED-load-before>=2',
'CONTENDED-load-during>=3']`, `certifying_eligible=False` reasons
`['competitor cascade present', 'load1_before=3.04>=2.0',
'max_load1_during=3.04>=3.0']`. Animal env unset
(`cascade-animals:` lines in `.err`: 0). Stderr line 5:
`settings loaded from …` ✓. FPS excl. w1: median **25.1**, mean
25.0091, min–max 23.9–25.6, n=11. Spawn settle (only line, verbatim):
`cascade-stream-settled: at_frame=142 loaded=49 prepared=49 vertices_desired=369012 jobs_total=142 stream_ms_total=2935.3`
— **exact radius-3 oracle spawn row** (pin verification route (b),
§1.2). Startup: t_atlas 0.472 s, t_first 6.744 s, w1 avg 51.05 →
residual **0.146 s**.

Classifier output **verbatim** (exit 2):

```
stream_classify: profile=release source=/tmp/opencode/perf1w5/rd3idle/20261215T093451_perf1w5rd3idle.err
load: load1=3.04, load1-before=3.04
load: INCONCLUSIVE-contended - load1=3.04 >= 3 (spec section 5: <3.0 at every sample during); load1-before=3.04 >= 2 (spec section 5: <2.0 before)
windows: total=12 excluded_w1=1 streaming_post_w1=1 idle_post_w1=10 malformed_stream_lines=0

 win class         frames    max_ms hitches>50ms   jobs  stream_ms  notes
   1 excluded-w1      120     161.9           51    119     2513.2  excluded-w1
   2 streaming        120      69.3           23     23      422.3
   3 idle             120      59.1           12      0        0.2
   4 idle             120      70.1           20      0        0.2
   5 idle             120      73.6           16      0        0.2
   6 idle             120      75.6           15      0        0.2
   7 idle             120      75.8           15      0        0.2
   8 idle             120      68.6           21      0        0.2
   9 idle             120      67.0           18      0        0.2
  10 idle             120      66.8           15      0        0.2
  11 idle             120      57.2           13      0        0.2
  12 idle             120      79.8           17      0        0.2

streaming (w2+, jobs>0): count=1, worst=69.3 ms, hitches>50ms=23
idle (w2+, jobs=0): count=10, worst=79.8 ms, hitches>50ms=162

G1: PASS - streaming worst 69.3 ms <= 75 ms cap (1 streaming windows w2+)
G2: FAIL - streaming hitches>50ms total=23 > 2/run budget (in w2)
G3: PASS - idle count=10, worst=79.8 ms, hitches>50ms=162 (excluded from G1/G2)
D1: NOT-APPLICABLE - debug clause; profile=release
G4/G5/G6/D2: NOT-EVALUATED - settle/cross-run oracles, outside the G1-G3/D1 stream-window clauses encoded here
VERDICT: INCONCLUSIVE-contended
```

Hand-check w3: classifier (`59.1 / 12 / 0 / 0.2`) == raw
`cascade-stream: frames=120 max_ms=59.1 hitches>50ms=12 jobs=0 stream_ms=0.2 pending_gen=0 pending_prep=0 pending_reprep=0 loaded=49 prepared=49` ✓.

**Idle-window report:** settled zero-work population w3–w12
(**10 idle windows, all `jobs=0`, `stream_ms≈0.2`**): worst
**79.8 ms** (w12), 162 hitches, **0/10 >90 ms** → raw G3 PASS, no
HOST-ANOMALY. This is **not a clean floor measurement**:
load-before 3.04 ≥2, load-during 3.04 ≥3, two competitors rendering
throughout (own FPS median 25.1). The single streaming window (w2,
fill tail: 69.3 ms, 23 hitches) passes G1 raw, fails G2 raw — at r=3
the fill completes inside w1+w2. **§5 gate verdict:
INCONCLUSIVE-contended**, despite raw G1/G3 PASS inside the
classifier.

## 4. Animal perf delta — `CASCADE_SPAWN_ANIMALS2=1` idle vs no-animals idle (same RD=3 pin, both contended)

§3 above is the no-animals baseline. The animals run follows
immediately (pin still installed, sha256 re-verified `083fe5a9…`):

```
CASCADE_SPAWN_ANIMALS2=1 CASCADE_ANIMALS_LOG=1 \
TMPDIR=/home/ltsber/.cache/mc189-tmp DISPLAY=:0 python3 tools/fps_harness.py \
  --mode idle --timeout 60 --jobs 1 --stream-budget \
  --label perf1w5rd3anim \
  --out-dir /tmp/opencode/perf1w5/rd3anim --json /tmp/opencode/perf1w5/rd3anim.json
python3 tools/stream_classify.py --profile release \
  --load1 2.99 --load1-before 2.5 <rd3anim.err>
```

Harness: exit 0, child pid 327495, own winid `0x5e00003` by
elimination, both competitors alive after. Labels:
`['COMPETITOR-PRESENT', 'CONTENDED-load-before>=2']` (load-during
max 2.99 <3 ✓ this run, load-before 2.50 ≥2 ✗).
Stderr line 5 `settings loaded from …` ✓; line 6 verbatim:
`cascade play: spawned 8 Wave-5 showcase animals (ids 1,2,3,4,5,6,7,8, entity_atlas=true, variant=0, markings=0, killer_bunny=false)`.
Startup: t_atlas 0.250 s, t_first 6.889 s, w1 avg 54.52 →
residual **0.097 s**. Spawn settle identical to baseline:
`at_frame=142 loaded=49 prepared=49 vertices_desired=369012 jobs_total=142 stream_ms_total=3314.8` ✓ (chunk streaming unperturbed by animals).

**Animal probe (`cascade-animals:`) counts:** 17 lines total =
11 periodic probes (`n=6 tick=130…1105`, all
`kinds=Bat=1,Squid=1,Wolf=1,Ocelot=1,Horse=1,Donkey=1`,
`pig0=none`) + 6 early event/died lines. The two showcase rabbits
died before the first probe: wolf (id 5) `Attack`→rabbit id 2
(`Hurt 4.0`, `mob.wolf.hurt`/`mob.rabbit.hurt`, died
`mob.rabbit.death`), then identically rabbit id 1 — so the standing
population for all 11 probes is **n=6, one each of
Bat/Squid/Wolf/Ocelot/Horse/Donkey** (no rabbits left, no pig in the
ANIMALS2 showcase). Baseline run: `cascade-animals:` lines = 0.

**Delta table (both runs RD=3 pinned, jobs=1, idle 60 s, competitors
present throughout — contended, not a clean pair):**

| Quantity (excl. w1 unless noted) | No animals (§3) | ANIMALS2=1 (§4) | Δ |
|---|---|---|---|
| load1 before / during-max | 3.04 / 3.04 | 2.50 / 2.99 | — (loads differ; see honesty note) |
| FPS median | 25.10 (n=11) | 24.75 (n=10) | **−0.35 (−1.4%)** |
| FPS mean | 25.0091 | 24.63 | −0.38 (−1.5%) |
| FPS min–max | 23.9–25.6 | 23.2–25.3 | — |
| avg_ms median | 39.84 | 40.335 | +0.50 (+1.2%) |
| `cascade-stream:` windows total | 12 | 11 | — |
| streaming (jobs>0, w2+) count / worst / hitches | 1 / 69.3 ms / 23 | 1 / 104.4 ms / 23 | worst +35.1 ms (single fill-tail window each) |
| idle (jobs=0, w2+) count / worst / hitches | 10 / 79.8 ms / 162 | 9 / 116.0 ms / 136 | worst +36.2 ms; hitches −26 (both counts saturated by contention) |
| settle | 142/49/369012/142 | 142/49/369012/142 | identical |
| `cascade-animals:` lines | 0 | 17 (11 probes n=6 + 6 events) | — |
| classifier | INCONCLUSIVE-contended (exit 2) | INCONCLUSIVE-contended (exit 2) | — |

Classifier output for the animals run **verbatim** (exit 2):

```
stream_classify: profile=release source=/tmp/opencode/perf1w5/rd3anim/20261215T093600_perf1w5rd3anim.err
load: load1=2.99, load1-before=2.5
load: INCONCLUSIVE-contended - load1-before=2.5 >= 2 (spec section 5: <2.0 before)
windows: total=11 excluded_w1=1 streaming_post_w1=1 idle_post_w1=9 malformed_stream_lines=0

 win class         frames    max_ms hitches>50ms   jobs  stream_ms  notes
   1 excluded-w1      120     248.0           59    119     2777.6  excluded-w1
   2 streaming        120     104.4           23     23      537.4  G1>75
   3 idle             120      61.3           19      0        0.3
   4 idle             120      86.8           13      0        0.3
   5 idle             120     100.9           16      0        0.4  idle>90
   6 idle             120      66.0           10      0        0.2
   7 idle             120      61.4           12      0        0.3
   8 idle             120      89.0           20      0        0.3
   9 idle             120      72.8           12      0        0.3
  10 idle             120      66.3           17      0        0.3
  11 idle             120     116.0           17      0        0.2  idle>90

streaming (w2+, jobs>0): count=1, worst=104.4 ms, hitches>50ms=23
idle (w2+, jobs=0): count=9, worst=116.0 ms, hitches>50ms=136

G1: FAIL - streaming worst 104.4 ms > 75 ms cap; windows over cap: w2
G2: FAIL - streaming hitches>50ms total=23 > 2/run budget (in w2)
G3: HOST-ANOMALY - idle count=9, worst=116.0 ms, hitches>50ms=136 (excluded from G1/G2); idle worst >90 ms at load1=2.99 <3 = HOST-ANOMALY (not a streaming FAIL)
D1: NOT-APPLICABLE - debug clause; profile=release
G4/G5/G6/D2: NOT-EVALUATED - settle/cross-run oracles, outside the G1-G3/D1 stream-window clauses encoded here
HOST-ANOMALY: idle worst >90 ms at load<3 (reported under G3; not a streaming FAIL)
VERDICT: INCONCLUSIVE-contended
```

Hand-check w5/w11: classifier (`100.9 / 16 / 0 / 0.4`,
`116.0 / 17 / 0 / 0.2`) == raw lines
`… max_ms=100.9 hitches>50ms=16 jobs=0 stream_ms=0.4 … loaded=49…`
and `… max_ms=116.0 hitches>50ms=17 jobs=0 stream_ms=0.2 …` ✓.

**Reading (honest labels):** no >5% FPS regression is visible
(−1.4% median, −1.5% mean), and chunk-stream accounting is
byte-identical ±animals (settle row above). But this is **not a
clean cost measurement**: both runs were competitor-present with
three cascades rendering, loads differed between the pair
(before 3.04→2.50, during-max 3.04→2.99 — if anything favouring the
animals run), window counts differ (n=11 vs 10 excl. w1), and the
standing animal count fell 8→6 within the first probe interval
(both rabbits killed by the wolf; tick/mesh work for the remaining
6 may differ from the initial 8). **Hitch attribution attempt:**
idle worst rose 79.8→116.0 ms and the single streaming window
69.3→104.4 ms, but with 130–162 hitches>50 ms saturated in *both*
runs' idle windows under triple rendering, no window-level
attribution to animal tick vs mesh build vs competitor/GPU
contention is possible from these logs — **INCONCLUSIVE** (same
conclusion as PERF1/PERF2-W4). There is still **no µs/entity probe
in-tree**: `build_animal_meshes` returns `(states, verts)` but the
call site discards it (`let _animal_mesh_stats = …`, `play.rs:3161`)
and no per-tick timing is logged, so animal tick/mesh cost cannot
be isolated without new instrumentation. The classifier's raw
HOST-ANOMALY flag (idle worst 116.0 >90 at load<3) is recorded
above; at the §5 gate this run is INCONCLUSIVE-contended
(competitors + load-before 2.50), not a FAIL and not a PASS.

## 5. Radius-6 default settle spot-check — 60 s idle, default settings restored

Pin removed first (sha256 verified `083fe5a9…`, file deleted,
directory removed; `~/.config/cascade` absent and
`./cascade-settings.json` absent, verified 09:37:15 immediately
before). Then:

```
TMPDIR=/home/ltsber/.cache/mc189-tmp DISPLAY=:0 python3 tools/fps_harness.py \
  --mode idle --timeout 60 --jobs 1 --stream-budget \
  --label perf1w5r6idle \
  --out-dir /tmp/opencode/perf1w5/r6idle --json /tmp/opencode/perf1w5/r6idle.json
python3 tools/stream_classify.py --profile release \
  --load1 2.69 --load1-before 2.69 <r6idle.err>
```

Harness: exit 0, child pid 329547, own winid `0x5e00003` by
elimination, both competitors alive after. Labels:
`['COMPETITOR-PRESENT', 'CONTENDED-load-before>=2']`
(load-before 2.69 ≥2 ✗; load-during max 2.69 <3 ✓). No
`settings loaded` line in stderr (count 0 — no file → defaults,
rd 12 → r 6 as designed). FPS excl. w1: median 21.7, mean 20.5889,
min–max 17.0–22.0, n=9 (fill windows included; informational only).
Startup: t_atlas 0.487 s, t_first 6.854 s, w1 avg 52.20 →
residual **0.103 s**.

**Settled line (only line) — the radius-6 default numbers:**

```
cascade-stream-settled: at_frame=502 loaded=169 prepared=169 vertices_desired=1137728 jobs_total=502 stream_ms_total=9836.8
```

i.e. **loaded=169, vertices_desired=1137728 — reproduced YES,
exactly**, including `at_frame=502` and `jobs_total=502`, identical
to PERF1-W4 and PERF2-W4's radius-6 idle settles (`502/169/1137728/502`;
their `stream_ms_total` 9526.9 / 9288.7 ms vs here 9836.8 ms —
same accounting, host-time difference under contention; the r=3 G6
band does not apply at r=6). Every post-fill window reads
`169/169/1137728`.

Classifier output **verbatim** (exit 2):

```
stream_classify: profile=release source=/tmp/opencode/perf1w5/r6idle/20261215T093718_perf1w5r6idle.err
load: load1=2.69, load1-before=2.69
load: INCONCLUSIVE-contended - load1-before=2.69 >= 2 (spec section 5: <2.0 before)
windows: total=10 excluded_w1=1 streaming_post_w1=4 idle_post_w1=5 malformed_stream_lines=0

 win class         frames    max_ms hitches>50ms   jobs  stream_ms  notes
   1 excluded-w1      120     250.8           51    119     2521.8  excluded-w1
   2 streaming        120      82.7           69    120     2382.4  G1>75
   3 streaming        120      91.6          101   120     2363.4  G1>75
   4 streaming        120      94.5           81    120     2126.5  G1>75
   5 streaming        120     101.0           31    23      442.8  G1>75
   6 idle             120      80.1           25      0        0.2
   7 idle             120      74.5           21      0        0.2
   8 idle             120      78.1           26      0        0.2
   9 idle             120      78.1           28      0        0.3
  10 idle             120      85.8           28      0        0.2

streaming (w2+, jobs>0): count=4, worst=101.0 ms, hitches>50ms=282
idle (w2+, jobs=0): count=5, worst=85.8 ms, hitches>50ms=128

G1: FAIL - streaming worst 101.0 ms > 75 ms cap; windows over cap: w2,w3,w4,w5
G2: FAIL - streaming hitches>50ms total=282 > 2/run budget (in w2,w3,w4,w5)
G3: PASS - idle count=5, worst=85.8 ms, hitches>50ms=128 (excluded from G1/G2)
D1: NOT-APPLICABLE - debug clause; profile=release
G4/G5/G6/D2: NOT-EVALUATED - settle/cross-run oracles, outside the G1-G3/D1 stream-window clauses encoded here
VERDICT: INCONCLUSIVE-contended
```

Hand-check w4: classifier (`94.5 / 81 / 120 / 2126.5`) == raw
`cascade-stream: frames=120 max_ms=94.5 hitches>50ms=81 jobs=120 stream_ms=2126.5 pending_gen=0 pending_prep=0 pending_reprep=23 loaded=169 prepared=169` ✓.

**§5 gate verdict: INCONCLUSIVE-contended (competitors present +
load-before 2.69), not certifying FAIL and not PASS.** This run's
purpose was the r=6 settle spot-check, which it satisfies exactly;
no bound verdict rests on it.

## 6. Debug walk — NOT RUN (both gating conditions failed)

**Debug:** the brief gates the 180 s debug walk on "load<3 during",
and the certifying condition (§5) additionally requires
competitor-free. Neither was available: competitors 50795 + 202963
were present at every poll and around all four runs (§1.3–1.4), and
the RD=3 diagnostic walk's load-during max was **3.04 ≥3** (§2). The
debug walk was therefore **not executed**; no D1/D2 verdicts and no
PASS/FAIL are claimed. Debug binary sha/mtime recorded in §1.1 for a
future run. G5 (legacy straight-cross) was likewise not in this
auditor's run list and is **not evaluated**. Release-attempt
accounting for PERF1-W5: **exactly 1** RD=3 diagnostic walk (90 s),
1 RD=3 idle control (60 s), 1 RD=3 animals idle (60 s), 1 radius-6
default idle spot-check (60 s) — no retry, because the blocking
condition (two competitors at all 25 polls and around all four runs)
is persistent, not transient.

## 7. Certification logic + bottom line

| Run | rd / r | load1 before (<2?) | load1 during max (<3?) | Competitor cascade? | Classifier verdict (verbatim) | §5 gate verdict |
|---|---|---|---|---|---|---|
| RD=3 walk 90 s (diagnostic, attempt 1 of 1) | 3 / 3 | 0.95 ✓ | 3.04 ✗ | **YES — 50795, 202963** | `VERDICT: INCONCLUSIVE-contended` (exit 2; raw G1/G2 FAIL, G3 UNKNOWN-LOAD) | **INCONCLUSIVE-contended — not certified** |
| RD=3 idle control 60 s (diagnostic; §4 baseline) | 3 / 3 | 3.04 ✗ | 3.04 ✗ | **YES — both** | `VERDICT: INCONCLUSIVE-contended` (exit 2; raw G1 PASS, G2 FAIL, G3 PASS) | **INCONCLUSIVE-contended — not certified** |
| RD=3 animals idle 60 s (diagnostic; §4) | 3 / 3 | 2.50 ✗ | 2.99 ✓ | **YES — both** | `VERDICT: INCONCLUSIVE-contended` (exit 2; raw G1/G2 FAIL, G3 HOST-ANOMALY) | **INCONCLUSIVE-contended — not certified** |
| radius-6 idle spot-check 60 s (diagnostic, default settings) | 12 / 6 | 2.69 ✗ | 2.69 ✓ | **YES — both** | `VERDICT: INCONCLUSIVE-contended` (exit 2; raw G1/G2 FAIL, G3 PASS) | **INCONCLUSIVE-contended — not certified** |
| debug walk 180 s | — | — | — | — | not run (competitor present + walk load-during 3.04 ≥3, §6) | — |
| certifying release walk (RD-pinned) | 3 / 3 | — | — | — | **not attempted — no competitor-free + load<2 window in 483 s poll** | — |

Settled-oracle accounting (hand-checked, §2.1/§3/§4/§5): at r=3 all
five oracle rows reproduced **exactly** on the walk, and the spawn
row exactly on both idles; at r=6 (default) the idle/spawn settle
`169/1137728` (`at_frame` 502, `jobs_total` 502) reproduced exactly
vs PERF1/PERF2-W4. G6 at r=3: 6408.4 ms vs band 5076–5255 ms,
explained by contention (§2.1), not certifying.

**Bottom line:**

1. **Certification verdict: BLOCKED-BY-COMPETITOR — NOT-CERTIFIED.**
   Exact conditions: (a) polls 09:24:39–09:32:43 (25 polls, 483 s) —
   competitors 50795 (`0x05600003`) **and** 202963 (`0x05a00003`)
   present at **every** poll (cargo never present), load1 range
   1.33–3.69, load1<2 only at polls 23–24 **with both competitors
   still present**, so no competitor-free + load1<2 window ever
   occurred; (b) all four runs then ran with both competitors present
   before/during/after (alive-after True ×4): RD=3 walk breaching
   competitor + load-during 3.04 (its load-before 0.95 was the only
   clean load gate met anywhere), RD=3 idle breaching competitor +
   load-before 3.04 + load-during 3.04, animals idle breaching
   competitor + load-before 2.50, radius-6 idle breaching competitor
   + load-before 2.69. **The restated bound is NOT certified by
   PERF1 in Wave 5, and no PASS is claimed from any competitor run.**
   Debug not run (certifying condition never met and walk
   load-during ≥3; §6). This stands independently of PERF1/PERF2-W4's
   identical BLOCKED-BY-COMPETITOR outcomes — third consecutive
   blocked certification, now with **two** persistent competitors.
2. **Both settle oracles reproduced exactly on the Wave-5 tree.**
   RD=3 pin (full-defaults file, verified by `settings loaded` line
   5 and `loaded=49` settles) → radius-3 oracle exact, all five
   centres + both idle spawn rows (§2.1/§3/§4). Default settings
   (pin restored to the exact prior absent state) → radius-6 settle
   `169/1137728` exact vs PERF1/PERF2-W4 (§5). Startup residuals
   (runbook §6.1): walk 0.130 s (t_atlas 0.908 s), RD=3 idle
   0.146 s, animals idle 0.097 s, radius-6 idle 0.103 s (§6.2 caveat
   noted; no IO-luck outlier this session).
3. **Animal perf (§4):** contended pair only — FPS median excl. w1
   25.10 → 24.75 (**Δ −0.35 FPS, −1.4%**; mean −1.5%), stream
   windows 1 streaming + 10 idle → 1 + 9, settle byte-identical,
   17 `cascade-animals:` lines (11 probes at n=6 after the wolf
   killed both rabbits, + 6 events). No >5% regression visible;
   **hitch attribution to animal tick/mesh INCONCLUSIVE** (no µs
   probe in-tree; `_animal_mesh_stats` discarded at `play.rs:3161`;
   both runs hitch-saturated under triple rendering). A clean
   0-vs-8-animal competitor-free pair remains outstanding.
4. **To certify**, the integrator needs 50795 **and** 202963 closed
   by their owners (this auditor may not touch them): poll to
   competitor-free + load1 <2.0, pin RD=3 per §1.2 (verify
   `settings loaded` + `loaded=49`), then one 90 s release walk +
   classifier (CERTIFIED only on a certifying-condition classifier
   PASS), RD=3 idle control, debug walk 180 s if load stays <3,
   restore the pin file (absent→absent), the radius-6 spot-check,
   and a clean 0-vs-8-animal pair. Until such a run exists, the
   Wave-5 gate item "restated bound certified under §5" must be
   recorded for PERF1 as **BLOCKED-BY-COMPETITOR**.

Evidence: `/tmp/opencode/perf1w5/poll-load.txt` (+ `poll.py`,
25 polls / 483 s), `classifier-selftest.txt` (20/20),
`settings-rd3.json` (sha256 `083fe5a9…`),
`rd3walk-classify.txt` + `rd3walk.json` +
`rd3walk/20261215T093306_perf1w5rd3walk.*`,
`rd3idle-classify.txt` + `rd3idle.json` +
`rd3idle/20261215T093451_perf1w5rd3idle.*`,
`rd3anim-classify.txt` + `rd3anim.json` +
`rd3anim/20261215T093600_perf1w5rd3anim.*`,
`r6idle-classify.txt` + `r6idle.json` +
`r6idle/20261215T093718_perf1w5r6idle.*` (each run dir also carries
its harness transcript `.txt` and `.load`).
Settings state restored (absent → absent: `~/.config/cascade`
absent, no `./cascade-settings.json`, verified 09:37:15 and at
session end ~09:38:38 IST; competitors 50795 + 202963 alive and
untouched; no cargo process). Git status verified unchanged apart
from this report. No code was edited, nothing was committed, and no
cargo/rebuild was invoked by PERF1-W5 (binaries non-stale, §1.1);
the only in-tree write is this report.
