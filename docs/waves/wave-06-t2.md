# Wave 6 — Tester T2 report (pose shots · natural spawn · cert reruns · LOW arbiter)

- **Tester:** T2 (Wave 6), independent live verification. Only this file
  written in-tree; shots in `/tmp/opencode/pose-shots-w6/`; runner variants
  and logs in `/tmp/opencode/w6t2/`. No code edits, no commit.
- **Binary freshness:** `target/release/cascade` mtime 11:01:19 is newer
  than `play.rs` (10:59:25), `glow_renderer.rs` (06:49), and every
  `crates/**/*.rs` (`find -newer` empty) — **release binary used as-is,
  no rebuild**. One cargo run only: §11.3b extent tests
  (`-p mc189-render zero_pose`, jobs=2/offline, fingerprint-fresh):
  **3 passed** (§4).
- **Display:** real `:0.0` (X healthy: `xwininfo -root` rc=0, 1366×768).
  **No Xvfb used.** All captures pid-match own-window only
  (`tools/pose_shot.py` mechanism); foreign Cascade windows
  **50795 / 202963** (present throughout) never touched, activated or
  signalled — see §1.2/§3 for how they nevertheless contaminated
  first-pass captures.
- **Spec read:** `wave-06-spec.md` §T2/§9/§14, `wave-06-r4.md` (F1),
  headers of `tools/pose_shot.py` / `tools/compare_animals.py`.

## 1. Pose shots + compare arbiter (§11.2/§11.3)

### 1.1 First pass (stock `tools/pose_shot.py`, `:0.0`)

55/55 shots tool-**OK** (batches: bat 11:15, sheep/cow/chicken/horse/
rabbit 11:17–11:27, pig/squid/wolf/mooshroom/ocelot/donkey/mule/
skeleton/zombie 11:32, exit-ticks 120). Visual full-size audit of
suspects then **disproved OK at face value**:

- **Wrong species (9, full-view confirmed):** `cow_adult_idle_yaw0` =
  bat; `chicken_adult_idle_yaw90`, `horse_adult_idle_yaw90`,
  `horse_adult_graze_yaw90` = squid; `horse_adult_idle_yaw0` = chicken;
  `rabbit_adult_idle_yaw0`, `sheep_adult_graze_yaw90`,
  `rabbit_adult_graze_yaw90` = black horse; `cow_baby_idle_yaw90` =
  sheep-like animal.
- **Empty specimen (3+):** `bat_adult_idle_yaw0`, `sheep_adult_idle_yaw0`,
  `sheep_adult_idle_yaw90`, `horse_baby_idle_yaw90` (per contact sheet).
- **Unidentifiable/drift-tiny (~6):** `chicken_adult_idle_yaw0` (dark
  blob behind plateau lip), `bat_adult_idle_yaw90` (speck),
  `pig_baby`, `rabbit_baby`, `cow_adult_walk_yaw90`, `cow_adult_idle_yaw45`.

Total ≥19/55 defective despite tool OK. Backup:
`/tmp/opencode/w6t2/first-pass/`.

**Mechanism (measured):** wrong-species files show the *competitor*
window geometry (HUD clipped at left edge — e.g. cow0/chicken0 start
mid-text "itch…", squid files in horse shots likewise), while correct
files show full HUD. `pose_shot.py` captures immediately after the
ready line (printed in `PlayApp::new()`); if `import -window` runs
before the child's own window has presented a frame, it returns the
screen region at that winid — and competitors 50795/202963 sit at
*identical* 1280×720 geometry. Pid-match resolution was satisfied in
every case (winid ∝ own pid); pid-match ≠ content guarantee on this
contended display. This is a harness/environment finding, not a game
defect (own-window captures at delay ≥1.5 s were consistently correct).

### 1.2 Reruns (delay runner in `/tmp/opencode/w6t2/pose_shot_delay.py`)

Same envs/pid-match/cleanup as `pose_shot.py`, plus a post-ready delay
before capture. Passes: chicken pilot delay 3.0 s (11:41, 3/3 OK,
content fixed but specimen drifted); full set delay 1.5 s (24 shots
11:42–12:07, then 31 shots 12:08–12:23 after a load spike timed out the
first invocation at shot 24 — orphan child exited naturally via pose
auto-exit, verified); targeted suspects delay 2.5 s (12:24–12:28,
13/13 OK: wolf0, zombie0, cow_baby, rabbit_baby, rabbit90,
rabbit_graze, pig_baby, chicken_baby, bat hang/fly, chicken0/90, cow90).
**Final set: 55/55 tool-OK PNGs (1280×712) in
`/tmp/opencode/pose-shots-w6/`.**

Final visual audit: **no wrong-species shot remains among audited
finals** (wolf0 = wolf front ✓, zombie0 = green zombie horse ✓ both
fixed in third pass; every full-viewed final shows the requested
species). Remaining final-set LIMITs (correct species, poor framing):
bat idle0/90/hang/fly all small/occluded behind the plateau lip;
chicken0 rear-turned far; cow90 walking/3-4-turned; rabbit_baby,
pig_baby, chicken_baby, cow_baby far-small (~100–180 px);
`rabbit_adult_graze_yaw90` final not full-viewed (sheet-level brown
blob on lip). Specimen drift/turn during the delay is the trade-off
(R4 F3): idle poses still walk/turn under the species scheduler.

### 1.3 `compare_animals.py` over the final set (official §11.3a numbers)

Run with `--shots-dir /tmp/opencode/pose-shots-w6 --out
/tmp/opencode/w6t2/wave-06-pose-report-final.md` (exit 1 = FAIL
verdicts present; the in-tree `wave-06-pose-report.md` deliberately not
written — T2 write scope is this file only):

| Kind | Front (exp) | Side (exp) | Palette | Verdict |
|---|---|---|---|---|
| bat | 1.54 (0.8) ✗ | 1.54 (0.7) ✗ | 0.18 ✗ | **FAIL** |
| pig | 1.54 (0.71) ✗ | 1.54 (1.14) ✗ | 0.00 ✗ | **FAIL** |
| sheep | 1.54 (0.48) ✗ | 1.54 (0.95) ✗ | 0.11 ✗ | **FAIL** |
| cow | 1.54 (0.50) ✗ | 1.54 (0.69) ✗ | 0.22 ✗ | **FAIL** |
| chicken | 1.54 (0.43) ✗ | 1.54 (0.50) ✗ | 0.16 ✗ | **FAIL** |
| squid | 1.54 (0.90) ✗ | 1.54 (0.80) ✗ | 0.07 ✗ | **FAIL** |
| wolf | 1.54 (0.50) ✗ | 1.54 (1.10) ✗ | 0.07 ✗ | **FAIL** |
| mooshroom | 1.54 (0.50) ✗ | 1.54 (0.69) ✗ | 0.10 ✗ | **FAIL** |
| ocelot | 1.54 (0.45) ✗ | 1.54 (1.00) ✗ | 0.02 ✗ | **FAIL** |
| horse | 1.54 (0.45) ✗ | 1.54 (1.50) ✓ | 0.14 ✗ | **FAIL** |
| donkey | 1.54 (0.45) ✗ | 1.54 (1.50) ✓ | 0.21 ✗ | **FAIL** |
| mule | 1.54 (0.45) ✗ | 1.54 (1.50) ✓ | 0.12 ✗ | **FAIL** |
| skeleton_horse | 1.54 (0.45) ✗ | 1.54 (1.50) ✓ | 0.23 ✗ | **FAIL** |
| zombie_horse | 1.54 (0.45) ✗ | 1.54 (1.50) ✓ | 0.11 ✗ | **FAIL** |
| rabbit | 1.54 (0.55) ✗ | 1.54 (0.90) ✗ | 0.08 ✗ | **FAIL** |

**These FAILs are a tool/scene artefact, proven measured:** for all 30
front/side shots the mask covers 361,540–383,232 of 383,232 ROI px
(94–100%) and the bbox is the *entire ROI* (256,106)–(1023,604);
aspect 1.54 ≡ 768/499 (the ROI itself). Corner-median bg pools sky
corners with grass/HUD corners ((98,132,144) or (110,151,217) per
shot), so sky, terrain and HUD are all >24 from bg. Palette
denominator is thus the whole ROI (animal ≈1–23% of mask px) — horse
side "✓" is arithmetic coincidence (1.54 vs 1.50). §11.3a as frozen
cannot arbiter these 3D-scene captures; §11.3b Rust extents (§4) are
the working fine arbiter. (First-pass contaminated set gave the same
shape of result — palette 0.01–0.23 — confirming insensitivity to
which species is in frame.)

**Horse palette F1 impact (per brief, tool not edited):** tool reads
`horse_brown`; runtime pose specimen is variant 0 = `horse_black`.
Top-5s measured: black `[(0,0,0),(2,1,1),(23,25,30),(18,20,24),(8,9,12)]`,
brown `[(82,41,16),(2,1,1),(42,37,29),(18,7,3),(65,27,7)]` — shared
near-blacks mitigate (R4). Tight-box supplementary test (diluted,
indicative only): front black 0.83 vs brown 0.86; side black 0.65 vs
brown 0.70 — **F1 does not flip any horse verdict** under either
method (both fail ROI-tool, both pass tight-box). Impact: LOW,
one-line fix stands owed (`horse → horse_black`).

Supplementary visual aspects (my full-view bbox estimates, ±~10%,
contamination flagged — *not* tool output): cow side ~1.21 (walking
splay; exp 0.69), sheep side ~1.11 (exp 0.95, +17%), horse side ~1.15
(exp 1.50, −23%; Rust zero-pose 1.11 corroborates), horse front ~0.73
(head turned; exp 0.45; Rust 0.56), rabbit side ~1.6 (hop-stretched;
exp 0.90), chicken front/rear ~0.68 (rear-turned; exp 0.43), bat side
visible ~1.1 (lip-occluded; exp 0.70). Automated sky-segmentation
also fails (component leaks into plateau at the feet — measured), so
no cleaner screenshot aspect is claimed.

## 2. Natural spawn live (§12 T2 demo / §14.3)

Own-process launch 11:27:48–11:31:50 (242 s wall) with
`CASCADE_NATURAL_SPAWN=1 CASCADE_ANIMALS_LOG=1`, all other `CASCADE_*`
stripped, default seed, own pgid cleanup (child rc −15 = own SIGTERM;
competitors untouched). Log: `/tmp/opencode/w6t2/natural-spawn.log`.
Player static at (8.5, 70, 8.5) (HUD-verified in screenshots).

**12 spawns logged** (`cascade-spawn:` lines), in 3 groups:

| t (s) | Kind | Pos | dist2D from player |
|---|---|---|---|
| 73.5 | Wolf ×4 (ids 1–4) | (13.5,70,40.5) (14.5,70,41.5) (10.5,70,38.5) (10.5,70,35.5) | 32.4 / 33.5 / 30.1 / 27.1 |
| 151.5 | Sheep ×4 (ids 5–8) | (33.5,72,3.5) (45.5,73,14.5) (43.5,70,5.5) (37.5,72,9.5) | 25.5 / 37.5 / 35.1 / 29.0 |
| 213.5 | Horse ×4 (ids 9–12) | (14.5,67,−76.5) (8.5,67,−77.5) (6.5,67,−67.5) (10.5,67,−76.5) | 85.2 / 86.0 / 76.0 / 85.0 |

- **Ring rule: PASS.** All 12 at dist2D 25.5–86.0 from (8.5, 8.5) —
  inside [24,128], none <24. Group sizes match §9.4 (wolf 1–4→4,
  sheep fixed 4, horse 2–6→4). No water/ambient spawns in 242 s
  (surface light rules; honest null).
- **Caps: no breach evident (exact e not logged — LIMIT).** Probes:
  t118.5 `n=4 kinds=Wolf=4` (tick 591); t238.8 `n=6 kinds=Sheep=2,Horse=4`
  (tick 1191; wolves despawned, sheep 2/4 remain — consistent with
  `can_despawn` at 27–37 blocks). Eligible ≤ ~162 ⇒ creature cap ≤5;
  n=6 arises only via the documented §9.2 group-overshoot (horse
  group of 4 spawned while 2 sheep alive; gate checked once per
  attempt). No sustained over-cap population observed.
- **Errors:** none from the game. Only 2 environment lines (xkbcommon
  locale compose-file missing) — not a game error.
- **Screenshots (`natural_t_first_spawn/t90s/t180s/final.png`): taken
  at first-spawn/+90/+180/final by pid-match, LIMIT-labelled:** no
  animal is discernible in any frame (wolves south at 27–33 blocks sit
  behind the plateau lip and the centre "CLICK TO CAPTURE" banner;
  centre crops inspected — empty). §14.3's *logged* half is met
  (≥1 in-ring spawn with kind+pos, ×12); the *screenshot-identifies-
  animal* half is **not met** by these artefacts. I do not claim
  visual confirmation.

**Verdict: natural spawning PASS on log/probe evidence; screenshot
visualisation LIMIT (occlusion, not absence — animals proven alive by
probes at t118/t238).**

## 3. Cert reruns (attempted-or-labelled, §12/§14.4)

- **Bare certifying run: BLOCKED-WINDOW-STATE, exit 2, at
  2026-12-15T11:10:53+05:30** (`tools/bare_wake_check.py` strict,
  default `:0`, threshold 5/40 s; out:
  `/tmp/opencode/w6t2/bare-cert/`). Tool aborted *before launch*:
  competitors 50795, 202963, 497163 (other agent's then-current pose
  child) present; loadavg 1.14/2.63/3.67; `certifying_clean_desktop:
  false`; binary_mtime 11:01:19 > play.rs (not stale). Truthful
  BLOCKED, not a FAIL-CLEAN and not a pass. No competitor window was
  used, moved or signalled.
- **RD-pinned-3 bound walk classify: NOT ATTEMPTED-BLOCKED.** Brief
  condition (competitor-free ∧ load1<2) never held at my polls:
  11:10 poll competitors present (load1 1.14); closing poll
  12:31:33 competitors 50795+202963 still present (load1 0.94,
  2.07/2.05 5/15-min). One quick check per brief, no polling burn.
  Labelled INCONCLUSIVE-contended by absence of attempt — which the
  brief accepts; an *unattempted-and-unlabelled* cert would fail §14.

## 4. Arbiter LOW-parts verdicts (§9/§11.3b; no geometry edited)

Rust §11.3b pins re-run live: `cargo test -p mc189-render zero_pose`
→ **3 passed** (`w6_arbiter_zero_pose_extents_pinned`,
`mesh_counts_and_zero_pose_bbox`, `zero_pose_axis_aligned_and_shading`).
Pinned zero-pose aspects vs table: horse front .56/side 1.11,
wolf .73/1.18, ocelot .53/1.03.

| LOW item | Verdict | Evidence |
|---|---|---|
| Cow udder slab (5,6,1)@(52,0) | **CONFIRMED-OK** | Final cow90 side: pink udder slab visible under rear belly between rear legs, correct pink palette, flush placement; (63,0) stray is sub-visible at shot scale. Whole-cow side aspect ~1.21 vs table 0.69 is a *table/model-length* deviation (body 18px long × ~22px tall + head ⇒ ~1.0–1.2 expected), walk-contaminated in shot — not an udder defect. |
| Chicken legs (1,2,1) + col-36 line | **CONFIRMED-OK** (legs) / omission stands | Final chicken0 (rear) + pilot front: two thin pale-yellow legs under body, correct colour/placement, visible length. No leg artefact from the unmodelled col-36 1×5 line. Front aspect unmeasurable (rear-turned, far). |
| Sheep 2×6 strip / ears omitted | **CONFIRMED-OK** (ears) / **LIMIT** (strip) | Sheep90 side clean: wool head cube with no ear protrusions (omission as documented), straight wool topline — no missing-chunk defect visible. The strip itself (top rect cols50–51) is not observable from side views. |
| Horse neck/muzzle/ears/tail + (80,0) plate | **WRONG-EXTENT** (silhouette tripwire) | Parts all present & plausible in final horse90/horse0: raised neck, muzzle box with pink nostril spot, ear nubs atop, tail slab hanging at rear, no missing (80,0) plate on head. But zero-pose extents deviate beyond ±15%: front .56 vs .45 (**+24%**), side 1.11 vs 1.50 (**−26%**); screenshot side ~1.15 corroborates Rust. I6's doc-only disposition (Texture pixels pin sizes/UVs, not pivots) stands unrebutted by screenshots — placement fix remains integrator's call with before/after extents. |
| Rabbit remnant (44 px omitted, 854/898) | **CONFIRMED-OK** | Final rabbit90 side: complete readable rabbit (ears up, body, hind leg/foot) with no visible holes/gaps. Remnant texels are by construction unsampled; at shot scale no defect attributable. |
| Bat remnant (107 px omitted) | **LIMIT** | All 4 final bat shots too small/lip-occluded to assess wing taper/wedge/feet remnants (wings folded slab only). First-pass bat imagery was foreign-window content and is not evidence. No verdict possible from this display session. |

Out-of-scope LOWs for completeness: wolf front .73 vs .50 (+46%,
Rust) but side 1.18 vs 1.10 ✓; ocelot front .53 vs .45 (+18%), side
1.03 vs 1.00 ✓ — front tripwire deviations are systematic (heads/
manes widen fronts), reinforcing that the RECALL-LOW table itself is
a weak tripwire (§15 R-7), not proof of geometry error per species.

## 5. Summary verdicts

| Task | Verdict |
|---|---|
| Pose shots (55 frozen set) | **PASS with harness caveat** — 55/55 final PNGs correct-species (audited); stock tool at delay≈0 on this contended display produced ≥19/55 defective first-pass captures (foreign-window content) — integrator should add a post-ready present-delay (~1.5 s) to `pose_shot.py` before trusting OK counts. Remaining LIMITs: bat×4 framing, baby far-small shots. |
| compare_animals (§11.3a) | **FAIL ×15 as printed; artefact-proven** (mask = whole ROI in 3D scenes). Not evidence against the animals. Horse F1 palette bug: real, verdict-neutral (LOW). Tool bg-model needs fixing before PASS/FAIL there means anything. |
| Natural spawn live | **PASS (log/probe) / LIMIT (screenshot)** — 12 spawns (Wolf×4, Sheep×4, Horse×4), all dist2D 25.5–86.0 ∈ ring, caps consistent w/ documented group overshoot, no game errors; no animal discernible in screenshots (occlusion). |
| Bare cert | **BLOCKED-WINDOW-STATE (exit 2, labelled)** — competitors 50795/202963 (+497163 at poll) present; not launched, not certifying. |
| RD-3 bound walk | **NOT ATTEMPTED-BLOCKED (labelled)** — competitor-free∧load<2 never held at 11:10 / 12:31 polls. |
| LOW arbiter | Cow udder ✓, chicken legs ✓, sheep ears-omission ✓, rabbit remnant ✓ CONFIRMED-OK; horse silhouette **WRONG-EXTENT** by tripwire (+24%/−26%, parts present); bat remnant **LIMIT**; sheep strip **LIMIT** (unobservable from side). |

**Integrator actions arising (none taken by T2):** (1) `pose_shot.py`:
wait for window present/viewable (≥1–1.5 s post-ready) before
`import` — first-pass OKs on contended displays are unreliable;
(2) `compare_animals.py`: horse palette `horse_brown→horse_black`
(F1, one line) and a scene-aware bg (sky-only or subject-segmented
mask) — current §11.3a FAILs are meaningless; (3) horse placement
revisit only via Rust before/after extents (screenshots cannot
discriminate pivots, per I6); (4) certs still owed in a
competitor-free window.

Artefacts: `/tmp/opencode/pose-shots-w6/` (55 pose + 4 natural PNGs),
`/tmp/opencode/w6t2/` (logs, first-pass backup, contact sheets, both
compare reports, supplement/mask numbers, bare-cert transcripts).
`tools/__pycache__/` byproduct from imports removed; no other tree
changes by T2.

— Tester T2, Wave 6.
