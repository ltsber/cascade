# Wave 2 — PERF2 measurement report (Perf Auditor 2, independent)

- **Role:** Perf Auditor 2 of Wave 2. Question assigned: is `hitches==0`
  achievable/certifiable on this host, or is there a ~50 ms host jitter floor?
  **This file is the only deliverable. No code edits, no commit.**
  Scratch logs/scripts live outside the repo in `/tmp/opencode/perf2w2/`
  (`walk1|walk2|idle1 .err/.out/.json/.load.txt/.console.txt`,
  `harness2.py`, `parse.py`, `*.parse.json`).
- **Procedure:** `docs/waves/wave-02-fps-runbook.md` §4.2 activation + §8
  streaming + §6.1 threaded-reader startup, read before running together with
  `docs/waves/wave-01-perf2.md` §5.6.4 bounds (release post-teleport
  `max_ms ≤ 60`, `hitches>50ms = 0` in windows containing streaming work).
  Cargo jobs ≤2 / `TMPDIR` / offline discipline honoured — in fact **no cargo
  invocation was needed at all** (binary fresh, §1.3); the harness launches
  carried `TMPDIR=/home/ltsber/.cache/mc189-tmp CARGO_BUILD_JOBS=2`.
  All runs `DISPLAY=:0`, repo-root cwd, default seed `3364116392406593341`
  (bare invocation), real atlas (`local-assets/vanilla-1.8.9` in every run).
- **Verdict logic applied exactly as briefed** (§5 below): CERTIFY
  bounds-met-modulo-jitter iff (a) all post-teleport *streaming* windows
  `max≤60` AND (b) every >50 ms hitch post-teleport occurs only in zero-job
  idle windows; FAIL-stated iff any streaming (`jobs>0`) post-teleport window
  `>60` or `hitches≥2` in streaming windows; INCONCLUSIVE iff load ≥3 during
  runs. "Load" = 1-min load average (the single-number convention of the
  PERF1/T2 briefs); all three load averages are nevertheless printed.
- **Headline answer:** a zero-work jitter floor **exists and is quantified**
  (isolated single frames of 59.5–61.8 ms at `jobs=0` in *every* run), and
  precisely because of it — plus one clean streaming-window breach — **`hitches==0`
  is not certifiable on this host**. Overall verdict is **FAIL-stated**
  (Walk 2), not certified. Details and per-run split in §5.

---

## 1. Preconditions

### 1.1 Host / display

Host `asus`, 4 cores (`nproc=4`), X11, `DISPLAY=:0` forced per run, 60 Hz
panel (vsync ceiling 60.0, runbook §5.3), repo
`/home/ltsber/minecraft-1.8.9-rust`.

### 1.2 No competitor cascade

Checked before **and** after every run (`pgrep -a -x cascade` — exact-comm,
because bare `pgrep -f cascade` self-matches the launching shell;
`pgrep -a -x cargo` / `-x golden_hash` before walk runs; `DISPLAY=:0 wmctrl -l`):

- `cascade` process: **none** before/after walk1, walk2, idle1.
- `cargo` / `golden_hash` process: **none** before walk1/walk2.
- `wmctrl -l` before/after every run listed only: `xfce4-panel`, `Desktop`,
  `plank`, `conky (asus)`, `Terminal`, `galculator`, Zen Browser — **no
  Cascade window** at any boundary. The sole Cascade winid resolved during
  each run was `0x5e00003` (single entry in the `xwininfo -root -tree` list,
  recorded in each harness JSON).

### 1.3 Load < 2 gate (waited for, not assumed)

At first check (19:01:31) load was 4.13/3.54/4.28 with io `some avg10=23.14%`
— **not run**. Polled every 15 s (load1 <2.0 AND io avg10 <10 AND no cascade
proc/window): 19:02:37 load1=2.54 io=3.64 → 19:02:52 2.20/3.57 →
19:03:07 **1.93/3.35 READY**. Per-run labels:

| Run | Load 1/5/15 before | io some avg10 before | Load1 max sampled during* | Load 1/5/15 after | io avg10 after |
|---|---|---|---|---|---|
| walk1 (19:03:13) | 1.78/2.93/3.98 | 3.46 | **2.30** | 1.77/2.67/3.79 | 8.43 |
| walk2 (19:04:58) | 1.38/2.54/3.73 | 6.01 | **2.20** | 1.89/2.45/3.59 | 8.73 |
| idle1 (19:06:43) | 1.83/2.41/3.56 | 5.84 | **2.36** | 2.41/2.47/3.51 | 8.50 |

\* harness `os.getloadavg()` every 5 s for the whole run (full sample lists in
the JSON logs). Between runs: walk1 load-after 1.77 (19:04:44) → walk2
load-before 1.38 (19:04:58) — rechecked <2, no contended marking needed.
**No run at any sampled point reached load1 ≥3** (before, during, or after),
so the INCONCLUSIVE clause never triggers (§5). The 5/15-min averages before
walk1/walk2 are decaying residue of the pre-wait period (2.93/3.98 etc.) and
are printed here rather than hidden; the 1-min series fell monotonically
into each run. io `some avg10` stayed single-digit before every run and
8.4–8.7 after (the runs' own chunk I/O).

### 1.4 Binary freshness — no rebuild

`play.rs` mtime **2026-12-14 18:16:58** (54,652 B) **predates**
`target/release/cascade` mtime **18:20:38** (7,106,320 B), so per brief
("rebuild if play.rs newer than binary") **no rebuild was performed**:

```
sha256(target/release/cascade) =
84d98173c8f18328e7fd1f0a53e29de945eddcc6fb8733eea84aed9624ed7c64
```

Streaming vars verified in landed code before §8 use (runbook §3 warning):
`play.rs:555-557` (`CASCADE_STREAM_JOBS` parse default 1, `CASCADE_STREAM_BUDGET=="1"`,
`CASCADE_STREAM_WALK=="1"`), stream line `:844`, settled line `:1039`.
`CASCADE_STREAM_JOBS` was **unset** in all three runs (harness explicitly
pops it) ⇒ default jobs=1.

### 1.5 Activation / run mechanics

Threaded-reader harness (`/tmp/opencode/perf2w2/harness2.py`, reader thread
timestamps every stderr line from spawn — runbook §6.1 method, no
`select()`+buffered `readline()`). On the atlas line (11–15 ms later) the
full §4.2 sequence: winid via `xwininfo -root -tree`, `wmctrl -i -a`,
`xdotool windowactivate --sync`, `windowfocus --sync`, `windowraise`,
`mousemove --window <winid> 640 360 click 1`, `key Tab`, `mousemove 700 400`.
Results recorded per-run in JSON (all exit 0 except walk1's `windowfocus`,
which returned 1 with an X `BadMatch`/`X_SetInputFocus` error; the window was
already activated by `wmctrl`/`windowactivate` and frames flowed for the
full 90 s — 43 windows — so activation was effective; reported as-is).
Timeout bounding is by harness SIGTERM at 90 s/60 s (game exit `-15` in JSON),
the python equivalent of `timeout …` (124); this is the normal end, not a
crash — `panic` count 0 in every run. Walk runs: `CASCADE_STREAM_BUDGET=1
CASCADE_STREAM_WALK=1 CASCADE_FPS_LOG=1`, timeout **90 s**.
Idle control: `BUDGET=1 FPS_LOG=1`, **no walk**, timeout **60 s**.

### 1.6 Window definitions (used in every table below)

Windows are 120-update probe windows (`cascade-fps:` + `cascade-stream:`
pairs, 43/walk run, 29/idle run). Scripted teleports at frames
180/420/660/900 fall in **w2/w4/w6/w8** (targets (1,0)/(2,0)/(3,3)/(6,3)).
**Post-teleport = w2+**; **w1 is excluded from all verdicts** (runbook §8.2:
startup fill burst lives there — w1 in these runs: max 167.6/138.2/138.5 ms,
7–9 hitches, 119 jobs; reported in tables for transparency, never counted).
*Streaming window* = post-teleport window with `jobs>0`; *idle window* =
post-teleport window with `jobs=0`. `hitches>50ms` = frames with raw >50 ms
in the window, so `max_ms>50` ⇔ `hitches≥1` in every window observed.

---

## 2. Two clean release walk runs (default jobs=1, 90 s)

### 2.1 Summary

| Run | Load1 before→max-during→after | Windows tot (post-tp) | Post-tp worst max_ms (overall) | Streaming w>0: n / worst / hitches | Idle w=0: n / worst / hitches | Teleport w2/w4/w6/w8 max_ms (hitches) |
|---|---|---|---|---|---|---|
| **walk1** 19:03 | 1.78 → 2.30 → 1.77 | 43 (42) | 60.9 (w30, **idle**) | 6 / **49.1** / **0** | 36 / 60.9 / 1 | 44.0 (0) / 46.4 (0) / 48.4 (0) / 49.1 (0) |
| **walk2** 19:04 | 1.38 → 2.20 → 1.89 | 43 (42) | 71.6 (w6, **streaming**) | 6 / **71.6** / **2** | 36 / 61.8 / 1 | 47.8 (0) / 42.8 (0) / **71.6 (2)** / 40.5 (0) |

FPS probe (excl. w1, informational — loaded grows 49→109 during walks):
walk1 median 59.1 (mean 58.56, min–max 53.4–60.1), walk2 median 59.1
(mean 58.65, 52.9–60.0). No panics, 5 settled lines each, trailing
`jobs=0` windows: **34 consecutive** (w10–w43) in both runs (≥2 required ✓).

### 2.2 Teleport windows

| Window (teleport) | walk1 max / hitch / jobs / stream_ms | walk2 max / hitch / jobs / stream_ms |
|---|---|---|
| w2 — @180 → (1,0) | 44.0 / 0 / 49 / 703.3 | 47.8 / 0 / 49 / 742.6 |
| w4 — @420 → (2,0) | 46.4 / 0 / 26 / 490.2 | 42.8 / 0 / 26 / 394.6 |
| w6 — @660 → (3,3) | 48.4 / 0 / 60 / **868.1** | **71.6 / 2 / 60 / 866.8** |
| w8 — @900 → (6,3) | 49.1 / 0 / 60 / 832.1 | 40.5 / 0 / 60 / 824.7 |

(w2's 49 jobs include the 23 spawn-fill reprepare jobs finishing at frame
142 plus the straight-cross set; stream_ms/jobs ≈14.4 ms in both w6 windows.)

### 2.3 All post-teleport streaming windows (`jobs>0`, 6 per run)

| Window | walk1 max / hitch / jobs / stream_ms | walk2 max / hitch / jobs / stream_ms |
|---|---|---|
| w2 | 44.0 / 0 / 49 / 703.3 | 47.8 / 0 / 49 / 742.6 |
| w4 | 46.4 / 0 / 26 / 490.2 | 42.8 / 0 / 26 / 394.6 |
| w6 | 48.4 / 0 / 60 / 868.1 | **71.6 / 2 / 60 / 866.8** |
| w7 (w6 spill) | 34.1 / 0 / 23 / 272.2 | 28.2 / 0 / 23 / 255.8 |
| w8 | 49.1 / 0 / 60 / 832.1 | 40.5 / 0 / 60 / 824.7 |
| w9 (w8 spill) | 28.6 / 0 / 8 / 107.2 | 34.5 / 0 / 8 / 111.6 |

Straight crosses settle inside their teleport window (no w3/w5 streaming);
diagonal/multi-chunk teleports spill one window (w7/w9). Raw walk2 w6 line:

```
cascade-stream: frames=120 max_ms=71.6 hitches>50ms=2 jobs=60 stream_ms=866.8 pending_gen=0 pending_prep=0 pending_reprep=23 loaded=88 prepared=88
```

### 2.4 Idle windows (`jobs=0`, post-teleport) per walk run

| Run | n idle windows | Worst max_ms | Hitch frames | Hitch windows (w, max, jobs, stream_ms) | Next-highest idle max |
|---|---|---|---|---|---|
| walk1 | 36 | 60.9 | 1 | (30, 60.9, 0, 0.2) | 46.0 (w22) |
| walk2 | 36 | 61.8 | 1 | (20, 61.8, 0, 0.2) | 43.6 (w38) |

Each walk run's *only* idle excursion is a single isolated frame ~15–18 ms
above the next-highest idle window. Raw lines:

```
walk1 w30: cascade-stream: frames=120 max_ms=60.9 hitches>50ms=1 jobs=0 stream_ms=0.2 pending_gen=0 pending_prep=0 pending_reprep=0 loaded=109 prepared=109
walk2 w20: cascade-stream: frames=120 max_ms=61.8 hitches>50ms=1 jobs=0 stream_ms=0.2 pending_gen=0 pending_prep=0 pending_reprep=0 loaded=109 prepared=109
```

### 2.5 Settled table (identical in both runs except stream_ms_total)

| Settle (centre) | at_frame | loaded/prepared | vertices_desired (oracle) | jobs_total (cum.) | stream_ms_total walk1 / walk2 |
|---|---|---|---|---|---|
| spawn (0,0) | 142 | 49/49 | 369012 ✓ | 142 | 2287.1 / 2225.2 |
| (1,0) tp@180 (+25f) | 205 | 56/56 | 326624 ✓ | 168 | 2684.4 / 2657.8 |
| (2,0) tp@420 (+25f) | 445 | 63/63 | 303104 ✓ | 194 | 3174.8 / 3052.5 |
| (3,3) tp@660 (+82f) | 742 | 88/88 | 276472 ✓ | 277 | 4315.1 / 4175.3 |
| (6,3) tp@900 (+67f) | 967 | 109/109 | 282072 ✓ | 345 | 5254.5 / 5111.6 |

All `vertices_desired`, `at_frame`, and cumulative `jobs_total` values match
the PERF1/T2 oracle **exactly** in both runs; settle correctness is not in
question — only the hitch/max bounds are.

---

## 3. Jitter-floor control: 60 s idle run (no walk)

`idle1` 19:06:43, release, default jobs, timeout 60 s, activated
winid=0x5e00003, no competitor (before/after checks §1.2), load1
1.83 → max-sampled 2.36 → 2.41, io avg10 5.84 → 8.50. Spawn fill settles at
`at_frame=142 … vertices_desired=369012 jobs_total=142` (the only settled
line); every fps window w2+ reads `loaded=49 prepared=49 vertices~=369012`
(comparability contract, runbook §5.4). FPS excl. w1: median **59.5**
(mean 59.46, min–max 58.1–60.2, n=28), avg_ms median 16.80.

`jobs>0` windows are only the spawn fill — w1 (138.5 ms, 8 hitches, 119 jobs,
excluded per §8.2) and w2 (32.0 ms, 0, 23 jobs, the frame-142 tail). The
settled zero-work population is w3–w29:

| Idle-control population | Count |
|---|---|
| `jobs=0` windows (w3–w29) | **27** |
| Windows with `max_ms>50` | **1** (w13) |
| Hitch frames (>50 ms) at `jobs=0` | **1** |
| Worst zero-work `max_ms` | **59.5 ms** (w13; next-highest 46.3, w17) |

Raw line: `cascade-stream: frames=120 max_ms=59.5 hitches>50ms=1 jobs=0
stream_ms=0.2 … loaded=49 prepared=49`. I.e. with **nothing streaming at
all** (0.2 ms of pump bookkeeping per window), one frame in 27 idle windows
(1 in 3,240 frames) still exceeded 50 ms, reaching 59.5 ms. **The idle floor
is positive in the control run itself.**

---

## 4. Combined floor quantification + streaming context

Zero-work (`jobs=0`) windows across all three runs, post-fill only
(walk w2+, idle w3+):

| Run | Zero-job windows | >50 ms windows | Values |
|---|---|---|---|
| walk1 idle | 36 | 1 | 60.9 |
| walk2 idle | 36 | 1 | 61.8 |
| idle1 control | 27 | 1 | 59.5 |
| **Combined** | **99** | **3 (3.0%)** | **59.5, 60.9, 61.8** |

Each zero-work excursion is exactly **one frame** (hitches=1 in the window),
and each run — 60 s or 90 s, walking or stationary — produced **exactly one**.
The excursions cluster at 59.5–61.8 ms (≈3.6× the 16.7 ms vsync frame,
+43–45 ms above baseline), well separated from the next-highest idle maxima
(43.6–46.3 ms in the same runs). As a consistency check (arithmetic, not a
model claim): a ~3% per-idle-window rate predicts ≈1.1 excursions per walk
run's 36 idle windows — observed 1, 1, and 1.

Streaming windows across both walk runs (12 total): worst 71.6 ms, 2 hitch
frames — **both in walk2 w6**, the heaviest streaming window (60 jobs,
866.8 ms stream). Context for w6 across all clean runs on this host
(T2/PERF1 figures are previously reported, not re-measured here):

| Run (clean, default jobs) | w6 max_ms / hitches | w6 jobs / stream_ms |
|---|---|---|
| T2 clean (load-before 1.50) | 53.0 / 1 | 60 / 847.7 |
| walk1 (this report) | 48.4 / 0 | 60 / 868.1 |
| walk2 (this report) | **71.6 / 2** | 60 / 866.8 |

**Evidence vs inference (kept separate).** *Evidence:* w6 streaming work is
nearly constant across runs (847.7–868.1 ms, always 60 jobs) while its
`max_ms` swings 48.4 → 71.6; a nominal streaming frame (16.7 ms vsync +
~14 ms prepare job ≈31 ms) cannot reach 71.6 ms from budgeted work alone;
zero-work excursions of +43–45 ms demonstrably occur on this host (§3–4).
*Inference (medium confidence):* walk2 w6 is most consistent with a host
excursion landing on the heaviest streaming window (w6 is also where T2's
sole streaming hitch occurred — the max-risk window where any extra latency
stacks onto 60 jobs). *But* causal attribution does not change the bound
verdict under the exact logic: the breach is in a streaming window and is
counted as such (§5). No evidence here exonerates the streaming path either —
w6 remains the window to watch.

---

## 5. Verdict — logic applied exactly

### 5.1 Per-run evaluation

| Run | (a) Streaming post-tp all ≤60? | (b) Every post-tp hitch only in idle windows? | FAIL clause triggered? | Load ≥3? |
|---|---|---|---|---|
| walk1 | **PASS** — worst 49.1 (w8), 0 streaming hitches | **PASS** — sole post-tp hitch w30 idle (60.9, jobs=0) | No | No (1.78→2.30→1.77) |
| walk2 | **FAIL** — w6 streaming **71.6 > 60** | **FAIL** — 2 hitches in w6 (jobs=60), not idle-only | **Yes, both:** >60 streaming *and* hitches=2 ≥2 in streaming windows | No (1.38→2.20→1.89) |
| idle1 (control) | n/a (no teleports; zero-work by design after w2) | n/a — floor measurement: 1/27 zero-job windows >50 | n/a | No (1.83→2.36→2.41) |

Strict original bound (`wave-01-perf2.md` §5.6.4: post-teleport
`hitches>50ms = 0`): **fails in all three runs** — walk1: 1 hitch (idle),
walk2: 3 hitches (2 streaming + 1 idle), idle1: 1 hitch (zero-work). Even
walk1, clean under the modulo clauses, misses strict `hitches==0` by the one
idle frame at `stream_ms=0.2`.

### 5.2 Certification statement (wording exactly as evidence supports)

> **FAIL-stated — NOT CERTIFIED.** Bounds are **not** certifiable on this
> host from these runs. Walk1 alone satisfies the modulo-jitter clauses
> (streaming worst 49.1 ms ≤60; its only post-teleport hitch is in a
> zero-job idle window, w30 60.9 ms) and would read "bounds met modulo
> measured host jitter floor" — the floor being 3 windows >50 ms among 99
> zero-job windows across the three runs (59.5 / 60.9 / 61.8 ms, one hitch
> frame each, next-highest idle maxima 43.6–46.3 ms). But Walk2, under clean
> conditions (load1 1.38 before, ≤2.20 sampled throughout, 1.89 after; no
> competitor process or window), breaches **both** clauses in teleport
> window w6 (71.6 ms >60, 2 hitches, jobs=60) and therefore triggers the
> FAIL clause twice over. INCONCLUSIVE does not apply to either walk run
> (load1 never ≥3). Independently of streaming, `hitches==0` strictly fails
> in every run including the zero-work idle control (59.5 ms at jobs=0), so
> on this host a certification of `hitches==0` is not achievable as stated —
> any future bound must either exclude/layout zero-job idle windows
> explicitly (walk1-style modulo wording, accepting that a jitter frame can
> still land in a streaming window as in walk2 w6) or be re-baselined with
> the measured ~60 ms zero-work excursion included.

### 5.3 Answer to the assigned question

There **is** a measurable host jitter floor: isolated single frames reaching
**59.5–61.8 ms at zero streaming work**, ~1 per run of 60–90 s (3/99 idle
windows, 3/11,880 idle frames), clustered tightly rather than as a smooth
tail. And `hitches==0` is **not certifiable** on this host: it failed in
3/3 of these runs, and in 1/2 walk runs the excursion (or whatever extra
latency) landed in a streaming teleport window and breached even the
modulo-jitter clauses. The streaming budget itself is not indicted by the
idle data — budgeted teleport windows were ≤49.1 ms with 0 hitches in walk1
and in 5/6 streaming windows of walk2 (vs legacy 300–900 ms in T2) — but the
bound as written (`max≤60`, `hitches=0`) cannot be certified here.

---

## 6. Startup progression (from walk1, threaded reader)

| Term (walk1) | Value |
|---|---|
| t_atlas (spawn → atlas line) | **0.203 s** (activation at 0.215 s, +12 ms) |
| t_first (spawn → first `cascade-fps:`) | **3.671 s** |
| First-window avg_ms (w1 fps line) | 28.70 ms (120 frames = 3.444 s) |
| **residual = t_first − t_atlas − 120·avg_ms/1000** | **0.024 s** |
| First settled line | t=4.098 s, `at_frame=142 … vertices_desired=369012 jobs_total=142` |

(3.671 − 0.203 − 3.444 = 0.0244 s.) w1 contains the budgeted fill, not a
synchronous burst: 119 jobs, stream_ms=1981.1, max 167.6 ms, 9 hitches
(excluded from verdicts per §8.2); the remaining 23 jobs finish in w2 at
frame 142. Post-I1 reading per runbook §6.2: the residual no longer isolates
a sync burst — near-zero residual + centre-only sync startup + progressive
fill to `at_frame=142` is the evidence.

**vs Wave-1 residual 1.18–1.27 s** (release, synchronous 49-chunk burst in
`PlayApp::new`): collapsed to **0.024 s** (~98% reduction).
**vs PERF1 residual 0.021 s**: agrees within 3 ms (same binary family;
walk2 as corroboration: t_atlas 0.152 s, t_first 3.232 s, w1 avg 25.49 ms →
residual 0.020 s; idle1: t_atlas 0.149 s). `t_atlas` itself (0.15–0.20 s
across the three runs) is filesystem luck under io avg10 3.5–6.0 and is
reported with its load label, not headlined (§6.2).

---

## 7. Bottom line

1. **Clean conditions were achieved and documented** (load1 <2 before every
   run, ≤2.36 sampled during, io single-digit before, no competitor cascade/
   cargo/window at any boundary) — these are not contended runs, and the
   INCONCLUSIVE clause does not fire.
2. **Settle correctness is perfect**: both walk runs reproduce the
   `at_frame` (142/205/445/742/967), `vertices_desired`, and `jobs_total`
   oracle exactly, with 34 trailing idle windows.
3. **Walk1 meets the modulo-jitter clauses** (streaming worst 49.1 ms, sole
   hitch idle-only); **Walk2 fails them in w6** (71.6 ms, 2 streaming
   hitches) — overall **FAIL-stated / not certified** under the exact logic.
4. **The jitter floor is real and quantified**: zero-work windows hit
   59.5–61.8 ms once per run (3/99 idle windows combined); strict
   `hitches==0` failed in 3/3 runs including the no-walk control. On this
   host that bound, as written, is not certifiable — the floor must be
   budgeted into any re-statement of it.
