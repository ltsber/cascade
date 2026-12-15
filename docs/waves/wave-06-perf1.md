# Wave 6 — PERF1 independent certification report (Perf Auditor 1)

- **Role:** Perf Auditor 1 of Wave 6, independent certification
  measurement. Mission: attempt certification of the restated bound
  (`docs/waves/wave-02-fps-runbook.md` §8.2, restating wave-03-spec §5;
  bound + RD3-pin rule referenced by `docs/waves/wave-06-spec.md` §12
  PERF1 row), classified exclusively with the in-tree
  `tools/stream_classify.py`, with render distance pinned to 3 so the
  settled oracle is comparable to the Wave-2/3 radius-3 table
  (runbook §8.2 G4 radius-parameterized re-baseline,
  `docs/waves/wave-04-perf2.md` §6 / `wave-05-perf2.md` §0). **This
  file is the only in-tree write by PERF1-W6. No code edits, no
  commit.** Scratch logs are outside the repo in
  `/tmp/opencode/perf1w6/` (`poll.py`, `poll-load.txt`,
  `classifier-selftest.txt`, `settings-rd3.json`, and `rd3walk/`,
  `rd3idle/`, `rd3anim/` harness `.err/.out/.load/_summary.json/
  _transcript.txt` plus `rd3walk.json`, `rd3idle.json`, `rd3anim.json`,
  `rd3walk-harness.txt`, `rd3idle-harness.txt`, `rd3anim-harness.txt`,
  `rd3walk-classify.txt`).
- **Certification verdict (up front, plainly):**

  > **BLOCKED-BY-COMPETITOR — NOT-CERTIFIED**
  > (gate label: **INCONCLUSIVE-contended**).
  > In a 481 s poll (12:33:58–12:42:00 IST, 25 polls, every ~20 s) a
  > competitor-free + load1<2 window **never occurred**: two foreign
  > Cascade processes, pids **50795** and **202963**, were present at
  > **every** poll (cargo never present), even though load1<2 held at
  > every poll (range 0.09–1.25). No certifying run was therefore
  > made. Per the blocked branch, exactly **one** labelled RD=3
  > diagnostic walk (90 s) was run, with both competitors present
  > before, during and after; it classifies
  > `VERDICT: INCONCLUSIVE-contended` (exit 2) verbatim, and the §5
  > gate verdict is likewise INCONCLUSIVE-contended. A clearly
  > labelled diagnostic animal pair (§4) was also run. **CERTIFIED/
  > PASS is claimed nowhere for the bound. No debug walk was run
  > (§3).**
  >
  > What this session *does* establish, cleanly: **the RD=3 pin works
  > and the radius-3 oracle is reproduced exactly on the current
  > (Wave-6) tree** — the diagnostic walk settles all five oracle
  > centres with exact `at_frame`/`vertices_desired`/`jobs_total`
  > (`142/49/369012/142 … 967/109/282072/345`, §2.1), independently
  > repeating PERF2-W5 §2.1. Contended animal cost (§4): FPS median
  > Δ **−0.15 FPS (−0.6%)**, mean Δ −2.4% — no >5% regression visible
  > contended; clean cost unproven.

## 0. Bound being certified (runbook §8.2 / wave-03-spec §5 restated)

Window = one `cascade-stream:` line (120 frames); **w1 excluded**;
post-teleport = w2+; *streaming* = `jobs>0`, *idle* = `jobs=0`.
Certifying run: **load1 <2.0 before, <3.0 at every sample during, no
competitor cascade/cargo**; otherwise **INCONCLUSIVE-contended
(never PASS/FAIL)** (`wave-06-spec.md` §12 PERF1: "bound-cert rerun
**iff** competitor-free+load1<2 window (poll ≥8min; W5 pids
50795/202963 may differ — never touch) else INCONCLUSIVE-contended;
RD3 pin per runbook G4 (verify-only, landed); spawn-tick µs + pose
cost").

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
`SELF-TEST: PASS`, exit 0; `/tmp/opencode/perf1w6/classifier-selftest.txt`).

**G4 radius-parameterization — verified landed in current runbook**
(grep + read this session, `wave-02-fps-runbook.md:542-580`, contra
the stale wording PERF2-W5 saw at its start): G4 is parameterized by
effective stream radius `r = min(clamp(render_distance, 2, 32), 6)`
(runbook cites `effective_stream_radius`, `play.rs:526-528`; current
tree `play.rs:529-531` — line drift only, same function; default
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
only if binary stale; `TMPDIR=/home/ltsber/.cache/mc189-tmp`,
`--offline`, `CARGO_BUILD_JOBS<=2` were therefore **not exercised —
cargo was never invoked**):

| Path | Size (B) | mtime (+05:30) | sha256 |
|---|---|---|---|
| `target/release/cascade` | 7,618,504 | 2026-12-15 11:18:16 | `cbdd52b4baddcc4442a52020f367c1e63a438fff92dd2ef0b3bdafc5f1627ff4` |
| `target/debug/cascade` (not run; §3) | 102,770,256 | 2026-12-15 11:07:22 | `87c8428f13303604b2d96672879524ad81e7e820bf2aed1d7e62672b58705a49` |
| `crates/mc189-game/src/play.rs` | 223,147 | 2026-12-15 11:16:14 | `cda833ecda3267362919fe97d43e70656db9501c819711f4e98967eb39908bfd` |
| `crates/mc189-render/src/glow_renderer.rs` | 50,531 | 2026-12-15 06:49:22 | `3d00c972d9a05ee03cf3d4231af67ac50cae1d6d6f759a2bdb6c06da5bfa08f6` |

**Release: fresh** — 0 `.rs` files under `crates/` newer than the
binary; release mtime (11:18:16) > `play.rs` (11:16:14) >
`glow_renderer.rs`; harness JSON agrees
(`binary_older_than_play_rs: false`, binary sha identical in all
three run JSONs). **Debug: stale** — exactly 1 `.rs` newer than the
debug binary (`play.rs` 11:16:14 > debug 11:07:22). No rebuild was
performed in the blocked branch (§3): the release certifying runs
were never unlocked (no clean window), and a debug run is gated on
certifying conditions plus load<3 during — neither held. Recorded
for a future attempt: rebuild debug first (`CARGO_BUILD_JOBS<=2`,
`TMPDIR=/home/ltsber/.cache/mc189-tmp`, `--offline`), then re-poll
for a clean window. Hashes re-checked at 12:46:33 IST after all
runs: unchanged. Real atlas in all runs (`atlas built from
local-assets/vanilla-1.8.9`), cwd = repo root, default seed (bare
invocation), jobs=1 explicit, `CASCADE_NATURAL_SPAWN` unset in every
run (env-gated OFF by default, `play.rs:2365`).

Pre-existing tree state (not PERF1-W6's): Wave-6 in-flight
modifications (`play.rs`, render `atlas.rs`/`lib.rs`/`model*.rs`,
sim `animal_*.rs`/`animals.rs`/`entities.rs`/`lib.rs`, tests,
`KNOWN_DIFFERENCES.md`, `TODO.md`, `docs/PROGRESS.md`) and untracked
Wave-6 files (`model_mooshroom.rs`, `animal_spawn.rs`,
`wave-06-{animals,log,r1,r2,r3,r4,t1,t2}.md`, `tools/compare_animals.py`,
`tools/pose_shot.py`). PERF1-W6 issued no write to any of those; the
only PERF1-W6 in-tree write is this report (plus the
preserved-then-restored settings home file, §1.2, outside the repo).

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

**Pin file:** full-defaults file copied from the PERF2-W5 scratch
file to `/tmp/opencode/perf1w6/settings-rd3.json`, sha256
`083fe5a9927faf868cc588f15a49b8e650318aa40c0ca3a3dd3a96151da9e23a`
(941 B, `"render_distance": 3`, all other fields at
`GameSettings::default`).

**Preserve/restore:** at session start `~/.config/cascade/` did not
exist and no `./cascade-settings.json` existed (checked 12:33 IST).
The pin was installed only for the three diagnostic runs
(`mkdir -p ~/.config/cascade`, copy at 12:42:14 IST; sha256
`083fe5a9…` re-verified before the walk, after the walk at
12:43:54, and immediately before removal), and **removed after the
animal pair** (file deleted, directory removed at 12:46:27 IST — the
exact absent state restored, verified: `~/.config/cascade` absent,
`./cascade-settings.json` absent). No save occurred during any run
(sha unchanged while installed).

**Verification that rd 3 actually loaded** (two routes, per pin
rule): (a) line 5 of the walk `.err` is
`cascade play: settings loaded from /home/ltsber/.config/cascade/settings.json`
(count 1; same line in both idle `.err`s); (b) settled state itself:
`loaded=49 … vertices_desired=369012` spawn settle in all three runs
(§2.1/§4), vs radius-6 `169/1137728`.

### 1.3 Competitors — present throughout (never touched)

Two pre-existing Cascade processes were present at every poll and
before/during/after all three runs:

- pid **50795**, winid `0x05600003`, `./target/release/cascade`
  (the Wave-4 blocker window);
- pid **202963**, winid `0x05a00003`, `./target/release/cascade`
  (new since Wave 4).

Neither was **ever activated, raised, clicked, or signalled** — the
only `wmctrl`/`xdotool` commands in each harness JSON are against
the own winid `0x5e00003`; polls only *listed* foreign windows via
`wmctrl -l -p`. Harness after-checks: `{50795: True, 202963: True}`
after every run.

**Activation-resolution disclosure:** all three harness runs
returned `pid_candidates=[]` and resolved the own window
(`0x5e00003`; child pids 636314 / 639225 / 640905) by
elimination-single-new-winid against the pre-launch snapshot
`pre_winids=["0x5600003","0x5a00003"]`. I.e. pid-match was tried
first and produced no candidate at resolve time; the
single-new-winid elimination is the harness's designed runbook-§4.2
fallback, and every activation command was issued only against
`0x5e00003`. I do **not** claim literal pid-match resolution. No
PASS rests on this — certification is BLOCKED regardless, because
competitors were present throughout.

### 1.4 Poll for a competitor-free + load1<2 window — never occurred (25 polls, 481 s)

Polled every ~20 s for ~8 min from 12:33:58, recording
`/proc/loadavg`, io pressure, `pgrep -a -x cascade/cargo`, and
`wmctrl -l -p` Cascade lines (`/tmp/opencode/perf1w6/poll-load.txt`,
script `/tmp/opencode/perf1w6/poll.py`; competitor-free defined as
no foreign cascade pid/window and no cargo — we had launched none
yet). Result abbreviated from the full lines (50795 + 202963 and
2 cascade windows present at every poll; cargo never present):

```
12:33:58 poll-00 elapsed=0s   load1=1.25 cascade=50795,202963 cargo=none cascade_windows=2
12:34:18 poll-01 elapsed=20s  load1=0.95 cascade=50795,202963 cargo=none cascade_windows=2
12:34:38 poll-02 elapsed=40s  load1=0.68 cascade=50795,202963 cargo=none cascade_windows=2
12:34:58 poll-03 elapsed=60s  load1=0.49 cascade=50795,202963 cargo=none cascade_windows=2
12:35:18 poll-04 elapsed=80s  load1=0.35 cascade=50795,202963 cargo=none cascade_windows=2
12:35:38 poll-05 elapsed=100s load1=0.25 cascade=50795,202963 cargo=none cascade_windows=2
12:35:58 poll-06 elapsed=120s load1=0.18 cascade=50795,202963 cargo=none cascade_windows=2
12:36:19 poll-07 elapsed=140s load1=0.13 cascade=50795,202963 cargo=none cascade_windows=2
12:36:39 poll-08 elapsed=160s load1=0.25 cascade=50795,202963 cargo=none cascade_windows=2
12:36:59 poll-09 elapsed=180s load1=0.18 cascade=50795,202963 cargo=none cascade_windows=2
12:37:19 poll-10 elapsed=200s load1=0.35 cascade=50795,202963 cargo=none cascade_windows=2
12:37:39 poll-11 elapsed=220s load1=0.45 cascade=50795,202963 cargo=none cascade_windows=2
12:37:59 poll-12 elapsed=240s load1=0.62 cascade=50795,202963 cargo=none cascade_windows=2
12:38:19 poll-13 elapsed=260s load1=0.58 cascade=50795,202963 cargo=none cascade_windows=2
12:38:39 poll-14 elapsed=280s load1=0.41 cascade=50795,202963 cargo=none cascade_windows=2
12:38:59 poll-15 elapsed=300s load1=0.56 cascade=50795,202963 cargo=none cascade_windows=2
12:39:19 poll-16 elapsed=321s load1=0.47 cascade=50795,202963 cargo=none cascade_windows=2
12:39:39 poll-17 elapsed=341s load1=0.34 cascade=50795,202963 cargo=none cascade_windows=2
12:39:59 poll-18 elapsed=361s load1=0.24 cascade=50795,202963 cargo=none cascade_windows=2
12:40:19 poll-19 elapsed=381s load1=0.17 cascade=50795,202963 cargo=none cascade_windows=2
12:40:39 poll-20 elapsed=401s load1=0.12 cascade=50795,202963 cargo=none cascade_windows=2
12:40:59 poll-21 elapsed=421s load1=0.09 cascade=50795,202963 cargo=none cascade_windows=2
12:41:19 poll-22 elapsed=441s load1=0.14 cascade=50795,202963 cargo=none cascade_windows=2
12:41:39 poll-23 elapsed=461s load1=0.39 cascade=50795,202963 cargo=none cascade_windows=2
12:42:00 poll-24 elapsed=481s load1=0.63 cascade=50795,202963 cargo=none cascade_windows=2
POLL-END elapsed=481s no competitor-free+load1<2 window
```

**Poll recorded: 25 polls over 481 s.** Load1<2 held at **every**
poll (range 0.09–1.25; io `some avg10` 3.77 at poll-00 falling to
0.00–0.51 late in the poll in the full lines — the competitors were
load-quiet but both processes/windows persisted), so the joint
competitor-free + load1<2 condition **never occurred** — the
blocker is competitor presence alone. The blocked branch therefore
applies (§2): no certifying attempt was made or claimed, and
exactly ONE labelled-competitor RD=3 diagnostic walk was run.

## 2. RD=3 pinned diagnostic walk 90 s — the one labelled diagnostic

Pin installed and verified per §1.2 immediately before (sha256
`083fe5a9…`, `render_distance: 3`, all other fields at default;
competitors 50795 + 202963 and load1 0.56 re-checked at 12:42:14).

Command (runbook §8.2 scripted walk via in-tree harness, own winid
only per §1.3; `BUDGET+WALK+FPS_LOG`, jobs=1, animal envs unset):

```
TMPDIR=/home/ltsber/.cache/mc189-tmp DISPLAY=:0 python3 tools/fps_harness.py \
  --mode walk --timeout 90 --jobs 1 --stream-budget \
  --label perf1w6rd3walk \
  --out-dir /tmp/opencode/perf1w6/rd3walk --json /tmp/opencode/perf1w6/rd3walk.json
python3 tools/stream_classify.py --profile release \
  --load1 3.12 --load1-before 0.51 <rd3walk.err>
```

Harness: exit 0, child pid 636314, own winid `0x5e00003` by
elimination-single-new-winid, 17 `cascade-fps` windows. Labels:
`['COMPETITOR-PRESENT', 'CONTENDED-load-during>=3']`,
`certifying_eligible=False` reasons
`['competitor cascade present', 'max_load1_during=3.12>=3.0']`;
`preexisting_pids=[50795, 202963]`, after-check
`{50795: True, 202963: True}`. Loads: before **0.51** (<2 ✓),
during max **3.12** over 19 samples every 5 s (≥3 ✗ — the final
sample; load built steadily 0.51→3.12 as three instances rendered
concurrently), after **3.12**. Stderr line 5: `settings loaded from
…` ✓. FPS excl. w1 (informational, competitor-present): median
24.4, mean 24.41, min–max 22.6–26.2, n=16; avg_ms median 40.945.
Startup: see §5 (residual from this run 0.049 s).
`cascade-animals:` lines in `.err`: 0.

Classifier output **verbatim** (exit 2):

```
stream_classify: profile=release source=/tmp/opencode/perf1w6/rd3walk/20261215T124217_perf1w6rd3walk.err
load: load1=3.12, load1-before=0.51
load: INCONCLUSIVE-contended - load1=3.12 >= 3 (spec section 5: <3.0 at every sample during)
windows: total=17 excluded_w1=1 streaming_post_w1=6 idle_post_w1=10 malformed_stream_lines=0

 win class         frames    max_ms hitches>50ms   jobs  stream_ms  notes
   1 excluded-w1      120    1354.7           42    119     2430.4  excluded-w1
   2 streaming        120     116.9           18     49      963.2  G1>75
   3 idle             120      73.8           15      0        0.3  
   4 streaming        120      59.8           13     26      470.3  
   5 idle             120      69.2           13      0        0.2  
   6 streaming        120      82.2           25     60    1178.6  G1>75
   7 streaming        120      83.7           27     23     392.4  G1>75
   8 streaming        120      92.1           33     60    1119.9  G1>75
   9 streaming        120      68.5           25      8      137.0  
  10 idle             120      74.9           14      0        0.3  
  11 idle             120      79.4           22      0        0.3  
  12 idle             120      87.3           10      0        0.3  
  13 idle             120      71.2           18      0        0.2  
  14 idle             120      87.5           20      0        0.2  
  15 idle             120      72.2           11      0        0.2  
  16 idle             120      68.7           22      0        0.3  
  17 idle             120      69.4           20      0        0.3  

streaming (w2+, jobs>0): count=6, worst=116.9 ms, hitches>50ms=141
idle (w2+, jobs=0): count=10, worst=87.5 ms, hitches>50ms=165

G1: FAIL - streaming worst 116.9 ms > 75 ms cap; windows over cap: w2,w6,w7,w8
G2: FAIL - streaming hitches>50ms total=141 > 2/run budget (in w2,w4,w6,w7,w8,w9)
G3: PASS - idle count=10, worst=87.5 ms, hitches>50ms=165 (excluded from G1/G2)
D1: NOT-APPLICABLE - debug clause; profile=release
G4/G5/G6/D2: NOT-EVALUATED - settle/cross-run oracles, outside the G1-G3/D1 stream-window clauses encoded here
VERDICT: INCONCLUSIVE-contended
```

Hand-checks: classifier w8 (`92.1 / 33 / 60 / 1119.9`) == raw
line 25 `cascade-stream: frames=120 max_ms=92.1 hitches>50ms=33
jobs=60 stream_ms=1119.9 pending_gen=0 pending_prep=0
pending_reprep=… loaded=109 prepared=109` ✓; w2
(`116.9 / 18 / 49 / 963.2`) == raw w2 line ✓ (`loaded=56`); w3 idle
(`73.8 / 15 / 0 / 0.3`) == raw w3 ✓.

**§5 gate verdict: INCONCLUSIVE-contended (two competitors present
+ load-during 3.12 ≥3), not certifying FAIL and not PASS.** The raw
breaches (G1 worst 116.9 ms in w2, over-cap w2/w6/w7/w8; G2 total
141) are a labelled-competitor diagnostic only, under triple
rendering (own FPS median 24.4 vs the ~60 clean ceiling). Idle
population w3,w5,w10–w17 (10 windows, all `jobs=0`): worst 87.5 ms,
0/10 >90 ms → raw G3 PASS, no HOST-ANOMALY (and none claimable at
load 3.12 in any case, per the §5 load<3 condition).

### 2.1 Settled vs radius-3 oracle — EXACT match, all five centres

Actual settled lines in this walk (verbatim, all 5):

```
cascade-stream-settled: at_frame=142 loaded=49 prepared=49 vertices_desired=369012 jobs_total=142 stream_ms_total=2886.3
cascade-stream-settled: at_frame=205 loaded=56 prepared=56 vertices_desired=326624 jobs_total=168 stream_ms_total=3393.6
cascade-stream-settled: at_frame=445 loaded=63 prepared=63 vertices_desired=303104 jobs_total=194 stream_ms_total=3864.1
cascade-stream-settled: at_frame=742 loaded=88 prepared=88 vertices_desired=276472 jobs_total=277 stream_ms_total=5435.2
cascade-stream-settled: at_frame=967 loaded=109 prepared=109 vertices_desired=282072 jobs_total=345 stream_ms_total=6692.1
```

| Centre (teleport order) | Oracle (loaded/at_frame/vertices_desired/jobs_total) | This run (RD=3 walk) | Match |
|---|---|---|---|
| spawn (0,0) | 49 / 142 / 369012 / 142 | 49 / 142 / 369012 / 142 | ✓ exact |
| (1,0) | 56 / 205 / 326624 / 168 | 56 / 205 / 326624 / 168 | ✓ exact |
| (2,0) | 63 / 445 / 303104 / 194 | 63 / 445 / 303104 / 194 | ✓ exact |
| (3,3) | 88 / 742 / 276472 / 277 | 88 / 742 / 276472 / 277 | ✓ exact |
| (6,3) final | 109 / 967 / 282072 / 345 | 109 / 967 / 282072 / 345 | ✓ exact |

**G4-settle-identity at r=3: reproduced exactly on the current
Wave-6 tree** (all five rows), independently repeating PERF2-W5
§2.1 — under a competitor-present, over-load-threshold run, which
makes the identity *more* informative, not less: frame/job
accounting is host-load-independent, and the Wave-6 sim/render
changes did not disturb r=3 settle accounting. This is oracle
correctness, **not** bound certification. G6: final
`stream_ms_total=6692.1 ms` vs the Wave-2 band 5076–5255 ms is
+27.3% above the band top (+31.8% above the bottom) — **explained**:
two competitors rendering throughout (own median FPS 24.4,
load-during max 3.12) inflates wall-clock stream time while
job/frame accounting stays exact (table above); the band is an r=3
figure and this run is not certifying in any case.

## 3. Certifying-branch items — NOT RUN (blocked branch)

Per brief, the blocked branch is exactly ONE diagnostic RD=3 walk
(§2) plus the clearly-labelled diagnostic animal pair (§4). No
certifying-condition window ever occurred (§1.4), so the
certifying-branch items were not attempted: no certifying release
walk, and no certifying RD=3 idle control (the §4 idles are the
diagnostic animal pair, labelled contended throughout — they are
not a cert idle control).

**Debug (180 s): NOT RUN.** Three gating failures, any one
sufficient: (a) the certifying condition requires competitor-free
— never occurred at any of 25 polls or around any run; (b) the
brief gates debug on load<3 during — the diagnostic walk's
load-during max was **3.12 ≥3** (§2), and both idle runs also ran
at load-during max >3 (§4); (c) the debug binary is **stale** vs
`play.rs` (§1.1) — a debug run would first require a rebuild
(`CARGO_BUILD_JOBS<=2`, `TMPDIR=/home/ltsber/.cache/mc189-tmp`,
`--offline`), which was not performed because (a)/(b) already
forbid a certifying debug attempt. No D1/D2 verdicts and no
PASS/FAIL are claimed. Debug binary sha/mtime recorded in §1.1 for
a future run. G5 (legacy straight-cross) was likewise not in this
auditor's run list and is **not evaluated**. Release-attempt
accounting for PERF1-W6: **exactly 1** RD=3 diagnostic walk (90 s)
+ **2** diagnostic idles (60 s pair, §4) — no retry, because the
blocking condition (two competitors at all 25 polls and around
every run) is persistent, not transient.

## 4. Animal cost spot-check — diagnostic pair, clearly labelled contended

Pin still installed (§1.2). Pair run back-to-back, same RD=3 pin,
same harness (`--mode idle --timeout 60 --jobs 1 --stream-budget`),
`CASCADE_ANIMALS_LOG=1` on **both** runs so the only differing env
is `CASCADE_SPAWN_ANIMALS2=1` on the animals run. Order: no-animals
idle first, then animals idle.

Commands:

```
CASCADE_ANIMALS_LOG=1 TMPDIR=/home/ltsber/.cache/mc189-tmp DISPLAY=:0 \
python3 tools/fps_harness.py --mode idle --timeout 60 --jobs 1 \
  --stream-budget --label perf1w6rd3idle \
  --out-dir /tmp/opencode/perf1w6/rd3idle --json /tmp/opencode/perf1w6/rd3idle.json
CASCADE_SPAWN_ANIMALS2=1 CASCADE_ANIMALS_LOG=1 \
TMPDIR=/home/ltsber/.cache/mc189-tmp DISPLAY=:0 \
python3 tools/fps_harness.py --mode idle --timeout 60 --jobs 1 \
  --stream-budget --label perf1w6rd3anim \
  --out-dir /tmp/opencode/perf1w6/rd3anim --json /tmp/opencode/perf1w6/rd3anim.json
```

| Run (diagnostic, contended) | Child pid / winid | Load before / during-max | FPS excl. w1 median (mean, min–max, n) | avg_ms median |
|---|---|---|---|---|
| no-animals idle 60 s | 639225 / `0x5e00003` | 3.28 / 3.34 (13 samples) | **24.6** (24.5, 23.5–25.1, n=10) | 40.58 |
| `SPAWN_ANIMALS2` idle 60 s | 640905 / `0x5e00003` | 2.74 / 3.41 (13 samples) | **24.45** (23.92, 21.2–24.9, n=10) | 40.895 |

Both runs: harness exit 0, `labels=['COMPETITOR-PRESENT',
'CONTENDED-load-before>=2', 'CONTENDED-load-during>=3']`,
`certifying_eligible=False`, competitors 50795+202963 before/during
and alive after (`{50795: True, 202963: True}`), own winid by
elimination-single-new-winid (`pid_candidates=[]`, §1.3 disclosure
applies), `settings loaded from …` line ✓, spawn settle identical
in both: `at_frame=142 loaded=49 prepared=49
vertices_desired=369012 jobs_total=142`
(`stream_ms_total` 2833.9 vs 3268.3 — wall-clock only).

**Δ (animals − no-animals): median −0.15 FPS (−0.6%); mean −0.58
FPS (−2.4%).** Animal evidence lines: no-animals run 11
`cascade-animals:` probes `n=0` (log on, world empty — control
clean); animals run 17 lines = 6 events (wolf `Attack`/`Hurt`
killing both rabbits, ids 1+2 died) + 11 probes at standing
`n=6` kinds `Bat=1,Squid=1,Wolf=1,Ocelot=1,Horse=1,Donkey=1`.
`CASCADE_NATURAL_SPAWN` unset in both (§1.1), so no natural spawns
contaminate the pair; the 8 showcase animals are the only animals
present (standing n=6 after the wolf killed both rabbits).

**Contended limits, honestly:** both runs are triple-render
contended (own FPS ~24.5 vs ~60 clean ceiling; load-before ≥2.74,
load-during max ≥3.34 in both, competitors present throughout),
n=10 FPS windows each, back-to-back (load drift between the two
runs is uncontrolled). Reading: **no >5% regression visible**
(median −0.6%, mean −2.4%), direction/magnitude consistent with
PERF1-W5's contended Δ −1.4% median, but **no clean animal cost is
proven** and hitch attribution to animal tick/mesh is
**INCONCLUSIVE**: there is no µs/entity probe in-tree —
`build_animal_meshes` result is discarded at `play.rs:3670`
(`let _animal_mesh_stats = …`), so spec §12's "spawn-tick µs +
pose cost" is **not measured** (no pose-shot run in this brief
either; pose cost = same discarded mesh build, unmeasured). A
clean competitor-free 0-vs-8-animal pair remains outstanding, as
does any clean animal tick/mesh µs cost.

## 5. Startup residual — from run 1 (diagnostic walk)

Walk (`perf1w6rd3walk`, §2): `t_atlas_s` 0.659, `t_first_fps_s`
9.572, w1 `avg_ms` 73.87 → **residual = 9.572−0.659−120·73.87/1000
= 0.049 s** (harness-rounded; recomputed 0.0486 s). First settled
line at t=10.652 s (`at_frame=142 loaded=49 … stream_ms_total=2886.3`)
is the budgeted radius-3 fill evidence. Runbook §6.2 caveat applies:
w1 contains the budgeted radius-3 fill, so the residual no longer
isolates a synchronous burst — report t_atlas/t_first/w1 avg_ms +
first settled line instead (as here). No IO-luck outlier at this
load level; the residual is a contended-run number, not a cert-run
startup claim. (Idle-pair residuals, informational only: 0.101 s
no-animals, 0.148 s animals — same caveat.)

## 6. Certification logic

| Run | rd / r | load1 before (<2?) | load1 during max (<3?) | Competitor cascade? | Classifier verdict (verbatim) | §5 gate verdict |
|---|---|---|---|---|---|---|
| RD=3 walk 90 s (diagnostic, attempt 1 of 1) | 3 / 3 | 0.51 ✓ | 3.12 ✗ | **YES — 50795, 202963** | `VERDICT: INCONCLUSIVE-contended` (exit 2; raw G1/G2 FAIL, G3 PASS) | **INCONCLUSIVE-contended — not certified** |
| RD=3 idle control 60 s (cert item) | 3 / 3 | — | — | — | not run as cert item (blocked branch, §3; §4 idles are diagnostic animal pair) | — |
| debug walk 180 s | — | — | — | — | not run (competitor present + walk load-during 3.12 ≥3 + debug binary stale, §3) | — |
| certifying release walk (RD-pinned) | 3 / 3 | — | — | — | **not attempted — no competitor-free + load<2 window in 481 s poll** | — |
| animal spot-check pair (diagnostic) | 3 / 3 | 3.28 / 2.74 ✗ | 3.34 / 3.41 ✗ | **YES — 50795, 202963** | not classified for cert (idle pair, FPS-median delta only, §4) | **INCONCLUSIVE-contended — diagnostic only** |

Settled-oracle accounting (hand-checked, §2.1): at r=3 all five
oracle rows reproduced **exactly** on the walk; spawn settle also
exact in both idles (§4). G6 at r=3: 6692.1 ms vs band 5076–5255 ms,
explained by contention (§2.1), not certifying.

## 7. Bottom line

1. **Certification verdict: BLOCKED-BY-COMPETITOR — NOT-CERTIFIED**
   (gate label INCONCLUSIVE-contended). Exact conditions: (a)
   polls 12:33:58–12:42:00 (25 polls, 481 s) — competitors 50795
   (`0x05600003`) **and** 202963 (`0x05a00003`) present at **every**
   poll (cargo never present), load1 0.09–1.25 (<2 at every poll),
   so no competitor-free + load1<2 window ever occurred; (b) the
   single diagnostic walk then ran with both competitors present
   before/during/after (after-check True ×2), breaching competitor
   + load-during 3.12 (its load-before 0.51 was the only clean load
   gate met). **The restated bound is NOT certified by PERF1 in
   Wave 6, and no PASS is claimed.** Debug and cert idle control
   not run (§3). This stands independently of the identical
   BLOCKED-BY-COMPETITOR outcomes in Waves 4–5 — now in a fresh
   25-poll/481 s window with **two** persistent competitors.
2. **The RD=3 oracle is reproduced exactly, independently.** Pin
   (full-defaults file, verified by `settings loaded` line 5 and
   the `loaded=49` settle) → radius-3 oracle exact, all five
   centres (§2.1), matching PERF2-W5 §2.1 row for row on the
   Wave-6 tree (release binary fresh, §1.1). Startup residual
   (§5): 0.049 s (t_atlas 0.659 s; §6.2 caveat noted).
3. **Animal perf (§4):** diagnostic contended pair re-measured —
   FPS median 24.6 → 24.45 (Δ −0.6%), mean Δ −2.4%, settle
   accounting identical ±animals; no >5% regression visible,
   hitch/tick/mesh µs attribution **INCONCLUSIVE** (no µs probe,
   `play.rs:3670`). A clean competitor-free 0-vs-8-animal pair +
   µs probe remains outstanding.
4. **To certify**, the integrator needs 50795 **and** 202963 closed
   by their owners (this auditor may not touch them): poll to
   competitor-free + load1 <2.0, pin RD=3 per §1.2 (verify
   `settings loaded` + `loaded=49`), then one 90 s release walk +
   classifier (CERTIFIED only on a certifying-condition classifier
   PASS), RD=3 idle control, rebuild debug first (**stale**,
   §1.1; jobs≤2, TMPDIR, offline) then debug walk 180 s if load
   stays <3, restore the pin file (absent→absent), and a clean
   0-vs-8-animal pair. Until such a run exists, the Wave-6 gate
   item "restated bound certified under §5" must be recorded for
   PERF1 as **BLOCKED-BY-COMPETITOR / INCONCLUSIVE-contended**
   (attempted-or-labelled per spec §12/D-d — satisfied by this
   report; unattempted would fail the gate).

Evidence: `/tmp/opencode/perf1w6/poll-load.txt` (+ `poll.py`,
25 polls / 481 s), `classifier-selftest.txt` (20/20),
`settings-rd3.json` (sha256 `083fe5a9…`),
`rd3walk-classify.txt` + `rd3walk.json` + `rd3walk-harness.txt` +
`rd3walk/20261215T124217_perf1w6rd3walk.*`, `rd3idle.json` +
`rd3idle-harness.txt` + `rd3idle/20261215T124412_perf1w6rd3idle.*`,
`rd3anim.json` + `rd3anim-harness.txt` +
`rd3anim/20261215T124517_perf1w6rd3anim.*` (each run dir also
carries its harness transcript `.txt` and `.load`).
Settings state restored (absent → absent: `~/.config/cascade`
absent, no `./cascade-settings.json`, verified 12:46:27 IST and
again at session end; competitors 50795 + 202963 alive and
untouched; no cargo process). Git status verified: PERF1-W6 made
no in-tree write except this report (`?? docs/waves/wave-06-perf1.md`
only); code/binary hashes were unchanged across the session
(release sha `cbdd52b4…` re-verified at end). Nothing was
committed, and no cargo/rebuild was invoked by PERF1-W6 (release
binary non-stale, §1.1); the only in-tree write is this report.

