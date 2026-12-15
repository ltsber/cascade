# Wave 7 — Tester T2 report (eviction · flow · void · pose/arbiter rerun · cert attempts)

- **Tester:** T2 (Wave 7), independent live verification. Only this file
  written in-tree; captures/scripts/logs in `/tmp/opencode/w7t2/`. No code
  edits, no commit, no cargo (binary fresh, below).
- **Spec read:** `wave-07-spec.md` §T2/§14, `wave-07-r4.md`,
  `wave-06-t2.md`, current `tools/pose_shot.py` + `tools/compare_animals.py`
  (post-I5).
- **Binary:** `target/release/cascade` sha256
  `7a0b86cffe81e3117444996e7fb5bad40f61549f3f79ee80dd5261e07796d9f2`,
  mtime 2026-12-15 14:05:23 +0530; `find crates -name '*.rs' -newer` = 0
  files -> **used as-is, no rebuild**.
- **Display:** real `:0.0` throughout (`xdpyinfo` rc=0 at start; no Xvfb
  used for any T2 run). All captures pid-match own-window only; foreign
  Cascade windows/processes never touched, activated or signalled. A stray
  `grep -R` of my own (pid 815237, scanning `$HOME`) was killed by me at
  14:30 — own process only.
- **Hosts/load:** loadavg was high all session (1-min 4–24, 5-min ~8–20;
  Xorg/opencode/IO pressure, threads ~800–1000). Foreign Xvfb Cascade
  pid 805009 existed at 14:24 and was gone by 14:29 (`pgrep -x cascade`
  empty in bare before-snapshot); a foreign debug-build Cascade
  (pid 921987, later 932663/942143) ran during the pose run (~15:23 on) —
  never touched; pose captures are own-pid-window + present-delay (see §4).
  Settings (real HOME): render_distance 12 -> effective r6 cap, gamemode
  1 (Creative) at start; restored to gamemode=1 by the games' own
  G-toggle saves after void attempts (verified `gamemode=1 rd=12` at 15:18).

## 1. Eviction LIVE — PASS

Launch 14:30:45 pid 825440, `:0`, RD default (rd12->r6; HUD `(rd 12 r6)`),
`CASCADE_STREAM_WALK=1 CASCADE_STREAM_BUDGET=1 CASCADE_FPS_LOG=1
CASCADE_STREAM_JOBS=0 CASCADE_FLOW_LOG=1`. `JOBS=0` (unlimited drain,
precedent i7live `d.log`) used so queues settle in wall-time on this
contended host; eviction logic is job-count independent. Phases:
STREAM_WALK teleports (frames 180/420/660/900 -> (1,0)/(2,0)/(3,3)/(6,3);
at fps ~2 only frames 180/420 were reached) + manual fly segment
(capture-click own window centre, hold W+sprint-R 50 s). Log:
`/tmp/opencode/w7t2/logs/evict.log`, shots `evict_start/fly_capture/
fly_1..5/end/final.png` (one `import` FAIL at walk-end, labelled).

- **Settled counts bounded, plateau/recede:** `at_frame=1 loaded=169
  prepared=169` (r6 desired 169) -> teleport (1,0) settle 182 -> during
  fly/teleport sequence 195, 208, 207, 206, 205, 204, 210, 215, 216, 217.
  Peak **217** — below the Chebyshev r+margin=8 bound (17²=289) and far
  below Wave-2's monotonic 528. `cascade-fps`/`cascade-stream` probes
  agree (`loaded==prepared==217` tail, pending 0).
- **Eviction lines live (7):** `n=14 centre=(1,3) loaded_now=194`,
  `n=14 (1,4) 193`, `n=14 (1,5) 192`, `n=14 (1,6) 191` (manual fly south,
  one row evicted per new centre chunk), **`n=56 centre=(2,0)
  loaded_now=154`** (frame-420 teleport during fly: loaded recedes
  210->154), then `n=13 (2,3) 204`, `n=13 (2,4) 204`.
- **HUD chunks start/end:** start `chunks: 169 (rd 12 r6)` pos
  8.5/70/8.5 -> fly-capture `chunks: 182` pos 24.5/72/8.5 (teleport
  (1,0), fly ON) -> mid-fly `chunks: 210` pos 14.4/75.4/108.7 ->
  end/final `chunks: 217` pos 35.3–35.7/79–81/64–74.8.
- fps probe ran 1.7–2.3 during this run (contended host; initial
  JOBS=0 sync drain 6,266 ms stream time) — counts above are the metric.

This closes R4's "live eviction NOT OBSERVED" gap (R4 also missed
`/tmp/opencode/i7live/d.log`, which itself had RD2 evict lines n=11/15).

## 2. Flow demo LIVE — PASS (optional break-source: LIMIT)

`CASCADE_FLOW_DEMO=1 CASCADE_FLOW_LOG=1 CASCADE_FPS_LOG=1`, RD default.
Run 1 (14:35:24): early `import` FAILs ×4 (window not viewable until
activated; labelled), t20 shot OK; log tick0 writes=4 -> tick45
writes=46 -> tick110. Run 2 (14:36:28, own-window activate + retry, all
shots OK first try): `flow2_t0.png` (tick15, chunks2, no water in view)
-> `flow2_t2.png` (tick90: blue water flooding foreground left/bottom)
-> `flow2_t6.png` (tick245: player surrounded by water sheet with
falling column centre-frame) -> t12/t20. Log run 2: tick0 writes4
chunks1 -> tick45 writes46 chunks2 -> tick70–85 writes27–40 chunks4 ->
decay to tick325 writes2 chunks1 (basin equilibrated). **Spread vs t0
is unambiguous in the t2/t6 frames.**

Two honest caveats: (a) the player drifts without input in run 2
(HUD pos 9.1/70/7.3 at t2 -> 15.8/70.7/0.6 at t6 -> 35.6/71/20.1 at t20,
face-in-dirt-wall useless frame) — water current pushing the player
entity, observed live, mechanism not code-read by T2; (b) the optional
break-the-source/retract step was **not cleanly driven to a click**:
raycast deliberately passes through fluids (`voxel.rs:468`ff,
Wave-3 fluid-targeting fix), so the still-water source cannot be
LMB-broken directly, and breaking the pillar would not retract flow
(sources never decay, spec §7). Two empirical attempts also failed on
harness grounds: fb1 hung pre-atlas under load 13.5 (log = xkb lines
only), fb2 reached `basin placed` then the shell was aborted by a
server restart (no orphan process left). **Optional item: LIMIT** —
code evidence says retract-on-source-break is unreachable via normal
targeting in this build; flow-log `writes` never returning to zero
while the source stands is the run-2 tick325 writes=2 tail.

## 3. Void guard LIVE — LIMIT (unit-pinned; live path not driven)

Spec §10: survival `Damage` 4 HP/tick for −32≤y<0, `Respawn` at spawn
for y<−32 (all modes incl. Creative). R4 §3 pins this by unit tests
(`voidfall_action_table`, zero-RNG-draw pin, `apply_void_guard` code);
no surviving log then had a `cascade-void` line. T2 attempted live
three times (all `:0`, own pid/window, screenshots+logs in
`/tmp/opencode/w7t2/void*`):

1. **v1** (pitch 46.1°): F/G single taps lost between frames at fps
   4–5 (fly stayed OFF, mode stayed Creative); player wedged in a
   1-block trench at pos 8.5/69/10.7 for 140 s. No void lines.
2. **v2** (pitch 88.8°, F/G as 2 s keydown holds — holds proven to
   register: fly ON screenshot, `gamemode -> Survival` line): creative
   fly-dig descended only to y69.0 in a 1-block hole and stuck;
   survival phase likewise stuck at y68. Plain `xdotool mousedown 1`
   never registered as attack (identical stuck frames 15:05:43→15:07:51).
3. **v3** (`mousedown --window`): started in Survival (gamemode
   persists in settings.json — v2's G-toggle saved it; a T2 finding in
   itself), F correctly no-op, player walked to pos 8.5/70/11.7 facing
   a grass wall, no break-through, no void lines; its G-toggle back
   restored persisted Creative.

Calibrations established live: pitch 350 px sent -> 46.1°, 700 px ->
88.8° (0.0023 rad/px sent, factor ≈1.0 — `border_click_test.py`'s
2.0× note is stale for this build); single-frame key taps unreliable
at fps≤5, 2 s holds reliable; `xdotool mousemove_relative --sync`
hangs against per-frame cursor recentring (one import then hung 3 min
on the dead window — killed own stuck import). Cross-shell staging
also failed once (game died with its launching shell's process group
despite `nohup`).

**Verdict: LIMIT.** Zero `cascade-void` lines in any attempt; the
dig-to-bedrock route could not be driven to y<0 with held LMB in this
environment. The guard itself remains PASS-by-unit per R4 §3
(`voidfall_action_table`, `void_damage_is_absolute_and_draws_no_rng`,
`apply_void_guard` play.rs:3150-3172) — live closure still owed
(needs a working held-attack input path at low fps, e.g. the
border-test click loop at higher fps, or a debug teleport env).

## 4. Pose set + compare arbiter rerun

### 4.1 Pose shots — PASS with framing caveats (present-delay fix verified)

`tools/pose_shot.py` full frozen set (55), **no `--present-delay`
flag (in-tree default 1.6 s)**, out `/tmp/opencode/w7t2/pose-shots/`,
15:18–16:23 under load 7–24 (raised only `--ready-timeout 120
--timeout 300` for the contended host; delay itself untouched).
Self-test first: PASS (asserts default 1.6 + explicit-0). Log:
`/tmp/opencode/w7t2/logs/pose_run.txt`.

- **Tool result: 54/55 OK** in the stock pass — every OK line shows
  pid-match winid and `present-delay slept 1.6s`. Sole failure:
  `cow_baby_idle_yaw90` CAPTURE-FAILED (`import` timeout, load ~20 at
  shot 33) — harness timeout, not a game defect. Labelled retry
  (`--only cow` into `pose-retry-cow/`, 7/7 OK, same default delay)
  recaptured it; copied in -> **55/55 PNGs**, all ≥177 KB, 1280×712.
- **Visual adjudication (all 55, contact sheets `logs/sheet1–4.png` +
  full view of cow_baby retry): zero wrong-species, zero empty.**
  Every frame shows the requested kind (bat fly/hang/idle dark but
  identifiable; cows/mooshrooms/pigs/sheep/horses/wolves/squid/
  ocelots/rabbits all correctly rendered). This is the direct
  contrast with W6-T2 stock: ≥19/55 defective (wrong-species/empty)
  at delay≈0 vs **0/55 defective at the in-tree 1.6 s default** —
  despite foreign debug-Cascade windows being present during shots
  ~14–55. **The I5 present-delay fix is live-verified.**
- Remaining framing LIMITs (correct species, poor framing — specimen
  drift/turn during ready+delay, same trade-off class as W6):
  far-tiny babies ×6 (`chicken_baby`, `horse_baby`, `mooshroom_baby`,
  `pig_baby`, `rabbit_baby`, `sheep_baby` — specks at distance);
  lip-truncated fronts (`mooshroom_idle0/180/270` bodies cut by the
  plateau lip, `pig_idle0`, `sheep_idle0` legs hidden); bat hang/idle90
  small-dark; rabbit_idle0 small rear view. Cow_baby retry is
  medium-small but identifiable (full-viewed).

### 4.2 `compare_animals.py` — FAIL ×15 as printed, artefact-proven (improved, not cured)

Run over the 55-set (`--shots-dir /tmp/opencode/w7t2/pose-shots --out
/tmp/opencode/w7t2/wave-07-pose-report.md`; out kept in /tmp per T2
write scope — integrator copies in-tree). Exit 1. Tool self-test
PASS first. **F1 verified in-tree:** `TEXTURES["horse"] =
entity/horse/horse_black` (compare_animals.py:96, self-test-pinned);
`horse_black.png` exists in local-assets. Horse palette 0.14 (W6,
brown) -> **0.22** (W7, black) — fix correct, still FAIL on dilution.

| Kind | Front (exp) | Side (exp) | Palette W6→W7 | Verdict |
|---|---|---|---|---|
| bat | 1.54 (0.8) ✗ | 1.54 (0.7) ✗ | 0.18→0.43 ✗ | FAIL |
| pig | 1.54 (0.71) ✗ | 1.54 (1.14) ✗ | 0.00→0.06 ✗ | FAIL |
| sheep | 1.54 (0.48) ✗ | 1.54 (0.95) ✗ | 0.11→0.26 ✗ | FAIL |
| cow | 1.54 (0.50) ✗ | 1.54 (0.69) ✗ | 0.22→**0.54 ✓** | FAIL |
| chicken | 1.54 (0.43) ✗ | 1.54 (0.50) ✗ | 0.16→0.38 ✗ | FAIL |
| squid | 1.54 (0.90) ✗ | 1.54 (0.80) ✗ | 0.07→0.17 ✗ | FAIL |
| wolf | 1.54 (0.50) ✗ | 1.54 (1.10) ✗ | 0.07→0.19 ✗ | FAIL |
| mooshroom | 1.54 (0.50) ✗ | 1.54 (0.69) ✗ | 0.10→0.26 ✗ | FAIL |
| ocelot | 1.54 (0.45) ✗ | 1.54 (1.00) ✗ | 0.02→0.04 ✗ | FAIL |
| horse | 1.54 (0.45) ✗ | 1.54 (1.50) ✓ | 0.14→0.22 ✗ | FAIL |
| donkey | 1.54 (0.45) ✗ | 1.54 (1.50) ✓ | 0.21→0.28 ✗ | FAIL |
| mule | 1.54 (0.45) ✗ | 1.54 (1.50) ✓ | 0.12→0.36 ✗ | FAIL |
| skeleton_horse | 1.54 (0.45) ✗ | 1.54 (1.50) ✓ | 0.23→0.45 ✗ | FAIL |
| zombie_horse | 1.54 (0.45) ✗ | 1.54 (1.50) ✓ | 0.11→0.17 ✗ | FAIL |
| rabbit | 1.54 (0.55) ✗ | 1.54 (0.90) ✗ | 0.08→0.22 ✗ | FAIL |

**Measured artefact (mask dump `logs/compare_masks.txt`):** all 30
front/side shots still have bbox = entire ROI (256,106)–(1023,604),
aspect 1.539 ≡ 768/499. The I5 scene-bg change **halved coverage**
(W6: 94–100% of ROI -> W7: **40.3–55.0%**) and every palette fraction
rose (cow now passes palette), because sky is now excluded (top bg
(120,166,255) in all 30). But the two-background model still cannot
represent the real 3-band scene: the mid-band (light grass top +
brown dirt cliff, >24 from both sky (120,166,255) and ground-median
(55,72,38)) remains foreground across the full ROI width/height, so
bbox/aspect/palette-denominator are still terrain-determined. Horse
side "✓" remains arithmetic coincidence (1.54 vs 1.50). **Honest
verdict: scene-bg fix = real improvement, not a cure on real 3D
scenes; §11.3a-style screenshot aspect cannot arbiter these captures**
(the Rust zero-pose extents remain the working fine arbiter, W6 §4).
Carried forward: a 3+-band model (sky/grass/dirt) or subject-segmented
mask is still owed before compare PASS/FAIL means anything.

## 5. Cert attempts

- **Bare strict: PASS.** `tools/bare_wake_check.py` (strict, default
  `:0`, threshold 5/40 s) at 2026-12-15T14:29:20+05:30, out
  `/tmp/opencode/w7t2/bare-cert/`: **exit 0, verdict PASS**, 5
  `cascade-fps` windows ≥5 (fps 13.0/23.6/23.5/10.7/46.0, loaded
  60->120->169), `window_state: CLEAN`, `competitor_present: False`,
  `certifying_clean_desktop: True`. (Loadavg was 4.3–6.9 during; the
  bare spec gates on competitor/window state, not load.)
- **RD3-pinned bound walk: NOT ATTEMPTED-BLOCKED (labelled).** Brief
  condition (competitor-free ∧ load1<2): polls 15:19:22–15:21:55
  load1 7.05–7.71 with T2's own pose child present at every poll;
  post-pose poll 16:36:10 load1 7.47 (competitor-free, load fails).
  ≤3 min poll budget spent as briefed; PERF owns long polls.

## 6. Summary verdicts

| Task | Verdict |
|---|---|
| Eviction live (RD default) | **PASS** — 7 live `cascade-evict:` lines, settled peak 217 ≤289 bound, loaded recedes 210->154 at teleport; HUD 169->217 |
| Flow demo live | **PASS** — t0 dry -> t2/t6 flooded frames; writes 4->46 (chunks 1->4) ->2. Optional break-source/retract: **LIMIT** (raycast ignores fluids; attempts harness-killed) |
| Void guard live | **LIMIT** — 3 dig attempts, zero `cascade-void` lines (held-LMB never registered at fps~4); unit-pinned PASS per R4 §3 stands |
| Pose shots (55, present-delay default) | **PASS** — 54/55 stock OK (+1 import-timeout, labelled cow-only retry OK = 55/55); visually adjudicated: 0 wrong-species, 0 empty (W6 stock: ≥19/55 defective). LIMITs: 6 far-tiny babies, lip-truncated mooshroom/pig/sheep fronts |
| compare_animals arbiter | **FAIL ×15 as printed; artefact-proven** — mask still spans full ROI (aspect 1.54 all), coverage improved 94–100%->40–55%, palette up everywhere (cow 0.54✓; horse_black F1 verified, 0.22). 2-bg model insufficient for 3-band scenes; not evidence against the animals |
| Bare cert (strict) | **PASS** (exit 0, 5/5 windows, CLEAN, certifying) |
| RD3 bound walk | **NOT ATTEMPTED-BLOCKED** — load1 7.0–7.7 at all polls (own pose child present pre-pose; post-pose competitor-free but load 7.47) |

**Integrator actions arising (none taken by T2):** (1) copy
`/tmp/opencode/w7t2/wave-07-pose-report.md` in-tree as the W7 pose
report (T2 write scope = this file only); (2) compare still needs a
3-band/subject-segmented mask before its verdicts mean anything —
do not gate animals on §4.2 FAILs; (3) void live closure still owed
(held-attack input at low fps, or a debug teleport env); flow
source-break retract is unreachable by design via raycast-through-
fluids — decide if that's accepted KD or needs a fluid-targeting
exception; (4) RD3 cert still owed in a load<2 window (bare is now
certified-clean PASS); (5) `border_click_test.py` mouse-factor 2.0
note is stale (measured 1.0×, 0.0023 rad/px sent).

Artefacts: `/tmp/opencode/w7t2/pose-shots/` (55 pose PNGs),
`/tmp/opencode/w7t2/logs/` (evict/flow/void/pose/compare logs, mask
dump, contact-sheet lists), `/tmp/opencode/w7t2/logs/sheet1–4.png`
(contact sheets), `/tmp/opencode/w7t2/bare-cert/`, `evict_*.png`,
`flow2_*.png`, `void*_*.png` in `/tmp/opencode/w7t2/`.

— Tester T2, Wave 7.
