# Wave 5 — PERF2 independent certification report (Perf Auditor 2)

- **Role:** Perf Auditor 2 of Wave 5, independent repeat certification.
  Mission: re-attempt certification of the restated bound
  (`docs/waves/wave-02-fps-runbook.md` §8.2, restating wave-03-spec §5;
  bound + pin rule referenced by `docs/waves/wave-05-spec.md` §11.2 and
  the PERF1/PERF2 row), classified exclusively with the in-tree
  `tools/stream_classify.py`, with render distance pinned to 3 so the
  settled oracle is comparable to the Wave-2/3 radius-3 table
  (PERF2-W4 method and re-baseline, `docs/waves/wave-04-perf2.md`
  §1.2/§6). **This file is the only in-tree write by PERF2-W5. No code
  edits, no commit.** Scratch logs are outside the repo in
  `/tmp/opencode/perf2w5/` (`poll-load.txt`, `poll.py`,
  `classifier-selftest.txt`, `settings-rd3.json`, and
  `rd3walk/` with harness `.err/.out/.load/_summary.json/
  _transcript.txt` plus `rd3walk-harness.txt`, `rd3walk.json`,
  `rd3walk-classify.txt`, `extract.py`).
- **Certification verdict (up front, plainly):**

  > **BLOCKED-BY-COMPETITOR — NOT-CERTIFIED.**
  > In a 604 s poll (09:40:43–09:50:48 IST, 31 polls, every ~20 s) a
  > competitor-free + load1<2 window **never occurred**: two foreign
  > Cascade processes, pids **50795** and **202963**, were present at
  > **every** poll (cargo never present); load1<2 held only at polls
  > 26–30 (1.78, 1.41, 1.01, 1.22, 1.23) with both competitors still
  > present. No certifying run was therefore made. Per the blocked
  > branch, exactly **one** labelled RD=3 diagnostic walk (90 s) was
  > run, with both competitors present before, during and after; it
  > classifies `VERDICT: INCONCLUSIVE-contended` (exit 2) verbatim, and
  > the §5 gate verdict is likewise INCONCLUSIVE-contended. **CERTIFIED/
  > PASS is claimed nowhere for the bound. No idle control, animal run,
  > radius-6 spot-check or debug walk was run in the blocked branch
  > (§3–§4).**
  >
  > What this session *does* establish, cleanly: **the RD=3 pin works
  > and the radius-3 oracle is reproduced exactly on the current
  > (Wave-5) tree** — the diagnostic walk settles all five oracle
  > centres with exact `at_frame`/`vertices_desired`/`jobs_total`
  > (`142/49/369012/142 … 967/109/282072/345`, §2.1), independently
  > repeating PERF1-W5 and PERF2-W4. Animal cost is **not** re-measured
  > contended (§4): PERF1-W5's contended Δ −1.4% median FPS is cited,
  > per brief.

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
separately for the gate verdict. Classifier self-test before the run:
**20/20 passed** (`SELF-TEST SUMMARY: 20/20 passed`,
`SELF-TEST: PASS`, exit 0; `/tmp/opencode/perf2w5/classifier-selftest.txt`,
re-run in this session).

Radius rule applied (task instruction; `wave-04-perf2.md` §6
re-baseline, `wave-05-spec.md` §11.2): `r = min(clamp(render_distance,
2,32),6)`; the r=3 oracle is judged only on RD-pinned-to-3 runs.
Discrepancy noted (evidence over brief wording, same as PERF1-W5): at
session start the runbook §8.2 G4 bullet was still the old
unparameterized wording (`wave-02-fps-runbook.md:531-535` as read
09:40 IST) — the parameterization was Wave-5 I8's task (§11.2). By
session end that concurrent edit had landed (runbook mtime
2026-12-15 09:45:54, new G4 bullet at line 542; §1.1) — not by
PERF2-W5. It does not affect the RD=3 methodology or the diagnostic
walk, whose code binaries/sources were unchanged throughout.

## 1. Preconditions

### 1.1 Host, tree, binaries — no rebuild

Host `asus`, repo `/home/ltsber/minecraft-1.8.9-rust`,
HEAD `d924ce5ba5e1f91e3e176eb129cfe70490ada347` (unchanged at start
and end). Staleness check (binary mtimes vs `play.rs`/
`glow_renderer.rs` mtimes, per brief: cargo only if binary stale):
**both binaries postdate both sources, so no rebuild was performed
and cargo was never invoked** (`TMPDIR=/home/ltsber/.cache/mc189-tmp`
set on the harness run; `--offline`/`CARGO_BUILD_JOBS<=2` therefore
not exercised):

| Path | Size (B) | mtime (+05:30) | sha256 |
|---|---|---|---|
| `target/release/cascade` | 7,581,272 | 2026-12-15 08:45:15 | `217d566be21e1eef9ddab9600ba72724c70ff16461daa37964093c063b8321f0` |
| `target/debug/cascade` (not run; §3) | 102,418,504 | 2026-12-15 09:07:59 | `352c9dc603ceb90a0d7acfc55f0819f35bd82073af496d0de4135ff1983c8b61` |
| `crates/mc189-game/src/play.rs` | 190,097 | 2026-12-15 08:43:23 | `232f438ce364a9c043b84f4c0c79eb97d21bd0843878459684d2eb59142978d3` |
| `crates/mc189-render/src/glow_renderer.rs` | 50,531 | 2026-12-15 06:49:22 | `3d00c972d9a05ee03cf3d4231af67ac50cae1d6d6f759a2bdb6c06da5bfa08f6` |

Release mtime (08:45:15) > `play.rs` (08:43:23) > `glow_renderer.rs`;
hashes identical to PERF1-W5 §1.1. Harness JSON agrees
(`binary_older_than_play_rs: false`). Re-checked at 09:52:51 IST after
the walk: same sizes/mtimes/sha256 for both binaries and both
sources. Real atlas in the run (`atlas built from
local-assets/vanilla-1.8.9`), cwd = repo root, default seed (bare
invocation), jobs=1 explicit.

Pre-existing/concurrent tree state (not PERF2-W5's): at session start
modified `play.rs`, render `atlas.rs`/`lib.rs`/`model.rs`/
`model_pig_sheep.rs`, sim `animal_cow_chicken.rs`/`animal_goals.rs`/
`animal_pig_sheep.rs`/`animal_sounds.rs`/`animals.rs`/`entities.rs`/
`lib.rs`, `docs/PROGRESS.md`; untracked Wave-5 new model/animal files,
`tests/animals_wave5.rs`, and `wave-05-{r1,r2,r3,r4,spec,t1,t2,perf1}.md`.
During the poll, foreign concurrent writes appeared (verified at
09:52:41–09:52:51, mtimes 09:45:54–09:49:34): modified
`KNOWN_DIFFERENCES.md`, `TODO.md`, `docs/waves/wave-02-fps-runbook.md`;
untracked `docs/waves/wave-05-{animals,log}.md`. PERF2-W5 issued no
write to any of those; its measurements are unaffected (code/binary
hashes above unchanged). The only PERF2-W5 in-tree write is this
report (plus the restored-absent settings home file, §1.2, outside
the repo).

### 1.2 RD=3 pin — method, verification, restore (byte-identical absent state)

Method = PERF2-W4 (§1.2 of wave-04-perf2.md), re-verified in PERF1-W5
§1.2 against current code: default `render_distance = 12`; startup
reads `$HOME/.config/cascade/settings.json` then
`./cascade-settings.json`, printing `cascade play: settings loaded
from <path>` (`play.rs:471`); `settings_from_file` overwrites every
field (missing keys zero before `clamp()` — a minimal
`{"render_distance":3}` file is therefore **not** equivalent);
streaming radius `effective_stream_radius(rd) = rd.clamp(2,32).min(6)`
(`play.rs:519-520`).

**Pin file:** full-defaults file copied from the PERF2-W4/PERF1-W5
scratch file to `/tmp/opencode/perf2w5/settings-rd3.json`, sha256
`083fe5a9927faf868cc588f15a49b8e650318aa40c0ca3a3dd3a96151da9e23a`
(941 B, `"render_distance": 3`, all other fields at default).

**Preserve/restore:** at session start `~/.config/cascade/` did not
exist and no `./cascade-settings.json` existed (checked 09:40 IST).
The pin was installed only for the one diagnostic walk
(`mkdir -p ~/.config/cascade`, copy at 09:50:56 IST; sha256
`083fe5a9…` re-verified before the walk and after it), and **removed
immediately after classification** (file deleted, directory removed
at 09:52:41 IST — the exact absent state restored, verified:
`~/.config/cascade` absent, `./cascade-settings.json` absent). The
file's sha256 was unchanged after the run (no save occurred).

**Verification that rd 3 actually loaded** (two routes): (a) line 5 of
the walk `.err` is
`cascade play: settings loaded from /home/ltsber/.config/cascade/settings.json`
(count 1; lines 1–4 are the two xkbcommon notices, atlas and arm
lines); (b) settled state itself: `loaded=49 …
vertices_desired=369012` spawn settle and every centre in §2.1, vs
radius-6 `169/1137728` (PERF1-W5 §5).

### 1.3 Competitors — present throughout (never touched)

Two pre-existing Cascade processes were present at every poll and
before/during/after the diagnostic walk:

- pid **50795**, winid `0x05600003`, `./target/release/cascade`
  (the Wave-4 blocker window);
- pid **202963**, winid `0x05a00003`, `./target/release/cascade`
  (new since Wave 4; also PERF1-W5's second competitor).

Neither was **ever activated, raised, clicked, or signalled** — the
only `wmctrl`/`xdotool` commands in the harness JSON are against the
own winid `0x5e00003`. No competitor `cargo` appeared at any poll or
around the run.

**Activation-resolution disclosure:** the harness returned
`pid_candidates=[]` and resolved the own window (`0x5e00003`; child
pid 351937) by elimination-single-new-winid against the pre-launch
snapshot `pre_winids=["0x5600003","0x5a00003"]`. I.e. pid-match was
tried first and produced no candidate at resolve time; the
single-new-winid elimination is the harness's designed runbook-§4.2
fallback, and every activation command was issued only against
`0x5e00003`. I do **not** claim literal pid-match resolution. No PASS
rests on this — certification is BLOCKED regardless, because
competitors were present throughout.

### 1.4 Poll for a competitor-free + load1<2 window — never occurred (31 polls, 604 s)

Polled every ~20 s from 09:40:43 for up to ~10 min, recording
`/proc/loadavg`, io pressure, `pgrep -a -x cascade/cargo`, and
`wmctrl -l -p` Cascade lines (`/tmp/opencode/perf2w5/poll-load.txt`,
script `/tmp/opencode/perf2w5/poll.py`; competitor-free defined as no
foreign cascade pid/window — we had launched none yet; foreign
windows were only listed via `wmctrl -l -p`, never touched). Result
abbreviated from the full lines (50795 + 202963 present at every
poll; cargo never present):

```
09:40:43 poll-00 elapsed=0s   load1=4.62 cascade=50795,202963 cargo=none
09:41:03 poll-01 elapsed=20s  load1=4.17 cascade=50795,202963 cargo=none
09:41:23 poll-02 elapsed=40s  load1=3.76 cascade=50795,202963 cargo=none
09:41:43 poll-03 elapsed=60s  load1=3.95 cascade=50795,202963 cargo=none
09:42:04 poll-04 elapsed=80s  load1=3.87 cascade=50795,202963 cargo=none
09:42:24 poll-05 elapsed=100s load1=3.69 cascade=50795,202963 cargo=none
09:42:44 poll-06 elapsed=121s load1=4.14 cascade=50795,202963 cargo=none
09:43:04 poll-07 elapsed=141s load1=3.73 cascade=50795,202963 cargo=none
09:43:24 poll-08 elapsed=161s load1=4.15 cascade=50795,202963 cargo=none
09:43:44 poll-09 elapsed=181s load1=4.47 cascade=50795,202963 cargo=none
09:44:04 poll-10 elapsed=201s load1=5.10 cascade=50795,202963 cargo=none
09:44:25 poll-11 elapsed=221s load1=4.84 cascade=50795,202963 cargo=none
09:44:45 poll-12 elapsed=242s load1=4.48 cascade=50795,202963 cargo=none
09:45:05 poll-13 elapsed=262s load1=3.76 cascade=50795,202963 cargo=none
09:45:25 poll-14 elapsed=282s load1=3.47 cascade=50795,202963 cargo=none
09:45:45 poll-15 elapsed=302s load1=3.33 cascade=50795,202963 cargo=none
09:46:06 poll-16 elapsed=322s load1=3.24 cascade=50795,202963 cargo=none
09:46:26 poll-17 elapsed=343s load1=3.11 cascade=50795,202963 cargo=none
09:46:46 poll-18 elapsed=363s load1=3.36 cascade=50795,202963 cargo=none
09:47:06 poll-19 elapsed=383s load1=3.41 cascade=50795,202963 cargo=none
09:47:26 poll-20 elapsed=403s load1=3.58 cascade=50795,202963 cargo=none
09:47:47 poll-21 elapsed=423s load1=3.47 cascade=50795,202963 cargo=none
09:48:07 poll-22 elapsed=443s load1=3.92 cascade=50795,202963 cargo=none
09:48:27 poll-23 elapsed=464s load1=4.58 cascade=50795,202963 cargo=none
09:48:47 poll-24 elapsed=484s load1=3.34 cascade=50795,202963 cargo=none
09:49:07 poll-25 elapsed=504s load1=2.39 cascade=50795,202963 cargo=none
09:49:27 poll-26 elapsed=524s load1=1.78 cascade=50795,202963 cargo=none
09:49:47 poll-27 elapsed=544s load1=1.41 cascade=50795,202963 cargo=none
09:50:07 poll-28 elapsed=564s load1=1.01 cascade=50795,202963 cargo=none
09:50:28 poll-29 elapsed=584s load1=1.22 cascade=50795,202963 cargo=none
09:50:48 poll-30 elapsed=604s load1=1.23 cascade=50795,202963 cargo=none
POLL-END elapsed=604s no competitor-free+load1<2 window
```

**Poll recorded: 31 polls over 604 s.** Load1 range 1.01–5.10 (io
`some avg10` 54.04 at poll-10 falling to 0.41 at poll-25 and 2.77 at
poll-30 in the full lines — the competitors went IO-quiet late in
the poll, but both processes/windows persisted), and load1<2 held
only at polls 26–30 **with both competitors still present**, so the
joint competitor-free + load1<2 condition **never occurred**. The
blocked branch therefore applies (§2): no certifying attempt was
made or claimed, and exactly ONE labelled-competitor RD=3 diagnostic
walk was run.

## 2. RD=3 pinned diagnostic walk 90 s — the one labelled diagnostic

Pin installed and verified per §1.2 immediately before (sha256
`083fe5a9…`, `render_distance: 3`, all other fields at default;
competitors 50795 + 202963 and load1 1.27 re-checked at 09:50:56).

Command (runbook §8.2 scripted walk via in-tree harness, own winid
only per §1.3; `BUDGET+WALK+FPS_LOG`, jobs=1, animal env unset):

```
TMPDIR=/home/ltsber/.cache/mc189-tmp DISPLAY=:0 python3 tools/fps_harness.py \
  --mode walk --timeout 90 --jobs 1 --stream-budget \
  --label perf2w5rd3walk \
  --out-dir /tmp/opencode/perf2w5/rd3walk --json /tmp/opencode/perf2w5/rd3walk.json
python3 tools/stream_classify.py --profile release \
  --load1 4.53 --load1-before 1.27 <rd3walk.err>
```

Harness: exit 0, child pid 351937, own winid `0x5e00003` by
elimination-single-new-winid, 17 `cascade-fps` windows. Labels:
`['COMPETITOR-PRESENT', 'CONTENDED-load-during>=3']`,
`certifying_eligible=False` reasons
`['competitor cascade present', 'max_load1_during=4.53>=3.0']`;
`preexisting_pids=[50795, 202963]`, after-check
`{'50795': True, '202963': True}`. Loads: before **1.27** (<2 ✓),
during max **4.53** over 19 samples every 5 s (≥3 ✗), after
`[3.42, 3.12, 3.47]`. Stderr line 5: `settings loaded from …` ✓.
FPS excl. w1 (informational, competitor-present): median 24.6,
mean 24.275, min–max 20.2–26.7, n=16; avg_ms median 40.625.
Startup: t_atlas 0.427 s, t_first 9.129 s, w1 avg_ms 71.97 →
residual = 9.129 − 0.427 − 120·71.97/1000 = **0.066 s** (runbook §6.2
caveat — w1 contains the budgeted radius-3 fill; first settled line
at t=10.199 s is the fill evidence). `cascade-animals:` lines in
`.err`: 0.

Classifier output **verbatim** (exit 2):

```
stream_classify: profile=release source=/tmp/opencode/perf2w5/rd3walk/20261215T095059_perf2w5rd3walk.err
load: load1=4.53, load1-before=1.27
load: INCONCLUSIVE-contended - load1=4.53 >= 3 (spec section 5: <3.0 at every sample during)
windows: total=17 excluded_w1=1 streaming_post_w1=6 idle_post_w1=10 malformed_stream_lines=0

 win class         frames    max_ms hitches>50ms   jobs  stream_ms  notes
   1 excluded-w1      120    1304.0           39    119     2364.9  excluded-w1
   2 streaming        120     110.3           19     49      856.2  G1>75
   3 idle             120      72.1           10      0        0.2  
   4 streaming        120      69.6           17     26      459.9  
   5 idle             120      70.5           17      0        0.3  
   6 streaming        120     129.9           50     60     1434.3  G1>75
   7 streaming        120      91.7           29     23      393.9  G1>75
   8 streaming        120      87.9           34     60     1151.6  G1>75
   9 streaming        120      67.3           21      8      153.6  
  10 idle             120      85.7           29      0        0.2  
  11 idle             120      74.3           16      0        0.2  
  12 idle             120      71.8           14      0        0.2  
  13 idle             120      72.4           21      0        0.2  
  14 idle             120      81.4           11      0        0.2  
  15 idle             120      76.2           18      0        0.2  
  16 idle             120      76.3           17      0        0.2  
  17 idle             120      72.7            9      0        0.3  

streaming (w2+, jobs>0): count=6, worst=129.9 ms, hitches>50ms=170
idle (w2+, jobs=0): count=10, worst=85.7 ms, hitches>50ms=162

G1: FAIL - streaming worst 129.9 ms > 75 ms cap; windows over cap: w2,w6,w7,w8
G2: FAIL - streaming hitches>50ms total=170 > 2/run budget (in w2,w4,w6,w7,w8,w9)
G3: PASS - idle count=10, worst=85.7 ms, hitches>50ms=162 (excluded from G1/G2)
D1: NOT-APPLICABLE - debug clause; profile=release
G4/G5/G6/D2: NOT-EVALUATED - settle/cross-run oracles, outside the G1-G3/D1 stream-window clauses encoded here
VERDICT: INCONCLUSIVE-contended
```

Hand-checks: classifier w6 (`129.9 / 50 / 60 / 1434.3`) == raw
`cascade-stream: frames=120 max_ms=129.9 hitches>50ms=50 jobs=60 stream_ms=1434.3 pending_gen=0 pending_prep=0 pending_reprep=23 loaded=88 prepared=88` ✓;
w2 (`110.3 / 19 / 49 / 856.2`) == raw w2 line ✓ (`loaded=56`);
w3 idle (`72.1 / 10 / 0 / 0.2`) == raw w3 ✓.

**§5 gate verdict: INCONCLUSIVE-contended (two competitors present +
load-during 4.53 ≥3), not certifying FAIL and not PASS.** The raw
breaches (G1 worst 129.9 ms in w6, over-cap w2/w6/w7/w8; G2 total 170)
are a labelled-competitor diagnostic only, under triple rendering
(own FPS median 24.6 vs the ~60 clean ceiling). Idle population
w3,w5,w10–w17 (10 windows, all `jobs=0`): worst 85.7 ms, 0/10 >90 ms
→ raw G3 PASS, no HOST-ANOMALY (and none claimable at load 4.53 in
any case, per the §5 load<3 condition).

### 2.1 Settled vs radius-3 oracle — EXACT match, all five centres

Actual settled lines in this walk (verbatim, all 5):

```
cascade-stream-settled: at_frame=142 loaded=49 prepared=49 vertices_desired=369012 jobs_total=142 stream_ms_total=2779.8
cascade-stream-settled: at_frame=205 loaded=56 prepared=56 vertices_desired=326624 jobs_total=168 stream_ms_total=3221.0
cascade-stream-settled: at_frame=445 loaded=63 prepared=63 vertices_desired=303104 jobs_total=194 stream_ms_total=3681.2
cascade-stream-settled: at_frame=742 loaded=88 prepared=88 vertices_desired=276472 jobs_total=277 stream_ms_total=5509.5
cascade-stream-settled: at_frame=967 loaded=109 prepared=109 vertices_desired=282072 jobs_total=345 stream_ms_total=6814.6
```

| Centre (teleport order) | Oracle (loaded/at_frame/vertices_desired/jobs_total) | This run (RD=3 walk) | Match |
|---|---|---|---|
| spawn (0,0) | 49 / 142 / 369012 / 142 | 49 / 142 / 369012 / 142 | ✓ exact |
| (1,0) | 56 / 205 / 326624 / 168 | 56 / 205 / 326624 / 168 | ✓ exact |
| (2,0) | 63 / 445 / 303104 / 194 | 63 / 445 / 303104 / 194 | ✓ exact |
| (3,3) | 88 / 742 / 276472 / 277 | 88 / 742 / 276472 / 277 | ✓ exact |
| (6,3) final | 109 / 967 / 282072 / 345 | 109 / 967 / 282072 / 345 | ✓ exact |

**G4-settle-identity at r=3: reproduced exactly on the current
Wave-5 tree** (all five rows), independently repeating PERF1-W5 §2.1
and PERF2-W4 §3.1.1 — under a competitor-present, over-load-threshold
run, which makes the identity *more* informative, not less:
frame/job accounting is host-load-independent. This is oracle
correctness, **not** bound certification. G6: final
`stream_ms_total=6814.6 ms` vs the Wave-2 band 5076–5255 ms is
+29.7% above the band top (+34.3% above the bottom) — **explained**:
two competitors rendering throughout (own median FPS 24.6, load-during
max 4.53) inflates wall-clock stream time while job/frame accounting
stays exact (table above); the band is an r=3 figure and this run is
not certifying in any case.

## 3. Idle control, radius-6 spot-check, debug — NOT RUN (blocked branch)

Per brief task 3, the blocked branch is exactly ONE diagnostic RD=3
walk (§2). No certifying-condition window ever occurred (§1.4), so
the certifying-branch items were not attempted: no RD=3 idle control,
no default-settings radius-6 idle spot-check (its r=6 settle
`169/1137728` at `502/502` already reproduced exactly by PERF1-W5 §5
on this same binary/tree, §1.1 hashes), and no debug walk.

**Debug (180 s): NOT RUN.** Both gating conditions failed: the
certifying condition requires competitor-free (never occurred), and
the brief gates debug on load<3 during — the diagnostic walk's
load-during max was **4.53 ≥3** (§2). No D1/D2 verdicts and no
PASS/FAIL are claimed. Debug binary sha/mtime recorded in §1.1 for a
future run. G5 (legacy straight-cross) was likewise not in this
auditor's run list and is **not evaluated**. Release-attempt
accounting for PERF2-W5: **exactly 1** RD=3 diagnostic walk (90 s) —
no retry, because the blocking condition (two competitors at all 31
polls and around the walk) is persistent, not transient.

## 4. Animal cost — not repeated contended; PERF1-W5 delta cited

Per brief task 4, an animal spot-check is run only if certifying
conditions are met. They were not (§1.4, §2), so **no animal run was
repeated**; the PERF1-W5 contended delta stands as the Wave-5
animal-perf evidence:

- PERF1-W5 §4 (RD=3 pinned, jobs=1, idle 60 s pair, both competitors
  present throughout): FPS median excl. w1 25.10 (no animals) →
  24.75 (`CASCADE_SPAWN_ANIMALS2=1`), **Δ −0.35 FPS (−1.4%)**; mean
  −1.5%; settle byte-identical (`142/49/369012/142` ±animals); 17
  `cascade-animals:` lines in the animals run (11 probes at standing
  n=6 after the wolf killed both rabbits + 6 events). Reading there:
  no >5% regression visible, no clean cost proven, hitch attribution
  to animal tick/mesh **INCONCLUSIVE** (hitch-saturated idle windows
  under triple rendering; no µs/entity probe in-tree —
  `build_animal_meshes` result discarded at `play.rs:3161`).

PERF2-W5 adds no new animal measurement: its one walk ran with the
animal env unset (`cascade-animals:` count 0, §2). A clean
competitor-free 0-vs-8-animal pair remains outstanding.

## 5. Certification logic

| Run | rd / r | load1 before (<2?) | load1 during max (<3?) | Competitor cascade? | Classifier verdict (verbatim) | §5 gate verdict |
|---|---|---|---|---|---|---|
| RD=3 walk 90 s (diagnostic, attempt 1 of 1) | 3 / 3 | 1.27 ✓ | 4.53 ✗ | **YES — 50795, 202963** | `VERDICT: INCONCLUSIVE-contended` (exit 2; raw G1/G2 FAIL, G3 PASS) | **INCONCLUSIVE-contended — not certified** |
| RD=3 idle control 60 s | 3 / 3 | — | — | — | not run (blocked branch: one diagnostic walk only, §3) | — |
| radius-6 idle spot-check 60 s | 12 / 6 | — | — | — | not run (blocked branch, §3; r=6 settle cited from PERF1-W5 §5) | — |
| debug walk 180 s | — | — | — | — | not run (competitor present + walk load-during 4.53 ≥3, §3) | — |
| certifying release walk (RD-pinned) | 3 / 3 | — | — | — | **not attempted — no competitor-free + load<2 window in 604 s poll** | — |
| animal spot-check | 3 / 3 | — | — | — | not run (certifying conditions unmet; PERF1-W5 Δ −1.4% cited, §4) | — |

Settled-oracle accounting (hand-checked, §2.1): at r=3 all five
oracle rows reproduced **exactly** on the walk. G6 at r=3: 6814.6 ms
vs band 5076–5255 ms, explained by contention (§2.1), not certifying.
The r=6 settle (`169/1137728`, `at_frame=502`, `jobs_total=502`) is
not re-measured this session; it was reproduced exactly by PERF1-W5
§5 on the identical binary/source hashes (§1.1).

## 6. Bottom line

1. **Certification verdict: BLOCKED-BY-COMPETITOR — NOT-CERTIFIED.**
   Exact conditions: (a) polls 09:40:43–09:50:48 (31 polls, 604 s) —
   competitors 50795 (`0x05600003`) **and** 202963 (`0x05a00003`)
   present at **every** poll (cargo never present), load1 range
   1.01–5.10, load1<2 only at polls 26–30 **with both competitors
   still present**, so no competitor-free + load1<2 window ever
   occurred; (b) the single diagnostic walk then ran with both
   competitors present before/during/after (after-check True ×2),
   breaching competitor + load-during 4.53 (its load-before 1.27 was
   the only clean load gate met). **The restated bound is NOT
   certified by PERF2 in Wave 5, and no PASS is claimed.** Debug,
   idle control, radius-6 spot-check and animal spot-check not run
   (§3–§4). This stands independently of PERF1-W5's, PERF1-W4's and
   PERF2-W4's identical BLOCKED-BY-COMPETITOR outcomes — fourth
   consecutive blocked certification, now in an independent
   31-poll/604 s window with **two** persistent competitors.
2. **The RD=3 oracle is reproduced exactly, independently.** Pin
   (full-defaults file, verified by `settings loaded` line 5 and the
   `loaded=49` settle) → radius-3 oracle exact, all five centres
   (§2.1), matching PERF1-W5 §2.1 / PERF2-W4 §3.1.1 row for row on
   identical binary/source hashes. Startup residual (§2): 0.066 s
   (t_atlas 0.427 s; §6.2 caveat noted; no IO-luck outlier).
3. **Animal perf (§4):** cited, not repeated — PERF1-W5 contended
   Δ −1.4% median FPS, no >5% regression visible, hitch attribution
   **INCONCLUSIVE** (no µs probe). A clean 0-vs-8-animal
   competitor-free pair remains outstanding, as does any clean
   animal tick/mesh cost.
4. **To certify**, the integrator needs 50795 **and** 202963 closed
   by their owners (this auditor may not touch them): poll to
   competitor-free + load1 <2.0, pin RD=3 per §1.2 (verify
   `settings loaded` + `loaded=49`), then one 90 s release walk +
   classifier (CERTIFIED only on a certifying-condition classifier
   PASS), RD=3 idle control, debug walk 180 s if load stays <3,
   restore the pin file (absent→absent), the radius-6 spot-check,
   and a clean 0-vs-8-animal pair. Until such a run exists, the
   Wave-5 gate item "restated bound certified under §5" must be
   recorded for PERF2 as **BLOCKED-BY-COMPETITOR**.

Evidence: `/tmp/opencode/perf2w5/poll-load.txt` (+ `poll.py`,
31 polls / 604 s), `classifier-selftest.txt` (20/20),
`settings-rd3.json` (sha256 `083fe5a9…`),
`rd3walk-classify.txt` + `rd3walk.json` + `rd3walk-harness.txt` +
`rd3walk/20261215T095059_perf2w5rd3walk.*` (run dir also carries its
harness transcript `.txt` and `.load`), `extract.py`.
Settings state restored (absent → absent: `~/.config/cascade`
absent, no `./cascade-settings.json`, verified 09:52:41 IST and
again at session end; competitors 50795 + 202963 alive and
untouched; no cargo process). Git status verified: PERF2-W5 made no
in-tree write except this report; foreign concurrent modifications
appeared during the poll (§1.1, mtimes 09:45:54–09:49:34) and
code/binary hashes were unchanged across the session. Nothing was
committed, and no cargo/rebuild was invoked by PERF2-W5 (binaries
non-stale, §1.1); the only in-tree write is this report.
