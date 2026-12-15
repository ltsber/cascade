# Wave 6 — PERF2 independent certification report (Perf Auditor 2)

- **Role:** Perf Auditor 2 of Wave 6, independent repeat certification
  measurement. Mission: attempt certification of the restated bound
  (`docs/waves/wave-02-fps-runbook.md` §8.2, restating wave-03-spec §5;
  bound + RD3-pin rule referenced by `docs/waves/wave-06-spec.md` §12
  PERF2 row), classified exclusively with the in-tree
  `tools/stream_classify.py`, with render distance pinned to 3 so the
  settled oracle is comparable to the Wave-2/3 radius-3 table
  (runbook §8.2 G4 radius-parameterized re-baseline,
  `docs/waves/wave-05-perf2.md` §0/§1.2). **This file is the only
  in-tree write by PERF2-W6. No code edits, no commit.** Scratch logs
  are outside the repo in `/tmp/opencode/perf2w6/` (`poll.py`,
  `poll-load.txt`, `classifier-selftest.txt`, `settings-rd3.json`, and
  `rd3walk/` harness `.err/.out/.load/_summary.json/_transcript.txt`
  plus `rd3walk.json`, `rd3walk-harness.txt`, `rd3walk-classify.txt`).
- **Certification verdict (up front, plainly):**

  > **BLOCKED-BY-COMPETITOR — NOT-CERTIFIED**
  > (gate label: **INCONCLUSIVE-contended**).
  > In a 483 s poll (12:49:13–12:57:16 IST, 25 polls, every ~20 s) a
  > competitor-free + load1<2 window **never occurred**: two foreign
  > Cascade processes, pids **50795** and **202963**, were present at
  > **every** poll (cargo never present), and load1<2 never held at
  > any poll either (range 3.47–13.28). No certifying run was
  > therefore made. Per the blocked branch, exactly **one** labelled
  > RD=3 diagnostic walk (90 s) was run, with both competitors
  > present before, during and after; it classifies
  > `VERDICT: INCONCLUSIVE-contended` (exit 2) verbatim, and the §5
  > gate verdict is likewise INCONCLUSIVE-contended. **CERTIFIED/
  > PASS is claimed nowhere for the bound. No idle-control, animal
  > pair, or debug walk was run (§3).**
  >
  > What this session *does* establish, cleanly: **the RD=3 pin works
  > and the radius-3 oracle is reproduced exactly on the current
  > (Wave-6) tree** — the diagnostic walk settles all five oracle
  > centres with exact `at_frame`/`vertices_desired`/`jobs_total`
  > (`142/49/369012/142 … 967/109/282072/345`, §2.1), independently
  > repeating PERF1-W6 §2.1 and PERF2-W5 §2.1.

## 0. Bound being certified (runbook §8.2 / wave-03-spec §5 restated)

Window = one `cascade-stream:` line (120 frames); **w1 excluded**;
post-teleport = w2+; *streaming* = `jobs>0`, *idle* = `jobs=0`.
Certifying run: **load1 <2.0 before, <3.0 at every sample during, no
competitor cascade/cargo**; otherwise **INCONCLUSIVE-contended
(never PASS/FAIL)** (`wave-06-spec.md` §12 PERF2: bare/debug + legacy
G5 attempt under the same precondition/labelling).

- **Release, budgeted (default jobs=1):** G1 every post-teleport
  streaming window `max_ms ≤ 75`. G2 streaming-window `hitches>50ms
  ≤ 2` per run. G3 idle windows excluded from G1/G2 but reported;
  idle worst `>90 ms` at load `<3` = HOST-ANOMALY (not a streaming
  FAIL). G4 settle oracle. G5 legacy validation. G6
  `stream_ms_total` to final settle within ±5% of the Wave-2 band
  (5076–5255 ms, r=3 only) or explained.
- **Debug, budgeted:** D1 every streaming window `max_ms ≤ 250`; no
  frame `≥500 ms` in any post-teleport window incl. idle. D2 settle
  oracle identical to release (at the run's own radius). (Debug
  `hitches>50` unbounded.)

The classifier encodes G1–G3/D1 plus the load rule (`--load1` = max
during, `--load1-before`); G4/G5/G6/D2 are hand-checked here. It
cannot see competitors, so the §5 competitor condition is applied
separately for the gate verdict. Classifier self-test before any
run: **20/20 passed** (`SELF-TEST SUMMARY: 20/20 passed`,
`SELF-TEST: PASS`, exit 0; `/tmp/opencode/perf2w6/classifier-selftest.txt`).

**G4 radius-parameterization — verified landed in current runbook**
(grep + read this session, `wave-02-fps-runbook.md:542-580`): G4 is
parameterized by effective stream radius
`r = min(clamp(render_distance, 2, 32), 6)` (runbook cites
`effective_stream_radius`, `play.rs:526-528`; current tree
`play.rs:529-531` — line drift only, same function; default
`render_distance=12`, `screens_ui.rs:1272` → r=6); every perf run
records `render_distance`, `r`, settings-file state next to its load
labels; the oracle applies **per-radius only** (mismatch against a
different radius's table = labelling error/INCONCLUSIVE, exact match
at own radius = oracle evidence only, not certification); r=3 table
(spawn `49/142/369012/142`, walk `(1,0)=56/205/326624/168`,
`(2,0)=63/445/303104/194`, `(3,3)=88/742/276472/277`,
`(6,3)=109/967/282072/345`); r=6 default table (idle/spawn
`169/502/1137728/502`, walk centres not a fixed table); **pin rule:
a certifying run MUST pin `render_distance=3` as a full-defaults
file and MUST verify two ways — `settings loaded from …` stderr line
(current `play.rs:481`) and a spawn settle at `loaded=49`**; restore
the pin file after the run. This session follows that rule exactly
(§1.2). Runbook G6 band applies at r=3 only.

## 1. Preconditions

### 1.1 Host, tree, binaries — release fresh, debug stale, no rebuild

Host `asus`, repo `/home/ltsber/minecraft-1.8.9-rust`,
HEAD `1bdca8048e30cc92c2a9b38e1c8968754be4374c`. Staleness check
(binary mtimes vs every `crates/**/*.rs` mtime, per brief: cargo
only if binary stale; `TMPDIR=/home/ltsber/.cache/mc189-tmp` set on
the harness run, `--offline` and `CARGO_BUILD_JOBS<=2` were
therefore **not exercised — cargo was never invoked**):

| Path | Size (B) | mtime (+05:30) | sha256 |
|---|---|---|---|
| `target/release/cascade` | 7,618,504 | 2026-12-15 11:18:16 | `cbdd52b4baddcc4442a52020f367c1e63a438fff92dd2ef0b3bdafc5f1627ff4` |
| `target/debug/cascade` (not run; §3) | 102,770,256 | 2026-12-15 11:07:22 | `87c8428f13303604b2d96672879524ad81e7e820bf2aed1d7e62672b58705a49` |
| `crates/mc189-game/src/play.rs` | 223,147 | 2026-12-15 11:16:14 | `cda833ecda3267362919fe97d43e70656db9501c819711f4e98967eb39908bfd` |
| `crates/mc189-render/src/glow_renderer.rs` | 50,531 | 2026-12-15 06:49:22 | `3d00c972d9a05ee03cf3d4231af67ac50cae1d6d6f759a2bdb6c06da5bfa08f6` |

**Release: fresh** — 0 `.rs` files under `crates/` newer than the
binary; release mtime (11:18:16) > `play.rs` (11:16:14) >
`glow_renderer.rs`; harness JSON agrees
(`binary_older_than_play_rs: false`, binary sha identical in the run
JSON). **Debug: stale** — exactly 1 `.rs` newer than the debug
binary (`play.rs` 11:16:14 > debug 11:07:22), exactly as PERF1-W6
§1.1 recorded. No rebuild was performed in the blocked branch (§3):
the release certifying runs were never unlocked (no clean window),
and a debug run is gated on certifying conditions plus load<3
during — neither held. Recorded for a future attempt: rebuild debug
first (`cargo build -p mc189-game --offline`,
`CARGO_BUILD_JOBS<=2`, `TMPDIR=/home/ltsber/.cache/mc189-tmp`), then
re-poll for a clean window. Hashes re-checked at 12:59:27 IST after
the run: unchanged (same table). Real atlas in the run
(`atlas built from local-assets/vanilla-1.8.9`), cwd = repo root,
default seed (bare invocation), jobs=1 explicit,
`CASCADE_NATURAL_SPAWN` and the animal envs unset in the walk (the
harness `env_set` is exactly
`CASCADE_FPS_LOG/CASCADE_STREAM_BUDGET/CASCADE_STREAM_JOBS=1/CASCADE_STREAM_WALK/DISPLAY`).

Pre-existing tree state (not PERF2-W6's): Wave-6 in-flight
modifications (`play.rs`, render `atlas.rs`/`lib.rs`/`model*.rs`,
sim `animal_*.rs`/`animals.rs`/`entities.rs`/`lib.rs`, tests,
`KNOWN_DIFFERENCES.md`, `TODO.md`, `docs/PROGRESS.md`) and untracked
Wave-6 files (`model_mooshroom.rs`, `animal_spawn.rs`,
`wave-06-{animals,log,perf1,r1,r2,r3,r4,t1,t2}.md`,
`tools/compare_animals.py`, `tools/pose_shot.py`). PERF2-W6 issued
no write to any of those; the only PERF2-W6 in-tree write is this
report (plus the preserved-then-restored settings home file, §1.2,
outside the repo).

### 1.2 RD=3 pin — method, verification, restore (byte-identical absent state)

Method = runbook §8.2 pin rule (G4), re-verified against current
code: default `render_distance = 12` (`screens_ui.rs:1272`); startup
reads `$HOME/.config/cascade/settings.json` then
`./cascade-settings.json`, printing `cascade play: settings loaded
from <path>` (`play.rs:481`); `settings_from_file` overwrites every
field from the file (missing keys zero before `clamp()` — a minimal
`{"render_distance":3}` file is therefore **not** equivalent);
streaming radius `effective_stream_radius(rd) =
rd.clamp(2,32).min(6)` (`play.rs:529-531`).

**Pin file:** full-defaults file copied from the PERF1-W6/PERF2-W5
scratch file to `/tmp/opencode/perf2w6/settings-rd3.json`, sha256
`083fe5a9927faf868cc588f15a49b8e650318aa40c0ca3a3dd3a96151da9e23a`
(941 B, `"render_distance": 3`, all other fields at
`GameSettings::default`) — the same `083fe5a9` file as
wave-05-perf2.

**Preserve/restore:** at session start `~/.config/cascade/` did not
exist and no `./cascade-settings.json` existed (checked 12:48 IST).
The pin was installed only for the one diagnostic walk
(`mkdir -p ~/.config/cascade`, copy at 12:57:28 IST; sha256
`083fe5a9…` re-verified on the installed file before the walk and
again after it at 12:59:07), and **removed immediately after
classification** (file deleted, directory removed at 12:59:27 IST —
the exact absent state restored, verified: `~/.config/cascade`
absent, `./cascade-settings.json` absent). No save occurred during
the run (sha unchanged while installed).

**Verification that rd 3 actually loaded** (two routes, per pin
rule): (a) line 5 of the walk `.err` is
`cascade play: settings loaded from /home/ltsber/.config/cascade/settings.json`
(count 1); (b) settled state itself: `loaded=49 …
vertices_desired=369012` spawn settle (§2.1), vs radius-6
`169/1137728`.

### 1.3 Competitors — present throughout (never touched)

Two pre-existing Cascade processes were present at every poll and
before/during/after the diagnostic walk:

- pid **50795**, winid `0x05600003`, `./target/release/cascade`
  (the Wave-4 blocker window);
- pid **202963**, winid `0x05a00003`, `./target/release/cascade`
  (new since Wave 4).

Neither was **ever activated, raised, clicked, or signalled** — the
only `wmctrl`/`xdotool` commands in the harness JSON are against
the own winid `0x5e00003`; polls only *listed* foreign windows via
`wmctrl -l -p`. Harness after-check: `{50795: True, 202963: True}`.

**Activation-resolution disclosure:** the harness run returned
`pid_candidates=[]` and resolved the own window (`0x5e00003`; child
pid 660073) by elimination-single-new-winid against the pre-launch
snapshot `pre_winids=["0x5600003","0x5a00003"]`. I.e. pid-match was
tried first and produced no candidate at resolve time; the
single-new-winid elimination is the harness's designed runbook-§4.2
fallback, and every activation command was issued only against
`0x5e00003`. I do **not** claim literal pid-match resolution. No
PASS rests on this — certification is BLOCKED regardless, because
competitors were present throughout.

### 1.4 Poll for a competitor-free + load1<2 window — never occurred (25 polls, 483 s)

Polled every ~20 s for ~8 min from 12:49:13, recording
`/proc/loadavg`, io pressure, `pgrep -a -x cascade/cargo`, and
`wmctrl -l -p` Cascade lines (`/tmp/opencode/perf2w6/poll-load.txt`,
script `/tmp/opencode/perf2w6/poll.py`; competitor-free defined as
no foreign cascade pid/window and no cargo — we had launched none
yet). Result abbreviated from the full lines (50795 + 202963 and
2 cascade windows present at every poll; cargo never present):

```
12:49:13 poll-00 elapsed=0s   load1=4.25 cascade=50795,202963 cargo=none cascade_windows=2
12:49:33 poll-01 elapsed=20s  load1=4.25 cascade=50795,202963 cargo=none cascade_windows=2
12:49:53 poll-02 elapsed=40s  load1=4.53 cascade=50795,202963 cargo=none cascade_windows=2
12:50:13 poll-03 elapsed=60s  load1=4.56 cascade=50795,202963 cargo=none cascade_windows=2
12:50:34 poll-04 elapsed=80s  load1=4.44 cascade=50795,202963 cargo=none cascade_windows=2
12:50:54 poll-05 elapsed=100s load1=3.86 cascade=50795,202963 cargo=none cascade_windows=2
12:51:14 poll-06 elapsed=121s load1=3.47 cascade=50795,202963 cargo=none cascade_windows=2
12:51:34 poll-07 elapsed=141s load1=3.91 cascade=50795,202963 cargo=none cascade_windows=2
12:51:54 poll-08 elapsed=161s load1=4.79 cascade=50795,202963 cargo=none cascade_windows=2
12:52:14 poll-09 elapsed=181s load1=6.00 cascade=50795,202963 cargo=none cascade_windows=2
12:52:35 poll-10 elapsed=201s load1=6.98 cascade=50795,202963 cargo=none cascade_windows=2
12:52:55 poll-11 elapsed=221s load1=7.10 cascade=50795,202963 cargo=none cascade_windows=2
12:53:15 poll-12 elapsed=242s load1=7.87 cascade=50795,202963 cargo=none cascade_windows=2
12:53:35 poll-13 elapsed=262s load1=8.52 cascade=50795,202963 cargo=none cascade_windows=2
12:53:55 poll-14 elapsed=282s load1=8.24 cascade=50795,202963 cargo=none cascade_windows=2
12:54:15 poll-15 elapsed=302s load1=8.66 cascade=50795,202963 cargo=none cascade_windows=2
12:54:35 poll-16 elapsed=322s load1=8.54 cascade=50795,202963 cargo=none cascade_windows=2
12:54:56 poll-17 elapsed=342s load1=10.61 cascade=50795,202963 cargo=none cascade_windows=2
12:55:16 poll-18 elapsed=362s load1=12.11 cascade=50795,202963 cargo=none cascade_windows=2
12:55:36 poll-19 elapsed=383s load1=13.28 cascade=50795,202963 cargo=none cascade_windows=2
12:55:56 poll-20 elapsed=403s load1=12.61 cascade=50795,202963 cargo=none cascade_windows=2
12:56:16 poll-21 elapsed=423s load1=12.57 cascade=50795,202963 cargo=none cascade_windows=2
12:56:36 poll-22 elapsed=443s load1=9.62 cascade=50795,202963 cargo=none cascade_windows=2
12:56:56 poll-23 elapsed=463s load1=6.89 cascade=50795,202963 cargo=none cascade_windows=2
12:57:16 poll-24 elapsed=483s load1=4.93 cascade=50795,202963 cargo=none cascade_windows=2
POLL-END elapsed=483s no competitor-free+load1<2 window
```

**Poll recorded: 25 polls over 483 s.** Load1<2 held at **no** poll
(range 3.47–13.28; io `some avg10` 15–19 through poll-21, then
2.81 / 0.38 / 0.21 at polls 22–24 in the full lines — some other
load went IO-quiet late in the poll, but both competitors'
processes/windows persisted and load1 was still 4.93 at poll-24),
so the joint competitor-free + load1<2 condition **never occurred**
— both halves of it failed. The blocked branch therefore applies
(§2): no certifying attempt was made or claimed, and exactly ONE
labelled-competitor RD=3 diagnostic walk was run.

## 2. RD=3 pinned diagnostic walk 90 s — the one labelled diagnostic

Pin installed and verified per §1.2 immediately before (sha256
`083fe5a9…`, `render_distance: 3`, all other fields at default;
competitors 50795 + 202963 and load1 3.99 re-checked at 12:57:28).

Command (runbook §8.2 scripted walk via in-tree harness, own winid
only per §1.3; `BUDGET+WALK+FPS_LOG`, jobs=1, animal envs unset):

```
TMPDIR=/home/ltsber/.cache/mc189-tmp DISPLAY=:0 python3 tools/fps_harness.py \
  --mode walk --timeout 90 --jobs 1 --stream-budget \
  --label perf2w6rd3walk \
  --out-dir /tmp/opencode/perf2w6/rd3walk --json /tmp/opencode/perf2w6/rd3walk.json
python3 tools/stream_classify.py --profile release \
  --load1 11.92 --load1-before 3.99 \
  /tmp/opencode/perf2w6/rd3walk/20261215T125730_perf2w6rd3walk.err
```

Harness: exit 0, child pid 660073, own winid `0x5e00003` by
elimination-single-new-winid, 17 `cascade-fps` windows. Labels:
`['COMPETITOR-PRESENT', 'CONTENDED-load-before>=2',
'CONTENDED-load-during>=3']`, `certifying_eligible=False` reasons
`['competitor cascade present', 'load1_before=3.99>=2.0',
'max_load1_during=11.92>=3.0']`; `preexisting_pids=[50795, 202963]`,
after-check `{50795: True, 202963: True}`. Loads: before **3.99**
(≥2 ✗), during max **11.92** over 19 samples every 5 s (≥3 ✗; load
built steadily 3.99→11.92 as three instances rendered concurrently),
after **11.92**. Stderr line 5: `settings loaded from …` ✓. FPS
excl. w1 (informational, competitor-present): median 24.3, mean
24.2, min–max 22.0–26.8, n=16; avg_ms median 41.14. Startup: see §4
(residual from this run, run 1 of 1: 0.049 s).
`cascade-animals:` lines in `.err`: 0.

Classifier output **verbatim** (exit 2):

```
stream_classify: profile=release source=/tmp/opencode/perf2w6/rd3walk/20261215T125730_perf2w6rd3walk.err
load: load1=11.92, load1-before=3.99
load: INCONCLUSIVE-contended - load1=11.92 >= 3 (spec section 5: <3.0 at every sample during); load1-before=3.99 >= 2 (spec section 5: <2.0 before)
windows: total=17 excluded_w1=1 streaming_post_w1=6 idle_post_w1=10 malformed_stream_lines=0

 win class         frames    max_ms hitches>50ms   jobs  stream_ms  notes
   1 excluded-w1      120    1304.9           41    119     2273.2  excluded-w1
   2 streaming        120      85.6           20     49      985.4  G1>75
   3 idle             120      84.7            9      0        0.2  
   4 streaming        120     123.2           22     26      602.3  G1>75
   5 idle             120      83.0           14      0        0.2  
   6 streaming        120      88.3           34     60     1146.6  G1>75
   7 streaming        120      72.3           20     23      356.9  
   8 streaming        120      86.5           32     60     1130.9  G1>75
   9 streaming        120      67.4           18      8      180.4  
  10 idle             120      71.8           13      0        0.2  
  11 idle             120      74.1           15      0        0.2  
  12 idle             120      78.2           16      0        0.2  
  13 idle             120      76.1           23      0        0.3  
  14 idle             120      84.2           19      0        0.3  
  15 idle             120      67.6           15      0        0.2  
  16 idle             120      73.9           14      0        1.5  
  17 idle             120      74.5           22      0        0.3  

streaming (w2+, jobs>0): count=6, worst=123.2 ms, hitches>50ms=146
idle (w2+, jobs=0): count=10, worst=84.7 ms, hitches>50ms=160

G1: FAIL - streaming worst 123.2 ms > 75 ms cap; windows over cap: w2,w4,w6,w8
G2: FAIL - streaming hitches>50ms total=146 > 2/run budget (in w2,w4,w6,w7,w8,w9)
G3: PASS - idle count=10, worst=84.7 ms, hitches>50ms=160 (excluded from G1/G2)
D1: NOT-APPLICABLE - debug clause; profile=release
G4/G5/G6/D2: NOT-EVALUATED - settle/cross-run oracles, outside the G1-G3/D1 stream-window clauses encoded here
VERDICT: INCONCLUSIVE-contended
```

Hand-checks: classifier w4 (`123.2 / 22 / 26 / 602.3`) == raw
line 16 `cascade-stream: frames=120 max_ms=123.2 hitches>50ms=22
jobs=26 stream_ms=602.3 pending_gen=0 pending_prep=0
pending_reprep=0 loaded=63 prepared=63` ✓; w2
(`85.6 / 20 / 49 / 985.4`) == raw w2 line 11 ✓ (`loaded=56`); w3
idle (`84.7 / 9 / 0 / 0.2`) == raw w3 line 13 ✓.

**§5 gate verdict: INCONCLUSIVE-contended (two competitors present
+ load-before 3.99 ≥2 + load-during 11.92 ≥3), not certifying FAIL
and not PASS.** The raw breaches (G1 worst 123.2 ms in w4, over-cap
w2/w4/w6/w8; G2 total 146) are a labelled-competitor diagnostic
only, under triple rendering (own FPS median 24.3 vs the ~60 clean
ceiling). Idle population w3,w5,w10–w17 (10 windows, all `jobs=0`):
worst 84.7 ms, 0/10 >90 ms → raw G3 PASS, no HOST-ANOMALY (and none
claimable at load 11.92 in any case, per the §5 load<3 condition).

### 2.1 Settled vs radius-3 oracle — EXACT match, all five centres

Actual settled lines in this walk (verbatim, all 5):

```
cascade-stream-settled: at_frame=142 loaded=49 prepared=49 vertices_desired=369012 jobs_total=142 stream_ms_total=2729.5
cascade-stream-settled: at_frame=205 loaded=56 prepared=56 vertices_desired=326624 jobs_total=168 stream_ms_total=3258.6
cascade-stream-settled: at_frame=445 loaded=63 prepared=63 vertices_desired=303104 jobs_total=194 stream_ms_total=3861.1
cascade-stream-settled: at_frame=742 loaded=88 prepared=88 vertices_desired=276472 jobs_total=277 stream_ms_total=5364.6
cascade-stream-settled: at_frame=967 loaded=109 prepared=109 vertices_desired=282072 jobs_total=345 stream_ms_total=6675.8
```

| Centre (teleport order) | Oracle (loaded/at_frame/vertices_desired/jobs_total) | This run (RD=3 walk) | Match |
|---|---|---|---|
| spawn (0,0) | 49 / 142 / 369012 / 142 | 49 / 142 / 369012 / 142 | ✓ exact |
| (1,0) | 56 / 205 / 326624 / 168 | 56 / 205 / 326624 / 168 | ✓ exact |
| (2,0) | 63 / 445 / 303104 / 194 | 63 / 445 / 303104 / 194 | ✓ exact |
| (3,3) | 88 / 742 / 276472 / 277 | 88 / 742 / 276472 / 277 | ✓ exact |
| (6,3) final | 109 / 967 / 282072 / 345 | 109 / 967 / 282072 / 345 | ✓ exact |

**G4-settle-identity at r=3: reproduced exactly on the current
Wave-6 tree** (all five rows), independently repeating PERF1-W6
§2.1 and PERF2-W5 §2.1 — under a competitor-present, over-load-
threshold run, which makes the identity *more* informative, not
less: frame/job accounting is host-load-independent, and the
Wave-6 sim/render changes did not disturb r=3 settle accounting.
This is oracle correctness, **not** bound certification. G6: final
`stream_ms_total=6675.8 ms` vs the Wave-2 band 5076–5255 ms is
+27.0% above the band top (+31.5% above the bottom) — **explained**:
two competitors rendering throughout (own median FPS 24.3,
load-during max 11.92) inflates wall-clock stream time while
job/frame accounting stays exact (table above); the band is an r=3
figure and this run is not certifying in any case.

## 3. Certifying-branch items — NOT RUN (blocked branch)

Per brief, the blocked branch is exactly ONE diagnostic RD=3 walk
(§2). No certifying-condition window ever occurred (§1.4), so the
certifying-branch items were not attempted: no certifying release
walk, and no RD=3 idle control. No animal pair was run either (the
PERF1-W6 contended animal delta, FPS median Δ −0.6%, §4 of
`wave-06-perf1.md`, stands as the Wave-6 contended animal evidence;
PERF2-W6 adds no new animal measurement).

**Debug (180 s): NOT RUN.** Three gating failures, any one
sufficient: (a) the certifying condition requires
competitor-free — never occurred at any of 25 polls or around the
run; (b) the brief gates debug on load<3 during — the diagnostic
walk's load-before was **3.99 ≥2** and load-during max **11.92 ≥3**
(§2); (c) the debug binary is **stale** vs `play.rs` (§1.1) — a
debug run would first require a rebuild
(`cargo build -p mc189-game --offline`, `CARGO_BUILD_JOBS<=2`,
`TMPDIR=/home/ltsber/.cache/mc189-tmp`), which was not performed
because (a)/(b) already forbid a certifying debug attempt. No
D1/D2 verdicts and no PASS/FAIL are claimed. Debug binary
sha/mtime recorded in §1.1 for a future run. G5 (legacy
straight-cross) was likewise not in this auditor's executed run
list and is **not evaluated**. Release-attempt accounting for
PERF2-W6: **exactly 1** RD=3 diagnostic walk (90 s) — no retry,
because the blocking condition (two competitors at all 25 polls and
around the run, with load1<2 at no poll) is persistent, not
transient.

## 4. Startup residual — from run 1 (the diagnostic walk)

Run 1 of 1 = `perf2w6rd3walk` (§2): `t_atlas_s` 0.427,
`t_first_fps_s` 8.392, w1 `avg_ms` 65.97 → **residual =
8.392−0.427−120·65.97/1000 = 0.049 s** (harness-rounded; recomputed
0.0486 s). First settled line at t=9.413 s (`at_frame=142 loaded=49
… stream_ms_total=2729.5`) is the budgeted radius-3 fill evidence.
Runbook §6.2 caveat applies: w1 contains the budgeted radius-3
fill, so the residual no longer isolates a synchronous burst —
report t_atlas/t_first/w1 avg_ms + first settled line instead (as
here). No IO-luck outlier claim at this load level; the residual is
a contended-run number, not a cert-run startup claim.

## 5. Certification logic

| Run | rd / r | load1 before (<2?) | load1 during max (<3?) | Competitor cascade? | Classifier verdict (verbatim) | §5 gate verdict |
|---|---|---|---|---|---|---|
| RD=3 walk 90 s (diagnostic, attempt 1 of 1) | 3 / 3 | 3.99 ✗ | 11.92 ✗ | **YES — 50795, 202963** | `VERDICT: INCONCLUSIVE-contended` (exit 2; raw G1/G2 FAIL, G3 PASS) | **INCONCLUSIVE-contended — not certified** |
| RD=3 idle control 60 s (cert item) | 3 / 3 | — | — | — | not run as cert item (blocked branch, §3) | — |
| debug walk 180 s | — | — | — | — | not run (competitor present + walk loads 3.99/11.92 + debug binary stale, §3) | — |
| certifying release walk (RD-pinned) | 3 / 3 | — | — | — | **not attempted — no competitor-free + load<2 window in 483 s poll** | — |
| animal spot-check pair | 3 / 3 | — | — | — | not run in blocked branch (PERF1-W6 contended Δ −0.6% cited, §3) | **INCONCLUSIVE-contended — diagnostic only, by citation** |

Settled-oracle accounting (hand-checked, §2.1): at r=3 all five
oracle rows reproduced **exactly** on the walk (the only run).
G6 at r=3: 6675.8 ms vs band 5076–5255 ms, explained by contention
(§2.1), not certifying.

## 6. Bottom line

1. **Certification verdict: BLOCKED-BY-COMPETITOR — NOT-CERTIFIED**
   (gate label INCONCLUSIVE-contended). Exact conditions: (a)
   polls 12:49:13–12:57:16 (25 polls, 483 s) — competitors 50795
   (`0x05600003`) **and** 202963 (`0x05a00003`) present at **every**
   poll (cargo never present), load1 3.47–13.28 (never <2), so no
   competitor-free + load1<2 window ever occurred; (b) the single
   diagnostic walk then ran with both competitors present
   before/during/after (after-check True ×2), breaching competitor
   + load-before 3.99 + load-during 11.92. **The restated bound is
   NOT certified by PERF2 in Wave 6, and no PASS is claimed.**
   Debug, idle control and animal pair not run (§3). This stands
   independently of PERF1-W6's identical BLOCKED outcome — a fresh
   25-poll/483 s window, this time with load1<2 failing at every
   poll as well.
2. **The RD=3 oracle is reproduced exactly, independently.** Pin
   (full-defaults file `083fe5a9…`, verified by `settings loaded`
   line 5 and the `loaded=49` settle) → radius-3 oracle exact, all
   five centres (§2.1), matching PERF1-W6 §2.1 row for row on the
   same Wave-6 tree/release binary (fresh, §1.1). Startup residual
   from run 1 (§4): 0.049 s (t_atlas 0.427 s; §6.2 caveat noted).
3. **Animal perf:** not re-measured in this blocked branch (one
   diagnostic walk only); PERF1-W6's contended Δ −0.6% median FPS
   stands uncorroborated by PERF2-W6. A clean competitor-free
   0-vs-8-animal pair + µs probe remains outstanding.
4. **To certify**, the integrator needs 50795 **and** 202963 closed
   by their owners (this auditor may not touch them): poll to
   competitor-free + load1 <2.0, pin RD=3 per §1.2 (verify
   `settings loaded` + `loaded=49`), then one 90 s release walk +
   classifier (CERTIFIED only on a certifying-condition classifier
   PASS), RD=3 idle control, rebuild debug first (**stale**, §1.1;
   `cargo build -p mc189-game --offline`, jobs≤2, TMPDIR set) then
   debug walk 180 s if load stays <3, restore the pin file
   (absent→absent), and a clean 0-vs-8-animal pair. Until such a
   run exists, the Wave-6 gate item "restated bound certified
   under §5" must be recorded for PERF2 as
   **BLOCKED-BY-COMPETITOR / INCONCLUSIVE-contended**
   (attempted-or-labelled per spec §12/D-d — satisfied by this
   report; unattempted would fail the gate).

Evidence: `/tmp/opencode/perf2w6/poll-load.txt` (+ `poll.py`,
25 polls / 483 s), `classifier-selftest.txt` (20/20),
`settings-rd3.json` (sha256 `083fe5a9…`),
`rd3walk-classify.txt` + `rd3walk.json` + `rd3walk-harness.txt` +
`rd3walk/20261215T125730_perf2w6rd3walk.*` (run dir also carries
its harness transcript `.txt` and `.load`).
Settings state restored (absent → absent: `~/.config/cascade`
absent, no `./cascade-settings.json`, verified 12:59:27 IST;
competitors 50795 + 202963 alive and untouched; no cargo process).
Git status verified: PERF2-W6 made no in-tree write except this
report (`?? docs/waves/wave-06-perf2.md` only, on top of the
pre-existing Wave-6 tree state in §1.1); code/binary hashes were
unchanged across the session (release sha `cbdd52b4…` re-verified
at end). Nothing was committed, and no cargo/rebuild was invoked by
PERF2-W6 (release binary non-stale, §1.1; debug rebuild not
attempted in the blocked branch, §3); the only in-tree write is
this report.
