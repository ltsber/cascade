# Wave 1 — Perf Auditor 2 (PERF2): independent repeat + streaming-budget design

- **Role:** Perf Auditor 2 of Wave 1 (independent repeat of PERF1 + Wave-2 design input).
  This file is the **only** repo file created by PERF2. No code was edited, nothing committed.
- **Date:** 2026-12-14, 16:17–16:32 IST (+05:30). Machine: 4 cores (`nproc=4`), X11 session
  (`XDG_SESSION_TYPE=x11`, `DISPLAY=:0.0` in shell env; runs forced `DISPLAY=:0`).
- **Constraints honoured:** cargo only via `cargo run --offline -j2` with
  `CARGO_BUILD_JOBS=2`, `TMPDIR=/home/ltsber/.cache/mc189-tmp`; the game binaries were the
  existing `target/release/cascade` / `target/debug/cascade` builds (no rebuild of the game
  was requested or performed). Raw logs: `/tmp/perf_audit2/` (this run), PERF1 logs:
  `/tmp/perf_audit1/` (recomputed, see §2.3 — not taken on faith).
- **Source state measured:** `crates/mc189-game/src/play.rs` (mtime 15:59:56),
  `crates/mc189-render/src/glow_renderer.rs` (15:24), `mesher.rs` (15:46),
  `crates/mc189-worldgen/examples/golden_hash.rs` (16:04). Golden binaries rebuilt/verified
  by cargo at measurement time (16:30).

## Executive verdicts

| # | Question | PERF2 verdict |
|---|---|---|
| 1 | Release idle FPS (49 chunks, `cascade-fps` probe) | **Agree with PERF1.** Fresh activated runs: median (excl. window 1) **59.9** and **60.0** FPS vs PERF1 recomputed **59.6** (90 s run) / 59.9 (35 s run). Difference ≤0.4 FPS, explained by falling contention. 60 Hz vsync ceiling confirmed. |
| 1b | Debug idle FPS | **Agree.** PERF2 activated debug run median **58.6** vs PERF1 **58.1** (150 s run). |
| 2 | Startup to first frame | Atlas-line time ranges **0.19 s → 38 s** across runs (IO-pressure dominated); once atlas prints, synchronous post-atlas work (49-chunk gen+light+mesh+upload in `PlayApp::new`) is **~1.2 s release / ~7.9 s debug** when the machine is comparatively clean. Load/IO contention, not code, dominates the variance. |
| 2b | New finding: unfocused window stall | A literally-launched window can sit **mapped but frameless** (>120 s observed) until synthetic click/key input. PERF1 also hit partial versions of this (one 60 s run: atlas at 38.4 s, zero fps windows). All PERF2 FPS medians below use an explicit activation+click harness (§1.2); literal no-activation runs are reported separately, not hidden. |
| 3 | Border-crossing hitch hypothesis | **Supported by arithmetic, not directly observed** (no teleport input exists in the client today). Current synchronous `ensure_chunks` costs an estimated **~0.28–0.31 s (release) / ~1.9 s (debug) per straight border cross**, ~0.53 s / ~3.6 s diagonal, ~1.2 s / ~7.9 s teleport-to-fresh. §5 designs a per-frame streaming budget and a probe to measure this for real in Wave 2. |
| 4 | Debug vs release bit-identical (`golden_hash`, seed 42, radius 2) | **CONFIRMED identical.** `diff` empty, both stdout SHA-256 `5cf47cace9a2a4c00f7f1bf77a0080a0ba54b83747795997e0d7cf36a3d758d8` (25 hashes). |

---

## 1. Methods, environment, and the activation caveat

### 1.1 Contention timeline (measured, not assumed)

`uptime` load (1/5/15 min) and `/proc/pressure/io` were sampled around every run:

| Time (IST) | Load average | Context |
|---|---|---|
| 16:17 | 8.20, 10.29, 11.13 | Start. Another agent's `golden_hash --seeds 0..9999 --radius 0` (debug) burning ~1 core; a `git add -n -A` in D-state from 16:16. |
| 16:18–16:19 | 13.2–14.3 (1-min) | IO pressure extreme: `io some avg10=96.8%`, `full avg10=77%` at 16:23 sample. |
| 16:24 | 9.71, 11.39, 11.49 | `git add` still D-state. |
| 16:28 (harness A) | 6.97, 9.14, 10.57 | Falling. |
| 16:29 (harness B / 30 s) | 5.66 / 5.26, ~8, ~10 | Falling. |
| 16:30 (golden) | 4.33, 7.32, 9.69 | Cleanest PERF2 window. |

Load here is inflated by D-state IO (never-evicting store walkers, `git add -n -A` over a
multi-GB `target/`, local search indexing), which is exactly the regime PERF1 reported
("load 10–13"). Startup/FPS numbers taken at 16:17–16:23 are therefore **not** comparable
to clean-machine numbers; §2–§3 label every run with its load context. The 16:28–16:31
runs are the cleanest available and are marked as such.

### 1.2 Activation caveat (load-bearing for reproducing any FPS number)

The literal Task-1 command — `DISPLAY=:0 CASCADE_FPS_LOG=1 timeout 40 ./target/release/cascade`
from repo root — produced **zero `cascade-fps` windows in 40 s** (atlas line present,
exit 124, load 8.2/10.3/11.1). Diagnostics (file-redirected stderr, `/proc/<pid>/stat`
sampling in `/tmp/perf_audit2/diag_run.py`):

- Window `Cascade (1.8.9 playable slice)` 1280×720 maps by ~10 s; process spends early
  life in D-state (`folio_wait_bit_common`, `__ext4_find_entry`) under IO pressure.
- After atlas (~20–25 s in that run) CPU time nearly flats (1.13 s @40 s → 1.18 s @60 s),
  state `S` in `poll_schedule_timeout`: the eframe loop is asleep, **no frames**, despite
  `ctx.request_repaint()` at the top of `update()` (`play.rs:593`).
- `wmctrl -a` by name (rc 0) plus failed `xdotool search --name` clicks: still **zero
  frames in 121 s** (`diag_focus.py`).
- Full sequence — `wmctrl -i -a <winid>`, `xdotool windowactivate/windowfocus/windowraise`,
  `xdotool mousemove --window <id> 640 360 click 1`, `xdotool key --window <id> Tab`,
  root `mousemove 700 400` (all rc 0): **frames start within seconds** (`diag_focus.py` § →
  `diag_focus2_err.txt`: 18.7 FPS first window, then 58.5–60.0). Note the window already
  reported as the active window (`xdotool getactivewindow` → Cascade) *before* the click
  sequence in that run, so "no focus" is not a sufficient explanation; empirically the
  click/key events are what wake the loop in this WM state. Mechanism confidence: **medium**
  (single A/B pair; v1 lacked the successful click, v2 had it). Phenomenon confidence: **high**
  (40 s file run, 60 s file diag, 121 s focus-by-name run, 45 s debug file run — all zero
  post-atlas windows without the click).

PERF1 hit the same phenomenon partially: `run_release_raw_60.txt` shows atlas at 38.44 s
with zero fps windows in 60 s, and `run_release_35b.txt` shows no atlas at all in 35 s —
while their `ts`-prefixed runs ticked at 60 FPS. Their activation method is not recorded;
presumably their window received input/expose events ours did not.

**Consequence for method:** every PERF2 FPS/startup median below from §2.1 onward uses
`/tmp/perf_audit2/harness.py`, which (a) timestamps stderr lines from a reader thread
(monotonic clock at `readline` return, ≤0.25 s poll granularity), (b) on seeing the atlas
line performs exactly the v2 activation+click sequence above, (c) runs to the stated
timeout. The click is the normal "CLICK TO CAPTURE MOUSE" the HUD itself solicits
(`play.rs:848`); it is consumed as the capture click (`can_act` is false on that frame,
`play.rs:732`), so it edits nothing. Literal no-activation results are kept in §2.2/§3
and are **not** averaged into any median.

A discarded method, for the record: the first python wrapper used `select()` +
buffered-text `readline()`, which can miss already-buffered pipe data; its
"no atlas in 30 s" result (`startup_timed_30.txt`) is a wrapper artifact and is **not**
used as process-state evidence anywhere below. The threaded-reader harness supersedes it.

### 1.3 Probe semantics (what the numbers mean)

`cascade-fps` lines are emitted by `play.rs:602-632` every 120 `update()` calls when
`CASCADE_FPS_LOG=1`: `fps = 120 / Σ raw frame seconds`, `avg_ms = Σ/120`, plus
`loaded_chunks = store.len()`, `prepared_chunks = prepared.len()`, and
`vertices~` = Σ over `prepared` of CPU-mesh vertex counts across the 4 layers
(`renderer.chunk_meshes(pos)`, `glow_renderer.rs:416-418`). All PERF2 activated runs:
**loaded=49, prepared=49, vertices~369012 in every window** (radius 3 ⇒ 7×7, `play.rs:26`),
identical to PERF1. Windows are wall-clock frame intervals, so on a vsync'd 60 Hz display
the floor is avg_ms ≈ 16.67 / fps ≈ 60.0 regardless of CPU headroom — idle FPS is
**ceiling-bound** and cannot show CPU headroom; it can only show excursions below the ceiling.

---

## 2. Task 1 — independent FPS repeat

### 2.1 Fresh runs (activated harness)

| Run | Binary | Timeout | Load before (1/5/15) | Windows | Median excl. w1 | Mean excl. w1 | Min–max excl. w1 | avg_ms median excl. w1 | First window |
|---|---|---|---|---|---|---|---|---|---|
| `harness40_a` | release | 40 s | 6.97/9.14/10.57 | 18 | **59.9** | 59.64 | 57.4–60.5 | 16.68 | 51.1 |
| `harness40_b` | release | 40 s | 5.66/8.54/10.30 | 19 | **60.0** | 59.82 | 59.0–60.1 | 16.67 | 52.6 |
| `harness30` (Task-2 run, also an FPS sample) | release | 30 s | 5.26/8.04/10.05 | 14 | **59.9** | 59.58 | 57.5–60.2 | 16.69 | 51.7 |
| `harness_debug40` (supplementary) | debug | 40 s | (16:31, ~5.9/7.0/9.4 after) | 14 | **58.6** | 58.25 | 56.2–59.5 | 17.08 | 33.9 |

Full window lists: Appendix A. Every window in every run: `loaded_chunks=49
prepared_chunks=49 vertices~369012`.

Reading: release medians sit **0.3–0.4 FPS above** PERF1's best recomputed values (next
table) with tighter spread (sd 0.33–0.68 vs PERF1 1.47–1.70), consistent with the lower
load/IO pressure at 16:28–16:30. The bulk of windows print exactly 60.0/60.1 with
avg_ms 16.66–16.67 — textbook vsync quantisation. Occasional 60.2–60.5 values show the
probe's raw-seconds arithmetic can read fractionally above the true refresh rate; treat
60.0 as the ceiling. Debug median 58.6 (avg_ms 17.08) sits just below the ceiling: debug
frame CPU occasionally overruns vsync, exactly PERF1's picture. First windows are always
depressed (51–53 release, 33.9 debug, 18.7 in the diag discovery run) — they contain the
first frames after the synchronous startup burst; medians exclude them per the brief.

### 2.2 Literal (no-activation) runs — reported, not discarded

| Run | Timeout | Post-atlas fps windows | Note |
|---|---|---|---|
| release, direct file redirect (Task 1 literal) | 40 s | **0** (atlas present) | §1.2. |
| release, diag file+`/proc` sampling | 60 s | **0** | CPU flat after atlas. |
| release, wmctrl-by-name only | 121 s | **0** | Click attempts failed (name-regex). |
| debug, direct file redirect | 45 s | **0** (atlas present) | Same stall, debug binary. |
| release, `diag_focus2` (click+Tab) | ~25 s | 5 (18.7, 58.5, 60.0, 57.5, 59.7) | Discovery run; median excl. w1 = 59.1. |

### 2.3 PERF1 numbers, independently recomputed from `/tmp/perf_audit1/`

Recomputed with the same excl.-first-window median definition (raw grep over their logs,
not their summary):

| PERF1 log | Windows | Median excl. w1 | Mean excl. w1 | Min–max excl. w1 |
|---|---|---|---|---|
| `run_release_90.txt` | 32 | 59.6 | 58.91 | 53.4–60.1 |
| `run_release_35c1.txt` | 8 | 59.9 | 59.20 | 56.2–60.1 |
| `run_debug_150.txt` | 59 | 58.1 | 57.56 | 48.3–60.0 |
| `run_debug_35b.txt` | 5 | 58.05 | 58.20 | 57.1–59.6 |

**Agree/disagree:** PERF1's headline claims (release median ≈59.7, debug ≈58.1, vsync
ceiling at 60 Hz under load 10–13 contention) are **confirmed within noise**. PERF2's
release medians are 0.3–0.4 FPS higher with smaller spread; the load/IO timelines
(§1.1) fully explain the direction (PERF1 ran at sustained load 10–13 with ts-run first
windows as low as 25.0 FPS; PERF2's activated runs ran as load fell 7→5). Nothing in the
repeat suggests a regression or improvement in the game code between the two audits —
the binaries measured are the same build lineage (release 15:59, debug rebuilt 16:14;
`play.rs` mtime 15:59:56). **Confidence: high** that idle release FPS is vsync-capped at
~60 and debug sits ~1–2 FPS below it under contention.

### 2.4 Worldgen timings (independent spot-check, seed 42 radius 2, cargo)

From the Task-4 runs (§4), per-chunk `elapsed_ms` on stderr (n=25 each):

| Profile | PERF2 seed 42 r2 median | mean | min–max | PERF1 (3 seeds × r2, n=75) median | mean |
|---|---|---|---|---|---|
| debug | 44.00 ms | 45.25 ms | 41.4–70.2 | 44.14 ms | 47.60 ms |
| release | 7.84 ms | 8.49 ms | 7.5–11.1 | 8.00 ms | 8.73 ms |

**Agree.** PERF2's single-seed debug mean is ~5% below PERF1's 3-seed mean (one 70 ms
outlier chunk included; without it ≈44.3 ms) — well within contention noise.
`generator new` cost: 2.96 ms debug / 0.19 ms release (PERF1: ~2.3 / ~0.15). These are
generation+hash costs only; they exclude `light_chunk` (`play.rs:303-313`), which runs
per chunk in-game between generation and meshing (§5.2 accounts for it inside the
mesh/upload residual).

---

## 3. Task 2 — startup timing (process start → atlas → first cascade-fps)

Method: `harness.py` threaded reader (§1.2), monotonic timestamps from spawn.
"Atlas time" = timestamp of `cascade play: atlas built from local-assets/vanilla-1.8.9`
(`play.rs:281`). Note what precedes it in `PlayApp::new` (`play.rs:471-487`):
`GlowRenderer::new_from_eframe` (GL context + shader compile), then `load_atlas()`
(reads hundreds of asset files), *then* `ensure_chunks(0,0)` synchronously generates +
lights + meshes + uploads all 49 chunks before the first frame can draw. So:

```
t_atlas  = process start → GL init + atlas build      (IO-dominated)
t_first  = t_atlas + [49×(gen+light+mesh+upload) synchronous] + [120 frames]
residual = t_first − t_atlas − (120 × first-window avg_ms)   ≈ synchronous chunk work
```

### 3.1 All timed runs

| Run | Load before | t_atlas | t_first cascade-fps | First window avg_ms | Residual (sync chunk work, est.) |
|---|---|---|---|---|---|
| PERF2 `harness40_a` (release) | 6.97/9.14/10.57 | 2.506 s | 6.120 s | 19.56 | **1.27 s** |
| PERF2 `harness40_b` (release) | 5.66/8.54/10.30 | 0.241 s | 3.705 s | 19.03 | **1.18 s** |
| PERF2 `harness30` (release, Task-2 run) | 5.26/8.04/10.05 | **0.187 s** | **3.754 s** | 19.36 | **1.24 s** |
| PERF2 `harness_debug40` (debug) | ~5.9 falling | 0.649 s | 12.106 s | 29.48 | **7.92 s** |
| PERF2 diag (no activation) | 12.1/11.8/11.6 | between 15–25 s | never (60 s) | — | — |
| PERF1 `run_release_90` (`ts`) | load 10–13 era | 21.05 s | 26.00 s | 27.76 (w1) | ~1.6 s (noisier first window) |
| PERF1 `run_release_ts2_60` (`ts`) | — | 10.02 s | 15.71 s | 39.17 (w1) | ~1.0 s |
| PERF1 `run_debug_150` (`ts`) | — | 17.53 s | 28.20 s | 22.86 (w1) | ~7.9 s |
| PERF1 `run_release_raw_60` (`ts`) | — | 38.44 s | never in 60 s | — | stall (§1.2) |

Task-2 headline (the dedicated 30 s run, `harness30`): **atlas at 0.187 s, first
cascade-fps at 3.754 s** at load 5.26/8.04/10.05 — but the atlas component of that
decomposes wildly across otherwise identical runs (0.19 / 0.24 / 2.51 / ~10 / 21 / 38 s).
Atlas build is a filesystem read of the asset tree; under the IO pressure documented in
§1.1 it is unbounded for practical purposes. The **post-atlas synchronous chunk burst is
the stable, design-relevant term**: 1.18–1.27 s release, 7.92 s debug, agreeing with
PERF1's ts-run residuals (~1.0–1.6 s / ~7.9 s). Residual-method caveats (confidence
**medium-high** for the totals, **medium** for the per-chunk split in §5.2): the first
120 frames may include a few slow early frames (first-draw shader/buffer warm-up),
which inflates the subtracted term and *under*estimates the residual slightly; activation
click is queued while `new()` is still running, so it adds no frame delay.

**Clean-machine expectation (extrapolation, low-medium confidence):** atlas ≈0.2–0.5 s
(cache-warm, as in `harness30`/`harness40_b`), first fps ≈3.7 s release / ≈12 s debug,
of which ~2.3 s (release) is simply the probe's first 120 vsync frames. The game itself
draws its first frame at ≈1.4 s release / ≈8.6 s debug (atlas + residual), i.e. the
*player-visible* startup delay is the synchronous 49-chunk burst, precisely PERF1's
"startup synchronous 49-chunk gen in `PlayApp::new`" finding — confirmed.

---

## 4. Task 4 — bit-identical check (debug vs release `golden_hash`, seed 42 radius 2)

Commands (run by PERF2, 16:30 IST, load 4.33–9.69 falling):

```
TMPDIR=/home/ltsber/.cache/mc189-tmp CARGO_BUILD_JOBS=2 cargo run --offline -j2 \
  -p mc189-worldgen --example golden_hash -- --seeds 42 --radius 2
TMPDIR=/home/ltsber/.cache/mc189-tmp CARGO_BUILD_JOBS=2 cargo run --offline -j2 \
  -p mc189-worldgen --release --example golden_hash -- --seeds 42 --radius 2
```

Result: both exit 0; stdout `diff` **empty**; SHA-256 of both stdout files
`5cf47cace9a2a4c00f7f1bf77a0080a0ba54b83747795997e0d7cf36a3d758d8`. All 25 hashes
(radius 2 ⇒ 5×5) identical across profiles, and identical to PERF1's recorded seed-42
rows (Appendix B). **Verdict: bit-identical confirmed.** (This exercises generation +
FNV-1a hashing only — `golden_hash.rs` is an example binary and changes no library
behaviour; it does not by itself prove mesh/upload determinism, which §5.6's settle
check covers.)

---

## 5. Design (§): per-frame streaming budget for Wave 2

Everything in this section is a **spec for the Wave-2 implementer**, derived from the
current `play.rs` code as measured. No code was written by PERF2. File/line refs are to
the tree as of 2026-12-14 16:30 IST.

### 5.1 Current code map (where the work happens)

| Site | What | Cost centre |
|---|---|---|
| `PlayApp::new` `play.rs:481-487` | `ensure_chunks(…, ChunkPos(0,0))` — all 49 chunks, synchronous, before first frame | startup freeze (§3) |
| `update()` `play.rs:722-728` | `ensure_chunks(…, pc)` every frame; early-returns if square fully loaded | border-cross freeze |
| `ensure_chunks` `play.rs:328-375` | (1) collect missing in 7×7; (2) per missing: `gen.generate_chunk` + `light_chunk` + `store.insert_chunk` + push `prepared`; (3) `prepare_chunk_at` each missing; (4) collect loaded non-missing 8-neighbours of missing (`affected`); (5) `prepare_chunk_at` each affected | phases 2–5 are the hitch |
| `prepare_chunk_at` `play.rs:315-322` / `PlayApp::prepare_chunk` `516-526` | `renderer.prepare_chunk(chunk, store, RenderOpts::default())` | `glow_renderer.rs:800-835`: `mesher::mesh_chunk` (CPU) + per-layer GPU upload (`upload_gpu_layer`, destroys old buffers first on re-prepare) |
| `reprepare_block` `play.rs:530-548` | break/place: re-prepare edited chunk + cardinal border neighbours | must stay immediate (§5.4.6) |
| draw loop `play.rs:784-787` | `for pos in self.prepared { renderer.draw_chunk(pos) }` | `draw_chunk` (`glow_renderer.rs:443-455`) no-ops if renderer has no entry for `pos` |
| fog/env `play.rs:777-782` | `fog_start=40, fog_end=90`, clear colour = fog colour | hole visibility (§5.4.5) |

Invariants of the current design the budget must preserve:
(a) a chunk is **generated+lit before it is meshed** (mesher reads neighbours via
`WorldAccess` over the store; absent sections read as light 0, hence `light_chunk`);
(b) when a chunk appears, its already-meshed neighbours are **re-meshed** (their border
faces were culled against air) — the `affected` phase;
(c) final settled meshes are a pure function of (chunk, neighbours, atlas) — preparation
*order* does not affect the settled result, only transient completeness. This is what
makes budgeting safe: it changes *when* faces appear, never *what* the settled mesh is.
No worldgen/f64/fog code is touched; golden hashes are unaffected by construction.

### 5.2 Per-chunk costs used for all estimates below

| Cost | Release | Debug | Source / confidence |
|---|---|---|---|
| generate (`TerrainGenerator::generate_chunk`, incl. hash in harness) | **8.5 ms** mean (7.84 median) | **45.2 ms** mean (44.0 median) | PERF2 §2.4 (n=25); PERF1 8.73/47.60 (n=75). **Confidence high.** |
| light + mesh + GPU upload (`prepare` phase, per `prepare_chunk` call) | **~16 ms** implied (PERF1 extrapolated ~18 ms) | **~116 ms** implied (PERF1 extrapolated ~114 ms) | PERF2 residual method: post-atlas sync ÷49 − gen = (1.22 s/49 − 8.5 ms) ≈ 16.4 ms release; (7.92 s/49 − 45.2 ms) ≈ 116.4 ms debug. Two independent methods (PERF1 extrapolation, PERF2 residual) agree within ~12%. **Confidence medium-high.** Caveat: residual bundles `light_chunk` + mesh + upload + queue overhead; the split between light and mesh is unmeasured (light is a heightmap column fill, `play.rs:303-313`). |
| gen+light+prepare, one chunk end-to-end (new chunk) | **~24.5 ms** | **~162 ms** | Residual ÷49 directly. **Confidence medium-high.** |

### 5.3 Current synchronous hitch bounds (why budgeting is needed)

Work per border event (simulated exactly on the 7×7 logic; straight cross = 7 missing +
7 affected; diagonal = 13+13; teleport-to-fresh = 49+0). Hitch = main-thread time inside
one `ensure_chunks` call = frames frozen (plus vsync/draw fallout):

| Event | Jobs (gen / prepare calls) | Release hitch est. | Debug hitch est. |
|---|---|---|---|
| Straight cross (+1 chunk) | 7 gen, 14 prepare | 7×8.5 + 14×16 ≈ **284 ms** (PERF1 costs: ~313 ms) | 7×45 + 14×116 ≈ **1.94 s** |
| Diagonal cross | 13 gen, 26 prepare | ≈ **526 ms** (PERF1 costs: ~575 ms) | ≈ **3.60 s** |
| Teleport to fresh area | 49 gen, 49 prepare | **~1.22 s measured** (§3 residual) | **~7.92 s measured** |
| Startup (`PlayApp::new`) | 49 gen, 49 prepare | ~1.22 s + atlas | ~7.92 s + atlas |

At 60 FPS a straight release cross drops ~17 frames; debug freezes for ~2 s — walking
in debug is effectively chunk-crossing slideshow. PERF1's hypothesis ("up to ~16 chunk
gens/meshes on main thread") is **confirmed and slightly understated**: a straight cross
is 21 chunk jobs (7 gen + 14 prepare), diagonal 39.

### 5.4 Budgeted design (implementable spec)

**Scope guardrail:** `play.rs` only. No render/sim/worldgen API changes, no threads in
Wave 2 (see §5.7), no eviction (store/`prepared` growth behaviour unchanged — today
nothing is ever unloaded; keep it that way in this wave), no MSRV>1.74 APIs
(`is_some_and` 1.70 is available and already used at `play.rs:510`).

#### 5.4.1 New `PlayApp` fields (add after `prepared`, `play.rs:449`)

```rust
/// Streaming-budget state (Wave 2). All ChunkPos queues are
/// nearest-first (ascending squared distance to `stream_center`,
/// ties by (dz, dx)); dedup via `contains` (n ≤ ~75, same style
/// as the existing `prepared`/`affected` vecs).
pending_gen: Vec<ChunkPos>,       // desired but not yet in store
pending_prepare: Vec<ChunkPos>,  // in store, not yet meshed (or meshed-then-invalidated)
pending_reprepare: Vec<ChunkPos>,// meshed neighbours whose border changed; lowest priority
stream_center: ChunkPos,         // centre the queues were last built for
stream_jobs: usize,              // per-update job budget (env CASCADE_STREAM_JOBS)
stream_log: bool,                // env CASCADE_STREAM_BUDGET=1 (§5.6 probe)
probe_max_ms: f64, probe_hitches: u32, probe_jobs: u64, probe_stream_ms: f64, // probe counters
```

`stream_jobs`: parse `CASCADE_STREAM_JOBS` once in `new()`; **default 1**; clamp
`1..=8`; the literal value `0` means *unlimited* (legacy synchronous behaviour — kept
as the A/B baseline for §5.6, not a user-facing mode). `CASCADE_STREAM_BUDGET=1` enables
the §5.6 probe (independent of the jobs value; pattern-matched like `fps_log` at
`play.rs:510`).

#### 5.4.2 Queue rebuild (only when the player's chunk changes)

Replace the `ensure_chunks` call in `update()` (`play.rs:722`) with
`self.pump_streaming(pc)` (below), whose first step is:

```
if pc != self.stream_center {
    self.stream_center = pc;
    desired = [pc+(dx,dz) for dz in -3..=3, dx in -3..=3]        // LOAD_RADIUS square
    // generation queue: drop no-longer-desired, add missing, re-sort nearest-first
    self.pending_gen.retain(|p| desired.contains(p));
    for p in desired where !store.is_chunk_loaded(p) { push_unique(pending_gen, p) }
    sort_nearest(&mut self.pending_gen, pc);
    // prepare queue: loaded desired chunks neither meshed nor queued -> queue them
    for p in desired where store.is_chunk_loaded(p)
        && renderer.chunk_meshes(p).is_none() && !pending_prepare.contains(p) {
        push_unique(pending_prepare, p) }
    sort_nearest(&mut self.pending_prepare, pc);
    // pending_reprepare: leave as-is (still valid work anywhere), re-sort nearest-first
    sort_nearest(&mut self.pending_reprepare, pc);
}
```

`sort_nearest`: `sort_by_key(|p| ((p.x-pc.x)^2 + (p.z-pc.z)^2, p.z-pc.z, p.x-pc.x))`
with i32→i64 widening (coords can be large; `(dx*dx+dz*dz)` in i32 overflows for
teleport-scale deltas — use `i64`). Rebuild cost is O(49²) worst-case with `contains` —
negligible, and only on chunk change, matching today's early-return when `pc` is stable
and the square is loaded *except* that budgeted queues may still be non-empty with a
stable `pc` (initial fill) — hence the rebuild is keyed on `pc`, while pumping (below)
runs every frame regardless.

#### 5.4.3 Per-update pump (the budget)

Called in `update()` at exactly the current `ensure_chunks` site (after player ticks,
before break/place — preserving today's order where streaming precedes edits). With
`t0 = Instant::now()` around it for the probe:

```
fn pump_streaming(&mut self, pc) {
    rebuild_if_center_changed(pc);                    // §5.4.2
    let mut budget = if self.stream_jobs == 0 { usize::MAX } else { self.stream_jobs };
    while budget > 0 {
        if let Some(pos) = self.pending_prepare.first().copied() {
            // Priority 1: mesh+upload the nearest loaded-but-unmeshed chunk.
            let was_new = !self.prepared.contains(&pos);
            self.pending_prepare.remove(0);
            self.prepare_chunk(pos);                  // existing method, play.rs:516
            if was_new && self.renderer.chunk_meshes(pos).is_some()
                && !self.prepared.contains(&pos) { self.prepared.push(pos); }
            budget -= 1; jobs_done += 1;
        } else if let Some(pos) = self.pending_gen.first().copied() {
            // Priority 2: generate+light the nearest missing chunk.
            self.pending_gen.remove(0);
            let mut chunk = self.generator.generate_chunk(pos);
            light_chunk(&mut chunk);
            self.store.insert_chunk(chunk);
            push_unique(&mut self.pending_prepare, pos);   // meshed next pump iteration/budget
            // Border invalidation (today's `affected` phase, generalised):
            for n in neighbours8(pos) {
                if self.store.is_chunk_loaded(n)
                   && self.renderer.chunk_meshes(n).is_some()   // only genuinely meshed
                   && !self.pending_prepare.contains(&n) {     // not about to be meshed anyway
                    push_unique(&mut self.pending_reprepare, n);
                } }
            budget -= 1; jobs_done += 1;
        } else if let Some(pos) = self.pending_reprepare.first().copied() {
            // Priority 3: re-mesh a border neighbour (replaces GPU buffers).
            self.pending_reprepare.remove(0);
            if self.store.is_chunk_loaded(pos) { self.prepare_chunk(pos); }
            budget -= 1; jobs_done += 1;
        } else { break; }
    }
}
```

Design decisions embedded above, with rationale:

- **No `neighbours_loaded` eligibility gate.** A chunk may be meshed before a fellow
  missing neighbour is generated; it then shows border faces that will later be culled.
  When that neighbour *is* generated, the meshed chunk is already in
  `pending_reprepare` via the gen-completion scan, so the settled mesh converges to
  exactly today's result. This avoids any deadlock/stall analysis (a strict gate needs
  care at the load-square edge, where the outward neighbour *never* loads — today's
  code meshes edge chunks against air permanently, and the gate would have to special-case
  the square boundary). Transient cost: a few extra reprepares (bounded below).
  If Wave-2 profiling shows reprepare churn matters, the gate can be added later as an
  optimisation behind the same probe — spec it as a follow-up, not Wave-2 scope.
- **Priority prepare > generate > reprepare.** Nearest ground appears ASAP; generation
  stays ahead of visible holes only as needed to feed prepares; border-face cleanup is
  cosmetic and self-heals last. Note the interplay: after a gen job, the new chunk goes
  to the *front region* of `pending_prepare` only if re-sorted — to keep the queue
  nearest-first without re-sorting every job, `push_unique` for `pending_prepare` should
  insert at the position that preserves sort order w.r.t. `stream_center` (simple
  insertion scan; n≤49). (Re-sorting the whole prepare queue after each gen is also
  fine at this n — implementer's choice, but pick one and keep it deterministic.)
- **Reprepare bound.** A reprepare is enqueued only for neighbours already meshed at gen
  time and not already pending preparation. Straight cross: 7 west neighbours (meshed)
  → 7 reprepares, identical to today. Fellow-column adjacencies (6 vertical edges in the
  new column) enqueue a reprepare only if the neighbour was meshed in an earlier frame —
  with jobs=1/frame and nearest-first order this happens rarely; worst case +6 jobs.
  Initial fill (expanding rings): each ring-boundary adjacency may trigger one reprepare
  before dedup; expect ≤ ~20 extra jobs over the 98-job ideal (estimate, low-medium
  confidence — the §5.6 probe's `jobs=` counter measures it).
- **`prepared` Vec semantics change (only) in timing:** push-on-successful-first-prepare
  instead of push-at-generation. `prepared_chunks=` in the fps probe then always means
  "drawable now", which is what a reader of that line already assumes today (today the
  push happens-before prepare within the same synchronous call, so it is unobservable).
  The draw loop itself is unchanged.
- **Legacy mode `CASCADE_STREAM_JOBS=0`:** `budget = usize::MAX` runs the same queues
  to exhaustion in one update. Ordering differs microscopically from today's
  (gen-all-then-prepare-all vs interleaved nearest-first), but settled meshes are
  identical by §5.1(c). The §5.6 A/B relies on this being semantically equivalent.

#### 5.4.4 Initial fill (startup) — progressive, spawn-safe

In `PlayApp::new`, replace the synchronous `ensure_chunks(0,0)` (`play.rs:481`) with:

1. Synchronously generate+light **only the centre chunk** (0,0), insert into store.
   (Spawn height lookup `store.height_at(8,8)`, `play.rs:489`, needs exactly this. Cost
   ~8.5 ms release / ~45 ms debug — first frame no longer waits for 48 other chunks.)
2. Build `pending_gen` for the other 48 + `pending_prepare` for the centre chunk,
   nearest-first around (0,0); `stream_center = (0,0)`; `prepared` starts empty.
3. First update's pump generates the 8 neighbours of centre before centre's prepare
   becomes the nearest pending prepare (centre distance 0 sorts first in
   `pending_prepare`, so on frame 1 the pump meshes centre against air, then subsequent
   neighbour gens enqueue centre for reprepare — ground under the player is visible from
   frame 1, border faces correct themselves within ~9 gen jobs + reprepares).

Player safety during fill: collision/raycast read the **store**, not meshes
(`WorldAdapter`, `play.rs:55-61`; `raycast_voxel`, `73-136`), and the centre chunk (which
contains the spawn point (8.5, y, 8.5)) is loaded synchronously — the player stands on
real blocks from frame 1 even if a neighbouring chunk is momentarily invisible. Walking
into a not-yet-generated chunk during the first ~1–2 s (release): `store.block()` returns
air for unloaded chunks (today's behaviour at the load edge), so the player could step
off into a hole that then generates under them — same class of behaviour as running past
the current 3-chunk edge faster than the synchronous hitch would allow... today the hitch
*prevents* this by freezing; budgeted, a sprinting player (~5.6 m/s walk, faster flying)
outruns generation by at most a chunk or two transiently. Acceptable for Wave 2 (noted
as a known transient); do **not** add collision-blocking on unloaded chunks in this wave
(that is a behaviour change needing its own spec).

#### 5.4.5 Draw, holes, and fog

- Chunks in `pending_gen`: not in store, not in `prepared` → not drawn. Hole = clear
  colour (fog colour, `[0.47, 0.65, 1.0]`, `play.rs:778`).
- Chunks in `pending_prepare` (loaded, unmeshed): not in `prepared` → not drawn; same hole.
  `draw_chunk` would no-op anyway (§5.1), so even a bug that queued them early cannot panic.
- Chunks in `pending_reprepare`: drawn with their *previous* mesh (border faces meshed
  against the absent neighbour — i.e. extra internal faces at the seam), then swapped
  when the reprepare job runs. Preferable to a hole: terrain silhouette stays complete.
- Fog assessment: linear fog 40→90 blocks (`play.rs:779-780`, shader
  `glow_renderer.rs:92-96`). Load-square edge is 48–64 blocks from a centred player
  (3 chunks + half-chunk): fog factor there is (48−40)/50=0.16 to (64−40)/50=0.48 — edge
  holes are **dimmed but not hidden**. Nearest-first ordering means holes are always at
  the periphery (never at the player's feet after the first pump cycles), and a straight
  cross settles in ~21 jobs ≈ 21 frames ≈ 0.35 s at jobs=1/release. **Verdict: transient
  peripheral holes are acceptable for Wave 2**; they replace a 0.3–2 s whole-frame freeze
  with a ≤0.5 s partial-reveal at the fog-dimmed edge. Do not shrink `LOAD_RADIUS` to
  hide holes (that changes the visible world, a different wave's decision), and do not
  raise fog (visual change). If playtesting finds edge holes objectionable, the lever is
  `stream_jobs` (2–3) at the cost of larger per-frame hitches (§5.5) — that tuning is
  what the env var is for.

#### 5.4.6 Break/place interaction (immediacy invariant)

`reprepare_block` (`play.rs:530-548`) is **not** routed through the budget:

- On successful `set_block` (break `745-747`, place `761-767`), the existing immediate
  `prepare_chunk` calls run in the same update, exactly as today. The player sees their
  edit the same frame; latency behaviour is unchanged.
- Additionally (new, required for queue coherence): before/inside `reprepare_block`,
  remove each target from `pending_prepare` and `pending_reprepare` (its mesh is now
  fresh; a queued job would be pure waste — and in debug, waste costs ~116 ms), and if
  the target chunk was loaded-but-unmeshed, push it into `prepared` (it is now meshed;
  without this it would never be drawn until the pump happens to reach it — but it was
  just removed from `pending_prepare`, so push-on-prepare in the pump would never fire).
  Factor this as: `fn prepare_chunk_now(&mut self, pos)` = existing `prepare_chunk` +
  queue-removal + push-if-new; both the pump's prepare jobs and `reprepare_block` call it.
  `reprepare_block`'s existing `is_chunk_loaded` guard (`544`) stays.
- Corner case: editing chunk borders while that chunk is still in `pending_gen` is
  impossible — place requires `is_chunk_loaded` (`758`) and break requires a raycast hit
  against a loaded block. Unmeshed-but-loaded is handled above.

#### 5.4.7 Teleports / fast flight / queue churn

- Rebuild (§5.4.2) drops pending gens outside the new desired square (player teleported
  away mid-fill: stale work is discarded, not generated). Loaded chunks outside the
  square stay loaded+meshed+drawn forever (today's no-eviction behaviour; `prepared`
  and vertex counts grow monotonically with exploration — pre-existing, out of scope).
- `pending_reprepare` entries for far-away chunks remain valid work and will drain at
  lowest priority; optionally (implementer's choice, document it) clear
  `pending_reprepare` on rebuild if `pc` moved >1 chunk since `stream_center` — those
  borders are off-screen; but their meshes are then stale-if-revisited... today a
  revisited chunk's mesh is whatever it was when last prepared, and re-entering its
  square with a *new* neighbour generated only happens via the gen-scan, which
  re-enqueues. Clearing on big moves is therefore safe **and** saves jobs. Recommended:
  clear reprepare queue when Chebyshev distance(old centre, pc) > 1.
- No thread, no lock, no channel: all work stays on the update thread, preserving the
  single-threaded GL upload requirement (`prepare_chunk` creates/deletes GL objects,
  `glow_renderer.rs:461-835`). Determinism: queue processing order is a pure function of
  (player chunk path, job budget); settled meshes are order-independent (§5.1c).

### 5.5 Estimated hitch bounds: current vs budgeted (jobs=1, and jobs=2 for contrast)

Per-frame streaming add = worst single job (prepare ≈ mesh+upload; gen is cheaper).
Frame total ≈ max(vsync 16.7 ms, idle-frame CPU + job) — idle CPU is unmeasured (probe
shows wall only, §1.3), so bounds are stated as *added* time over an idle frame:

| Scenario | Current sync (one frame) | Budgeted jobs=1: worst added/frame | Budgeted jobs=2: worst added/frame | Budgeted settle time (jobs=1) |
|---|---|---|---|---|
| Straight cross (21 jobs) | rel ~284 ms / dbg ~1.94 s | rel ~16–18 ms (1 dropped vsync; frame ≲45 ms) / dbg ~116 ms (frame ≲180 ms) | rel ~32–36 ms / dbg ~232 ms | rel 21 frames ≈0.35–0.9 s wall / dbg ≈2.3 s (0.35 s of idle gaps + 1.94 s work) |
| Diagonal (39 jobs) | rel ~526 ms / dbg ~3.60 s | same | same | rel ≈0.65–1.3 s / dbg ≈4.2 s |
| Teleport fresh (98 jobs) | rel ~1.22 s / dbg ~7.92 s | same | same | rel ≈1.6–2.5 s / dbg ≈9.5 s |
| Startup to first frame | rel 1.22 s / dbg 7.92 s post-atlas | **rel ~9 ms / dbg ~45 ms** (centre gen only, §5.4.4) then progressive fill as above | same | player grounded on real centre chunk from frame 1 |

Jobs=1 is the recommended default: in release the worst streaming frame adds roughly one
prepare (~16 ms ≈ one vsync interval) — a single dropped frame at a border cross instead
of ~17. In debug a single prepare (~116 ms) is irreducibly atomic (mesh+upload cannot be
split across frames without a much larger render refactor), so debug hitches during
streaming bursts remain ~0.12–0.18 s/frame — but they *interleave* with control response
between frames instead of freezing for 2–8 s straight, and debug is not the shipping
profile. Raising jobs trades larger hitches for faster settle; the env var exists so
§5.6 can measure the tradeoff rather than argue it here.
**Confidence:** medium-high for release job costs (§5.2), medium for settle wall-times
(vsync interaction + reprepare-churn estimate §5.4.3), high that jobs=1 bounds the
per-frame add by one prepare job (structural).

### 5.6 Acceptance test — `CASCADE_STREAM_BUDGET` probe + scripted teleport walk (spec only)

Implementer adds, gated on `CASCADE_STREAM_BUDGET=1` (fields in §5.4.1), inside
`update()` alongside the existing fps probe (`play.rs:602-632`):

1. **Per-frame hitch accounting:** measure `raw_secs` (already computed, `play.rs:596`);
   track `probe_max_ms` (max over the reporting window), `probe_hitches` (count of
   frames with raw > 50 ms), `probe_stream_ms` (Σ `Instant` around `pump_streaming`),
   `probe_jobs` (jobs executed). Every 120 frames emit, after the `cascade-fps` line:
   ```
   cascade-stream: frames=120 max_ms=41.2 hitches>50ms=0 jobs=118 stream_ms=2103.4 pending_gen=0 pending_prep=3 pending_reprep=5 loaded=56 prepared=54
   ```
   Reset counters per window (same cadence as fps probe). A *settle* line on the transition
   `pending_gen+pending_prepare+pending_reprepare: non-empty → empty`:
   ```
   cascade-stream-settled: at_frame=N loaded=.. prepared=.. vertices_desired=369012 jobs_total=.. stream_ms_total=..
   ```
   where `vertices_desired` sums `chunk_meshes` vertices over the current 7×7 square only
   (reuse the summation at `play.rs:609-619`, filtered to the square).
2. **Scripted walk (env `CASCADE_STREAM_WALK=1`, probe-only):** a tiny state machine in
   `update()` before player tick: on script frames 180/420/660/900… teleport:
   `player.pos = [x_chunk*16+8.5, height+2, z*16+8.5]` with `vel=[0,0,0]`, `fly=true`,
   for targets (1,0) → (2,0) → (3,3) → (6,3) (straight, straight, diagonal-ish,
   multi-chunk jump). Height from `store.height_at` after ensuring that chunk is loaded —
   during the script, generation of the teleport target chunk may itself be queued;
   teleporting into an ungenerated chunk is fine (air column, fly mode, no fall) and is
   in fact the stress case. Script ends after the last teleport + settle; process still
   exits only via timeout/close (probe never calls exit).
3. **Run matrix (acceptance evidence, both profiles):**
   - Legacy baseline: `CASCADE_STREAM_JOBS=0 CASCADE_STREAM_BUDGET=1 CASCADE_STREAM_WALK=1 CASCADE_FPS_LOG=1 timeout 60 ./target/release/cascade` (repeat debug).
   - Budgeted: same with `CASCADE_STREAM_JOBS` unset (default 1); repeat with `=2`.
   Activation: the harness from §1.2 (click) — probe windows before seat-of-pants
   activation read as stalls, not hitches; the script's first teleport at frame 180 is
   safely after activation. Windows *before* the first scripted teleport are excluded
   from max/hitch verdicts (startup burst lives there in legacy mode).
4. **Pass criteria:**
   - Budgeted release: after first teleport, every `max_ms ≤ 60` and `hitches>50ms = 0`
     in windows containing streaming work (one prepare + idle frame + vsync quantisation
     must not reach 50 ms at jobs=1; if it does, the bound in §5.5 was wrong — report, don't tune silently).
   - Budgeted debug: `max_ms ≤ 250` during streaming windows (one atomic prepare ~116 ms
     + frame overhead under contention), and **no single frame ≥ 500 ms** after first teleport.
   - Legacy comparison reproduces the predicted ≥200 ms (release) / ≥1.5 s (debug)
     single-window `max_ms` on the straight-cross teleports — this validates the probe
     itself (if legacy shows no hitch, the probe is measuring the wrong thing).
   - Settle correctness: budgeted and legacy runs end with **equal `vertices_desired`**
     for the final scripted centre (and equal `loaded`/`prepared` counts for the same
     script) — proves reprepare convergence (§5.1c). Also assert idle-after-settle:
     two consecutive windows with `jobs=0`.
   - Edit immediacy spot-check (manual, in the same session): after settle, break a block
     and place one (incl. one on a chunk border); both appear the same frame, and the
     next `cascade-stream` line shows the edited chunk absent from all pending queues.
   - Regression gates: `golden_hash` seed 42 r2 debug+release still diff-empty
     (§4 command); workspace gate unchanged. The queue logic itself (rebuild/sort/dedup/
     budget slicing on `ChunkPos` sets) should be factored as pure free functions taking
     `&ChunkStore`-shaped predicates — or simply unit-tested via the pump's queue
     transitions with a destroyed `GlowRenderer` (CPU-mesh-only mode,
     `glow_renderer.rs:828-832`) if the implementer can construct one without eframe;
     if that proves awkward, the scripted-walk A/B above is the acceptance evidence and
     no headless GL test is required in Wave 2.
5. **Perf recording:** paste the matrix table (profile × mode × max_ms × settle frames)
   into the Wave-2 log; a jobs=1 release settle >30 frames for a straight cross, or any
   criteria miss, is a finding to explain, not a knob to silently turn.

### 5.7 Alternatives considered (for the Wave-2 log's decision record)

- **Background generation/meshing threads.** `TerrainGenerator` is documented immutable
  with no cross-chunk state (`golden_hash.rs:112-115`), and `mesher::mesh_chunk` is a
  pure function of (chunk, neighbours, atlas index) — both are thread-amenable in
  principle. But `prepare_chunk`'s GPU upload must stay on the GL thread, `ChunkStore`
  sharing needs synchronisation design, and determinism/threading review is a wave of
  its own. Budgeting (this design) removes the *freeze* without any of that; threading
  can later hide the same jobs behind the same queues. **Deferred, not rejected.**
- **Time-based budget** (`pump until 4 ms elapsed` instead of N jobs): smoother in
  release, but in debug a single 116 ms prepare blows any ms budget identically, and
  count-based is deterministic/testable headless. The probe records `stream_ms` either
  way; if §5.6 shows job-count hitches are lumpy in release, switching the budget
  predicate is a ~5-line change. **Count first.**
- **Do nothing (accept hitches):** rejected — §5.3 bounds (debug ~2 s per chunk cross)
  make the playable slice unusable for development in debug and hitchy at every border
  in release.

---

## 6. Conclusions

1. **PERF1's FPS/worldgen numbers are confirmed independently** (§2.1 vs §2.3, §2.4):
   release idle is vsync-capped ~60 FPS (medians 59.9/60.0 excl. first window, 49/49
   chunks, 369,012 vertices), debug ~58.6, worldgen ~8.5 ms release / ~45 ms debug per
   chunk. Differences are contention-sized and in the expected direction.
2. **Startup** is atlas-IO variance (0.19 s clean → 38 s thrashed for the same binary)
   plus a stable synchronous 49-chunk burst (~1.2 s release / ~7.9 s debug post-atlas)
   in `PlayApp::new` — PERF1's finding, now decomposed and reproduced.
3. **New:** the unfocused-window frameless stall (§1.2) — any future automated FPS
   measurement on this desktop must click/activate, or it will report zeroes. PERF1's
   anomalous runs show they hit it too.
4. **Bit-identical** debug/release generation confirmed by direct diff (§4).
5. **Border-crossing hitches** are arithmetically certain under current synchronous
   streaming (§5.3: ~0.28 s / ~1.9 s per straight cross) but have never been *measured*
   in-game because the client has no teleport/scripted input. §5.4–§5.6 specify the
   budgeted pump (1 job/frame default, nearest-first, deferred reprepare, immediate
   edits, progressive initial fill) and the probe+scripted-walk acceptance test that
   will measure it in Wave 2.

## Appendix A — raw `cascade-fps` windows (PERF2, activated runs)

- `harness40_a` (release, 18w): 51.1, 60.5, 59.9, 57.4, 60.0, 59.5, 60.0, 59.5, 60.0,
  59.4, 59.6, 60.0, 60.0, 60.0, 59.5, 59.4, 60.1, 59.0
- `harness40_b` (release, 19w): 52.6, 59.0, 59.1, 59.4, 60.0, 60.0, 60.1, 60.0, 60.0,
  59.7, 60.0, 60.0, 60.0, 60.0, 60.0, 59.9, 59.6, 60.0, 60.0
- `harness30` (release, 14w): 51.7, 59.4, 59.9, 59.9, 58.3, 60.1, 60.0, 60.0, 59.5,
  60.0, 57.5, 59.8, 60.2, 59.9
- `harness_debug40` (debug, 14w): 33.9, 58.8, 58.9, 59.5, 58.6, 58.5, 56.7, 58.5,
  58.6, 58.6, 58.6, 56.2, 58.0, 57.7

All windows in all runs: `loaded_chunks=49 prepared_chunks=49 vertices~369012`.

## Appendix B — `golden_hash` seed 42 radius 2 (25 hashes, identical debug/release)

```
42 -2 -2 0x6c7a90ad8dbc852d    42 -1  1 0x105143616a8b7167
42 -1 -2 0x60bda2c7ec2ef41f    42  0  1 0x0fc0738b3b4a8bdf
42  0 -2 0xb1e5400db33411c0    42  1  1 0x3ba8215dd9ff7eea
42  1 -2 0xf061c60b62bcfe8a    42  2  1 0x3fa1119c5bca0108
42  2 -2 0xc25eef3484eecf39    42 -2  2 0x9953410d0f13de34
42 -2 -1 0xedf1af9b61f23c38    42 -1  2 0x6ae038dd12c8fdcb
42 -1 -1 0xb10abf6cc94b92c0    42  0  2 0xf19f67b54f4d3e95
42  0 -1 0x27f6841fcfde08f1    42  1  2 0xc5775582102a67a2
42  1 -1 0x0f2235d419d409eb    42  2  2 0x9cd4e30a657a5813
42  2 -1 0x72b5ea0fd8437c53    (stdout SHA-256, both profiles:
42 -2  0 0x8ae58399ca1f6771     5cf47cace9a2a4c00f7f1bf77a0080a0ba54b83747795997e0d7cf36a3d758d8)
42 -1  0 0xc6bb3c60d44d1068
42  0  0 0xb7156b1deae5d08b
42  1  0 0x76d0eefac2731cf1
42  2  0 0x5f6ecf371fd5091b
42 -2  1 0xc771a7d53c9827e8
```

## Appendix C — artifacts and reproduction

- PERF2 raw logs: `/tmp/perf_audit2/` — `run_release_40.txt` (literal Task 1),
  `harness40_a_console.txt`, `harness40_b_console.txt`, `harness30_console.txt`,
  `harness_debug40_console.txt`, `diag_run.py`/`diag_focus.py`/`diag_focus2.py` +
  consoles, `startup_wrap.py` (discarded method, §1.2), `harness.py` (threaded reader +
  activation; `CASCADE_BIN` env selects the binary), `golden_{debug,release}_*.txt`,
  `uptime_before_*.txt`.
- PERF1 logs recomputed: `/tmp/perf_audit1/run_*.txt`, `worldgen_*.txt`.
- Reproduce Task 1/2: `python3 /tmp/perf_audit2/harness.py 40 <out> <label>` from repo
  root (harness sets `DISPLAY=:0`, `CASCADE_FPS_LOG=1`); literal form is
  `DISPLAY=:0 CASCADE_FPS_LOG=1 timeout 40 ./target/release/cascade` (§1.2 caveat applies).
- Key source refs: `crates/mc189-game/src/play.rs` (`ensure_chunks:328`, `PlayApp:446`,
  `new:471`, `prepare_chunk:516`, `reprepare_block:530`, fps probe `:602`, streaming call
  `:722`, draw `:784`), `crates/mc189-render/src/glow_renderer.rs` (`chunk_meshes:416`,
  `draw_chunk:443`, `prepare_chunk:800`), `crates/mc189-worldgen/examples/golden_hash.rs`.
