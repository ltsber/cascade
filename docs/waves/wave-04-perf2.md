# Wave 4 — PERF2 independent certification report (Perf Auditor 2, RD-pinned repeat)

- **Role:** Perf Auditor 2 of Wave 4, independent repeat certification.
  Mission: re-attempt certification of the restated bound
  (`docs/waves/wave-02-fps-runbook.md` §8.2, restating wave-03-spec §5;
  bound referenced by `docs/waves/wave-04-spec.md` §11 PERF1/PERF2 row)
  under the §5 certifying-run rule, classified exclusively with the
  in-tree `tools/stream_classify.py`, **with render distance pinned to
  3** so the settled oracle is comparable to the Wave-2/3 radius-3
  table. This resolves the comparability blocker PERF1 found
  (`docs/waves/wave-04-perf1.md` §2.1: on the current tree the
  default-settings spawn settle is radius-6, `loaded=169`,
  `vertices_desired=1137728`, not the radius-3 `369012`). **This file
  is the only in-tree write. No code edits, no commit.** Scratch logs
  are outside the repo in `/tmp/opencode/perf2w4/` (`poll-load.txt`,
  `r6idle*`, `rd3idle*`, `rd3walk*`, each with harness
  `.err/.out/.load/_summary.json/_transcript.txt` + classifier `.txt`).
- **Certification verdict (up front, plainly):**

  > **BLOCKED-BY-COMPETITOR — NOT-CERTIFIED.**
  > In a 482 s poll (07:36:27–07:44:30 IST, 25 polls) a
  > competitor-free + load1<2 window **never occurred**: Cascade pid
  > **50795** was present at **every** poll (load1 fell to 0.68 by the
  > last polls, but the competitor never left). No certifying run was
  > therefore made. The blocked-branch runs below (one RD=3 diagnostic
  > walk 90 s + RD=3 idle control 60 s, plus one default-settings
  > radius-6 idle diagnostic 60 s) all ran with 50795 present before,
  > during and after. The two RD=3 runs classify
  > `VERDICT: INCONCLUSIVE-contended` (exit 2) verbatim, and the
  > radius-6 idle's raw classifier `VERDICT: FAIL` (load inputs clean)
  > is likewise **INCONCLUSIVE-contended at the §5 gate** because a
  > competitor was present (the classifier cannot see competitors).
  > **PASS is claimed nowhere for the bound.**
  >
  > What this repeat *does* establish, cleanly: **the RD=3 pin works
  > and the radius-3 oracle is reproduced exactly on the current
  > tree.** With `render_distance=3` pinned (§1.2), the idle control
  > settles `loaded=49 vertices_desired=369012` and the walk settles
  > all five oracle centres with exact `at_frame`/`vertices_desired`/
  > `jobs_total` (`49/142/369012/142 … 109/967/282072/345`, §3.1).
  > And the default-settings (rd 12 → radius 6) idle settle is
  > reproduced byte-identically to PERF1: `at_frame=502 loaded=169
  > vertices_desired=1137728 jobs_total=502` (§2). The oracle
  > discrepancy is therefore purely a radius-labelling problem, not
  > code drift — §6 gives the exact re-baseline wording for
  > runbook §8.2 G4. No debug walk was run: certifying debug needs
  > competitor-free (never occurred) and the RD=3 walk's load-during
  > max was 3.05 ≥3 in any case (§4).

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
`SELF-TEST: PASS`, exit 0; `/tmp/opencode/perf2w4/classifier-selftest.txt`).

## 1. Preconditions

### 1.1 Host, tree, binaries — no rebuild

Host `asus`, 4 cores, X11, repo `/home/ltsber/minecraft-1.8.9-rust`,
HEAD `d7a8f491a516e1306b44e0e596e04046f8a2feb3`. Staleness check
(binary mtimes vs `play.rs`/`glow_renderer.rs` mtimes): **both
binaries postdate both sources, so no rebuild was performed**
(`CARGO_BUILD_JOBS<=2`, `TMPDIR=/home/ltsber/.cache/mc189-tmp`,
`--offline` therefore not exercised — no cargo invocation was
needed). Hashes are identical to PERF1's (§1.1 of wave-04-perf1.md):

| Path | Size (B) | mtime (+05:30) | sha256 |
|---|---|---|---|
| `target/release/cascade` | 7,522,592 | 2026-12-15 06:56:37 | `766187e7923502865e04cc0dcc82ee7cd7c95bcfb1bf27c57ddcdf8235a4b614` |
| `target/debug/cascade` (not run; §4) | 102,099,264 | 2026-12-15 07:07:27 | `05a3532cd00a43811c37873cf8a4cf79694202606969d7dc324f87c4665245e5` |
| `crates/mc189-game/src/play.rs` | 147,068 | 2026-12-15 06:51:34 | `136527cc4c4428324d29e213a14fe265f29d060580bdce6ab34787974540e38e` |
| `crates/mc189-render/src/glow_renderer.rs` | 50,531 | 2026-12-15 06:49:22 | `3d00c972d9a05ee03cf3d4231af67ac50cae1d6d6f759a2bdb6c06da5bfa08f6` |

Real atlas in every run (`atlas built from local-assets/vanilla-1.8.9`),
cwd = repo root, default seed (bare invocation), jobs=1 explicit for
all runs. Pre-existing tree state (not PERF2-W4's; verified unchanged
at session end, §7): modified `KNOWN_DIFFERENCES.md`, `TODO.md`,
`mc189-anvil` example, `play.rs`, `glow_renderer.rs`, render/sim
`lib.rs`, `inventory.rs`, `survival.rs`; untracked `mc189-sim/tests/`
and `wave-04-{log,perf1,r1,r2,r3,r4,t1,t2}.md` at session start.

### 1.2 RD=3 pin (the Wave-4-specific precondition) — method, verification, restore

Mechanism (code-read, `crates/mc189-game/src/play.rs`):
`GameSettings::default().render_distance = 12`
(`screens_ui.rs:1272`); at startup `load_settings` reads
`$HOME/.config/cascade/settings.json` then `./cascade-settings.json`
(`play.rs:116-125,462-477`, printing `cascade play: settings loaded
from <path>` on a successful parse at `play.rs:471`); the file is
converted by `settings_from_file`, which **overwrites every field
from the file** (missing keys become 0/false) and then `clamp()`s
(`play.rs:330-457`, `screens_ui.rs:1313-1325`); the streaming radius
is `effective_stream_radius(rd) = rd.clamp(2,32).min(6)`
(`play.rs:519-520`, `MAX_STREAM_RADIUS=6` at `play.rs:55`), computed
once for the initial desired set (`play.rs:1496-1508`). So rd 12 →
r 6 (13×13=169) by default, and rd 3 → r 3 (7×7=49).

**Pin file:** a *full* defaults file, not a minimal
`{"render_distance":3}`. Reason, verified in code: a minimal file
zeroes every other field before clamping — e.g. `max_framerate`
0 → `framerate_clamped(0) = 10` (`screens_ui.rs:1388-1391`), and
`mouse_sensitivity`/`brightness`/`saturation` → 0 — silently changing
the measured condition. The pin therefore carries every
`GameSettings::default()` value (defaults `screens_ui.rs:1268-1303`,
enum raws `screens_ui.rs:488-739`, sounds all 1.0
`screens_ui.rs:800-814`, chat defaults `screens_ui.rs:867-881`,
`keybinds: {}`, no `gamemode` → Creative, same as no-file default)
with the single change `"render_distance": 3`. Staged at
`/tmp/opencode/perf2w4/settings-rd3.json`, sha256
`083fe5a9927faf868cc588f15a49b8e650318aa40c0ca3a3dd3a96151da9e23a`.

**Preserve/restore:** at session start `~/.config/cascade/` did not
exist (no settings file; also no `./cascade-settings.json` in the
repo — checked). The pin was installed only for the two RD=3 runs
(`mkdir -p ~/.config/cascade`, copy; sha256 re-verified
`083fe5a9…` before each), and **removed after the last RD=3 run**
(file deleted, directory removed — i.e. the exact absent state
restored). The file's sha256 was unchanged after both RD=3 runs (the
game only saves on a settings change while a screen is open,
`play.rs:2647-2649`; no save occurred). `./cascade-settings.json`
was absent before, during (checked) and after. Restore verified at
07:49:04 IST: `~/.config/cascade` absent, repo fallback absent (§7).

**Verification that rd 3 actually loaded** (two independent routes):
(a) the load-path line `cascade play: settings loaded from
/home/ltsber/.config/cascade/settings.json` is line 5 of both RD=3
runs' stderr (and absent — count 0 — in the radius-6 run's stderr,
which had no file); (b) the settled state itself: RD=3 idle settle
`loaded=49 … vertices_desired=369012` and every RD=3 window
`49/49/369012` (§3), vs radius-6 `169/1137728` (§2). The HUD status
string also carries `(rd {} r{})` (`play.rs:2558,2575-2576`) but is
drawn, not logged, so (a)+(b) are the log evidence. The radius-6
diagnostic (§2) ran **before** the pin was installed, with no
settings file present — pure default (rd 12 → r 6).

### 1.3 Competitor — present throughout (never touched)

One pre-existing Cascade process was present at every poll and
before/during/after all three runs: pid **50795**, winid
`0x05600003`, `./target/release/cascade` (`wmctrl -l -p`:
`0x05600003 0 50795 asus Cascade (1.8.9 playable slice)`; harness
`preexisting_pids_still_alive_after: {50795: True}` in all three
run JSONs). It was **never activated, raised, clicked, or signalled**
— no `wmctrl`/`xdotool` command was ever issued against `0x05600003`.
No competitor `cargo` appeared at any poll or run.

**Activation-resolution disclosure (same as PERF1):** in all three
runs the harness returned `pid_candidates=[]` and resolved the own
window (`0x5a00003`, child pids 122081 / 123877 / 125677) by
elimination-single-new-winid against the pre-launch snapshot
`pre_winids=["0x5600003"]` (50795's winid). I.e. pid-match was tried
first and produced no candidate at resolve time; the single-new-winid
elimination is the harness's designed runbook-§4.2 fallback, and
every activation command was issued only against `0x5a00003` (command
lists in the harness JSONs). I do **not** claim literal pid-match
resolution. No PASS rests on this — certification is BLOCKED
regardless, because competitor 50795 was present throughout.

### 1.4 Poll for a competitor-free + load1<2 window — never occurred (25 polls, 482 s)

Polled every ~20 s from 07:36:27 for up to ~8 min, recording
`/proc/loadavg`, io pressure, `pgrep -a -x cascade/cargo`, and
`wmctrl -l -p` Cascade lines (`/tmp/opencode/perf2w4/poll-load.txt`,
script `/tmp/opencode/perf2w4/poll.py`). Stop condition was
competitor-free (no `cascade` pid and no Cascade window) **and**
load1<2.0. Result (50795 present at every poll; cargo never present):

```
07:36:27 poll-00 elapsed=0s    load1=3.60   cascade=50795 cargo=none
07:36:47 poll-01 elapsed=20s   load1=3.28   cascade=50795 cargo=none
07:37:08 poll-02 elapsed=40s   load1=3.89   cascade=50795 cargo=none
07:37:28 poll-03 elapsed=60s   load1=4.84   cascade=50795 cargo=none
07:37:48 poll-04 elapsed=80s   load1=3.73   cascade=50795 cargo=none
07:38:08 poll-05 elapsed=100s  load1=3.76   cascade=50795 cargo=none
07:38:28 poll-06 elapsed=120s  load1=3.23   cascade=50795 cargo=none
07:38:48 poll-07 elapsed=141s  load1=2.68   cascade=50795 cargo=none
07:39:08 poll-08 elapsed=161s  load1=3.46   cascade=50795 cargo=none
07:39:28 poll-09 elapsed=181s  load1=2.89   cascade=50795 cargo=none
07:39:48 poll-10 elapsed=201s  load1=2.35   cascade=50795 cargo=none
07:40:08 poll-11 elapsed=221s  load1=2.41   cascade=50795 cargo=none
07:40:29 poll-12 elapsed=241s  load1=2.07   cascade=50795 cargo=none
07:40:49 poll-13 elapsed=261s  load1=2.33   cascade=50795 cargo=none
07:41:09 poll-14 elapsed=281s  load1=2.60   cascade=50795 cargo=none
07:41:29 poll-15 elapsed=301s  load1=2.80   cascade=50795 cargo=none
07:41:49 poll-16 elapsed=322s  load1=2.29   cascade=50795 cargo=none
07:42:09 poll-17 elapsed=342s  load1=2.55   cascade=50795 cargo=none
07:42:29 poll-18 elapsed=362s  load1=2.68   cascade=50795 cargo=none
07:42:49 poll-19 elapsed=382s  load1=2.12   cascade=50795 cargo=none
07:43:09 poll-20 elapsed=402s  load1=1.52   cascade=50795 cargo=none
07:43:29 poll-21 elapsed=422s  load1=1.09   cascade=50795 cargo=none
07:43:50 poll-22 elapsed=442s  load1=0.78   cascade=50795 cargo=none
07:44:10 poll-23 elapsed=462s  load1=0.77   cascade=50795 cargo=none
07:44:30 poll-24 elapsed=482s  load1=0.68   cascade=50795 cargo=none
POLL-END elapsed=482s no competitor-free+load1<2 window
```

**Poll recorded: 25 polls over 482 s.** Load1 fell steadily
(peak 4.84 at poll-03; io `some avg10` 10.17 → 0.00 by poll-24 —
the competitor apparently went quiet/idle late in the poll), and
load1<2 held for the last five polls (20–24, 1.52 → 0.68), **but
50795 was present at every poll**, so the joint
competitor-free + load1<2 condition **never occurred**. The
blocked branch therefore applies (§2–§3): no certifying attempt was
made or claimed; exactly ONE labelled-competitor RD=3 diagnostic
walk (§3) + RD=3 idle control (§3.2), preceded by the
default-settings radius-6 idle diagnostic (§2) that the
re-baselining task requires.

## 2. Radius-6 default diagnostic — idle 60 s (no settings file; rd 12 → r 6)

Purpose: observe the default-settings settle numbers for
re-baselining (§6), on this tree, in this session. Command
(in-tree harness, own winid only per §1.3; `BUDGET+FPS_LOG`, jobs=1,
**no settings file installed** — verified absent immediately before):

```
TMPDIR=/home/ltsber/.cache/mc189-tmp DISPLAY=:0 python3 tools/fps_harness.py \
  --mode idle --timeout 60 --jobs 1 --stream-budget \
  --label perf2w4r6idle \
  --out-dir /tmp/opencode/perf2w4/r6idle --json /tmp/opencode/perf2w4/r6idle.json
python3 tools/stream_classify.py --profile release \
  --load1 2.17 --load1-before 0.58 <r6idle.err>
```

Harness: exit 0, child pid 122081, own winid `0x5a00003` by
elimination-single-new-winid (`pid_candidates=[]`,
`pre_winids=["0x5600003"]`), 14 `cascade-fps` windows. Labels:
`['COMPETITOR-PRESENT']` only — load-before **0.58** (<2 ✓),
load-during max **2.17** over 13 samples (<3 ✓), after
`[2.16, 2.51, 4.48]`; `certifying_eligible=False` reason
`['competitor cascade present']` alone. FPS excl. w1 (diagnostic
only, competitor-present): median 33.1, mean 31.65, min–max
23.8–34.5, n=13. No `settings loaded` line in stderr (no file →
defaults, rd 12 → r 6 as designed).

**Settled line (only line) — the radius-6 default numbers:**

```
cascade-stream-settled: at_frame=502 loaded=169 prepared=169 vertices_desired=1137728 jobs_total=502 stream_ms_total=9288.7
```

i.e. **loaded=169, vertices_desired=1137728** — identical
centre/`at_frame`/`vertices_desired`/`jobs_total` to PERF1's
contended idle settle (`502/169/1137728/502`, wave-04-perf1.md §2.3;
its `stream_ms_total` was 9526.9 ms under load ~8.4, here 9288.7 ms
at load ≤2.17 — same accounting, host-time difference). Every
post-fill window reads `169/169/1137728`.

Classifier output **verbatim** (exit 1; classifier sees loads only,
not the competitor):

```
stream_classify: profile=release source=/tmp/opencode/perf2w4/r6idle/20261215T074439_perf2w4r6idle.err
stream_classify: profile=release source=/tmp/opencode/perf2w4/r6idle/20261215T074439_perf2w4r6idle.err
load: load1=2.17, load1-before=0.58
windows: total=14 excluded_w1=1 streaming_post_w1=4 idle_post_w1=9 malformed_stream_lines=0

 win class         frames    max_ms hitches>50ms   jobs  stream_ms  notes
   1 excluded-w1      120    1319.3           17    119     2483.7  excluded-w1
   2 streaming        120      93.5           14    120     2465.1  G1>75
   3 streaming        120      78.5           17    120     2163.1  G1>75
   4 streaming        120     108.2            6    120     1805.1  G1>75
   5 streaming        120      55.1            2     23      371.9  
   6 idle             120      53.9            2      0        0.2  
   7 idle             120      53.7            2      0        0.2  
   8 idle             120      47.3            0      0        0.2  
   9 idle             120      54.4            1      0        0.2  
  10 idle             120      49.1            0      0        0.2  
  11 idle             120      67.6            2      0        0.2  
  12 idle             120      68.1            1      0        0.2  
  13 idle             120      84.4            5      0        0.2  
  14 idle             120      63.5            1      0        0.2  

streaming (w2+, jobs>0): count=4, worst=108.2 ms, hitches>50ms=39
idle (w2+, jobs=0): count=9, worst=84.4 ms, hitches>50ms=14

G1: FAIL - streaming worst 108.2 ms > 75 ms cap; windows over cap: w2,w3,w4
G2: FAIL - streaming hitches>50ms total=39 > 2/run budget (in w2,w3,w4,w5)
G3: PASS - idle count=9, worst=84.4 ms, hitches>50ms=14 (excluded from G1/G2)
D1: NOT-APPLICABLE - debug clause; profile=release
G4/G5/G6/D2: NOT-EVALUATED - settle/cross-run oracles, outside the G1-G3/D1 stream-window clauses encoded here
VERDICT: FAIL
```

Hand-check: classifier w4 (`108.2 / 6 / 120 / 1805.1`) == raw
`cascade-stream: frames=120 max_ms=108.2 hitches>50ms=6 jobs=120 stream_ms=1805.1 pending_gen=0 pending_prep=0 pending_reprep=23 loaded=169 prepared=169` ✓.

**§5 gate verdict for this run: INCONCLUSIVE-contended (competitor
50795 present), not certifying FAIL and not PASS** — spec §5's
certifying definition requires *no competitor cascade*; a
competitor-present run is INCONCLUSIVE-contended regardless of its
load inputs. The raw G1/G2 breaches (worst 108.2 ms; 39 hitches in
the 169-chunk fill windows) are recorded as diagnostic only. Note
also that even at load-clean inputs this run's FPS median is 33.1
(idle windows w6–w14 worst 84.4 ms, 0/9 >90 ms → raw G3 PASS, no
HOST-ANOMALY) vs the clean ~59.95 ceiling — consistent with a second
cascade rendering on the same host throughout; reported with its
label, not used as a floor measurement.

Startup residual (this run): t_atlas 0.295 s, t_first 7.770 s, w1
avg_ms 62.06 → residual = 7.770 − 0.295 − 120·62.06/1000 = **0.028 s**
(w1 here contains the radius-6 budgeted fill, 119 jobs; runbook §6.2
caveat applies — the settled line above is the fill evidence).

## 3. RD=3 pinned runs — idle control + the one diagnostic walk

Pin installed and verified per §1.2 immediately before these runs
(sha256 `083fe5a9…` at `~/.config/cascade/settings.json`,
`render_distance: 3`, all other fields at `GameSettings::default`).

### 3.1 Release walk 90 s — labelled-competitor diagnostic (the only walk)

Command (runbook §8.2 scripted walk via in-tree harness, own winid
only per §1.3; `BUDGET+WALK+FPS_LOG`, jobs=1):

```
TMPDIR=/home/ltsber/.cache/mc189-tmp DISPLAY=:0 python3 tools/fps_harness.py \
  --mode walk --timeout 90 --jobs 1 --stream-budget \
  --label perf2w4rd3walk \
  --out-dir /tmp/opencode/perf2w4/rd3walk --json /tmp/opencode/perf2w4/rd3walk.json
python3 tools/stream_classify.py --profile release \
  --load1 3.05 --load1-before 2.53 <rd3walk.err>
```

Harness: exit 0, child pid 125677, own winid `0x5a00003` by
elimination-single-new-winid, 25 `cascade-fps` windows. Labels:
`['COMPETITOR-PRESENT', 'CONTENDED-load-before>=2',
'CONTENDED-load-during>=3']`, `certifying_eligible=False` reasons
`['competitor cascade present', 'load1_before=2.53>=2.0',
'max_load1_during=3.05>=3.0']`. Loads: before **2.53** (≥2 ✗),
during max **3.05** over 19 samples every 5 s (≥3 ✗, by 0.05),
after `[2.71, 2.64, 4.20]`. Stderr line 5:
`cascade play: settings loaded from /home/ltsber/.config/cascade/settings.json`
✓ (pin verification route (a), §1.2). FPS excl. w1 (informational,
competitor-present): median 34.95, mean 34.84, min–max 31.5–38.1,
n=24.

Classifier output **verbatim** (exit 2):

```
stream_classify: profile=release source=/tmp/opencode/perf2w4/rd3walk/20261215T074700_perf2w4rd3walk.err
stream_classify: profile=release source=/tmp/opencode/perf2w4/rd3walk/20261215T074700_perf2w4rd3walk.err
load: load1=3.05, load1-before=2.53
load: INCONCLUSIVE-contended - load1=3.05 >= 3 (spec section 5: <3.0 at every sample during); load1-before=2.53 >= 2 (spec section 5: <2.0 before)
windows: total=25 excluded_w1=1 streaming_post_w1=6 idle_post_w1=18 malformed_stream_lines=0

 win class         frames    max_ms hitches>50ms   jobs  stream_ms  notes
   1 excluded-w1      120     130.7            8    119     2189.5  excluded-w1
   2 streaming        120      72.5            4     49      833.0  
   3 idle             120      47.4            0      0        0.2  
   4 streaming        120     145.5            3     26      614.0  G1>75
   5 idle             120      71.2            1      0        0.3  
   6 streaming        120      70.1            5     60     1132.5  
   7 streaming        120      60.6            3     23      324.0  
   8 streaming        120     108.5            5     60     1061.7  G1>75
   9 streaming        120      51.2            1      8      123.2  
  10 idle             120      61.1            2      0        0.2  
  11 idle             120      52.8            2      0        0.2  
  12 idle             120      59.5            2      0        0.2  
  13 idle             120      54.2            1      0        0.2  
  14 idle             120      52.1            1      0        0.2  
  15 idle             120      56.0            1      0        0.2  
  16 idle             120      64.8            3      0        0.2  
  17 idle             120      57.8            3      0        0.2  
  18 idle             120      42.3            0      0        0.2  
  19 idle             120      52.7            1      0        0.2  
  20 idle             120      56.4            1      0        0.2  
  21 idle             120      49.1            0      0        0.3  
  22 idle             120      46.5            0      0        0.2  
  23 idle             120      44.3            0      0        0.2  
  24 idle             120      51.2            1      0        0.2  
  25 idle             120      58.8            1      0        0.2  

streaming (w2+, jobs>0): count=6, worst=145.5 ms, hitches>50ms=21
idle (w2+, jobs=0): count=18, worst=71.2 ms, hitches>50ms=20

G1: FAIL - streaming worst 145.5 ms > 75 ms cap; windows over cap: w4,w8
G2: FAIL - streaming hitches>50ms total=21 > 2/run budget (in w2,w4,w6,w7,w8,w9)
G3: PASS - idle count=18, worst=71.2 ms, hitches>50ms=20 (excluded from G1/G2)
D1: NOT-APPLICABLE - debug clause; profile=release
G4/G5/G6/D2: NOT-EVALUATED - settle/cross-run oracles, outside the G1-G3/D1 stream-window clauses encoded here
VERDICT: INCONCLUSIVE-contended
```

Hand-checks: classifier w4 (`145.5 / 3 / 26 / 614.0`) == raw
`cascade-stream: frames=120 max_ms=145.5 hitches>50ms=3 jobs=26 stream_ms=614.0 pending_gen=0 pending_prep=0 pending_reprep=0 loaded=63 prepared=63` ✓;
w8 (`108.5 / 5 / 60 / 1061.7`) == raw w8 line ✓ (`loaded=109`).

**§5 gate verdict: INCONCLUSIVE-contended (competitor present +
load-before 2.53 ≥2 + load-during 3.05 ≥3), not certifying FAIL
and not PASS.** The raw breaches (G1 worst 145.5 ms in w4 — the
(2,0)-centre streaming window; G2 total 21) are a labelled-competitor
diagnostic only. Idle population w3,w5,w10–w25 (18 windows, all
`jobs=0`): worst 71.2 ms, 0/18 >90 ms → raw G3 PASS, no
HOST-ANOMALY (and none claimable at load 3.05 in any case).

#### 3.1.1 Settled vs radius-3 oracle — EXACT match, all five centres

Actual settled lines in this walk (verbatim, all 5):

```
cascade-stream-settled: at_frame=142 loaded=49 prepared=49 vertices_desired=369012 jobs_total=142 stream_ms_total=2594.3
cascade-stream-settled: at_frame=205 loaded=56 prepared=56 vertices_desired=326624 jobs_total=168 stream_ms_total=3022.5
cascade-stream-settled: at_frame=445 loaded=63 prepared=63 vertices_desired=303104 jobs_total=194 stream_ms_total=3636.7
cascade-stream-settled: at_frame=742 loaded=88 prepared=88 vertices_desired=276472 jobs_total=277 stream_ms_total=5093.3
cascade-stream-settled: at_frame=967 loaded=109 prepared=109 vertices_desired=282072 jobs_total=345 stream_ms_total=6278.2
```

| Centre (teleport order) | Oracle (loaded/at_frame/vertices_desired/jobs_total) | This run (RD=3 walk) | Match |
|---|---|---|---|
| spawn (0,0) | 49 / 142 / 369012 / 142 | 49 / 142 / 369012 / 142 | ✓ exact |
| (1,0) | 56 / 205 / 326624 / 168 | 56 / 205 / 326624 / 168 | ✓ exact |
| (2,0) | 63 / 445 / 303104 / 194 | 63 / 445 / 303104 / 194 | ✓ exact |
| (3,3) | 88 / 742 / 276472 / 277 | 88 / 742 / 276472 / 277 | ✓ exact |
| (6,3) final | 109 / 967 / 282072 / 345 | 109 / 967 / 282072 / 345 | ✓ exact |

**G4-settle-identity at r=3: reproduced exactly on the current
tree** (centre/`at_frame`/`vertices_desired`/`jobs_total`, all five
rows) — under a competitor-present, marginally-over-load-threshold
run, which makes the identity *more* informative, not less: the
frame/job accounting is host-load-independent. This is oracle
correctness, **not** bound certification (the run is not certifying;
G1/G2 raw breaches stand as diagnostic). G6: final
`stream_ms_total=6278.2 ms` vs the Wave-2 band 5076–5255 ms is
+19.5% above the band top (+23.7% above the bottom) — **explained**:
competitor rendering throughout + load-before 2.53/during 3.05
inflates wall-clock stream time while job/frame accounting stays
exact (table above); the band itself is an r=3 figure (§6(c)) and
this run is not certifying in any case.

Startup residual (this run, primary): t_atlas 0.237 s, t_first
4.551 s, w1 avg_ms 35.61 → residual = 4.551 − 0.237 −
120·35.61/1000 = **0.041 s** (vs PERF1's contended 0.202 s and
Wave-3's 0.017/0.018 s; runbook §6.2 caveat — w1 contains the
budgeted radius-3 fill, first settled line at t=5.332 s is the fill
evidence). `t_atlas=0.237 s` is in line with this session's other
runs (0.295/0.470 s) — no IO-luck outlier this time.

### 3.2 Idle floor control 60 s (RD=3 pinned, no walk) — labelled-competitor diagnostic

Command:

```
TMPDIR=/home/ltsber/.cache/mc189-tmp DISPLAY=:0 python3 tools/fps_harness.py \
  --mode idle --timeout 60 --jobs 1 --stream-budget \
  --label perf2w4rd3idle \
  --out-dir /tmp/opencode/perf2w4/rd3idle --json /tmp/opencode/perf2w4/rd3idle.json
python3 tools/stream_classify.py --profile release \
  --load1 3.01 --load1-before 2.43 <rd3idle.err>
```

Harness: exit 0, child pid 123877, own winid `0x5a00003` by
elimination, competitor 50795 alive after. Labels:
`['COMPETITOR-PRESENT', 'CONTENDED-load-before>=2',
'CONTENDED-load-during>=3']`, `certifying_eligible=False` reasons
`['competitor cascade present', 'load1_before=2.43>=2.0',
'max_load1_during=3.01>=3.0']` (both load breaches marginal:
+0.43/+0.01). Stderr line 5: `settings loaded from
/home/ltsber/.config/cascade/settings.json` ✓. FPS excl. w1:
median **38.3**, mean 38.13, min–max 36.5–39.2, n=17. Spawn settle
(only line, verbatim):
`cascade-stream-settled: at_frame=142 loaded=49 prepared=49 vertices_desired=369012 jobs_total=142 stream_ms_total=2400.6`
— **exact radius-3 oracle spawn row** (pin verification route (b),
§1.2). Every window reads `49/49/369012` (w1 transient 512872
excluded per runbook).

Classifier output **verbatim** (exit 2):

```
stream_classify: profile=release source=/tmp/opencode/perf2w4/rd3idle/20261215T074549_perf2w4rd3idle.err
stream_classify: profile=release source=/tmp/opencode/perf2w4/rd3idle/20261215T074549_perf2w4rd3idle.err
load: load1=3.01, load1-before=2.43
load: INCONCLUSIVE-contended - load1=3.01 >= 3 (spec section 5: <3.0 at every sample during); load1-before=2.43 >= 2 (spec section 5: <2.0 before)
windows: total=18 excluded_w1=1 streaming_post_w1=1 idle_post_w1=16 malformed_stream_lines=0

 win class         frames    max_ms hitches>50ms   jobs  stream_ms  notes
   1 excluded-w1      120     161.5            7    119     2039.1  excluded-w1
   2 streaming        120      45.8            0     23      361.6  
   3 idle             120      66.4            1      0        0.3  
   4 idle             120      56.5            1      0        0.2  
   5 idle             120      51.1            1      0        0.2  
   6 idle             120      57.6            2      0        0.2  
   7 idle             120      44.3            0      0        0.2  
   8 idle             120      47.6            0      0        0.2  
   9 idle             120      47.1            0      0        0.2  
  10 idle             120      54.6            1      0        0.2  
  11 idle             120      49.0            0      0        0.2  
  12 idle             120      65.6            2      0        0.3  
  13 idle             120      46.7            0      0        0.2  
  14 idle             120      43.8            0      0        0.3  
  15 idle             120      63.3            1      0        0.2  
  16 idle             120      54.4            1      0        0.2  
  17 idle             120      59.7            2      0        0.2  
  18 idle             120      55.3            1      0        0.2  

streaming (w2+, jobs>0): count=1, worst=45.8 ms, hitches>50ms=0
idle (w2+, jobs=0): count=16, worst=66.4 ms, hitches>50ms=13

G1: PASS - streaming worst 45.8 ms <= 75 ms cap (1 streaming windows w2+)
G2: PASS - streaming hitches>50ms total=0 <= 2/run
G3: PASS - idle count=16, worst=66.4 ms, hitches>50ms=13 (excluded from G1/G2)
D1: NOT-APPLICABLE - debug clause; profile=release
G4/G5/G6/D2: NOT-EVALUATED - settle/cross-run oracles, outside the G1-G3/D1 stream-window clauses encoded here
VERDICT: INCONCLUSIVE-contended
```

Hand-check on w3: classifier (`66.4 / 1 / 0 / 0.3`) == raw
`cascade-stream: frames=120 max_ms=66.4 hitches>50ms=1 jobs=0 stream_ms=0.3 pending_gen=0 pending_prep=0 pending_reprep=0 loaded=49 prepared=49` ✓.

**Idle-window report:** settled zero-work population w3–w18
(**16 idle windows, all `jobs=0`, `stream_ms≈0.2`**): worst
**66.4 ms** (w3), 13 hitches, **0/16 >90 ms** → raw G3 PASS, **no
HOST-ANOMALY**. This is **not a clean floor measurement**:
load-before 2.43 ≥2, load-during 3.01 ≥3, competitor rendering
throughout (own FPS median 38.3 vs clean ~60 ceiling at r=3). The
single streaming window (w2, the fill tail: 45.8 ms, 0 hitches)
passes G1/G2 raw — unlike the radius-6 control (§2), where the
169-chunk fill tail breached both; at r=3 the fill completes inside
w1+w2. Startup residual (this run): t_atlas 0.470 s, t_first
4.833 s, w1 avg 35.96 → **0.048 s**.

**§5 gate verdict: INCONCLUSIVE-contended** (competitor + marginal
load-before/during), despite raw G1/G2/G3 PASS inside the classifier.

## 4. Debug walk — NOT RUN (condition never allowed); animal note

**Debug:** the certifying-debug branch requires competitor-free
(never occurred — §1.4) and load <3 during; the RD=3 walk measured
load-during max 3.05 with 50795 present (§3.1). The debug walk was
therefore **not executed**; no D1/D2 verdicts and no PASS/FAIL are
claimed. Debug binary sha/mtime recorded in §1.1 for a future run.
G5 (legacy straight-cross) was likewise not in this auditor's run
list and is **not evaluated**. Release-attempt accounting for
PERF2: **exactly 1** RD=3 diagnostic walk (90 s), 1 RD=3 idle
control (60 s), 1 radius-6 default idle diagnostic (60 s) — no
retry, because the blocking condition (50795 present at all 25
polls and around all three runs) is persistent, not transient.

**Animals (cited, not repeated — per task allowance):** PERF1-W4
already measured the 0-vs-5-animal delta contended
(wave-04-perf1.md §4): matched-window median FPS excl. w1 walk
27.25 → 27.25 (**Δ 0.0 FPS, 0.0%**), idle 30.6 → 30.9 (**Δ +0.3 FPS,
+1.0%**); no >5% regression visible, but no clean cost proven
(animal runs at lower host load, competitor throughout, pig0 left
the 64-block draw cull ~tick 300–390 and fell); hitch attribution
to animal tick **INCONCLUSIVE** (no µs/entity probe exists in-tree;
draw verts ≤936/frame by construction; chunk streaming unperturbed
— settled centres/jobs/vertices byte-identical ±animals). PERF2
adds no new animal run: the PERF1 animal runs were at default
settings (radius-6), so their delta statement stands as the
Wave-4 animal-perf evidence, and a clean 0-vs-5 pair (ideally
RD-pinned, competitor-free, with an animal tick/mesh µs probe)
remains outstanding for Wave 5. Nothing in PERF2's three runs
touches animals (`CASCADE_SPAWN_ANIMALS` unset throughout).

## 5. Certification logic

| Run | rd / r | load1 before (<2?) | load1 during max (<3?) | Competitor cascade? | Classifier verdict (verbatim) | §5 gate verdict |
|---|---|---|---|---|---|---|
| radius-6 idle control 60 s (diagnostic, default settings) | 12 / 6 | 0.58 ✓ | 2.17 ✓ | **YES — 50795** | `VERDICT: FAIL` (exit 1; raw G1/G2 FAIL, G3 PASS) | **INCONCLUSIVE-contended — not certified** (competitor) |
| RD=3 idle control 60 s (diagnostic) | 3 / 3 | 2.43 ✗ | 3.01 ✗ | **YES — 50795** | `VERDICT: INCONCLUSIVE-contended` (exit 2; raw G1/G2/G3 PASS) | **INCONCLUSIVE-contended — not certified** |
| RD=3 walk 90 s (diagnostic, attempt 1 of 1) | 3 / 3 | 2.53 ✗ | 3.05 ✗ | **YES — 50795** | `VERDICT: INCONCLUSIVE-contended` (exit 2; raw G1/G2 FAIL, G3 PASS) | **INCONCLUSIVE-contended — not certified** |
| debug walk 180 s | — | — | — | — | not run (condition never met, §4) | — |
| certifying release walk (RD-pinned) | 3 / 3 | — | — | — | **not attempted — no competitor-free + load<2 window in 482 s poll** | — |

Settled-oracle accounting (hand-checked, §2/§3.1.1): at r=3 all
five oracle rows reproduced **exactly** (centres, `at_frame`,
`vertices_desired`, `jobs_total`); at r=6 (default) the idle/spawn
settle `169/1137728` (at_frame 502, jobs_total 502) reproduced
exactly vs PERF1. G6 at r=3: 6278.2 ms vs band 5076–5255 ms,
explained by contention (§3.1.1), not certifying.

## 6. Re-baseline recommendation (for the integrator — Wave 5 docs)

Root cause, now pinned down by measurement on both sides: the
SETTINGS-WIRE default (`render_distance=12`,
`screens_ui.rs:1272`) flows through
`effective_stream_radius = clamp(rd,2,32).min(6)` (`play.rs:519-520`)
to r=6, so every default-settings run settles at 169 chunks —
breaking comparability with the Wave-2/3 radius-3 oracle (49
chunks) that T2/PERF1-W3/classifier-G4 history used. Nothing about
streaming regressed: same tree, RD=3 pinned → oracle exact (§3.1.1);
RD default → radius-6 settle exact vs PERF1 (§2). Recommend the
integrator adopt **both** (a) radius-parameterized G4 (below) and
(b) the pin-RD3-for-certification rule. Exact proposed wording for
runbook §8.2 (replacing the G4 bullet at lines 531–533; the
wave-05 spec §5 should carry the same text):

> **G4 settle oracle — parameterized by effective stream radius.**
> The effective streaming radius is
> `r = min(clamp(render_distance, 2, 32), 6)`
> (`effective_stream_radius`, `play.rs:519-520`; `MAX_STREAM_RADIUS=6`,
> `play.rs:55`). Every perf run MUST record `render_distance`, `r`,
> and the settings-file state (absent = default rd 12, or pinned
> value + path + sha256) next to its load labels. The settle oracle
> applies **per-radius only**:
> - **r=3 table (historical Wave-2/3 oracle; applies only when the
>   run pins render_distance=3):** spawn/idle settle
>   `loaded=49, at_frame=142, vertices_desired=369012, jobs_total=142`;
>   walk centres `(1,0)=56/205/326624/168`,
>   `(2,0)=63/445/303104/194`, `(3,3)=88/742/276472/277`,
>   `(6,3)=109/967/282072/345`
>   (loaded/at_frame/vertices_desired/jobs_total). Reproduced
>   exactly on the Wave-4 tree (PERF2-W4 RD=3 walk, contended).
> - **r=6 default (render_distance ≥6, incl. the rd-12 default):**
>   idle/spawn settle `loaded=169, vertices_desired=1137728`
>   (measured contended, jobs=1: `at_frame=502, jobs_total=502` —
>   PERF1-W4 idle and PERF2-W4 radius-6 idle, identical). Walk-centre
>   r=6 settles are **not** a fixed table: teleports at frames
>   180/420/660/900 routinely occur before queues-empty at jobs=1,
>   so centres merge (PERF1-W4 measured 182/231/270). Compare an
>   r=6 walk settle only centre-by-centre against a settled line
>   emitted for that centre in the same run, and never against the
>   r=3 table.
> - **Pin rule for certification:** a certifying run MUST pin
>   `render_distance=3` (`~/.config/cascade/settings.json`, all
>   other fields at `GameSettings::default` — a minimal
>   `{"render_distance":3}` file is **not** equivalent: missing
>   fields zero before `clamp()`, e.g. `max_framerate` → 10) and
>   MUST verify the pin two ways: the `settings loaded from …`
>   stderr line (`play.rs:471`) **and** an idle/spawn settle at
>   `loaded=49`. Restore/remove the pin file after the run;
>   record before/after sha256 or absence. Default-settings (r=6)
>   runs remain valuable diagnostics but are labelled by radius and
>   never judged against the r=3 table.
> - **G6 band is r=3:** the 5076–5255 ms `stream_ms_total` band was
>   measured at r=3; do not apply it to r=6 runs (contended r=6
>   idle measured 9288.7–9526.9 ms). An r=6 G6 band, if wanted,
>   must be measured competitor-free at r=6 and published
>   separately.
> - A settle mismatch against a table for a **different radius**
>   is a labelling error, not a streaming FAIL. Conversely, an
>   exact settle match at the run's own radius is oracle-correctness
>   evidence only — bound certification still requires a
>   competitor-free, load-clean certifying run (§5).

Suggested one-line addition to the wave-05 spec's perf section:
"PERF certification runs pin `render_distance=3` (full-defaults
settings file, §1.2 method of wave-04-perf2.md) and report `rd/r`
with every row; G4 is judged against the per-radius table in
runbook §8.2."

## 7. Bottom line

1. **Certification verdict: BLOCKED-BY-COMPETITOR — NOT-CERTIFIED.**
   Exact conditions: (a) polls 07:36:27–07:44:30 (25 polls, 482 s) —
   competitor 50795 (`0x05600003`) present at **every** poll (cargo
   never present), load1 range 0.68–4.84, load1<2 only at polls
   20–24 **with the competitor still present**, so no
   competitor-free + load1<2 window ever occurred; (b) all three
   runs then ran with 50795 present before/during/after
   (alive-after True ×3): radius-6 idle breaching only the
   competitor condition (loads 0.58/2.17 clean; classifier raw
   `VERDICT: FAIL` exit 1 recorded verbatim, gate
   INCONCLUSIVE-contended), RD=3 idle breaching competitor +
   load-before 2.43 + load-during 3.01 (classifier
   `INCONCLUSIVE-contended` exit 2, raw G1/G2/G3 PASS), RD=3 walk
   breaching competitor + load-before 2.53 + load-during 3.05
   (classifier `INCONCLUSIVE-contended` exit 2, raw G1 worst
   145.5 ms/G2 21). **The restated bound is NOT certified by PERF2
   in Wave 4, and no PASS is claimed from any competitor run.**
   Debug not run (certifying condition never met; §4). This
   verdict stands independently of PERF1's identical
   BLOCKED-BY-COMPETITOR outcome (different session, different
   poll window, RD-pinned this time).
2. **The radius/oracle question is resolved.** Pinning
   `render_distance=3` (full-defaults file, verified by the
   `settings loaded` line and `loaded=49` settle) reproduces the
   radius-3 oracle **exactly, all five centres** (G4 settle
   identity, §3.1.1), and default settings reproduce the radius-6
   settle `169/1137728` exactly vs PERF1 (§2). The discrepancy
   PERF1 flagged is labelling (rd 12 → r 6 by
   `min(clamp(rd,2,32),6)`), not drift. §6 gives the exact
   radius-parameterized G4 wording + pin-RD3-for-certification
   rule for the integrator to adopt in Wave 5 docs. Startup
   residuals (runbook §6.1): RD=3 walk **0.041 s** (t_atlas
   0.237 s), RD=3 idle 0.048 s, radius-6 idle 0.028 s — all without
   the IO outlier PERF1's first run had; §6.2 caveat noted.
3. **Animal perf:** cited from PERF1-W4 §4 (Δ 0.0 FPS walk /
   +0.3 FPS idle contended; attribution INCONCLUSIVE; no µs probe
   exists); PERF2 ran no animal pair (§4). Outstanding for a
   future clean window.
4. **To certify**, the integrator needs 50795 closed by its owner
   (this auditor may not touch it): poll to competitor-free +
   load1 <2.0, pin RD=3 per §1.2/§6 (verify `settings loaded` +
   `loaded=49`), then one 90 s release walk + classifier (PASS
   only on a certifying run with classifier PASS), RD=3 idle
   control, debug walk if load stays <3, restore the pin file,
   and a clean 0-vs-5-animal pair. Until such a run exists,
   Wave-4 gate item 3 (“restated bound certified under §5”) must
   be recorded for PERF2 as **BLOCKED-BY-COMPETITOR**.

Evidence: `/tmp/opencode/perf2w4/poll-load.txt` (+ `poll.py`),
`r6idle-classify.txt` + `r6idle.json` +
`r6idle/20261215T074439_perf2w4r6idle.*`,
`rd3idle-classify.txt` + `rd3idle.json` +
`rd3idle/20261215T074549_perf2w4rd3idle.*`,
`rd3walk-classify.txt` + `rd3walk.json` +
`rd3walk/20261215T074700_perf2w4rd3walk.*`,
`settings-rd3.json` (sha256 `083fe5a9…`), `classifier-selftest.txt`.
Settings state restored (absent → absent, §1.2/§7 check at
07:49:04 IST: `~/.config/cascade` absent, no
`./cascade-settings.json`, competitor 50795 alive and untouched).
No code was edited and nothing was committed by PERF2-W4; the only
in-tree write is this report.
