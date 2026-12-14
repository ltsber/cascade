# Wave 2 — PERF1 measurement report (Perf Auditor 1, independent)

- **Role:** Perf Auditor 1 of Wave 2. Read-only code; this file is the only
  deliverable. No commit. Builds were **not** rebuilt: both binaries are
  newer than `crates/mc189-game/src/play.rs` (mtime 18:16:58), so no rebuild
  was required by the brief ("rebuild if play.rs newer than binary").
- **Procedure:** `docs/waves/wave-02-fps-runbook.md` verbatim — activation
  recipe §4.2 (full winid sequence; winid resolved **by elimination** against
  a pre-launch snapshot because T2 was running concurrently), parsing §5
  (window 1 excluded unconditionally), streaming §8, startup §6 threaded
  reader. All runs `DISPLAY=:0`, repo-root cwd, default seed
  `3364116392406593341` (bare invocation), real atlas
  (`local-assets/vanilla-1.8.9` in every run's atlas line).
- **Coordination with T2:** independent runs; T2's cascade windows were never
  touched (elimination-resolved winids, verify-before-launch `pgrep`). One
  overlap occurred anyway (T2 relaunched 9 s after my first idle launch —
  see idle_rel below); handled by wait/retry-once + honest labels. T2 logs
  in `/tmp/opencode/t2w2/` were read **after** my runs for comparison only.
- **Hosts/binaries (recorded per runbook §1.3/§9):** host `asus`, 4 cores,
  X11, `DISPLAY=:0`, 60 Hz panel (vsync ceiling 60.0 — §5.3).

| Binary | Path | sha256 (first 12) | Size (B) | mtime |
|---|---|---|---|---|
| release | `target/release/cascade` | `84d98173c8f1` | 7,106,320 | 2026-12-14 18:20:38 +0530 |
| debug | `target/debug/cascade` | `bb1e01b9f971` | 98,744,696 | 2026-12-14 18:29:10 +0530 |
| source | `crates/mc189-game/src/play.rs` | — | 54,652 | 2026-12-14 18:16:58 +0530 |

Both binaries postdate `play.rs` → **fresh, not stale** (§10.4 satisfied).
Streaming vars verified in code before §8 use (`play.rs:555-557` parse,
`:844` stream line, `:1039` settled line; `CASCADE_STREAM_JOBS` parse
`:330-339`: unset/garbage → 1, `0` → legacy, clamp 8).

Log directories: PERF1 `/tmp/opencode/perf1w2/` (`*.err`, `*.load.txt`),
startup `/tmp/opencode/perf1w2/startup_rel.json`, T2 comparison
`/tmp/opencode/t2w2/`.

---

## 1. Idle FPS (release, 60 s, `CASCADE_FPS_LOG=1`, activated)

Two attempts were made. The first overlapped T2's relaunch and is reported
as a contended duplicate, **excluded from the verdict**; the retry is the
evidence run.

| Run | Binary | Load 1-min before→after | io some avg10 before→after | Act. | Windows tot/excl. w1 | FPS median | FPS mean | FPS min–max | avg_ms median | loaded/prepared/vertices~ (w2+) |
|---|---|---|---|---|---|---|---|---|---|---|
| idle_rel (18:35:23) | release | 2.15 → 2.41 | 8.41 → 15.02 | activated winid=0x5e00003 | 22/21 | 44.1 | 46.83 | 42.5–60.1 | 22.69 | 49/49/369012 |
| **idle_rel2 (18:38:48)** | release | 3.30 → 4.33 | 6.28 → 8.08 | activated winid=0x5e00003 | 29/**28** | **59.95** | 59.72 | 57.2–60.3 | 16.69 | 49/49/369012 |

- **idle_rel is CONTENDED and must not be averaged.** T2's
  `p1_rel_default_rep` (pid 503117) launched at 18:35:33, ~9 s after mine.
  My windows decay monotonically from the overlap onward (w2 58.7, w3 60.1,
  w4 59.5 ≈ clean; w5 53.7 → … → w22 42.5) — two cascades on 4 cores + HDD.
  The three pre-overlap windows agree with idle_rel2, which is the
  contamination signature, not a game regression.
- **idle_rel2 had no competitor cascade/cargo process at any point**
  (`cascade_proc_before: none`; no new T2 files after 18:37:03). Its
  1-min load labels (3.30 → 4.33) are residue of my own just-finished
  streaming run plus other-agent/Xorg activity (`ps`: opencode, Xorg,
  snip); io pressure stayed low (6.28 → 8.08). Labelled **clean-ish** per
  brief Task 1, with the load numbers stated rather than hidden.
- **Comparability (§5.4): confirmed.** Every window 2+ in both runs reads
  `loaded_chunks=49 prepared_chunks=49 vertices~=369012` exactly (the sole
  exception is window 1, `vertices~=512872` during spawn fill — excluded
  per §5.2). Median 59.95 sits inside the Wave-1 PERF2 band (59.9/60.0,
  §5.5) and avg_ms median 16.69 ms is at the 60 Hz ceiling (§5.3): **no
  settled-state tax from the streaming rework**. Window count 28 ≥ 5 ✓.
  (One aborted launch at 18:33:54, exit 127 from a bad script arg order,
  created no window and produced no data; superseded by idle_rel.)

**Verdict T1: PASS** — idle release median 59.95 (mean 59.72) vs Wave-1
59.9/60.0, comparability contract met in every settled window.

## 2. Streaming bounds (release, 90 s, default jobs=1)

`CASCADE_STREAM_BUDGET=1 CASCADE_STREAM_WALK=1 CASCADE_FPS_LOG=1`,
`CASCADE_STREAM_JOBS` **unset** (= budgeted 1, C2). Run 18:37:06–18:38:36,
activated winid=0x5e00003 by elimination; **no competitor cascade during
the run** (`cascade_proc_before: none`, T2 quiescent 18:37:03–18:38:36+).

| Run | Load 1-min before→after | io some avg10 before→after | Windows | Post-teleport worst max_ms | Post-tp hitches>50 total | Teleport windows w2/w4/w6/w8 max_ms (hitches) |
|---|---|---|---|---|---|---|
| stream_rel (PERF1) | 3.20 → 2.41 | 8.30 → 8.97 | 43 | 55.8 | 1 | 38.0 (0) / 41.0 (0) / 44.6 (0) / 35.0 (0) |

Post-teleport = windows 2+ (teleports at frames 180/420/660/900 fall in
w2/w4/w6/w8); window 1 (startup fill, max 142.3 ms, 7 hitches, 119 jobs)
excluded per §8.2. The single post-teleport hitch is **window 32, an idle
settled window with `jobs=0`** (`max_ms=55.8 hitches=1 jobs=0
stream_ms=0.2`): one system-excursion frame, not streaming work. Every
window containing streaming jobs stayed ≤ 44.6 ms with 0 hitches.

### Settled lines vs oracle (budgeted, jobs_total is post-C5-fix actual)

| Settle | at_frame | loaded/prepared | vertices_desired | oracle | jobs_total (cum.) | stream_ms_total |
|---|---|---|---|---|---|---|
| spawn (0,0) | 142 | 49/49 | 369012 | 369012 ✓ | 142 | 2230.4 |
| (1,0) tp@180 | 205 | 56/56 | 326624 | 326624 ✓ | 168 | 2626.5 |
| (2,0) tp@420 | 445 | 63/63 | 303104 | 303104 ✓ | 194 | 3020.1 |
| (3,3) tp@660 | 742 | 88/88 | 276472 | 276472 ✓ | 277 | 4147.5 |
| (6,3) tp@900 | 967 | 109/109 | 282072 | 282072 ✓ | 345 | 5076.2 |

All five `vertices_desired` match the brief oracle **exactly**; final
`loaded/prepared` 109/109; tail windows show `jobs=0` idle ×2+ ✓ (§8.2
settle correctness). Settle latencies: straight crosses 25 frames
(180→205, 420→445 — inside the PERF2 §8.2 "explain if >30" note),
diagonal-ish 82 frames, multi-chunk 67 frames. Per-segment jobs:
142 / +26 / +26 / +83 / +68.

**Verdict T2 (vs PERF2 §5.6.4, rel max ≤ 60, hitches = 0):
INCONCLUSIVE-contended (not a pass), bounds met on the strict data
reading.** Honesty per brief rule: `load_before=3.20 ≥ 3`, so the run
cannot be labelled PASS even though (a) no competitor process ran during
it and load decayed to 2.41, (b) the max bound holds everywhere
post-teleport (55.8 ≤ 60; teleport windows ≤ 44.6), and (c) the strict
hitches=0 bound fails by exactly one frame — in an idle `jobs=0` window.
Corroboration from T2's independent clean run below shows the identical
pattern, so the residual risk is system single-frame excursions
(51–56 ms), not the streaming budget.

### Cross-check vs T2 logs (same binary, read after my runs)

| T2 run | Mode | Load before→after | Post-tp worst max_ms | Post-tp hitches | Notes |
|---|---|---|---|---|---|
| p1_rel_default (18:32) | budgeted default | 1.50 → 2.63 | 53.0 | 2 (w6 tp-window 53.0 ms ×1 + w31 idle 51.0 ×1) | **independently clean**; teleport maxes 46.1/27.4/53.0/42.3 |
| p1_rel_legacy0 (18:33) | `JOBS=0` legacy | 2.31 → 2.08 | 896.9 | 5 (1 per tp window + w41 idle) | probe validation: straight crosses 369.9/329.1 ms single frames (≥200 predicted ✓), diagonal 896.9, multi 757.6; w1 drain 2257.9 ms |
| p1_rel_default_rep (18:35) | budgeted (overlapped my idle_rel) | 2.21 → 3.20 | 88.3 | 25 | competitor-contended both ways; do not use for bounds |

Settled correctness cross-validates perfectly: all budgeted runs (PERF1
rel, PERF1 dbg §4, T2 default, T2 rep) converge to the **identical**
`vertices_desired` sequence (369012/326624/303104/276472/282072), identical
`at_frame` sequence (142/205/445/742/967), and identical cumulative
`jobs_total` (142/168/194/277/345) — budgeting changes timing only.
Legacy (`jobs=0`) settles synchronously at the teleport frame itself
(at_frame 180/420/660/900) with final-centre `vertices_desired=282072`
equal to budgeted ✓ (§8.2), though its intermediate settles read +32
vertices higher (326656/303136/276504) — reported as observed; final-centre
equality is the §8.2 criterion and it holds.

## 3. Startup progression (release, threaded reader per §6)

Harness: `/tmp/perf_audit2/harness.py` (reader thread, atlas-triggered
§4.2 activation; patched only to add `CASCADE_STREAM_BUDGET=1` so the
settled line appears), 30 s, winid 0x5e00003, no competitor proc/cargo at
launch. Load before 5.17/3.67/4.26, io some avg10 6.07 (other-agent
activity; no cascade competitor).

| Term | Value |
|---|---|
| t_atlas (spawn → atlas line) | **0.165 s** |
| activation t | 0.180 s |
| t_first (spawn → first `cascade-fps:`) | **3.253 s** |
| first-window avg_ms | 25.56 ms (120 frames = 3.067 s; w1: 119 jobs, max 152.4 ms) |
| residual = t_first − t_atlas − 120·avg_ms/1000 | **0.021 s** |
| first settled line | `at_frame=142 … vertices_desired=369012 jobs_total=142` at t≈3.735 s |

**vs Wave-1 residual 1.18–1.27 s (release, synchronous 49-chunk burst in
`PlayApp::new`): collapsed to 0.021 s (~98% reduction).** The §6.2
post-I1 reading applies — the old residual formula no longer isolates a
sync burst because window 1 now *contains* the budgeted fill (119 jobs,
stream_ms 1793.5 ms in-window; +23 reprepare jobs finishing at frame 142
in window 2). The near-zero residual is exactly the centre-chunk-only
synchronous startup the brief predicts, and the settled evidence matches:
`at_frame=142` (same in every budgeted run measured), queue drain visible
as window-2's 23 jobs. Player-visible first frame ≈ t_atlas + residual ≈
0.19 s after spawn (activation permitting), vs Wave-1 ≈1.4 s clean.

**Verdict T3: PASS (design term collapsed as predicted)** — t_atlas is
filesystem luck (§6.2) and is reported with its load label, not headlined;
residual 0.021 s vs 1.18–1.27 s and settled at_frame 142 are the evidence.

## 4. Debug spot-check (debug, 180 s, same streaming env)

Ran because no competitor cascade was present; labelled honestly below —
load was heavy throughout (other agents), so hitch bounds are
contended regardless of the game.

| Run | Load 1-min before→after | io some avg10 before→after | Windows | Post-tp worst max_ms | ≥500 ms frames | Teleport w2/w4/w6/w8 max_ms |
|---|---|---|---|---|---|---|
| stream_dbg (PERF1) | 7.75 → 11.15 | 5.88 → 9.36 | 70 | 301.0 | none | 232.3 / 197.7 / 212.0 / 301.0 |

Settled lines identical to release (same at_frame/jobs_total sequence;
`vertices_desired` = oracle at all five centres ✓; final stream_ms_total
35821.4 ms vs release 5076.2 ms, ~7×). Post-tp hitches>50 total 222 —
expected in debug (each prepare job ≈116 ms inherently exceeds 50 ms);
the debug bound is carried by max_ms (§8.2).

**Verdict T4: INCONCLUSIVE-contended.** Debug bound (≤250, none ≥500)
fails on one window (w8 multi-chunk teleport, 301.0 ms) under load
7.75→11.15 with no competitor *window* but heavy system load; "none ≥500"
holds. Settle correctness passes (load-independent). A clean re-run in a
quiet window is needed to pass/fail the 250 ms bound — not claimed here.

## 5. Comparison vs Wave-1 (PERF1/PERF2)

| Metric | Wave-1 reference | Wave-2 PERF1 (this report) | Reading |
|---|---|---|---|
| Idle release median (excl. w1) | 59.9 / 60.0 (PERF2 ×2); 59.6 (PERF1 recomputed) | **59.95** (idle_rel2, clean-ish) | unchanged; at vsync ceiling; no settled-state tax |
| Idle debug median | 58.6 (PERF2); 58.1 (PERF1) | not re-measured (optional spot was streaming-shaped, §4) | — |
| Settled idle state | 49/49/369012 every window | 49/49/369012 every w2+ ✓ (w1 transient 512872 excluded) | comparability contract holds |
| Startup sync term (release) | residual 1.18–1.27 s (49-chunk sync burst) | **0.021 s** + budgeted fill to at_frame 142 | centre-only sync confirmed; burst is now progressive |
| t_atlas (release, clean) | ~0.2–0.5 s expected (0.19 s best observed) | 0.165 s (load 5.17, io 6.07) | within clean band; IO luck, not headlined |
| Straight-cross hitch (legacy) | predicted ≈284 ms single frame (PERF2 §8.3, unmeasured) | T2 legacy0: 369.9 / 329.1 ms single frames | prediction validated (same order); probe trustworthy |
| Budgeted teleport max_ms (release) | bound ≤60, predicted added ≈16–18 ms/job | teleport windows ≤44.6 ms (PERF1), ≤53.0 ms (T2 clean); worst post-tp 55.8 idle-window | bound met where streaming works; residual 51–56 ms system excursions remain (both auditors) |
| Budgeted debug max_ms | bound ≤250, none ≥500 | 301.0 worst (contended, load 7.75→11.15); none ≥500 | inconclusive-contended; clean re-run needed |

**Bottom line:** the streaming rework delivers its two design claims in
independent measurement — (1) no settled-state FPS tax (59.95 vs
59.9/60.0) and startup sync-work collapse (1.18–1.27 s → 0.021 s, fill
visible to at_frame 142); (2) budgeted streaming removes the legacy
300–900 ms teleport hitches (all teleport windows ≤53.0 ms across both
clean release runs, settled meshes bit-identical to oracle and to legacy
at the final centre). The strict release hitch bound (hitches=0) is
missed by single idle-window system frames (55.8 ms PERF1 / 51–53 ms T2)
in both independent runs, and my headline streaming run carries
load_before 3.20 — hence INCONCLUSIVE-contended per the brief's honesty
rule rather than PASS, with T2's load-1.50 run as the cleanest existing
evidence. Debug bounds remain unproven under load.
