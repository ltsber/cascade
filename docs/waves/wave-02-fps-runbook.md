# Wave 2 — FPS / streaming measurement runbook (closes Wave-1 gap G2)

- **Role:** Implementer I8, Wave 2. This file is the **only** deliverable. No
  measurement was taken by I8 and no code was edited.
- **Purpose:** a self-contained, execute-as-written procedure for measuring
  (a) idle FPS of the `cascade` playable slice (debug + release),
  (b) startup timing, (c) worldgen per-chunk timing, and (d) streaming
  hitches / settle behaviour (landed in Wave 2; bound restated in §8.2 per
  `docs/waves/wave-03-spec.md` §5). A perf auditor with only this file and
  the repo must be able to reproduce PERF1/PERF2-grade numbers. Wave 1 closed
  its gate *without* this runbook (gap **G2**, `docs/waves/wave-01-log.md`
  §2/§5.7: PERF1 was briefed from a runbook that never existed on disk), and its
  numbers were correspondingly absent in-tree (gap **G3**). Wave 2 must not
  repeat that: PERF executes this file verbatim and pastes results into the
  wave log (numbers only, §9).
- **Primary sources verified by I8 on 2026-12-14 ~16:47 IST** (read/grepped,
  no cargo run): `crates/mc189-game/src/play.rs` (FPS probe :463-467,510,
  602-632; atlas :261-292; streaming :328-375,722-728), `crates/mc189-game/src/main.rs`
  (default seed :296, no-args launch :333-335), `crates/mc189-worldgen/examples/golden_hash.rs`
  (CLI/timings :51-64,733-768; caps :142-144), `docs/waves/wave-01-perf2.md`
  §§1-5 + Appendices, `docs/waves/wave-01-log.md`, `scripts/gate.sh` smokes.
  Host at verify time: `asus`, 4 cores (`nproc=4`), X11 (`XDG_SESSION_TYPE=x11`,
  `DISPLAY=:0.0`; runs force `DISPLAY=:0`), HEAD `5e31f3f`.
- **Streaming vars landed (formerly pending, Wave 2):** the streaming-budget
  probe/walk env vars **`CASCADE_STREAM_JOBS`, `CASCADE_STREAM_BUDGET`,
  `CASCADE_STREAM_WALK` exist in code** — read at `play.rs:555-557` (parse
  helper `parse_stream_jobs` at `play.rs:327-339`). At the original verify
  time they did not exist and §§3/8 were written per-spec; Wave-2 code has
  since landed, and the tags/line refs in the sections touched by this
  restatement have been refreshed to it. Before using §8, re-verify:
  `grep -n 'CASCADE_STREAM\|cascade-stream' crates/mc189-game/src/play.rs`
  If a format below differs from the code, **the code wins** and the
  runbook is the defect (fix it via the wave log, never silently).

---

## 1. Prerequisites

### 1.1 Machine / display

| Item | Requirement | Why |
|---|---|---|
| Workdir | Repo root `/home/ltsber/minecraft-1.8.9-rust` for **every** run | Atlas candidate paths are relative (`play.rs:268-276`); `./target/…/cascade` paths assume it. From another cwd the game silently falls back to procedural tiles (`play.rs:290`) — FPS/vertices then not comparable. |
| `DISPLAY` | `DISPLAY=:0` (force it per-run, even if the shell has `:0.0`) | PERF2 forced `:0`; `:0` and `:0.0` are the same display/screen, but stay literal to the measured runs. X11 session on this machine. |
| Display refresh | Record it; on this panel **60 Hz** | Sets the FPS ceiling (§5.3). A different monitor/refresh changes what idle FPS can show. |
| Window tools | `wmctrl`, `xdotool`, `xwininfo` on PATH | Verified present (`/usr/bin/...`) at verify time. Needed for the activation recipe (§4.2). `ts` (moreutils) is **absent** — do not depend on it; timestamp with the §6 method instead. |

### 1.2 Contention hygiene (jobs / TMPDIR / load labelling)

This machine is small (4 cores, HDD, 4 GB RAM; `.cargo/config.toml` pins
`jobs = 2`). PERF2 §1.1 measured load averages of 5–14 during its runs and
atlas times swinging **0.19 s → 38 s** for the *same binary* under IO
pressure (`/proc/pressure/io` `some avg10=96.8%` at peak). Rules:

1. **One cargo process machine-wide.** No concurrent `cargo build/test/run`,
   no `golden_hash` sweeps, no `git add -n -A` over `target/` during any
   timed run. (PERF2's worst runs coincided with another agent's
   `golden_hash --seeds 0..9999` and a D-state `git add`.)
2. **Build/run env, always:** `TMPDIR=/home/ltsber/.cache/mc189-tmp
   CARGO_BUILD_JOBS=2 cargo … --offline -j 2` (the gate.sh + Wave-2 spec §2.7
   convention; `gate.sh` itself clamps `CARGO_BUILD_JOBS` to ≤2).
3. **Label every run with load.** Before *and* after each run, capture:
   ```sh
   date; uptime; cat /proc/pressure/io; cat /proc/pressure/cpu
   ```
   Paste the 1/5/15-min load into the run header (§9). If 1-min load ≫ core
   count (4) or `io some avg10` is in double digits, mark the run
   **CONTENDED** and repeat it in a clean window. Never average contended
   and clean runs, and never silently re-baseline (§10.1).
4. Currently nothing else is required: no sudo, no network (`--offline`
   everywhere), no asset installs (`local-assets/` must exist for the real
   atlas; check `test -d local-assets/vanilla-1.8.9`).

### 1.3 Binary freshness

Record for every run: binary path, `sha256sum`, `stat` size + mtime.
At verify time (2026-12-14): `target/debug/cascade` 98,583,944 B
(`du` 94M, mtime 16:14), `target/release/cascade` 7,087,488 B (6.8M, mtime
15:59) — the exact builds PERF2 measured (`play.rs` mtime 15:59:56 then).
**A binary older than the newest `play.rs` edit is stale evidence**: rebuild
(§2) and re-record hashes before measuring (§10.4).

---

## 2. Build commands

Run from repo root, serially (one cargo at a time):

```sh
cd /home/ltsber/minecraft-1.8.9-rust
export TMPDIR=/home/ltsber/.cache/mc189-tmp CARGO_BUILD_JOBS=2

# debug game binary  -> target/debug/cascade
cargo build --offline -j 2 -p mc189-game

# release game binary -> target/release/cascade
cargo build --release --offline -j 2 -p mc189-game

# worldgen timing harness (built on demand by cargo run; no separate build)
#   debug:   cargo run --offline -j 2 -p mc189-worldgen --example golden_hash -- …
#   release: cargo run --offline -j 2 -p mc189-worldgen --release --example golden_hash -- …
```

Smoke-check the fresh binaries headlessly before any windowed run (these are
the `gate.sh` smoke-game/launcher contracts, `scripts/gate.sh:45-51`;
`--help`/`--version` exit before any window opens, no display needed):

```sh
timeout 20 ./target/release/cascade --help     # expect: Usage text, exit 0
timeout 20 ./target/debug/cascade   --version  # expect: version line, exit 0
timeout 20 env CASCADE_LAUNCHER_SMOKE=1 ./target/debug/cascade-launcher
# expect stdout: "cascade-launcher smoke ok", exit 0
```

Invocation facts (verified, `main.rs:331-351,296`): **no args launches the
window** (default seed `3364116392406593341`, the `fps-test-cr` user seed);
`--play [--seed <n>|--seed=<n>]` is the explicit form. All procedures below
use the bare form — the default seed is part of the baseline comparability
contract (§5.4).

---

## 3. Environment-variable table (verified in code)

Re-verify before trusting any row:
`grep -rn 'CASCADE_' crates/mc189-game/src/play.rs crates/cascade-launcher/src/main.rs`

| Var | Status | Semantics (verified) |
|---|---|---|
| `CASCADE_FPS_LOG` | **IN CODE** `play.rs:577` | Exact `"1"` only (`is_ok_and(|v| v == "1")`): `"0"`, `"true"`, `""`, unset ⇒ probe inert. Emits one `cascade-fps:` line per 120 `update()` calls (§5.1). |
| `CASCADE_ASSETS` | **IN CODE** `play.rs:189-193` | Game-only: non-empty dir is tried first as the atlas tree (repo-root relative candidates follow at `play.rs:194-202`). Normally **unset**. Set per-run only to test asset-path variants, and record it — it changes startup I/O. ⚠️ Not `CASCADE_ASSETS_DIR` — that is the *launcher's* var (`cascade-launcher/src/settings.rs:46`); setting it does nothing for the game. |
| `CASCADE_STREAM_JOBS` | **IN CODE** `play.rs:327-339` (parse), read `:555` | Per-update streaming job budget, parsed once. `None`/empty/non-numeric (incl. `"abc"`,`"-1"`) → **1**; `"0"` → **0 = legacy-unlimited** (drain queues in one update — the A/B baseline, not a user mode); `1..=8` as-is; `>8` → 8 (`"9"`,`"999"`→8). Garbage must never panic (T2 tests `abc/-1/999` per spec). |
| `CASCADE_STREAM_BUDGET` | **IN CODE** `play.rs:556` | Exact `"1"` (`is_ok_and(|v| v == "1")`, like `CASCADE_FPS_LOG`). Enables the per-window `cascade-stream:` line (`play.rs:842-855`) + `cascade-stream-settled:` transitions (`play.rs:1037-1047`, §8.1). Independent of `CASCADE_STREAM_JOBS`. |
| `CASCADE_STREAM_WALK` | **IN CODE** `play.rs:557` | Exact `"1"` (`is_ok_and(|v| v == "1")`). Scripted teleports at frames 180/420/660/900 (`play.rs:362-370`) → chunk centres `(1,0)→(2,0)→(3,3)→(6,3)` (`play.rs:31-38`), `fly=true`, `vel=0` before the player tick (`play.rs:935-950`), height per C4 (`play.rs:341-350`: `height_at>0 → h+2.0`, `==0 → 74.0`; ungenerated target intended). Probe-only: never exits the process (§8.2). |
| `CASCADE_STREAM_DEBUG_VERTS` | **IN CODE** `play.rs:1068` | Exact `"1"` only (`is_ok_and(|v| v == "1")`); inert when unset. Requires `CASCADE_STREAM_BUDGET=1` (inherits the settled block's `stream_log` gate, `play.rs:1054`). Emits one `cascade-stream-verts:` line per desired chunk at settle (`play.rs:1069-1093`, inside the settled block `play.rs:1054-1095`) for legacy-vs-budgeted per-chunk diffs. |
| `CASCADE_LAUNCHER_SMOKE` | **IN CODE** (`cascade-launcher/src/main.rs:15`) | Launcher smoke only (§2). (Legacy misspelled alias `CASCADE_LAUTCHER_SMOKE` also accepted there; use the correct spelling as gate.sh does.) Not a game/perf var. |
| `DISPLAY`, `TMPDIR`, `CARGO_BUILD_JOBS` | standard | See §1. `WAYLAND_DISPLAY`/`WAYLAND_SOCKET` only steer winit's backend inside the game (`play.rs:419-422`); this machine is X11 — leave unset for baseline runs. |

---

## 4. Idle-FPS procedure

### 4.1 The activation caveat (read first — PERF2 §1.2, confirmed load-bearing)

A literally-launched window can sit **mapped but frameless indefinitely**:
PERF2 observed zero `cascade-fps` windows in 40 s (release), 60 s (diag,
CPU flat after the atlas line, process asleep in `poll_schedule_timeout`
despite `ctx.request_repaint()` at `play.rs:593`), 121 s (after
`wmctrl -a` by name), and 45 s (debug) — while the window already reported
as the active window. Frames started only after the **full
activate+click sequence** (§4.2): first window 18.7 FPS, then 58.5–60.0.
Mechanism confidence is medium (single A/B pair); phenomenon confidence is
high (four independent zero-frame runs). PERF1 hit partial versions
(atlas at 38.4 s, zero windows in 60 s; one 35 s run with no atlas at all).

**Consequences, non-negotiable:**

- Every FPS/startup/streaming run is labelled **`bare`** (literal command,
  §4.3) or **`activated`** (§4.2). Never average the two kinds; a bare run
  with zero windows is reported as a *stall observation*, never as "0 FPS".
- In Wave-1 code (pre-I1/I5) the bare expectation on this desktop is
  **zero windows**. Wave-2 I5 may land wake levers (spec §I5 ladder L1–L3);
  until its outcome is recorded in the wave log, the §4.2 activation recipe
  is normative. After I5, follow spec §I5: bare-run PASS ⇔ ≥5 windows/40 s.
- The activating click is the HUD's own "CLICK TO CAPTURE MOUSE"
  (`play.rs:848`); it is consumed as the capture click with `can_act=false`
  (`play.rs:732`), so it edits nothing.
- Do **not** depend on `/tmp/perf_audit2/harness.py` persisting. §4.2 inlines
  the identical sequence (its commands were read and replicated by I8). The
  harness remains useful for timestamped startup runs (§6.1) if present.

### 4.2 Activated run (normative recipe)

Launch in the background with stderr to a file, wait for the atlas line,
activate+click, then let `timeout` bound the run. From repo root:

```sh
# LOAD LABEL FIRST (§1.2), then:
uptime > run_label.txt; cat /proc/pressure/io >> run_label.txt

DISPLAY=:0 CASCADE_FPS_LOG=1 timeout 40 ./target/release/cascade \
  >run.out 2>run.err &
GAME_PID=$!

# wait (bounded) for the atlas line; record t_atlas per §6.1 if timing
for i in $(seq 1 240); do grep -q 'atlas built' run.err && break; sleep 0.25; done

WINID=$(xwininfo -root -tree | grep -E '0x[0-9a-fA-F]+ +"Cascade' | head -1 | awk '{print $1}')
wmctrl -i -a "$WINID"
xdotool windowactivate --sync "$WINID"
xdotool windowfocus    --sync "$WINID"
xdotool windowraise "$WINID"
xdotool mousemove --window "$WINID" 640 360 click 1
xdotool key --window "$WINID" Tab
xdotool mousemove 700 400

wait $GAME_PID; echo "exit=$? (124 = timeout kill, expected)"
grep -c 'cascade-fps:' run.err   # window count; need ≥5 usable (§5.2)
```

Notes: window is 1280×720 (`play.rs:876`), so `(640,360)` is its centre.
`wmctrl -a` **by name alone failed** in PERF2 (name-regex clicks missed) —
always resolve the winid via `xwininfo -root -tree` and use `wmctrl -i -a`.
Activating on the atlas line is safe pre-I1: `PlayApp::new` is still in its
synchronous 49-chunk burst at that point, so the click simply queues
(PERF2 §3). Timeout guide: **40 s release / 40 s debug** for idle medians
(PERF2: 18–19 release windows, 14 debug windows); 30 s is acceptable only if
≥5 post-warm-up windows result. Repeat each condition **≥2×** and report
every run (PERF2's two release medians: 59.9, 60.0).

### 4.3 Bare run (for stall/wake evidence — e.g. the I5 ladder)

```sh
DISPLAY=:0 CASCADE_FPS_LOG=1 timeout 40 ./target/release/cascade >run.out 2>run.err
echo "exit=$? windows=$(grep -c 'cascade-fps:' run.err)"
```

No `wmctrl`/`xdotool` anything. Record load (§1.2) and the atlas line's
presence/absence. Zero windows + atlas present = the §4.1 stall, reported
as such with the timeout and load — that is a valid, publishable result,
not a failed measurement.

### 4.4 Stationary vs walking idle

The baseline condition is **stationary at spawn** (default seed, no input
beyond the one activation click): release ≈60.0, debug ≈58.6 medians
(§5.5). Manual walking is **not** a baseline condition in Wave 1 code —
there is no scripted input, and crossing a chunk border freezes
synchronously (§8.3 estimates); a hand-walked run measures the walker, not
the game. Walking/teleport comparability comes from the landed
`CASCADE_STREAM_WALK` scripted teleports (§8.2; `play.rs:935-950`). If a human walk is ever recorded, label it
`manual-walk`, note the route, and never mix it into idle medians.

---

## 5. Parsing `cascade-fps` windows

### 5.1 Line format and semantics (verified, `play.rs:831-841`)

```
cascade-fps: frames=120 avg_ms=16.69 fps=59.9 loaded_chunks=49 prepared_chunks=49 vertices~369012
```

Emitted every 120 `update()` calls when `CASCADE_FPS_LOG=1` (exact `"1"`,
`play.rs:577`; emission `play.rs:831-841`). The example line above is the
**radius-3** (`render_distance=3`) settle; at the default radius 6 the settled
line reads `loaded_chunks=169 prepared_chunks=169 vertices~1137728` (§8.2 G4).
Per window, over the summed
**raw** (unclamped — note `dt` for physics is clamped to 0.25 s at
`play.rs:796`, the probe sum is not) frame seconds `Σ` since the last report:

- `frames=` — always `120` in practice (counter increments by 1 per update).
- `avg_ms = Σ×1000/120`; `fps = 120/Σ` (guarded by `max(EPSILON)`).
- `loaded_chunks = store.len()` — chunks in the store. **No eviction exists**:
  monotonic over a session.
- `prepared_chunks = prepared.len()`. Pushed on first successful mesh
  (`prepare_chunk_now`, `play.rs:600-608`), so during streaming fill
  `prepared < loaded` transiently and `prepared` means "drawable now".
  When settled (all queues empty) `loaded == prepared` over the desired
  square; in a settled idle run both readings give 49/49 at r=3
  (`render_distance=3`; 169/169 at the r=6 default, §8.2 G4).
- `vertices~` — Σ over **all** `prepared` chunks of CPU mesh vertex counts
  across the 4 layers (solid + cutout-mipped + cutout + translucent;
  `play.rs:820-830`). Post-exploration this exceeds the 7×7 figure because
  `prepared` never shrinks. The comparable-in-walk figure is
  `vertices_desired` (§8.1; `play.rs:708-722`), summed over the current 7×7 only.

The `cascade-fps:` line carries **no** streaming fields. The per-window
`jobs`/`stream_ms` classification fields live on the following
`cascade-stream:` line, emitted on the same 120-frame cadence only when
`CASCADE_STREAM_BUDGET=1` (`play.rs:556`, `:842-855`; §8.1): `jobs` = streaming
jobs executed in the window and `stream_ms` = Σ time inside the pump
(accumulated `play.rs:973-981`; per-frame `max_ms`/`hitches>50ms` accounting
at `play.rs:801-812`). Classification for the §8.2 bound (Wave-3 spec §5):
a window is *streaming* iff `jobs>0` and *idle* iff `jobs=0` — classify on
the `cascade-stream:` line's `jobs`, never on `loaded`/`prepared` deltas.
Window 1 is excluded and post-teleport means w2+ (§5/§8.2).

The HUD's on-screen `fps:` (`play.rs:816`, an EMA) is **not** the probe —
never transcribe it. Probe lines go to **stderr** (`eprintln!`); keep
`run.out`/`run.err` separate.

### 5.2 Statistics recipe (exclude window 1, always)

The first window contains the startup burst / first-draw warm-up
(PERF2 first windows: 51.1–52.6 release, 33.9 debug, 18.7 in the discovery
run). **Discard window 1 unconditionally**, then require **≥5 remaining
windows** per condition (Wave-1 PERF brief; 40 s runs yield 13–18).

```sh
grep 'cascade-fps:' run.err | sed -E 's/.* fps=([0-9.]+).*/\1/' | tail -n +2 > fps.txt
wc -l fps.txt                       # n excl. warm-up; must be ≥5
sort -n fps.txt | awk '{v[NR]=$1; s+=$1}
  END{n=NR; m=(n%2)? v[(n+1)/2] : (v[n/2]+v[n/2+1])/2
       printf "n=%d median=%.1f mean=%.2f min=%.1f max=%.1f\n", n, m, s/n, v[1], v[n]}'
# same for avg_ms: sed -E 's/.* avg_ms=([0-9.]+).*/\1/'
```

Report per condition: **median, mean, min, max** of `fps` (median of
`avg_ms` too), window count, and confirm steady-state
`loaded/prepared/vertices~` are constant (else the run wasn't idle-settled).

### 5.3 The vsync ceiling (60 Hz panel)

Windows are wall-clock intervals on a vsync'd 60 Hz display: the floor is
`avg_ms ≈ 16.67`, `fps ≈ 60.0`, **regardless of CPU headroom**. Idle FPS is
therefore ceiling-bound — it can only show *excursions below* the ceiling,
never headroom above it. Bulk windows print exactly 60.0/60.1
(`avg_ms` 16.66–16.67); occasional 60.2–60.5 is probe arithmetic reading
fractionally above refresh — **treat 60.0 as the ceiling**, do not report
"60.5 FPS" as performance. Debug sitting at median 58.6 (`avg_ms` 17.08)
means debug frame CPU *occasionally overruns* vsync. Any regression claim
>5% needs this lens (§9) and a load label (§1.2).

### 5.4 Comparability contract

An idle run is comparable to PERF1/PERF2 **iff**: repo-root cwd, default
seed `3364116392406593341` (bare invocation), real atlas (atlas line names
`local-assets/vanilla-1.8.9`, not the procedural fallback), stationary,
settled `loaded=49 prepared=49 vertices~=369012` in every window
**at r=3** (`render_distance` pinned to 3; radius 3 ⇒ 7×7, `play.rs:26`
legacy const — live radius per §8.2 G4), load labelled. At default settings
(rd 12 → r=6) the comparable settled line is `169/169/1137728`; never judge
an r=6 run against the r=3 line (§8.2 G4). Any deviation (different
seed via `--play --seed`, `CASCADE_ASSETS` set, moved/walked) ⇒ new
condition, reported separately with the deviation stated.

### 5.5 Wave-1 reference numbers (do not re-derive expectations from memory)

| Condition | Median excl. w1 | Mean | Min–max | Windows |
|---|---|---|---|---|
| PERF2 release 40 s ×2 (activated) | **59.9 / 60.0** | 59.64 / 59.82 | 57.4–60.5 / 59.0–60.1 | 18 / 19 |
| PERF2 release 30 s (activated) | 59.9 | 59.58 | 57.5–60.2 | 14 |
| PERF2 debug 40 s (activated) | **58.6** | 58.25 | 56.2–59.5 | 14 |
| PERF1 release 90 s (recomputed) | 59.6 | 58.91 | 53.4–60.1 | 32 |
| PERF1 debug 150 s (recomputed) | 58.1 | 57.56 | 48.3–60.0 | 59 |

All windows above (Wave-1 radius-3 runs): `loaded=49 prepared=49 vertices~369012` at r=3. PERF2's
release medians sit 0.3–0.4 FPS above PERF1's with tighter spread —
explained by falling contention (load ~7→5 vs PERF1's 10–13), not by code
(PERF2 §2.3). Wave-2 PERF verdicts are against this table (spec §7:
release/debug idle medians vs 59.9/60.0 and 58.6 — no settled-state tax).

---

## 6. Startup timing method

### 6.1 Atlas line → first fps line (needs timestamps)

Method (PERF2 §3, threaded-reader harness; ≤0.25 s poll granularity —
sufficient, since the terms are ≥0.19 s): spawn the game, timestamp each
stderr line monotonically from spawn, record `t_atlas` (first
`cascade play: atlas built from …`, `play.rs:281`) and `t_first` (first
`cascade-fps:` line). If `/tmp/perf_audit2/harness.py` survives, it does
exactly this + §4.2 activation;
otherwise replicate with a reader thread — **not** `select()`+buffered
`readline()` (PERF2 discarded that wrapper: it missed buffered pipe data
and fabricated a "no atlas" result).

```
t_atlas   = spawn → GL init + atlas build             (IO-dominated)
t_first   = t_atlas + synchronous chunk work + 120 frames
residual  = t_first − t_atlas − 120 × (first-window avg_ms)/1000
```

### 6.2 Reading the terms

- **`t_atlas` is filesystem luck, not code timing.** Same binary, clean vs
  thrashed machine: 0.19 s → 38 s (PERF2 §3.1). Report it with its load
  label; never headline it. Clean-machine expectation ≈0.2–0.5 s.
- **`residual` is the design term.** Pre-I1 it is the synchronous
  49×(gen+light+mesh+upload) burst in `PlayApp::new` (`play.rs:481-487`,
  after the atlas print): measured **1.18–1.27 s release / 7.92 s debug**
  (PERF1 ts-runs agree: ~1.0–1.6 s / ~7.9 s). Player-visible first frame ≈
  `t_atlas + residual` ≈ 1.4 s release / 8.6 s debug clean.
- **Landed (Wave 2):** startup is centre-chunk-only synchronous
  (generate + light only the centre chunk; the other 48 desired chunks
  stream in through the per-frame budget, `play.rs:523-539`; with
  `CASCADE_STREAM_JOBS=0` the first update drains the queues
  synchronously instead, `play.rs:526-528`). The residual formula no
  longer isolates a synchronous burst — the first 120-frame window
  *contains* budgeted fill jobs. Report instead: `t_atlas`, `t_first`,
  first-window `avg_ms`, and the first `cascade-stream-settled:` line
  (§8.1) as the fill-complete evidence. Do not compare a pre-streaming
  residual to a post-streaming one.

---

## 7. Worldgen timing via `golden_hash` (debug vs release)

Headless, deterministic, and the only timing that must also be
bit-identical. Timings are on **stderr**, hashes on **stdout** — keep the
streams in separate files or the diff check (§7.2) is polluted.

### 7.1 Commands (seed 42, radius 2 ⇒ 25 chunks; the canonical spot-check)

```sh
TMPDIR=/home/ltsber/.cache/mc189-tmp CARGO_BUILD_JOBS=2 \
cargo run --offline -j 2 -p mc189-worldgen --example golden_hash -- \
  --seeds 42 --radius 2 >golden_debug.out 2>golden_debug.err

TMPDIR=/home/ltsber/.cache/mc189-tmp CARGO_BUILD_JOBS=2 \
cargo run --offline -j 2 -p mc189-worldgen --release --example golden_hash -- \
  --seeds 42 --radius 2 >golden_release.out 2>golden_release.err
diff golden_debug.out golden_release.out && echo BIT-IDENTICAL
sha256sum golden_debug.out golden_release.out
```

### 7.2 What to extract

From each `.err` (`golden_hash.rs:733-768`):

- `generator seed=… new_elapsed_ms=…` — one-time construction per seed.
- `elapsed seed=… chunk_x=… chunk_z=… elapsed_ms=…` — per-chunk
  **generate + FNV-hash** wall time (excludes in-game `light_chunk`).
  Report **median / mean / min–max** over n=25 (same `sort|awk` recipe as
  §5.2, on `elapsed_ms=` values; no warm-up exclusion — but note cargo-run
  compile time is *not* in these lines, only binary runtime is).
- `done chunks=… total_elapsed_ms=…` — sanity total.

Reference (PERF2 §2.4, load 4.3–9.7 falling; PERF1 n=75 in parens):
debug median **44.00 ms** mean 45.25 (44.14 / 47.60); release median
**7.84 ms** mean 8.49 (8.00 / 8.73); `generator new` 2.96 ms debug /
0.19 ms release. Bit-identical check (§7.1): both stdout SHA-256 were
`5cf47cace9a2a4c00f7f1bf77a0080a0ba54b83747795997e0d7cf36a3d758d8`
(PERF2 §4/App.B). A `diff` non-empty result is a **worldgen defect**, not a
perf finding — stop and ticket it.

### 7.3 Guardrails

`--radius` ∈ `0..=256` and one run may select ≤ **250,000 chunks**
(`MAX_RADIUS`/`MAX_TOTAL_CHUNKS`, `golden_hash.rs:142-144`, enforced
:516-518 with exit 2) — split large sweeps. Default radius is 1;
`--seeds 42 --radius 2` (25 chunks) is the spot-check size: bigger sweeps
are contention bait on this HDD (§10.5). `--csv` gives
`seed,chunk_x,chunk_z,hash` stdout if a machine join is needed.

---

## 8. Streaming hitch measurement (landed Wave 2; bound restated Wave 3)

Everything in §8 was specified by `wave-01-perf2.md` §5.6 + `wave-02-spec.md`
§I1/C2–C5 and **landed in Wave-2 code** (§3: vars read at `play.rs:555-557`).
The probe/walk formats below are verified against that code; re-run the §3
grep before use and, if a format differs, the code wins. **Pass criteria are
the restated bound in §8.2** (Wave-3 spec §5) — for Waves 3+ it replaces the
Wave-2 spec §9.3 wording; historical texts are not rewritten.

### 8.1 Probe lines (verified formats)

Every 120 frames, after that window's `cascade-fps:` line (when
`CASCADE_FPS_LOG=1`), gated on `CASCADE_STREAM_BUDGET=1` (`play.rs:556`,
emission `play.rs:842-855`, counters reset `play.rs:857-862`):

```
cascade-stream: frames=120 max_ms=41.2 hitches>50ms=0 jobs=118 stream_ms=2103.4 pending_gen=0 pending_prep=3 pending_reprep=5 loaded=56 prepared=54
```

- `max_ms` — max raw frame time in the window; `hitches>50ms` — count of
  frames with raw > 50 ms; `jobs` — streaming jobs executed in the window;
  `stream_ms` — Σ time inside the pump; `pending_gen/prep/reprep` — queue
  depths **at window end**; `loaded/prepared` — as §5.1.
- Counters reset per window (same cadence as §5.1), **except** settled
  totals, which are cumulative since start (Wave-2 C3).

On each queues-empty transition (non-empty → all three empty):

```
cascade-stream-settled: at_frame=N loaded=.. prepared=.. vertices_desired=369012 jobs_total=.. stream_ms_total=..
```

`vertices_desired` sums mesh vertices over the **current square only**
(at r=3 that is the 7×7 square; generally (2r+1)×(2r+1), §8.2 G4)
(PERF2 §5.6.1; `desired_vertices`, `play.rs:708-722`) — at spawn-settle
**at r=3** it is 369012, matching §5.4 (r=3); at the **r=6 default**
spawn-settle it is 1137728 (`loaded=169`, §8.2 G4). The example settled
line above (`vertices_desired=369012`) is likewise the r=3 form. After
walks it is the only `vertices~`-comparable
figure (at the walk's own radius). `at_frame` is the monotonic `frame_count` (`play.rs:478`, emitted
`play.rs:1037-1047` on the queues-empty transition, `queues_pending`
`play.rs:290-292`); the fps probe's `probe_frames` resets each window and
cannot be reused for scripting.

### 8.2 Scripted walk + A/B legacy comparison (the acceptance matrix)

With `CASCADE_STREAM_WALK=1` the client teleports itself (before the player
tick) at frames 180/420/660/900: `(1,0)→(2,0)→(3,3)→(6,3)`
(straight, straight, diagonal-ish, multi-chunk), `fly=true`, `vel=0`,
height per C4 (§3; targets `play.rs:31-38`, frame map `play.rs:362-370`,
teleport block `play.rs:935-950`). The process never self-exits — `timeout` bounds it.

```sh
# legacy baseline (unlimited jobs), then budgeted default, then =2; ×2 profiles
DISPLAY=:0 CASCADE_STREAM_JOBS=0 CASCADE_STREAM_BUDGET=1 CASCADE_STREAM_WALK=1 CASCADE_FPS_LOG=1 \
  timeout 60 ./target/release/cascade >walk_legacy_rel.out 2>walk_legacy_rel.err
DISPLAY=:0 CASCADE_STREAM_BUDGET=1 CASCADE_STREAM_WALK=1 CASCADE_FPS_LOG=1 \
  timeout 60 ./target/release/cascade >walk_budget_rel.out 2>walk_budget_rel.err
DISPLAY=:0 CASCADE_STREAM_JOBS=2 CASCADE_STREAM_BUDGET=1 CASCADE_STREAM_WALK=1 CASCADE_FPS_LOG=1 \
  timeout 60 ./target/release/cascade >walk_j2_rel.out 2>walk_j2_rel.err
# repeat all three with ./target/debug/cascade
```

Activation: §4.2 applies (click on atlas line); the first teleport at
frame 180 is safely after it. Labelling rules unchanged: every run is
**`bare`** or **`activated`** (§4.1/§4.3), never averaged, and a
bare run with zero windows is a stall observation, never "0 FPS".
**w1 excluded; post-teleport = w2+** (§5 below) — verdict windows are
w2+ only (startup/fill burst lives in w1; in legacy mode the whole
initial fill is one synchronous drain, §8.3). Sample load1 before and
during the run per §1.2/§5. Probe-before-activation reads as a stall,
not a hitch (§4.1).

> **Waiver history (KD#12) — pointer, not criteria:** the Wave-2 bound
> this section formerly stated was **not met as written** (PERF2
> FAIL-stated verdict retained in `docs/waves/wave-02-perf2.md`) and was
> **waived by the integrator for host jitter** (verifier-recommended
> PASS-WITH-WAIVER; see `KNOWN_DIFFERENCES.md` #12). Historical texts
> are not rewritten; the restated bound below supersedes that wording
> for Waves 3+. Do not re-judge the Wave-2 runs as PASS under the new
> bound — classify them with their raw numbers shown (§5).

**Pass criteria — restated bound (Wave-3 spec §5 verbatim; replaces
wave-02-spec §9.3 wording for Waves 3+):**

Historical texts are **not** rewritten; runbook §8.2 + KD#12 annotation carry
the new text with a pointer back. Window = one `cascade-stream:` line (120
frames, `play.rs:844`); **w1 excluded**; post-teleport = w2+; *streaming* =
`jobs>0`, *idle* = `jobs=0`. Certifying run: load1 <2.0 before, <3.0 at every
sample during, no competitor cascade/cargo; otherwise **INCONCLUSIVE-contended**
(never PASS/FAIL). Rationale: measured zero-work floor 59.5–61.8 ms (one frame
in 3/99 idle windows, ≈+43–45 ms over the 16.7 ms vsync frame); nominal
streaming frame ≈16.7 + ~14.4 (`stream_ms`/job at w6) ≈31 ms; worst-case stack
≈62+14 ≈76 ms → cap 75 (observed worst stack 71.6, PERF2 walk2 w6). The cap
stays ~4× below legacy straight-cross frames (329–370 ms), so regression
detection is retained. If a future idle control measures floor >65 ms the
integrator re-derives the cap — no silent stretching.

- **Release, budgeted (default jobs=1):** G1 every post-teleport streaming
  window `max_ms ≤ 75`. G2 total streaming-window `hitches>50ms ≤ 2` per run.
  G3 idle windows excluded from G1/G2 but reported (count, worst, hitches);
  idle worst >90 ms at load <3 = HOST-ANOMALY flag (not a streaming FAIL).
  G4 settle oracle — **parameterized by effective stream radius** (Wave-5
  I8-doc wording per `docs/waves/wave-04-perf2.md` §6; both radii reproduced
  exactly on the Wave-5 tree by `docs/waves/wave-05-perf1.md` §2.1/§5).
  Effective radius `r = min(clamp(render_distance, 2, 32), 6)`
  (`effective_stream_radius`, `play.rs:526-528`; `MAX_STREAM_RADIUS=6`,
  `play.rs:62`; default `render_distance=12`, `screens_ui.rs:1272` → r=6).
  Every perf run records `render_distance`, `r`, and settings-file state
  (absent = default rd 12, or pinned value + path + sha256) next to its load
  labels. The oracle applies **per-radius only**: a settle mismatch against
  a table for a different radius is a labelling error (INCONCLUSIVE), not a
  streaming FAIL, and an exact match at the run's own radius is
  oracle-correctness evidence only — bound certification still requires a
  competitor-free, load-clean certifying run (above). The
  `vertices_desired`/`at_frame`/`jobs_total` sequence, legacy-vs-budgeted
  equality at the final centre, and the I5 intermediates disposition apply
  at the run's own radius.
  - **r=3 table (historical Wave-2/3 oracle; applies only when the run pins
    `render_distance=3`):** spawn/idle settle `loaded=49, at_frame=142,
    vertices_desired=369012, jobs_total=142`; walk centres
    `(1,0)=56/205/326624/168`, `(2,0)=63/445/303104/194`,
    `(3,3)=88/742/276472/277`, `(6,3)=109/967/282072/345`
    (loaded/at_frame/vertices_desired/jobs_total).
  - **r=6 default (`render_distance ≥6`, incl. the rd-12 default):**
    idle/spawn settle `loaded=169, at_frame=502, vertices_desired=1137728,
    jobs_total=502`. Walk-centre r=6 settles are **not a fixed table**:
    scripted teleports at frames 180/420/660/900 routinely fire before
    queues-empty at jobs=1, so centres merge — compare an r=6 walk settle
    only centre-by-centre against a settled line emitted for that centre in
    the same run, and never against the r=3 table.
  - **Pin rule for certification:** a certifying run MUST pin
    `render_distance=3` (`~/.config/cascade/settings.json`) as a
    **full-defaults file** (every other field at `GameSettings::default` —
    a minimal `{"render_distance":3}` file is **not** equivalent: missing
    fields zero before `clamp()`, e.g. `max_framerate` 0 → 10) and MUST
    verify the pin two ways: the `cascade play: settings loaded from …`
    stderr line (`play.rs:478`) **and** a spawn settle at `loaded=49`.
    Restore/remove the pin file after the run (record before/after sha256
    or absence). Default-settings (r=6) runs remain valuable diagnostics
    but are labelled by radius and never judged against the r=3 table.
  G5 legacy validation unchanged (straight crosses ≥200 ms).
  G6 (auditor rule, plan gate #4): `stream_ms_total` to final settle within
  ±5% of the Wave-2 band (5076–5255 ms) or explained — this band is
  **r=3 only** (measured at rd=3); do not apply it to r=6 runs (W4 contended
  r=6 idles measured `stream_ms_total` 9288.7–9526.9 ms; an r=6 G6 band, if
  wanted, must be measured competitor-free at r=6 and published
  separately).
- **Debug, budgeted:** D1 every streaming window `max_ms ≤ 250`; **no frame
  ≥500 ms in any post-teleport window incl. idle**. D2 settle oracle identical
  to release (at the run's own radius, G4 above). (Debug `hitches>50`
  unbounded — ~116 ms/prepare is expected.)

`tools/stream_classify.py` encodes G1–G3/D1 only (its header states
G4/G5/G6/D2 are not evaluated there); G4 is hand-checked against the
per-radius table above — no classifier change for this parameterization.
PERF/T2 run it and hand-check one window per run against the raw line.

A legacy run *without* the predicted hitch (G5) invalidates the probe, not
the design — investigate the probe before believing budgeted numbers.

| Check | Procedure |
|---|---|
| Edit immediacy | After settle, break + place incl. one on a chunk border via `tools/border_click_test.py` (Wave-3 border click-test harness); judge by that tool's probe-observed evidence/screenshots (a `LIMIT` verdict is a valid reported outcome, harness retained for manual reuse). Game-side immediacy path: `reprepare_block` (`play.rs:724-746`). |

### 8.3 Why: synchronous costs (legacy arithmetic, PERF2 §5.2–5.3)

Per-chunk: generate ≈8.5 ms release / ≈45 ms debug (§7, generation+hash);
light+mesh+upload ≈16 ms / ≈116 ms (residual method, medium-high
confidence). One straight border cross = 7 gen + 14 prepare ≈ **284 ms
release / 1.94 s debug** in a single frame; diagonal ≈526 ms / 3.6 s;
teleport-to-fresh = the §6.2 startup burst (now: legacy `JOBS=0` first-update
drain, `play.rs:526-528`). §8.2 exists to *measure* these in-game via the
scripted walk and to verify the restated budgeted bound (§5 above; worst
added frame ≈ 1 prepare job: ~16–18 ms release / ~116 ms debug) plus settle
convergence (`vertices_desired` equality, G4).

---

## 9. Reporting template (paste into the wave log, numbers only)

Header per run (attach to every table row / log file):

```text
run=<id> date=<YYYY-MM-DD HH:MM IST> host=asus cores=4
load_before=<1/5/15> load_after=<1/5/15> io_some_avg10=<n>
binary=<debug|release> path=target/<profile>/cascade sha256=<12 chars>… size=<B> mtime=<…>
seed=3364116392406593341 (default) timeout=<s> activation=<bare|activated winid=0x…>
cwd=<repo root> DISPLAY=:0
```

Idle-FPS table (one row per run; §5.2 recipe, window 1 excluded):

| Run | Binary | Load (1-min) | Act. | Windows (tot/excl.) | FPS median | FPS mean | FPS min–max | avg_ms median | loaded/prepared/vertices~ |
|---|---|---|---|---|---|---|---|---|---|
| … | release | … | activated | …/**…** | … | … | …–… | … | loaded/prepared/vertices~ at the run's radius (r=3 example: 49/49/369012; r=6 default: 169/169/1137728) |

Startup table (§6):

| Run | Load | t_atlas (s) | t_first (s) | 1st-window avg_ms | residual/sync term (s) | settled evidence |
|---|---|---|---|---|---|---|
| … | … | … | … | … | … (pre-I1) / first settled line (post-I1) | … |

Worldgen table (§7):

| Profile | Seed/radius (n) | per-chunk median ms | mean ms | min–max ms | generator new ms | stdout sha256 | diff vs other profile |
|---|---|---|---|---|---|---|---|
| debug | 42/r2 (25) | … | … | …–… | … | … | empty = identical |

Streaming matrix (§8.2 restated bound — classify windows by `jobs`:
streaming `jobs>0`, idle `jobs=0`, w1 excluded, post-teleport w2+; report
idle telemetry and load samples with every row):

| Profile | JOBS mode | worst streaming max_ms (jobs>0, w2+) | streaming hitches>50 total | idle windows n / worst / hitches (jobs=0) | jobs_total to final settle | settle frame/time | final vertices_desired | final loaded/prepared | load1 before/during | verdict vs §8.2 (G/D; HOST-ANOMALY / INCONCLUSIVE-contended where §5 applies) |
|---|---|---|---|---|---|---|---|---|---|---|
| release | 0 (legacy) | … | … | … | … | … | … | … | … | … |
| release | default(1) | … | … | … | … | … | … | … | … | … |
| release | 2 | … | … | … | … | … | … | … | … | … |
| debug | 0 / default / 2 | … | … | … | … | … | … | … | … | … |

Rules: numbers only (no adjectives standing in for data); every number
carries its load label; bare and activated runs in separate rows, never
averaged; a >5% move vs §5.5/§7 references must be explained (contention?
binary? code?) or reverted (Wave-1 spec §7 rule, carried into Wave 2 §7).

---

## 10. Pitfalls checklist

1. **Contention masquerading as regression.** Load 10–14 + `io some avg10`
   near 100% swung atlas 0.19→38 s and first windows to 25 FPS (PERF1).
   Label (§1.2), repeat clean, never compare across regimes. Watch for
   other agents' cargo, `golden_hash` sweeps, `git add -n -A` over
   `target/`, search indexing — all present during PERF2.
2. **Unfocused-window stall (§4.1).** Zero windows ≠ 0 FPS. Activate
   (§4.2) or report bare as a stall. `wmctrl -a` by name alone is
   insufficient; use winid + full xdotool sequence.
3. **Vsync ceiling misread.** Idle ≈60.0 release is the panel, not CPU
   headroom (§5.3). "No regression" claims need the ceiling stated;
   excursions *below* it (debug 58.6) are the signal.
4. **Stale binaries.** Debug 94M/`du` (98,583,944 B) vs release 6.8M
   (7,087,488 B) at verify time — sizes differ ~14×, so a wrong-path run is
   silently a different profile. Record `sha256sum`+mtime (§1.3); a binary
   predating the latest `play.rs` edit measures old code. `gate.sh`
   refuses stale smokes for the same reason (`gate.sh:75-78`).
5. **`golden_hash` cap + stream mixing.** >250,000 chunks/run or radius
   >256 ⇒ exit 2 (§7.3). Mixing stderr timings into the stdout hash file
   breaks the bit-identical diff — always `>out 2>err` (§7.1).
6. **First-window contamination.** Always exclude window 1 (§5.2); in §8.2
   verdict windows are post-teleport w2+ only (§5), w1 excluded.
7. **Env-var exactness.** `CASCADE_FPS_LOG=1` means the string `"1"`
   (§3); `=0`/`=true` silently disable the probe and produce a convincing
   zero-window log. Same for `CASCADE_STREAM_BUDGET`/`CASCADE_STREAM_WALK`
   (exact `"1"`, `play.rs:556-557`); `CASCADE_STREAM_JOBS` garbage falls
   back to 1 (§3) — re-grep §3 before use. And `CASCADE_ASSETS` (game)
   ≠ `CASCADE_ASSETS_DIR` (launcher).
8. **Wrong-cwd procedural fallback.** Outside repo root the atlas line
   reads `no usable asset tree; using procedural tiles` (`play.rs:290`) —
   FPS/vertices then describe a different scene (§5.4).
9. **Timeout exit 124 is success-shaped.** `timeout 40 …` killing the game
   is the normal end of every probe run; `wait` echoing 124 is not a crash.
   Probe/walk code must never self-exit (§8.2) — a run ending early with
   exit 0 means something else exited it; investigate.
10. **Threaded-reader trap (§6.1).** `select()` + buffered `readline()`
    fabricates missing-atlas results (PERF2's discarded wrapper). Use a
    reader thread or plain file redirect + polling (§4.2).

---

## Appendix A — gate.sh smokes (context, not perf evidence)

`scripts/gate.sh` (default mode) ends with: `smoke-launcher`
(`CASCADE_LAUNCHER_SMOKE=1`, timeout 20, expects `cascade-launcher smoke ok`),
`smoke-game` (`cascade --help` + `--version`, timeout 20, exit 0 + output,
no display), and with `--release` also `release-game-help` (builds
`-p mc189-game` release, then `--help`). `--quick` skips smokes. These prove
the binaries start and exit cleanly; they measure nothing about FPS. Run
them (§2) before a perf session; if `gate.sh` itself is red, fix that first
— perf numbers on a red tree are not evidence.

## Appendix B — source index for every claim above

| Claim | Source |
|---|---|
| FPS probe emission, fields, 120-frame cadence | `play.rs:463-467,602-632` (format string :621) |
| `CASCADE_FPS_LOG` exact-`"1"` gate | `play.rs:577` |
| `CASCADE_ASSETS` candidates + atlas/stderr lines | `play.rs:187-218` (atlas line :207) |
| `LOAD_RADIUS=3` ⇒ 49 chunks; sync `ensure_chunks` + call site | `play.rs:26`, `:328-375`, `:481-487`, `:722-728` |
| Default seed; no-args launch; `--play --seed` | `main.rs:296,298-351` |
| Window title/size; activation-click HUD text; `can_act` | `play.rs:25`, `:873-876`, `:848`, `:732` |
| `golden_hash` stderr timings; caps 256 / 250,000; stdout formats | `golden_hash.rs:51-64,142-144,516-518,733-768` |
| Activation stall + recipe; contention timeline; startup decomposition | `wave-01-perf2.md` §1.1–1.2, §3 (harness replicated from `/tmp/perf_audit2/harness.py` as read by I8) |
| PERF1/PERF2 FPS + worldgen reference numbers | `wave-01-perf2.md` §2, §4, Apps. A–B; `wave-01-log.md` §2 (G2/G3) |
| Streaming probe/walk formats (landed Wave 2); pass criteria | `play.rs:327-339,555-557,801-855,935-950,1037-1047`; formats specified in `wave-01-perf2.md` §5.6 + `wave-02-spec.md` §I1/C2–C5; **bound restated in `wave-03-spec.md` §5** (runbook §8.2), waiver history `KNOWN_DIFFERENCES.md` #12 |
| Gate smokes; jobs/TMPDIR/offline discipline | `scripts/gate.sh:19-55,386-480`; `.cargo/config.toml` |
