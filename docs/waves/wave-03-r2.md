# Wave 3 — R2 Review (I2 border harness + I3 mouse sensitivity)

Reviewer R2, read-only audit (code untouched; only this file written; no
live game runs by R2; one scoped cargo test run). Spec:
`docs/waves/wave-03-spec.md` §§R2/§I2/§I3. Evidence audited:
`tools/border_click_test.py` (1191 lines, read in full),
`/tmp/opencode/w3border/i2live{1..6}/` (steps.txt, summary.json, game.err,
screenshots incl. HUD reads), `/tmp/opencode/t2w2/` Wave-2 screenshots,
`play.rs` mouse hunks + `git diff`, `/tmp/opencode/w3mouse/`
(result.json ×4, xi2 logs ×7, measure.py/uinput_inject.py).

## A) I2 — `tools/border_click_test.py`

### A1. Code audit

**Window resolution is pid==child-only; no elimination-only path exists.**
`resolve_window` (`border_click_test.py:657-677`) snapshots pre-existing
windows, then accepts only a window with `w[2] == self.proc.pid` **and**
"Cascade" in the title (`:666-667`). There is no fallback that picks "the
new/other Cascade window" if the pid match fails — failure is
`LIMIT-WINDOW`. A pid-collision with a pre-existing window aborts with
RuntimeError before any window is touched (`:660-662`). Every
actionable call is addressed to `self.winid`: `wmctrl -i -a`,
`windowactivate/windowfocus/windowraise`, `import -window`, all
`keydown/keyup --window`, capture `mousemove/click --window`
(`:492-605,699-704` — grep-verified). The only non-window-targeted
xdotool calls are read-only `getactivewindow` queries and two
pointer-targeted calls (`mousemove_relative :545`, `click :598`) that
rely on the activate/raise immediately before them plus the game's own
X11 confinement while captured (per-frame warp to centre,
`play.rs:919-926`); no code path activates, raises, clicks, or
screenshots a foreign winid. Foreign windows appear only in
before/after snapshots and in the "pre-existing untouched" log line.

**Cleanup signals only our pid.** Single `Popen` (`:623`); grep finds no
`pkill/killall/os.kill/xdotool search/wmctrl -c` anywhere in the file.
`cleanup` (`:987-1011`) terminates/kills only `self.proc`
(`terminate :998`, `kill :1002` after timeout), after releasing keys.
Live corroboration: every run's `windows_after` still lists the
pre-existing user Cascade pid 566205, and steps log "terminating ONLY
our child pid=…" with `rc=-15`.

**Keys are always released.** `key_hold` releases in `finally`
(`:571-579`); `key_tap` (`:564-569`) and every hold add the key to
`held_keys` for the duration, and `cleanup` sweeps `held_keys` with
`keyup --window winid` before signalling (`:989-991`). Minor note:
`key_tap` has no try/finally of its own, so an exception mid-tap relies
on the cleanup sweep — acceptable, and Escape-to-release is itself a
`key_tap` only attempted when captured.

**Confounded-attempt guards (added after runs 4/6; present in current
code, mtime after i2live6).** Three layers, all verified in code:
(i) loop-top `loaded != spawn_loaded` stop (`:882-888`);
(ii) per-attempt `confounded = loaded changed OR |break delta| > 1000`
(`:919-925`), computed after place attempts so a chunk-cross during
the place wait is also caught; candidate acceptance requires
`in_edge_column_est and break.effect and not confounded` (`:931-932`
and again in `compose_verdict :958-962`), and a confounded attempt
stops the loop (`:936-937`). The 1000 threshold sits ~20–60× above
every genuine single-block delta observed in-tree (≤48; run4 control
+32, makeshift breaks +16) and ~64× below the chunk-cross delta it
must reject (+64104, run4 b1) — soundly placed.
(iii) `LIMIT-INTERFERENCE` baseline guard in `wait_settled`
(`:758-764`): first settle **or** baseline-time `loaded != 49` aborts
before the control phase. Known residual holes (non-blocking, see
gate notes): the guard is probe-based, so *within-chunk* steering
(pos/yaw wander with `loaded` pinned at 49) is invisible to it — the
docstring discloses this and demands operator HUD confirmation
(`:47-58`, summary notes, PASS caveat print `:1183-1186`); the
no-settled-line fallback (`:734-739`) skips the interference guard;
a deadline `Limit` raised inside `do_place_attempts` can lose that
attempt's record (events still logged).

**Crosshair detector thresholds validated.** `crosshair_bright_frac`
(`:220-240`) samples the ±7px arms — exactly the pixels
`play.rs:1118-1127` draws (1.5px white, captured-only) — bright =
channel-mean >170; capture acceptance is `cross >= 0.30` with
centre-diff only as no-decoder fallback (`:713-718`). Recomputed with
the tool's own function over all 21 Wave-2 shots in
`/tmp/opencode/t2w2/`: uncaptured (precapture, escaped) = **0.100**
every time; captured = **0.433–1.000** every time — the 0.30 threshold
separates cleanly, matching the docstring's claim. Retrospective
application to w3border runs is equally telling: run3 (accepted on
centre-diff by pre-detector code) scores 0.100 on *every* shot —
false capture, exactly the failure the detector prevents; run4
precapture 0.100 → captured 1.000 → released 0.100. Caveat: runs 5/6
precapture scored 1.000 (bright scene centre and/or window already
captured by a foreign agent); the tool only logs this (`:689-690`)
rather than aborting. Not load-bearing for the verdicts below.

**No chunk-attribution overclaim.** Assertions use only probe verts
deltas / pending / settled lines + screenshots; every verdict surface
(docstring `:42-46`, summary `notes`, PASS stdout caveat) states
neighbour-reprepare attribution is structural (`reprepare_block`) and
position is a timed-move estimate requiring HUD `pos:` confirmation.
The verdict name `PASS-border-exercised` is nonetheless stronger than
the evidence class — it must never be transcribed into the gate
without the HUD check (see A2: this is precisely what went wrong in
runs 4/5, and what the agent's adjudication caught).

### A2. Live-run adjudication (`/tmp/opencode/w3border/i2live*`)

All six runs were contaminated by concurrent agents steering the
shared display / our reused winid `0x06200003`; loads 4.6–10.7. The
agent's adjudication — **tool PASSes in runs 4/5 rejected, overall
LIMIT-REACH, no border-success claim** — is independently confirmed
below. No in-tree text claims border success (grep: `PASS-border`
occurs only as the tool's verdict vocabulary). **LIMIT-REACH is
sound.**

**Run 4 (tool PASS — correctly rejected, two independent grounds).**
Clean start: first settle loaded=49, `vertices_desired=369012`,
baseline `vertices~=369012`; **spawn control break +32 evidenced**
(369012→369044, `pending_after=0`, aim HUD pos 8.5/70.0/8.5 yaw 5.5 —
the "+32 break" of the brief; control *places* all failed to move
verts, 4 attempts). Border phase was then externally steered:
`06_border_positioned.png` HUD reads **pos 2.5/72.8/7.7, yaw 187.4**
where the tool's own input (A-strafe east from spawn, yaw untouched)
implies x≈14, yaw≈0; `b1_aim.png` pos **1.0**, yaw 176.6, pitch 46.1
(tool est: x=15.21, pitch ~78). b1's break delta was **+64104**
(369220→433324) and game.err shows settled `loaded` marching
49→56→63→70→71→78 during the run — a chunk-column stream-in, not a
single-block edit. Focus-steal warns ×2 in steps (active
106954755 = 0x06600003 ≠ ours). Current code's confound guards
(loaded-change and |delta|>1000) both fire on this attempt; the old
code that produced run4 had neither — hence the spurious tool PASS.

**Run 5 (tool PASS — correctly rejected; probe-blind steering).**
Steering began before any tool input: `01_captured.png` HUD already
reads **pos 10.7/70.0/7.9, yaw 45.4, pitch 88.8, slot 1** (spawn is
8.5/yaw 0; the tool had sent only activate+click). Thereafter the
view is black underground (screenshots collapse to ~11–14 KB from
`02_settled` on; centre_diff 0.0 on every break/place); yaw reads
281.8 → 76.4 → 79.0 across phases the tool pitches dy-only; verts
drift without tool clicks (369012 desired → 369076 at settle →
369140 control baseline; +32 jump between control break and place1).
`b1_aim.png`: **pos 10.7/64.3/7.7, yaw 79.0** against the tool's
"est x=15.21, edge column" — the ±16 break/place effects were real
verts changes at the x=10 column underground, not border edits.
`windows_after` shows a foreign Cascade (pid 644721) launched during
the run. Crucially `loaded` stayed 49 throughout, so neither the
current interference guard nor the confound guards would fire on a
run5-type contamination — only the HUD evidence (and the agent's
adjudication) rejects it. This residual hole is disclosed in-tool
and is a gate-note for T2, not a reason to reject the harness.

**Run 6 (LIMIT-TIMEOUT; superseded code).** Pre-fix binary
(`binary_stale_vs_play_rs=True` correctly warned), control break +16,
b0 break/place effected but the attempt record was lost when the
post-place `pitch_to` hit the deadline (append-order bug the current
code fixes at `:930` before `:945-947`). HUDs confirm steering again
(`02_settled` yaw 191.1 pitch 88.8 at spawn pos before any tool
mouse/key input; `b0_aim` pos 2.6). **Run 3** LIMIT-INTERFERENCE
sound (first settle 49 but baseline loaded 66; retrospective
crosshair 0.100 throughout). **Run 2** LIMIT-CAPTURE sound (centre
diffs 0.0076 ×2; retrospective crosshair 0.100). **Run 1**
superseded (centre-diff-only code, no summary.json, loaded→70 stop).

### A3. Static checks (R2-run)

`python3 -m py_compile tools/border_click_test.py` → exit 0.
`python3 tools/border_click_test.py --help` → exit 0.

**I2 overall: PASS** — harness safety properties verified in code;
ghost PASSes of runs 4/5 correctly rejected by the agent's own
adjudication, independently confirmed by HUD/probe evidence; the
border effect itself is **not proven** (LIMIT-REACH stands). Gate
notes below (quiet T2 rerun owed) are conditions on closing the
border *item*, not on the harness deliverable.

## B) I3 — mouse sensitivity (`play.rs` `look_delta`)

### B1. Code audit

- **Single application.** `pointer.motion()` is read once (`:890`)
  and applied once, inside `was_captured && captured` (`:927-933`),
  via `look_delta(m.x, m.y, self.wayland)`. Grep confirms these are
  the only `yaw +=` / `pitch = … +` sites in the file. No second
  application anywhere.
- **Helper scales.** `look_delta` (`:448-451`): X11 `0.0023 * 0.5`,
  Wayland `0.0023` — exactly the spec'd backend-dependent constant
  via the existing `wayland_backend()` split (`:414-417`,
  `self.wayland` cached `:586`). **Pitch clamp unchanged**: helper is
  unclamped; `(pitch + dpitch).clamp(-1.55, 1.55)` at the call site
  (`:931`) identical to pre-fix.
- **Instrument fully removed.** `grep -c CASCADE_MOUSE_DEBUG` = 0,
  `TEMPORARY` = 0, and no `cascade-mouse-debug` /
  `cascade-mouse-heartbeat` strings anywhere in `crates/` or
  `tools/` (the interim instrument that produced the w3mouse logs is
  gone from the tree).
- **Diff scope confined.** Vs HEAD, `play.rs` carries two serialized
  owners' hunks (neither committed): I5's +31-line gated dump block
  in the settled section (env-gated `CASCADE_STREAM_DEBUG_VERTS=1`,
  additive lines; R1 PASS, `wave-03-r1.md` §B) and I3's three hunks —
  helper+comment inserted after `grab_cursor` (`:437-451`), call
  site 2 lines → 3 (`:929-931`), three tests (`:1417-1449`). I3's
  hunks do not touch the I5 dump block, the pump, or `grab_cursor`;
  the warp line and its comment (`:919-926`) are untouched. (An
  unrelated `glow_renderer.rs` depth-mask hunk in the working tree
  belongs to another agent; it is not part of I3's diff.)

### B2. Evidence audit (`/tmp/opencode/w3mouse/`)

R2 recomputed factors from all four `result.json` segment tables
(measure.py sums the temporary instrument's delivered-motion lines
per segment; `ppp=1.0` recorded on every segment, ruling out spec
outcome (c) ppp-scaling on this host). Excluded, honestly:
absolute-positioning segments (`abs_*`, idle), lines=0 segments
(focus never delivered motion), and yaw-factors for pitch-clamped
`+y` segments (pitch pinned at +1.55 ceiling; motion factor still
valid there).

| run (path) | delivered motion ÷ sent px | yaw ÷ (sent × 0.0023) |
|---|---|---|
| warp-on, XTest (pre-fix) | 2.000 on every delivered segment | 2.000 |
| warp-on-uinput, evdev (pre-fix) | 2.000 (11/12 segments; see note) | 2.000 |
| warp-off-uinput, evdev (pre-fix) | 2.000 (all delivered segments) | 2.000 |
| postfix-warp-on-uinput (post-fix) | 2.000 delivered, halved in helper | **1.000** (all x and −y segments: 100 px → 0.23 rad exactly) |

Notes: warp-on XTest has five `lines=0` x-segments (focus lost) —
excluded, not averaged. warp-on-uinput `slow_y_plus` delivered only
80/100 (8/20 bursts, incomplete segment) and postfix `slow_y_plus`
190/100 (19/20) — both are short-delivery anomalies to list as
excluded, not as factor evidence; neither affects the conclusion
(every complete segment in every run is exactly 2.000× pre-fix,
1.000× post-fix). The warp A/B is null: warp-on-uinput ≡
warp-off-uinput segment-for-segment, so the per-frame warp
contributes nothing (consistent with `play.rs:922-924`). Because
the evdev/uinput path (kernel-level, indistinguishable from a real
mouse to the X server) doubles identically, this is **not** the
spec's outcome (b) synthetic-only artefact; outcome (a)'s fix shape
is the correct disposition.

**XI2 pair-generation logs exist and support the slave+master
claim.** `xi2_root2.log` (root selection) and `xi2_slave4.log`
(slave-4 selection) are concurrent recordings of the same physical
bursts: identical timestamps and valuators (e.g. t=22878770
(10.00, 0.00); t=22879859 (−4.00, 0.00) … 7/7 events) arriving as
device 2 (master, source 4) at root and device 4 (slave) directly.
The uinput pair matches the same way (`xi2_uinput_root.log`
device 2/source 20 ≡ `xi2_uinput_slave.log` device 20 at
t=23134000 (3.50, 0.00), t=23134703 (0.00, 4.21)). Precision note:
no single log captures one selection receiving *both* copies; the
dual-delivery attribution is inferred from (i) both copies existing
server-side with identical ts/valuators and (ii) the end-to-end
egui motion sum being exactly 2.000× on both injection paths. That
inference is strong, and the X11-only halving is correct under any
of the possible micro-mechanisms; the code comment (`:439-446`)
states it at the right confidence for this stack/host.

### B3. Tests (R2-run)

Assertions read (`:1417-1449`): X11 halving (200 delivered → ±0.23;
2.0 → 0.0023), Wayland unchanged (200 → ±0.46; 1.0 → 0.0023), zero
stays zero on both backends and helper does not clamp (100 000 →
115.0 — clamp pinned to call site). R2 ran
`TMPDIR=/home/ltsber/.cache/mc189-tmp CARGO_BUILD_JOBS=2 cargo test -p mc189-game --offline -j 2 look_delta`
→ **3 passed, 0 failed** (43 filtered out; game total now 46 =
43 baseline + 3 new pins, zero lost). Clippy `-D warnings` was
**not** run by R2: another agent's `cargo build --release` held the
machine-wide cargo slot (load ~11) for the whole audit window;
T1's workspace clippy remains the clippy evidence path.

**I3 overall: PASS** — factor measured exactly (2.000 pre-fix both
paths/warp states, 1.000±0 post-fix), outcome (a) fix confined to
owned lines, Wayland branch untouched, pitch clamp unchanged,
instrument removed, tests pin the helper and pass under R2's own run.

## Gate notes (for integrator / T2 / D2)

1. **Border item still owed a quiet rerun by T2** (single live
   Cascade, load-labelled). Current `border_click_test.py` has never
   had a live run in its final form (runs 4/5 predate the confound/
   interference/crosshair guards; run 6 predates the append-order fix).
2. **T2 must pass `--mouse-factor 1.0` with the post-I3 binary.**
   The tool default 2.0 was correct for the pre-fix game; I3 halved
   X11 sensitivity, so per sent pixel the yaw/pitch now turns
   0.0023 rad net (tool docstring `:79-87` anticipates exactly this
   re-measurement). With 2.0, `pitch_to(79°)` would actually pitch
   ~39.5° and border aiming would likely miss. Any other xdotool
   pitch choreography from Wave 2 has the same dependency.
3. **T2 must HUD-confirm `pos x ∈ [15,16)` (east) in the aim/break
   screenshots before transcribing any tool PASS** — run5 proves a
   tool PASS can be produced by within-chunk steering that no
   probe-based guard can see (`loaded` pinned at 49, small deltas).
   If the rerun is contaminated, the correct transcription is
   LIMIT-REACH/INTERFERENCE, as the agent adjudicated here.
4. **Control place-back effect was not cleanly evidenced in any
   w3border run** (run4 control break +32 ✓, places ✗; same pattern
   runs 5/6). T2's quiet rerun should evidence control break+place;
   Wave-2 T2 already proved place mechanics, so this is a rerun
   completeness item, not a game defect.
5. **Sensitivity is closed pending integrator acceptance of this
   verdict** (I3 PASS above); D2 needs no KD entry for a corrected
   constant, but the border tool's `--mouse-factor` default/docs
   should be updated by its owner (T2 rerun note suffices if the
   flag is passed explicitly).
6. R2 did not run clippy (contention, §B3) and ran no live game
   (per brief); `cargo test … look_delta` above is R2's only cargo
   run. Working-tree `glow_renderer.rs` depth-mask hunk observed —
   not I2/I3 scope, flagged for its owner/R1 awareness.

**Summary: I2 PASS (harness + LIMIT-REACH adjudication; border
effect unproven, quiet T2 rerun owed) · I3 PASS (sensitivity closed).**
