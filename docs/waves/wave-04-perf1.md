# Wave 4 — PERF1 independent certification report (Perf Auditor 1)

- **Role:** Perf Auditor 1 of Wave 4, independent certification measurement.
  Mission: certify (or honestly fail to certify) the **restated bound**
  (`docs/waves/wave-04-spec.md` §11 PERF1/PERF2 row, bound restated in
  `docs/waves/wave-03-spec.md` §5 / runbook §8.2) under the §5 certifying-run
  rule, classified exclusively with the in-tree `tools/stream_classify.py`,
  plus the Wave-4 animal perf delta (0 vs 5 animals, spec §11). **This file
  is the only in-tree deliverable. No code edits, no commit.** Scratch logs
  are outside the repo in `/tmp/opencode/perf1w4/` (`poll-load.txt`,
  `relwalk*`, `idle*`, `animalwalk*`, `animalidle*`, each with harness
  `.err/.out/.load/_summary.json/_transcript.txt` + classifier `.txt`).
- **Certification verdict (up front, plainly):**

  > **BLOCKED-BY-COMPETITOR — NOT-CERTIFIED.**
  > In a ~10-minute poll (07:17:09–07:27:16 IST, 31 polls, 607 s) a
  > competitor-free + load1<2 window **never occurred**: Cascade pid
  > **50795** was present at **every** poll (pid 69207 was also present
  > for polls 00–02, then exited on its own), load1 never fell below
  > 4.17, and every run below then ran with 50795 present before,
  > during and after, with load1-before ≥2 and load1-during-max ≥3.
  > Spec §5 requires *“load1 <2.0 before, <3.0 at every sample during,
  > no competitor cascade/cargo”* for a certifying run; otherwise the
  > run is **INCONCLUSIVE-contended (never PASS/FAIL)**. All four runs
  > classify `VERDICT: INCONCLUSIVE-contended` (exit 2), quoted
  > verbatim below. **PASS is claimed nowhere for the bound.**
  > A separate discrepancy is recorded in §2.1: the brief's settled
  > oracle (49-centre, `369012/326624/303104/276472/282072`) is **not
  > reproduced on the current tree** — spawn settle is the radius-6
  > 169-centre (`vertices_desired=1137728`). Certification against that
  > stale oracle would also be impossible; the integrator must
  > re-baseline it. No debug walk was run: that branch requires
  > load <3 during (and certifying requires competitor-free), which
  > never occurred.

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
exit 0). Spec §11 PERF1 row asks additionally for settled-scene FPS
0 vs 5 animals (release) and entity mesh-build µs/entity; §4 reports
the FPS delta honestly and states plainly that no µs/entity probe
exists in-tree (see §4.3).

## 1. Preconditions

### 1.1 Host, tree, binaries — no rebuild

Host `asus`, 4 cores, X11, repo `/home/ltsber/minecraft-1.8.9-rust`,
HEAD `d7a8f491a516e1306b44e0e596e04046f8a2feb3`. Staleness check
(binary mtime vs `play.rs`/`glow_renderer.rs` mtimes): **both binaries
postdate both sources, so no rebuild was performed** (`CARGO_BUILD_JOBS<=2`,
`TMPDIR=/home/ltsber/.cache/mc189-tmp`, `--offline` therefore not
exercised — no cargo invocation was needed):

| Path | Size (B) | mtime (+05:30) | sha256 |
|---|---|---|---|
| `target/release/cascade` | 7,522,592 | 2026-12-15 06:56:37 | `766187e7923502865e04cc0dcc82ee7cd7c95bcfb1bf27c57ddcdf8235a4b614` |
| `target/debug/cascade` (not run; §3) | 102,099,264 | 2026-12-15 07:07:27 | `05a3532cd00a43811c37873cf8a4cf79694202606969d7dc324f87c4665245e5` |
| `crates/mc189-game/src/play.rs` | 147,068 | 2026-12-15 06:51:34 | `136527cc4c4428324d29e213a14fe265f29d060580bdce6ab34787974540e38e` |
| `crates/mc189-render/src/glow_renderer.rs` | 50,531 | 2026-12-15 06:49:22 | `3d00c972d9a05ee03cf3d4231af67ac50cae1d6d6f759a2bdb6c06da5bfa08f6` |

Real atlas in every run (`atlas built from local-assets/vanilla-1.8.9`),
cwd = repo root, default seed (bare invocation), jobs=1 explicit for
all runs. Pre-existing tree state (not PERF1-W4's): modified
`KNOWN_DIFFERENCES.md`, `TODO.md`, `mc189-anvil` example, `play.rs`,
`glow_renderer.rs`, render/sim `lib.rs`, `inventory.rs`, `survival.rs`;
untracked `mc189-sim/tests/` and `wave-04-{log,r1,r2,r3,r4,t1,t2}.md`
at session start. No PERF1 write touched any of these.

### 1.2 Competitors — present throughout (never touched)

Two pre-existing Cascade processes were present at poll-00
(`pgrep -a -x cascade` + `wmctrl -l -p`, pid↔winid pairs):

- pid **50795**, winid `0x05600003`, `./target/release/cascade` —
  present at **all 31 polls** and before/during/after all four runs
  (`preexisting_pids_still_alive_after: {50795: True}` in every harness
  JSON).
- pid **69207**, winid `0x05a00003`, `./target/release/cascade --play
  --seed 7` — present at polls 00–02 only; gone by poll-03
  (07:18:10), on its own. (X later reused winid `0x5a00003` for this
  auditor's own windows; at run time the pre-launch snapshot contained
  only `0x5600003`, so resolution stayed unambiguous — see below.)

They were **never activated, raised, clicked, or signalled**. One
transient competitor `cargo` (pid 82447, `cargo test -p mc189-sim
--offline`) appeared at poll-04 only (07:18:30) and was gone by
poll-05; no cargo was present at any run.

**Activation-resolution disclosure:** in all four runs the harness
returned `pid_candidates=[]` and resolved the own window
(`0x5a00003`, child pids 96330 / 99170 / 101205 / 102945) by
elimination-single-new-winid against the pre-launch snapshot
`pre_winids=["0x5600003"]` (competitor 50795's winid). Every
`wmctrl`/`xdotool` command was issued only against `0x5a00003` after
resolution (command lists in the harness JSONs); no command touched
`0x05600003`. I therefore do **not** claim literal pid-match
resolution. No PASS rests on this — certification is BLOCKED
regardless, because competitor 50795 was present throughout.

### 1.3 Poll for a competitor-free + load1<2 window — never occurred (31 polls, 607 s)

Polled every 20 s from 07:17:09 for up to ~10 min, recording
`/proc/loadavg`, io pressure, `pgrep -a -x cascade/cargo`, and
`wmctrl -l -p` Cascade lines (`/tmp/opencode/perf1w4/poll-load.txt`).
Stop condition was competitor-free (no `cascade` pid at all) **and**
load1<2.0. Result (load1 values; 50795 present at every poll; 69207
additionally at polls 00–02; cargo only at poll-04):

```
07:17:09 poll-00 elapsed=0s    load1=5.05   cascade=50795,69207 cargo=none
07:17:29 poll-01 elapsed=21s   load1=4.54   cascade=50795,69207 cargo=none
07:17:49 poll-02 elapsed=41s   load1=4.21   cascade=50795,69207 cargo=none
07:18:10 poll-03 elapsed=61s   load1=4.17   cascade=50795        cargo=none
07:18:30 poll-04 elapsed=81s   load1=5.49   cascade=50795        cargo=82447(cargo test -p mc189-sim)
07:18:50 poll-05 elapsed=102s  load1=7.03   cascade=50795        cargo=none
07:19:11 poll-06 elapsed=122s  load1=7.58   cascade=50795        cargo=none
07:19:31 poll-07 elapsed=142s  load1=8.52   cascade=50795        cargo=none
07:19:51 poll-08 elapsed=163s  load1=9.05   cascade=50795        cargo=none
07:20:11 poll-09 elapsed=183s  load1=8.90   cascade=50795        cargo=none
07:20:32 poll-10 elapsed=203s  load1=9.33   cascade=50795        cargo=none
07:20:52 poll-11 elapsed=223s  load1=9.84   cascade=50795        cargo=none
07:21:12 poll-12 elapsed=243s  load1=9.81   cascade=50795        cargo=none
07:21:32 poll-13 elapsed=263s  load1=10.37  cascade=50795        cargo=none
07:21:52 poll-14 elapsed=284s  load1=12.55  cascade=50795        cargo=none
07:22:13 poll-15 elapsed=304s  load1=13.29  cascade=50795        cargo=none
07:22:33 poll-16 elapsed=324s  load1=12.17  cascade=50795        cargo=none
07:22:53 poll-17 elapsed=344s  load1=11.97  cascade=50795        cargo=none
07:23:13 poll-18 elapsed=365s  load1=11.78  cascade=50795        cargo=none
07:23:34 poll-19 elapsed=385s  load1=11.19  cascade=50795        cargo=none
07:23:54 poll-20 elapsed=405s  load1=12.62  cascade=50795        cargo=none
07:24:14 poll-21 elapsed=425s  load1=11.87  cascade=50795        cargo=none
07:24:34 poll-22 elapsed=445s  load1=12.13  cascade=50795        cargo=none
07:24:54 poll-23 elapsed=466s  load1=12.89  cascade=50795        cargo=none
07:25:14 poll-24 elapsed=486s  load1=11.85  cascade=50795        cargo=none
07:25:35 poll-25 elapsed=506s  load1=12.67  cascade=50795        cargo=none
07:25:55 poll-26 elapsed=526s  load1=12.32  cascade=50795        cargo=none
07:26:15 poll-27 elapsed=546s  load1=12.40  cascade=50795        cargo=none
07:26:35 poll-28 elapsed=566s  load1=11.29  cascade=50795        cargo=none
07:26:55 poll-29 elapsed=587s  load1=9.42   cascade=50795        cargo=none
07:27:16 poll-30 elapsed=607s  load1=9.81   cascade=50795        cargo=none
```

**Poll recorded: 31 polls over 607 s. Load1 never fell below 4.17**
(peak 13.29 at poll-15); competitor 50795 was present at every poll,
so the joint competitor-free + load1<2 condition **never occurred**.
The blocked branch therefore applies (§2–§4): exactly ONE
labelled-competitor diagnostic release walk (§2) + idle floor control
(§2.2), certification **BLOCKED-BY-COMPETITOR**, followed by the
animal pair (§4) labelled contended the same way. No certifying
attempt was made or claimed.

## 2. Release walk 90 s — labelled-competitor diagnostic (the only release walk)

Command (runbook §4.2 activation via in-tree harness, own winid only,
see §1.2; `BUDGET+WALK+FPS_LOG`, jobs=1):

```
TMPDIR=/home/ltsber/.cache/mc189-tmp DISPLAY=:0 python3 tools/fps_harness.py \
  --mode walk --timeout 90 --jobs 1 --stream-budget \
  --label perf1w4relwalk \
  --out-dir /tmp/opencode/perf1w4/relwalk --json /tmp/opencode/perf1w4/relwalk.json
python3 tools/stream_classify.py --profile release \
  --load1 11.34 --load1-before 8.76 <relwalk.err>
```

Harness: exit 0, child pid 96330, own winid `0x5a00003` by
elimination-single-new-winid (`pid_candidates=[]`,
`pre_winids=["0x5600003"]`), 19 `cascade-fps` windows. Labels:
`['COMPETITOR-PRESENT', 'CONTENDED-load-before>=2',
'CONTENDED-load-during>=3']`, `certifying_eligible=False` reasons
`['competitor cascade present', 'load1_before=8.76>=2.0',
'max_load1_during=11.34>=3.0']`. Loads: before **8.76** (≥2 ✗),
during max **11.34** over 19 samples every 5 s (≥3 at every sample
✗), after `[9.60, 10.04, 7.61]`. FPS excl. w1 (informational,
competitor-present): median 28.2, mean 27.37, min–max 22.1–29.6,
n=18 — not comparable to the clean ~59.95 ceiling precisely because
another cascade was rendering under load ~9–11.

Classifier output **verbatim** (exit 2):

```
stream_classify: profile=release source=/tmp/opencode/perf1w4/relwalk/20261215T072726_perf1w4relwalk.err
load: load1=11.34, load1-before=8.76
load: INCONCLUSIVE-contended - load1=11.34 >= 3 (spec section 5: <3.0 at every sample during); load1-before=8.76 >= 2 (spec section 5: <2.0 before)
windows: total=19 excluded_w1=1 streaming_post_w1=8 idle_post_w1=10 malformed_stream_lines=0

 win class         frames    max_ms hitches>50ms   jobs  stream_ms  notes
   1 excluded-w1      120     374.5           10    119     2355.0  excluded-w1
   2 streaming        120     101.9           11    120     2409.2  G1>75
   3 streaming        120      93.8           26    120     2376.4  G1>75
   4 streaming        120      85.1           12    120     1926.0  G1>75
   5 streaming        120      57.6            4     62     1045.1
   6 streaming        120      93.1            4     60     1150.5  G1>75
   7 streaming        120      91.1           13    107     1858.0  G1>75
   8 streaming        120      93.3            8     60     1135.5  G1>75
   9 streaming        120      61.2            6     68     1060.9
  10 idle             120      66.6            5      0        0.2
  11 idle             120      57.8            4      0        0.2
  12 idle             120      59.5            7      0        0.2
  13 idle             120      50.4            1      0        0.2
  14 idle             120      53.3            3      0        0.3
  15 idle             120      54.5            1      0        0.2
  16 idle             120      66.3            4      0        0.2
  17 idle             120      54.3            4      0        0.2
  18 idle             120      71.6            4      0        0.2
  19 idle             120     120.0           10      0        0.3

streaming (w2+, jobs>0): count=8, worst=101.9 ms, hitches>50ms=84
idle (w2+, jobs=0): count=10, worst=120.0 ms, hitches>50ms=43

G1: FAIL - streaming worst 101.9 ms > 75 ms cap; windows over cap: w2,w3,w4,w6,w7,w8
G2: FAIL - streaming hitches>50ms total=84 > 2/run budget (in w2,w3,w4,w5,w6,w7,w8,w9)
G3: UNKNOWN-LOAD - idle count=10, worst=120.0 ms, hitches>50ms=43 (excluded from G1/G2); idle worst >90 ms but load<3 not confirmed (load1=11.34) - HOST-ANOMALY requires load<3; still excluded, not a FAIL
D1: NOT-APPLICABLE - debug clause; profile=release
G4/G5/G6/D2: NOT-EVALUATED - settle/cross-run oracles, outside the G1-G3/D1 stream-window clauses encoded here
VERDICT: INCONCLUSIVE-contended
```

Hand-check: classifier w2 (`101.9 / 11 / 120 / 2409.2`) == raw
`cascade-stream: frames=120 max_ms=101.9 hitches>50ms=11 jobs=120 stream_ms=2409.2 pending_gen=49 pending_prep=0 pending_reprep=106 loaded=120 prepared=120` ✓.

**§5 gate verdict for this run: INCONCLUSIVE-contended (competitor
present, load-before 8.76 ≥2, load-during 11.34 ≥3), not certifying
FAIL and not PASS.** The raw breaches (G1 worst 101.9 ms w2, over cap
w2/w3/w4/w6/w7/w8; G2 total 84) are recorded as a labelled-competitor
diagnostic only.

### 2.1 Settled oracle — brief oracle NOT reproduced on this tree (discrepancy)

Brief/Wave-3 oracle (centre / at_frame / vertices_desired / jobs_total):
`49/142/369012/142`, `56/205/326624/168`, `63/445/303104/194`,
`88/742/276472/277`, `109/967/282072/345`. **Actual settled lines in
this walk (verbatim, only 3):**

```
cascade-stream-settled: at_frame=541 loaded=182 prepared=182 vertices_desired=989964 jobs_total=541 stream_ms_total=10111.7
cascade-stream-settled: at_frame=826 loaded=231 prepared=231 vertices_desired=919348 jobs_total=708 stream_ms_total=13120.3
cascade-stream-settled: at_frame=1027 loaded=270 prepared=270 vertices_desired=786696 jobs_total=836 stream_ms_total=15316.6
```

**No line matches any brief-oracle centre/value.** This is not a
load artefact alone: the idle control (§2.2, no teleports) settles at
`loaded=169`, i.e. the current tree's desired square is radius-6
(13×13=169; `effective_stream_radius` clamps settings render_distance
(default 12) to max 6, `play.rs:519-520`, `screens_ui.rs:1272`), not
the Wave-2/3 radius-3 (49) square the brief oracle encodes. Walk
loaded counts (182/231/270) exceed 169 because teleports at frames
180/420/660/900 occur before queues-empty under jobs=1, so centres
merge and retained chunks accumulate. `jobs_total` to final settle
here is 836 (vs brief 345) and final `stream_ms_total=15316.6 ms`.
G4/G6 are therefore **not evaluated as PASS** — the oracle as stated
in the brief is stale for this tree, and this contended run could
not certify a re-baselined oracle either. The integrator must publish
a current-tree oracle (idle settle on this tree: `at_frame=502
loaded=169 vertices_desired=1137728 jobs_total=502`, §2.2/§4 — itself
measured contended) before any future G4/G6 claim. Animal-vs-baseline
settle *identity* (§4) does hold on this tree.

### 2.2 Startup residual (from this run 1; runbook §6.1)

| Term | Value |
|---|---|
| t_atlas (spawn → atlas line) | **3.825 s** (atlas: `local-assets/vanilla-1.8.9`) |
| activation t_rel | 5.192 s (winid `0x5a00003`, elimination; §1.2) |
| t_first (spawn → first `cascade-fps:`) | **8.765 s** |
| First-window avg_ms (w1) | 39.48 ms (120 frames = 4.738 s; w1: 119 jobs, max 374.5 ms, excluded) |
| **residual = t_first − t_atlas − 120·avg_ms/1000** | **8.765 − 3.825 − 4.738 = 0.202 s** |
| First settled line | t=26.040 s, `at_frame=541 loaded=182 … vertices_desired=989964 jobs_total=541 stream_ms_total=10111.7` |

Residual **0.202 s** vs Wave-3 PERF2's 0.017 s / PERF1's 0.018 s:
an order larger, but under the runbook §6.2 post-streaming reading
(w1 contains the budgeted fill over merged centres here; residual no
longer isolates a sync burst, settled-at-541 is the fill evidence).
`t_atlas=3.825 s` is far above this session's other runs
(idle 0.507 s, animalwalk 0.275 s, animalidle 0.271 s): IO luck under
labelled load (io `some avg10` 9.90 before → ~16–20 during, two
cascades at poll start); reported with its label, not headlined (§6.2).

## 2.3 Idle floor control 60 s (no walk) — labelled-competitor diagnostic

Command:

```
TMPDIR=/home/ltsber/.cache/mc189-tmp DISPLAY=:0 python3 tools/fps_harness.py \
  --mode idle --timeout 60 --jobs 1 --stream-budget \
  --label perf1w4idle \
  --out-dir /tmp/opencode/perf1w4/idle --json /tmp/opencode/perf1w4/idle.json
python3 tools/stream_classify.py --profile release \
  --load1 8.43 --load1-before 8.03 <idle.err>
```

Harness: exit 0, child pid 99170, own winid `0x5a00003` by
elimination (`pid_candidates=[]`, `pre_winids=["0x5600003"]`),
competitor 50795 alive after. Labels: `['COMPETITOR-PRESENT',
'CONTENDED-load-before>=2', 'CONTENDED-load-during>=3']`,
`certifying_eligible=False` reasons `['competitor cascade present',
'load1_before=8.03>=2.0', 'max_load1_during=8.43>=3.0']`. Loads:
before **8.03**, during max **8.43** over 13 samples, after
`[6.49, 8.95, 7.44]`. FPS excl. w1: median **30.6**, mean 29.05,
min–max 20.9–31.4, n=13. Spawn settle (only line):
`at_frame=502 loaded=169 prepared=169 vertices_desired=1137728
jobs_total=502 stream_ms_total=9526.9` (see §2.1 re oracle).

Classifier output **verbatim** (exit 2):

```
stream_classify: profile=release source=/tmp/opencode/perf1w4/idle/20261215T072920_perf1w4idle.err
load: load1=8.43, load1-before=8.03
load: INCONCLUSIVE-contended - load1=8.43 >= 3 (spec section 5: <3.0 at every sample during); load1-before=8.03 >= 2 (spec section 5: <2.0 before)
windows: total=14 excluded_w1=1 streaming_post_w1=4 idle_post_w1=9 malformed_stream_lines=0

 win class         frames    max_ms hitches>50ms   jobs  stream_ms  notes
   1 excluded-w1      120     202.2           11    119     2300.2  excluded-w1
   2 streaming        120     123.8           16    120     2527.8  G1>75
   3 streaming        120     109.8           36    120     2466.6  G1>75
   4 streaming        120      89.6           10    120     1875.2  G1>75
   5 streaming        120      83.3            3     23     357.2  G1>75
   6 idle             120      49.8            0      0        0.2
   7 idle             120      75.1            2      0        0.2
   8 idle             120      52.3            2      0        0.2
   9 idle             120      50.1            2      0        0.2
  10 idle             120      53.3            2      0        0.2
  11 idle             120      55.2            1      0        0.2
  12 idle             120      58.9            2      0        0.2
  13 idle             120      66.2            3      0        0.2
  14 idle             120      84.4            5      0        0.2

streaming (w2+, jobs>0): count=4, worst=123.8 ms, hitches>50ms=65
idle (w2+, jobs=0): count=9, worst=84.4 ms, hitches>50ms=19

G1: FAIL - streaming worst 123.8 ms > 75 ms cap; windows over cap: w2,w3,w4,w5
G2: FAIL - streaming hitches>50ms total=65 > 2/run budget (in w2,w3,w4,w5)
G3: PASS - idle count=9, worst=84.4 ms, hitches>50ms=19 (excluded from G1/G2)
D1: NOT-APPLICABLE - debug clause; profile=release
G4/G5/G6/D2: NOT-EVALUATED - settle/cross-run oracles, outside the G1-G3/D1 stream-window clauses encoded here
VERDICT: INCONCLUSIVE-contended
```

Hand-check: classifier w14 (`84.4 / 5 / 0 / 0.2`) == raw last
`cascade-stream:` line in the idle `.err` ✓.

**Idle-window report:** settled zero-work population w6–w14
(**9 idle windows, all `jobs=0`, `stream_ms≈0.2`**): worst **84.4 ms**
(w14), 19 hitches, 1/9 windows >75 ms, **0/9 >90 ms** → G3 raw PASS,
**no HOST-ANOMALY flagged** (and none could be cleanly flagged at
load 8.43 in any case). This is **not a clean floor measurement**:
load-before 8.03 ≥2, load-during 8.43 ≥3, competitor rendering
throughout (own FPS median 30.6 vs clean ~60 ceiling). The idle w2
“streaming” tail (fill to the 169-centre) FAILs G1/G2 mechanically
in an idle control, as in prior waves; the control's evidence is
the w6+ idle population.

**§5 gate verdict: INCONCLUSIVE-contended** (competitor +
load-before + load-during), despite raw G3 PASS.

## 3. Debug walk — NOT RUN (condition never allowed)

Task/spec condition: debug walk 180 s only if load <3 during
(certifying debug additionally needs competitor-free). Load-during
maxima measured: relwalk 11.34, idle 8.43, animalwalk 8.25,
animalidle 5.49 — **all ≥3**, competitor 50795 present in all, poll
load1 never <2. The debug branch was therefore **not executed**; no
debug numbers, D1/D2 verdicts, or PASS/FAIL are claimed. Debug
binary sha/mtime recorded in §1.1 for the integrator's future run.
G5 (legacy straight-cross) was likewise not in this auditor's run
list and is **not evaluated**.

## 4. Animal perf — `CASCADE_SPAWN_ANIMALS=1` vs no-animals baseline

### 4.1 Method and labels (honesty disclosures first)

Animal runs: same harness/mode/jobs=1, 60 s each, with
`CASCADE_SPAWN_ANIMALS=1 CASCADE_ANIMALS_LOG=1` set in the harness
process environment. Disclosure: the harness records only its own
`env_set` (FPS_LOG/BUDGET/JOBS/WALK/DISPLAY) in its JSON — the two
animal vars are **not** in `env_set`, they were inherited by the
child from the parent env (harness strips only `CASCADE_ASSETS` and
the STREAM_* vars it sets itself). Presence is therefore verified
from the game log itself, not the harness JSON: every animal probe
line is `cascade-animals: n=5 tick=…` (13/13 probes in animalwalk,
14/14 in animalidle, tick advancing 88→1161 / 92→1185) — 5 animals
spawned (pig, sheep, cow, chicken + baby pig, spec §9) and ticking
for the whole run. Commands:

```
TMPDIR=/home/ltsber/.cache/mc189-tmp CASCADE_SPAWN_ANIMALS=1 CASCADE_ANIMALS_LOG=1 \
DISPLAY=:0 python3 tools/fps_harness.py --mode walk --timeout 60 --jobs 1 \
  --stream-budget --label perf1w4animalwalk \
  --out-dir /tmp/opencode/perf1w4/animalwalk --json /tmp/opencode/perf1w4/animalwalk.json
# …and identically --mode idle --label perf1w4animalidle …/animalidle …
```

Baselines are §2 (walk 90 s — comparisons below use matched windows
w2–w13 only, so durations cancel) and §2.3 (idle 60 s). Same default
seed, same scripted-walk teleports (“pose-ish” = identical centre
sequence): paired `loaded_chunks`/`vertices~` sequences are
**identical at every window** in both pairs (max abs delta 0 in
`cascade-fps vertices~`), and settled centres/`jobs_total`/
`vertices_desired` are identical (§4.4). All four runs are
competitor-present contended; animal runs actually ran at *lower*
load than their baselines (walk: before 7.49/during-max 8.25 vs
8.76/11.34; idle: 5.27/5.49 vs 8.03/8.43) — a bias **in favour of**
the animal runs that must be kept in mind below.

Animal-walk classifier **verbatim** (exit 2):
`--load1 8.25 --load1-before 7.49`; labels
`['COMPETITOR-PRESENT','CONTENDED-load-before>=2','CONTENDED-load-during>=3']`;
streaming w2+ count=8 worst=98.2 ms hitches=93; idle w2+ count=4
worst=82.6 ms hitches=22; `G1: FAIL … w2,w3,w4,w7,w8`;
`G2: FAIL … total=93`; `G3: PASS - idle count=4, worst=82.6 ms,
hitches>50ms=22 (excluded from G1/G2)`; `VERDICT: INCONCLUSIVE-contended`.
Full table: `/tmp/opencode/perf1w4/animalwalk-classify.txt`
(w2 95.1/13/120/2390.8, w3 98.2/38/120/2357.3, w10 idle 82.6/9/0/0.3 …).

Animal-idle classifier **verbatim** (exit 2):
`--load1 5.49 --load1-before 5.27`; same three labels; streaming
w2+ count=4 worst=99.1 ms hitches=54; idle w2+ count=9 worst=95.4 ms
hitches=23; `G1: FAIL … w2,w3`; `G2: FAIL … total=54`;
`G3: UNKNOWN-LOAD - idle count=9, worst=95.4 ms, hitches>50ms=23
(excluded from G1/G2); idle worst >90 ms but load<3 not confirmed
(load1=5.49) - HOST-ANOMALY requires load<3; still excluded, not a
FAIL`; `VERDICT: INCONCLUSIVE-contended`. Full table:
`/tmp/opencode/perf1w4/animalidle-classify.txt`.

### 4.2 FPS median delta (excl. w1) — headline numbers

Matched-window medians (windows w2+ present in both runs of a pair):

| Pair | Baseline median FPS | Animal median FPS | Δ median | Δ % | Per-window Δ (median / mean) |
|---|---|---|---|---|---|
| Walk (w2–w13, n=12 each) | 27.25 | 27.25 | **0.0 FPS** | **0.0%** | −0.2 / −0.29 FPS |
| Idle (w2–w14, n=13 each) | 30.6 | 30.9 | **+0.3 FPS** | **+1.0%** | +0.5 / +0.40 FPS |

Sub-populations: walk streaming-only paired medians 25.75 → 26.0
(+0.25), walk idle-only (w10–w13) 28.9 → 28.5 (−0.4); idle
streaming-only 24.2 → 25.0 (+0.8), idle settled-only (w6–w14)
31.1 → 31.1 (0.0). Harness overall excl-w1 medians (unmatched n,
for the record): relwalk 28.2 (n=18, 90 s), animalwalk 27.25
(n=12), idle 30.6 (n=13), animalidle 30.9 (n=13).

**Reading (honest):** the observed animal-vs-baseline delta is
**≈0 FPS (walk) to +0.3 FPS (+1%, idle)** — i.e. no measurable
regression in these contended runs, and certainly no >5% regression
of the kind spec §11 asks to explain/revert. **But it is not a clean
0-vs-5 cost measurement:** (a) animal runs enjoyed lower host load
(§4.1), which alone inflates their FPS, so the true animal cost is
bounded only loosely (cost could be hiding under the load drop);
(b) competitor 50795 rendered throughout all runs; (c) drawn-animal
count decays mid-run (§4.3). The correct statement is: *under
competitor+load contention ≥5.3, adding the 5-animal showcase
moved matched-window median FPS by 0.0 (walk) / +0.3 (idle) FPS,
within run-to-run jitter; a clean-room cost number requires a
competitor-free re-run.* No PASS for the §5 bound is claimed from
these runs.

### 4.3 Entity draw cost / vertices_delta, and the missing µs probe

`cascade-fps vertices~` counts **chunk** meshes only
(`play.rs:2012-2031`), so paired delta is exactly **0 at every
window** — that probe cannot see animal verts. Animal meshes are
built by `build_animal_meshes` (`play.rs:1958-1976`, 64-block cull
inside `render_states`, one `draw_mesh(Entity)` per state) and its
`(states, vertices)` return is **discarded** (`let
_animal_mesh_stats = …`, `play.rs:2497`) — not logged anywhere.
There is likewise **no µs/entity timing probe** for animal tick or
mesh build in-tree, so spec §11's “entity mesh-build µs/entity”
cannot be reported as a measured number; anyone quoting one from
these runs would be inventing it.

What can be stated from code+tests (bounded by construction):
parts×24 verts / ×36 idx per animal (`play.rs:3565,3603-3636`):
pig 7 parts = 168 verts (baby pig another 168), sheep 8 = 192
(144 sheared), cow 9 = 216, chicken 8 = 192 → **≤936 verts /
1404 indices per frame** with all 5 in cull, unsheared — ≈0.04–0.06%
of the 1.6–2.3 M chunk `vertices~` in the same windows. Actual
drawn count per window after the early windows is **unknown from
the probes**: only `pig0` position is logged, and pig0 wandered out
of the 64-block cull quickly — idle: distance from spawn ≈17 blocks
(tick 88) → 62.8 (tick 296) → 83.2 (tick 389) → 100.4 (tick 467),
then fell (`y=64.0 → −22.6 → −2366.3` by end); walk: 18.1 (tick 92)
→ 65.0 (tick 306) → falling to `y=−2746.5`. Other animals'
positions are not logged, so “5 drawn” is verified only for the
early windows; animal **tick** cost, however, persists regardless
of cull (`n=5`, tick advancing to 1161/1185 even after pig0 left —
`AnimalWorld::tick` runs for all animals; only drawing is culled).
The falling-pig behaviour itself is a correctness observation for
the integrator, outside PERF1's remit; it is recorded here because
it confounds the draw-cost reading.

### 4.4 Hitch-window attribution (`stream_ms` vs `max_ms`) — honest INCONCLUSIVE

Pearson r(`stream_ms`, `max_ms`) over w2+: relwalk 0.567
(streaming-only 0.635), idle 0.874 (0.836), animalwalk 0.724
(0.867), animalidle 0.636 (0.616). The correlation is dominated by
the streaming/idle split (`stream_ms` ≈0.2 idle vs >1000 streaming;
`stream_ms` times only the streaming pump, not animal tick/mesh).
Within idle windows `stream_ms` is constant (≈0.2–0.3) while
`max_ms` varies widely — e.g. animalidle idle w10 **95.4 ms**
(jobs=0, stream_ms=0.2, hitches=3; the run's only >90 ms idle
window, G3 UNKNOWN-LOAD), animalwalk idle w10 82.6 ms vs baseline
walk w10 66.6 ms, baseline idle w14 84.4 ms. Animal runs' streaming
worst/hitches are no worse than baselines (animalwalk 98.2 ms/93
vs relwalk w2–w9 101.9 ms/84; animalidle 99.1 ms/54 vs idle
123.8 ms/65) — mixed, under lower animal-run loads.

**Attribution verdict: INCONCLUSIVE.** No probe separates animal
tick ms or animal mesh-build ms from frame time, host load was
≥5.27-before/≥5.49-during in even the quietest run, and a competitor
cascade was rendering throughout. Specific hitch windows
**cannot** be honestly attributed to (or cleared of) the animal
tick from these logs. The paired settled identity is the one clean
animal-isolation fact available: walk settles
`541/182/989964/541`, `826/231/919348/708`, `1027/270/786696/836`
and idle settle `502/169/1137728/502` are **byte-identical in
centre/at_frame/vertices_desired/jobs_total** with and without
animals (final walk `stream_ms_total` 14911.6 vs 15316.6 ms, −2.6%;
idle 9110.3 vs 9526.9 ms, −4.4% — host jitter under falling load,
not an animal saving): animals do not perturb chunk streaming.

## 5. Certification logic

| Run | load1 before (<2?) | load1 during max (<3?) | Competitor cascade? | Classifier verdict (verbatim) | §5 gate verdict |
|---|---|---|---|---|---|
| release walk 90 s (diagnostic, attempt 1 of 1) | 8.76 ✗ | 11.34 ✗ | **YES — 50795** | `VERDICT: INCONCLUSIVE-contended` (exit 2; raw G1/G2 FAIL, G3 UNKNOWN-LOAD) | **INCONCLUSIVE-contended — not certified** |
| idle control 60 s (diagnostic) | 8.03 ✗ | 8.43 ✗ | **YES — 50795** | `VERDICT: INCONCLUSIVE-contended` (exit 2; raw G3 PASS) | **INCONCLUSIVE-contended — not certified** |
| animal walk 60 s (§4) | 7.49 ✗ | 8.25 ✗ | **YES — 50795** | `VERDICT: INCONCLUSIVE-contended` (exit 2; raw G1/G2 FAIL, G3 PASS) | **INCONCLUSIVE-contended — not certified** |
| animal idle 60 s (§4) | 5.27 ✗ | 5.49 ✗ | **YES — 50795** | `VERDICT: INCONCLUSIVE-contended` (exit 2; raw G1/G2 FAIL, G3 UNKNOWN-LOAD) | **INCONCLUSIVE-contended — not certified** |
| debug walk 180 s | — | — | — | not run (condition <3 during never met, §3) | — |

Release-attempt accounting: **exactly 1** diagnostic release walk
(plus the 1 idle control, plus the 2 animal runs §4 prescribes). No
retry was made: the blocking condition is the persistent presence
of competitor 50795 at all 31 polls and around all four runs plus
load ≥5.27-before/≥5.49-during in even the quietest run — not a
transient spike a retry could escape, and any further competitor
run could not become certifying. G5 not evaluated (§3). G4 as
briefed: **not matched** on this tree (§2.1, stale-oracle finding).

## 6. Bottom line

1. **Certification verdict: BLOCKED-BY-COMPETITOR — NOT-CERTIFIED.**
   Exact conditions: (a) polls 07:17:09–07:27:16 (31 polls, 607 s) —
   competitor 50795 (`0x05600003`) present at **every** poll
   (69207 additionally at polls 00–02, then exited on its own;
   transient cargo 82447 at poll-04 only), load1 range 4.17–13.29,
   **never <2**, so no competitor-free + load1<2 window ever
   occurred; (b) all four runs then ran with 50795 present
   before/during/after (alive-after True ×4), release additionally
   breaching load-before (8.76 ≥2) and load-during (11.34 ≥3), idle
   breaching both (8.03/8.43), animal runs breaching both
   (7.49/8.25, 5.27/5.49). Under spec §5's certifying definition
   none is certifying, and “otherwise INCONCLUSIVE-contended (never
   PASS/FAIL)” governs all four. **The restated bound is NOT
   certified by PERF1 in Wave 4, and no PASS is claimed from any
   competitor run.** Independently, the brief's settled oracle does
   not describe the current tree (§2.1: radius-6 169-centre settle
   `1137728` vs brief 49-centre `369012…`) — the integrator must
   re-baseline G4/G6 before any future certification attempt.
2. **Animal perf delta (contended, labelled):** matched-window
   median FPS excl. w1: walk 27.25 → 27.25 (**Δ 0.0 FPS, 0.0%**;
   per-window median Δ −0.2), idle 30.6 → 30.9 (**Δ +0.3 FPS,
   +1.0%**; per-window median Δ +0.5). No >5% regression is visible;
   equally, no clean cost is proven — animal runs had lower host
   load, a competitor rendered throughout, pig0 left the 64-block
   draw cull by ~tick 300–390 (idle) and fell, and no probe times
   animal tick/mesh-build (draw verts ≤936/frame all-in-cull by
   construction, `cascade-fps vertices~` delta 0 by construction).
   Hitch attribution to animal tick: **INCONCLUSIVE** (§4.4).
   Chunk streaming is unperturbed by animals (settled
   centres/jobs/vertices byte-identical ±animals).
3. **To certify**, the integrator needs a competitor-free window
   (50795 closed by its owner — this auditor may not touch it):
   poll to competitor-free + load1 <2.0 as in §1.3, publish a
   current-tree (radius-6) settle oracle, then one 90 s release
   walk + classifier (PASS only on a certifying run with classifier
   PASS), an idle control, a debug walk if load stays <3, and a
   clean 0-vs-5-animal pair (ideally with an animal tick/mesh µs
   probe added first, and animals that stay in cull). Until such a
   run exists, Wave-4 gate item 3 (“restated bound certified under
   §5”) must be recorded for PERF1 as **BLOCKED-BY-COMPETITOR**,
   standing independently (never averaged with any other auditor).

Evidence: `/tmp/opencode/perf1w4/poll-load.txt`,
`relwalk-classify.txt` + `relwalk.json` +
`relwalk/20261215T072726_perf1w4relwalk.*`,
`idle-classify.txt` + `idle.json` +
`idle/20261215T072920_perf1w4idle.*`,
`animalwalk-classify.txt` + `animalwalk.json` +
`animalwalk/20261215T073038_perf1w4animalwalk.*`,
`animalidle-classify.txt` + `animalidle.json` +
`animalidle/20261215T073147_perf1w4animalidle.*`.
No code was edited and nothing was committed by PERF1-W4; the only
in-tree write is this report.
