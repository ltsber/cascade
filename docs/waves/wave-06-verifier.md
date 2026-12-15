# Wave 6 — Verifier report (independent final verification)

- **Role:** Final Verifier of Wave 6, independent live re-execution.
  Read-only on code; **only this file written**. No commit.
- **Repo:** `/home/ltsber/minecraft-1.8.9-rust`, HEAD
  `1bdca8048e30cc92c2a9b38e1c8968754be4374c`
  (`docs: wave 6 spec (mooshroom, natural spawning, screenshot arbiter)`)
  plus the uncommitted Wave-6 tree (31 files before this report, §5).
- **Environment for every cargo run:** `CARGO_BUILD_JOBS=2`, `-j 2`,
  `TMPDIR=/home/ltsber/.cache/mc189-tmp`, `--offline`
  (gate.sh also exports `CARGO_NET_OFFLINE=true` and clamps jobs to ≤2).
  Toolchain: `rustc 1.99.1 (58cf8f9c3 2026-10-13)`,
  `cargo 1.99.1 (5f94df478 2026-08-27)`.
- **Read in full before running:** `docs/waves/wave-06-spec.md` (§14
  exit gate :397-398, §5 bound referral via §12 PERF rows, §7.3, §9,
  §11.3), `wave-06-t1.md`, `wave-06-t2.md`, `wave-06-perf1.md`,
  `wave-06-perf2.md`; plus (for the §14.4 mapping) `wave-06-r1.md`,
  `wave-06-r2.md`, `wave-06-r3.md`, `wave-06-r4.md`, `wave-06-log.md`
  (D1), `wave-06-animals.md`, `TODO.md`/`KNOWN_DIFFERENCES.md` Wave-6
  sections (D2), runbook §8.2 G4, and `wave-05-verifier.md` as the
  format precedent (its §3.4/§3.5 tables are the carried live/R2
  exceptions assessed in §3.4/§3.5 below).
- **Logs (outside repo):** `/tmp/opencode/wave06-verifier/`
  (`gate-default.log`, `gate-release.log`, `golden_hash.log`,
  `golden_capture.log`, `would_stage.txt`).
- **Competitors:** Cascade pids **50795** and **202963**
  (`./target/release/cascade`) were present before, during and after
  the gate runs and at verification close. This verifier never
  activated, raised, clicked, screenshotted or signalled them.
  They are irrelevant to the gate (no window is opened by gate
  smokes) and fatal to bound certification (§3.2) — exactly as in
  PERF1/PERF2-W6 and T2-W6.

## 1. Gate runs — live, both profiles exit 0

| Run | Command | Exit | Wall (external) | Gate-reported total |
|---|---|---:|---:|---:|
| Default | `env CARGO_BUILD_JOBS=2 TMPDIR=/home/ltsber/.cache/mc189-tmp ./scripts/gate.sh` (2026-12-15 13:01:42–13:05:43 +05:30) | **0** | 241 s | `total=4m01s` |
| Release | `… ./scripts/gate.sh --release` (13:05:48–13:07:06 +05:30) | **0** | 78 s | `total=1m18s` |

Verbatim SUMMARY blocks from the live logs:

```text
==================================================================
SUMMARY  (mode=default jobs=2 total=4m01s)
STAGE                  RESULT     TIME  DETAIL
---------------------- ------ --------  ------
preflight              PASS         1s  cargo 1.99.1
fmt                    PASS         7s  cargo fmt --all --check
fmt-fallback           SKIP         0s  no non-member crates
build                  PASS      1m04s  cargo build --workspace --offline -j 2
test                   PASS      1m39s  cargo test --workspace --offline -j 2
clippy                 PASS      1m06s  cargo clippy --workspace --all-targets -- -D warnings
test-fallback          SKIP         1s  no non-member crates
clippy-fallback        SKIP         0s  no non-member crates
public-tree            PASS         2s  python3 tools/check_public_tree.py --history
smoke-launcher         PASS         1s  CASCADE_LAUNCHER_SMOKE=1 target/debug/cascade-launcher
smoke-game             PASS         0s  --help/--version exit 0 (target/debug/cascade)
---------------------- ------ --------  ------
passed=8 failed=0 skipped=3
==================================================================
gate.sh: GATE PASS
```

```text
==================================================================
SUMMARY  (mode=--release jobs=2 total=1m18s)
STAGE                  RESULT     TIME  DETAIL
---------------------- ------ --------  ------
preflight              PASS         0s  cargo 1.99.1
fmt                    PASS         7s  cargo fmt --all --check
fmt-fallback           SKIP         0s  no non-member crates
build                  PASS      1m04s  cargo build --workspace --offline -j 2
test                   PASS        32s  cargo test --workspace --offline -j 2
clippy                 PASS        15s  cargo clippy --workspace --all-targets -- -D warnings
test-fallback          SKIP         0s  no non-member crates
clippy-fallback        SKIP         0s  no non-member crates
public-tree            PASS         2s  python3 tools/check_public_tree.py --history
smoke-launcher         PASS         0s  CASCADE_LAUNCHER_SMOKE=1 target/debug/cascade-launcher
smoke-game             PASS         0s  --help/--version exit 0 (target/debug/cascade)
release-game-help      PASS        11s  release build + cascade --help exit 0 (target/release/cascade)
---------------------- ------ --------  ------
passed=9 failed=0 skipped=3
==================================================================
gate.sh: GATE PASS
```

Release stage detail (verbatim from log): `Finished release profile
[optimized] target(s) in 10.25s` (incremental — the release binary
was still fresh), then release `cascade --help` exit 0 with
`Usage:` present.

Example tests (outside the workspace count, run separately by this
verifier, 7 s combined, both exit 0):

| Example | Command essence | Result |
|---|---|---|
| `golden_hash` | `cargo test -j 2 --offline -p mc189-worldgen --example golden_hash` | **13 passed, 0 failed** |
| `golden_capture` | `cargo test -j 2 --offline -p mc189-worldgen --example golden_capture` | **10 passed, 0 failed** |

Reconciliation note on the brief's arithmetic: T1's 849 already
*inclusively* counts `tests/animals_wave5.rs` **18** inside sim 275
(249 lib + 8 `animals` + 18 `animals_wave5`); that 18-test file was
the Wave-5 Batch-C file already counted in the 803 floor (sim 247 =
221 + 8 + 18 at the Wave-5 gate). Wave-6-new is therefore lib-only:
sim lib 221 → 249 (+28, incl. the 12 `animal_spawn` tests *inside*
the 249, per R2/R3). There is no second, uncounted Batch-C 18 to
add on top of 849 — the live recount (§2) settles this.

## 2. Test-count reconciliation — 803 floor → 849 actual, zero lost

Recounted from **both** live gate logs (identical counts): summing
every `test result: ok. N passed; 0 failed; …` line per binary gives
**849 passed, 0 failed, 5 ignored in binaries + 1 ignored render
doc-test = 6 ignored** in each run. Per-crate aggregate (lib +
integration binaries), Wave-5 settled floor (`wave-05-verifier.md`
§2: 803) vs this verification:

| Crate | Wave-5 settled | Wave-6 expected (T1/R1–R4) | This verifier (both gates) |
|---|---:|---:|---:|
| `mc189-core` | 9 | 9 | 9 |
| `mc189-java-math` | 9 | 9 | 9 (0 unit + 9 `random_oracle`) |
| `mc189-nbt` | 4 | 4 | 4 |
| `mc189-world` | 18 | 18 | 18 |
| `mc189-worldgen` | 64 | 64 | 64 (57 unit + 7 `golden_baselines`; 2 of the 6 ignored) |
| `mc189-protocol47` | 38 | 38 | 38 |
| `mc189-assets` | 30 | 30 | 30 (25 unit + 5 `fixture_install`) |
| `cascade-launcher` | 53 | 53 | 53 (51 unit + 2 `launcher_logic`; 1 ignored) |
| `mc189-render` | 98 | 110 (R1/R3, incl. 5 mooshroom) | **110** |
| `mc189-sim` | 247 | 275 (R2/R3: 249 lib incl. spawn 12, + 8 + 18) | **275** (249 + 8 + 18) |
| `mc189-game` | 137 | 143 (R4: +6 `play.rs`) | **143** |
| `mc189-gui` | 29 | 29 | 29 (1 ignored) |
| `mc189-anvil` | 12 | 12 | 12 (1 ignored) |
| `mc189-registry` | 8 | 8 | 8 |
| `mc189-testutil` | 20 | 20 | 20 |
| `mc189-audio` | 27 | 27 | 27 |
| **Total** | **803** | **849** | **849 passed, 0 failed, 6 ignored** |

Net **+46** over the 803 floor (render +12, sim-lib +28, game +6),
**zero lost**: every crate is ≥ its Wave-5 settled count and the
three changed crates are strictly up. This confirms T1's settled
figure exactly, on both gate profiles, live. The 18 `animals_wave5`
names from the source file all appear `… ok` in the default gate
log (counted by this verifier, zero missing; §3.3).

## 3. Exit-gate items (spec §14 — all required; integrator signs)

Spec §14 exact list (:398): (1) `gate.sh` exit 0 default +
`--release`, clippy `-D warnings` clean on render/sim/game;
(2) tests ≥803 + W6-new, zero lost, §7.3 + §9 scenarios green (T2,
≥2 seeds); (3) live — mooshroom showcase-III shot + stew/shear
logs, natural-spawn demo with ≥1 in-ring spawn logged + screenshot,
pose-compare report with per-species verdict ×15
(PASS/FIXED-evidence/OPEN-KD — silent skip fails); (4) R1–R4
PASS-or-fixed, PERF1/2 attempts recorded (CERTIFIED or
INCONCLUSIVE-contended, never absent), D1/D2/Safety in-tree,
public-tree-history PASS. The bound-certification question (§5
rule via runbook §8.2; spec §12 PERF rows, D-d) is assessed as its
own row because §14.4's "attempts recorded" does not by itself
certify it, and PERF1/PERF2 were tasked to attempt it.

| # | Item (§14) | Assessment |
|---|---|---|
| 1 | `gate.sh` + `--release` exit 0; clippy clean | **PASS** — both exit 0 live (§1); workspace clippy `-D warnings` (superset of render/sim/game) PASS in both |
| 2a | Tests ≥803 + W6-new, zero lost | **PASS** — 849, zero lost vs 803 (§2); examples 13+10 (§1) |
| 2b | Headless Batch-C scenarios (`animals_wave5.rs` 18) | **PASS** — 18/18 reproduced in both gate runs, all names present (§3.3) |
| 2c | §7.3 + §9 W6 scenarios | **PASS-WITH-EXCEPTION** — components pinned green in both gates (mooshroom/bounds/PreyAttack/spawn unit tests, §3.3); formal `tests/animals_wave6.rs` bridge file absent, §7.3's confined-600t/ridge bridge fixtures not landed as integration tests |
| 2d | Restated bound certification (§5 rule) | **BLOCKED-EXCEPTION** — PERF1 + PERF2 both BLOCKED-BY-COMPETITOR (50795+202963 at every poll); RD3 oracle exact in both (W6); RD6 settle exact is carried W5 evidence, **not re-run in W6**; runbook G4 parameterization in-tree (§3.2) |
| 3 | Live evidence (§14.3) | **PASS-WITH-EXCEPTIONS (PARTIAL-PASS)** — natural spawn PASS log/probe, screenshot LIMIT; pose set PASS only via out-of-tree delay runner (stock tool caveat); compare_animals 15/15 FAIL artefact-proven, no in-tree pose report; showcase-III stew/shear live logs not in T2 evidence; carried W5 tempt/wolf/ocelot/horse/squid/bat-hang/panic/graze live LIMITs not closed (§3.4) |
| 4a | R2 conditions C1–C3 (W5 carried) | **PASS-WITH-EXCEPTIONS** — C1 successor half closed W6 (new §7.3 file owed, row 2c); C2 FIXKB closed in tree + tests; C3 deviation documented, integrator accept owed (§3.5) |
| 4b | R3/R4 minors | **PASS-WITH-EXCEPTIONS** — rabbit 854/44 + chestnut 4627 header corrections **landed**; compare F1 horse palette + F2 PENDING-I7 staleness **still owed** (§3.5) |
| 4c | R1–R4, PERF, D1/D2/Safety, public-tree | **PASS-WITH-EXCEPTIONS** — R1/R2/R3 PASS, R4 CONDITIONAL PASS (F1/F2/F3); PERF recorded as INCONCLUSIVE-contended (certification row 2d); D1 log + D2 TODO/KD in tree with stale pending bullets; no standalone Safety file (gate stage + §5 scans are the evidence, W4/W5 precedent); `check_public_tree --history` PASS in both gates (§3.6) |

### 3.1 Gate exit (item 1) — PASS

Both modes exit 0 on the settled tree as found (§1): default
241 s wall (gate total 4m01s), release 78 s wall (gate total 1m18s;
the release binary was fresh, 10.25 s incremental). All 8/9
non-skip stages PASS in each run (fmt, build, test, clippy,
public-tree, launcher + game smokes; release adds
`release-game-help`). The three SKIP stages
(`fmt-fallback`/`test-fallback`/`clippy-fallback`: "no non-member
crates") are the gate's designed no-op when all crates are root
members (16/16, §5), identical in both runs. This supersedes R1's
snapshot clippy FAIL (3 `doc_lazy_continuation` lines in I6's
`model_horse_wolf_ocelot.rs:39-41` at R1 review time, outside
I1/I2 scope): T1 §4, R3, and both verifier gate runs have workspace
clippy `-D warnings` clean on the settled tree.

### 3.2 Restated bound certification (item 2d) — BLOCKED-EXCEPTION

Both independent perf auditors returned the same verdict, for the
same external reason, in different sessions/poll windows:

- **PERF1** (`wave-06-perf1.md`): **BLOCKED-BY-COMPETITOR —
  NOT-CERTIFIED** (gate label INCONCLUSIVE-contended). 25 polls
  over 481 s (12:33:58–12:42:00); pids **50795 and 202963 present
  at every poll** (cargo never), load1 0.09–1.25 (<2 at every
  poll) — no competitor-free + load<2 window ever occurred. Exactly
  one labelled RD=3 diagnostic walk 90 s (competitors before/
  during/after; load-before 0.51, during-max 3.12): classifier
  `VERDICT: INCONCLUSIVE-contended` (exit 2; raw G1 FAIL worst
  116.9 ms, G2 FAIL 141 hitches, G3 PASS). Debug walk and certifying
  RD=3 idle not run (competitor + load-during ≥3 + debug binary
  stale). **RD=3 pin verified** (full-defaults file `083fe5a9…`,
  `settings loaded` line 5, `loaded=49` settles; pin restored
  absent→absent) and **radius-3 oracle reproduced exactly, all
  five centres**: `142/49/369012/142 … 967/109/282072/345`.
  Contended animal pair (RD=3): FPS median 24.6 → 24.45
  (**Δ −0.6%**, mean −2.4%); tick/mesh µs and pose cost
  **INCONCLUSIVE** (no µs probe in-tree; mesh stats discarded at
  `play.rs:3670`).
- **PERF2** (`wave-06-perf2.md`): **BLOCKED-BY-COMPETITOR —
  NOT-CERTIFIED** (independent repeat). 25 polls over 483 s
  (12:49:13–12:57:16); **50795 + 202963 at every poll** (cargo
  never), load1 3.47–13.28 (never <2). Exactly one labelled RD=3
  diagnostic walk 90 s (load-before 3.99, during-max 11.92):
  `VERDICT: INCONCLUSIVE-contended` (exit 2; raw G1 FAIL worst
  123.2 ms, G2 FAIL 146, G3 PASS). **Radius-3 oracle reproduced
  exactly, independently** (same five rows). No idle control,
  animal pair, debug walk or G5 in the blocked branch (debug
  binary stale). Pin restored absent→absent.
- **RD6**: the radius-6 default settle (`502/169/1137728/502`)
  exactness is **Wave-5 PERF1 evidence on the Wave-5 tree**
  (carried), cited in both W6 perf reports only as the r=6 table
  contrast (`169/1137728` vs the pinned `49/369012`). **No RD=6
  run was made in Wave 6** by either auditor — recorded here
  accurately rather than re-claimed; an RD6 spot-check rides the
  owed cert rerun package (§4.1).
- **Bare cert** (T2 §3): `tools/bare_wake_check.py` strict run
  **BLOCKED-WINDOW-STATE, exit 2**, at 11:10:53 (competitors
  50795/202963 + a transient pose child; `certifying_clean_desktop:
  false`; not launched). Labelled, not a FAIL-CLEAN and not a pass.
- This verifier additionally observed both pids still alive at
  verification close (§5 preamble), untouched throughout.

**Runbook G4 parameterization — verified landed in-tree.**
`wave-02-fps-runbook.md:542-580` (read this session; also
PERF1/PERF2 §0, D1 log §3.11): G4 parameterized by
`r = min(clamp(render_distance, 2, 32), 6)`, per-radius-only
oracle (cross-radius mismatch = labelling error/INCONCLUSIVE,
exact own-radius match = oracle evidence only, not
certification), r=3 table (spawn `49/142/369012/142`, walk centres
`(1,0)=56/205/326624/168`, `(2,0)=63/445/303104/194`,
`(3,3)=88/742/276472/277`, `(6,3)=109/967/282072/345`), r=6
default settle (`169/502/1137728/502`), and the pin-RD3 rule
(full-defaults file, verified by `settings loaded` line **and**
`loaded=49` settle; restore after). The DOCFIX landing closes
the W5-owed docs task; it certifies nothing by itself.

Under §5's certifying definition (load1 <2.0 before, <3.0 at
every sample during, no competitor cascade/cargo; otherwise
INCONCLUSIVE-contended, never PASS/FAIL) **no run in Wave 6
certifies the bound, and no PASS is claimed from any competitor
run**. That is an external-window block (now six consecutive
blocked PERF certifications across W4–W6, with two persistent
competitors), not a code failure: the r=3 settle accounting is
exact on this tree in both auditors' diagnostics and the
contended animal delta shows no >5% regression. Item 2d is
therefore **BLOCKED-EXCEPTION**, recorded independently for
PERF1 and PERF2 (never averaged), with the owed reruns in §4.1.
The *attempted-or-labelled* gate rule (spec D-d/§14.4) is
satisfied by both reports; an absent attempt would have failed.

### 3.3 Headless scenarios (items 2b/2c) — 18/18 PASS; §7.3 file exception

**Animals_wave5 Batch-C (item 2b) — PASS.** The 18-test binary
`tests/animals_wave5.rs` reports **18 passed, 0 failed** in *both*
live gate logs, and all 18 test names from the source file appear
in the default gate log (counted by this verifier, zero missing):
rabbit hop/panic/ahead-blocked, squid swim, bat hang/flight,
wolf chase/tame/sit/teleport, ocelot avoid/tame, pig breeding,
live-parent follow, killer bunny, horse tame/graze/foal, two-seed
determinism — i.e. the W5-T2 Batch-C set, unchanged in count.

**Wave-6 §7.3 + §9 components (item 2c) — PASS-WITH-EXCEPTION.**
The frozen §7.3 file `crates/mc189-sim/tests/animals_wave6.rs`
**does not exist** (verified this session; also D1 G39 / D2 check).
Its behaviours are instead pinned piecemeal at unit level, all
green in both verifier gate runs (names counted in the default
log): mooshroom spawn/settle-wander-tempt/bowl-stew-bucket/
shear×3-stays/breed (5 sim tests + 5 render `model_mooshroom`
tests + sounds shear test); bounds probe edges + `None` control
and teleport clamp/degenerate-skip; `WanderLand`/`HopMove`
out-of-bounds repick (2); `PreyAttack` delegate/stall
201st-tick/cooldown/epsilon/zero-RNG (4); spawn director (12
inside sim-lib 249, incl. the seed-42 first-tick pin, ring bounds,
stream-independence both halves — R3 §B2–B5); successor
`baby_pig_halved_aabb_follows_live_parent_wave6`
(`tests/animals.rs:375`, inside the 8). What is **not** landed:
the §7.3 bridge-level integration fixtures as specified
(flat/pool/cave + bounds-rect-over-flat confined-600t never-exits
 + 3-block ridge wound through `AnimalWorld`; the goal-level
stall and probe tests above cover the components, not that
fixture), and no T2 ≥2-seed adversarial rerun of §7.3/§9 is
reported in `wave-06-t2.md` (its live scope was pose/natural/
certs; determinism is pinned in-test). Behaviour evidence is
complete at unit level; the integration-file deliverable is owed
(§4.3) — hence PASS-WITH-EXCEPTION, not a clean PASS on 2c.

### 3.4 Live evidence (item 3) — PASS-WITH-EXCEPTIONS (PARTIAL-PASS)

W6 live evidence is T2's (`wave-06-t2.md`: release binary fresh,
real `:0`, own-pid windows only, competitors 50795/202963 never
touched), supplemented by the carried W5-T2 live labels
(`wave-05-verifier.md` §3.4). Exact labels:

| Behaviour | Live verdict | Evidence |
|---|---|---|
| Natural spawn (§14.3) | **PASS (log/probe) / LIMIT (screenshot)** | 242 s run: 12 spawns (Wolf×4, Sheep×4, Horse×4), all dist2D 25.5–86.0 ∈ [24,128], group sizes per §9.4, caps consistent with the documented group overshoot, no game errors; 4 pid-match screenshots taken but **no animal discernible** in any frame (plateau-lip/banner occlusion) — §14.3's logged half met ×12, its screenshot-identifies-animal half not met (T2 §2) |
| Pose set, 55 shots (§11.2) | **PASS with harness caveat** | Final set 55/55 tool-OK, correct-species on visual audit — but only via T2's out-of-tree delay runner (≥1.5 s post-ready). Stock in-tree `tools/pose_shot.py` captures immediately on the ready line: first pass ≥19/55 defective (foreign-window content at identical geometry; pid-match ≠ content guarantee on this contended display). **In-tree present-delay fix still owed** (§4.3); verified absent this session (only 0.1/0.4 s poll sleeps at `pose_shot.py:338,369`). Remaining framing LIMITs: bat×4 small/lip-occluded, babies far-small |
| `compare_animals` (§11.3a) | **FAIL ×15 as printed; artefact-proven** | All 30 front/side masks cover 94–100% of the ROI (aspect 1.54 ≡ ROI itself; corner-median bg pools sky/grass/HUD) — palette denominators are the whole scene. Not evidence against the animals; the §11.3b Rust extents are the working fine arbiter (3 passed: horse .56/1.11, wolf .73/1.18, ocelot .53/1.03 — T2 §4, reproduced in gate logs). **Scene-aware bg fix owed**; no in-tree `wave-06-pose-report.md` (report lives in `/tmp/opencode/w6t2/` + T2 §1.3 table — not a silent skip, but not landed) |
| Horse palette (F1) | **Bug real, verdict-neutral; fix owed** | `TEXTURES["horse"]=horse_brown` (`compare_animals.py:88`, verified in tree) vs runtime variant-0 `horse_black`; T2 tight-box supplement: neither coat flips any verdict. One-line fix owed (§3.5) |
| Horse silhouette (arbiter) | **WRONG-EXTENT tripwire; parts present** | Zero-pose front .56 vs .45 (+24%), side 1.11 vs 1.50 (−26%), screenshot side ~1.15 corroborates Rust; neck/muzzle/ears/tail all present/plausible. Placement fix remains the integrator's call via Rust before/after extents — OPEN-KD until then (T2 §4) |
| Mooshroom showcase-III + stew/shear logs (§14.3) | **LIMIT / not in T2 evidence** | Code + game tests pin spawn/gives (`gives=282`/`gives=40…x5`, R4 §A4; 143 green in both gates); I7-era artefacts exist under `/tmp/opencode/i7-shots/` with a spawn log, but **no stew/shear live log lines are in the T2/in-tree evidence set** this verifier was tasked to assess. Live retry owed (§4.2) |
| Rabbit hop / bat flight (carried W5) | **PASS (W5-T2, carried)** | Brown adult + white baby mid-hop frames; winged bat, two wing poses (W5 verifier §3.4). W6 pose shots (rabbit side, bat hang/fly) do not supersede these labels |
| Tempt / interact (live, carried) | **PARTIAL** | Zero live follow/interact frames obtained in W5-T2; W6 T2 obtained none either (forced pose shots ≠ tempt behaviour). Headless tempt matrices green in gate logs |
| Wolf tame / ocelot live | **LIMIT / NOT VERIFIED live** | Never framed/aimed live (W5); W6 pose shots are forced poses, not tame attempts. Headless exact (gate logs) |
| Horse-coat / squid-visual / bat-hang live | **LIMITs stand** | Coat not identifiable close-up (W5); squid dry-spawn blob only, swim headless-proven; bat hang by-construction unobservable in open-sky showcase, W6 hang/fly shots lip-occluded (T2 §1.2/§4) |
| Panic / graze (live, carried) | **NOT VERIFIED live** | No hurt→panic or goal-graze live frame exists; both headless-proven. W6 graze *pose* shots exercise `pose_override`, not the `Graze` goal live |

Item 3 as written is therefore met only in part live: natural
spawn is log-proven with the ring rule intact, the pose set
exists and is species-correct, and the Rust extents arbiter
works — while the screenshot-compare tool as frozen cannot
arbiter 3D scenes, its in-tree report/fixes are unlanded, and
the carried behaviour-level live frames remain open. Assessed
**PASS-WITH-EXCEPTIONS (PARTIAL-PASS)**, matching the W4/W5
handling; owed retry in §4.2. This is not a silent skip: every
§14.3 sub-item has a labelled verdict above.

### 3.5 R2 conditions + R3/R4 minors (items 4a/4b)

**R2 conditions C1–C3** (`wave-05-r2.md`, carried; W6 R2 =
`wave-06-r2.md` PASS I3/I4):

- **C1 (Batch-C) — W5 halves closed; W6 §7.3 file owed.** The
  successor edit that was owed at the W5 gate **landed in W6**:
  `baby_pig_halved_aabb_follows_live_parent_wave6`
  (`tests/animals.rs:375`, halved-AABB verbatim, live `parent_id`,
  vel > walk speed and ≈1.25 FollowParent — R2-W6 §B6, green in
  both gate logs). The W5 Batch-C file itself (`animals_wave5.rs`
  18) reproduces (§3.3). The *new* W6 §7.3 deliverable
  (`tests/animals_wave6.rs`) is absent — see item 2c. So: C1 as
  carried from W5 is **closed**; C1-W6 (the §7.3 integration
  file) is the open exception.
- **C2 (killer bunny, FIXKB) — closed in tree.** `ctx.killer_bunny`
  (variant 7 + named) gates `KillerBunnyAttack` at rabbit
  **index 2**, rabbit row 11→12, delegating to the unchanged
  `AttackOnCollide` (`animal_goals.rs:62-65,1228ff,1509,1614`);
  pinned by the two unit tests (`:3171`, `:3247`) and W5 Batch-C
  #14, all present `… ok` in the default gate log (counted this
  session). No W6 regression.
- **C3 (bat floor clamp) — deviation documented; accept owed.**
  Spec `floor+0.5 ≤ y` has no ctx probe; in-code at
  `animal_goals.rs:43-48` (and `:155`): ceiling side clamped,
  descent bounded by ordinary bridge floor collision, symmetric
  clamp one place away if a `floor_dist` probe lands. Headless
  "never below floor" stands (Batch-C #5). The integrator
  accept-as-KD (or add-probe) decision is still not recorded in
  KD/TODO Wave-6 text — owed (§4.3), non-blocking.

**R3/R4 minors:**

- **Rabbit doc correction — LANDED.** `model_rabbit_squid_bat.rs:35`
  now "covers **854/898** px", `:49` remnant "**44 opaque px**"
  (the residual 864 mention is labelled history). R4 §B4 PASS,
  grep-verified this session.
- **Chestnut doc correction — LANDED.**
  `model_horse_wolf_ocelot.rs:27-30`: six coats 4620 px,
  chestnut **4627 px, +7 row 68 cols {2,3,4,51–54}**; `:37`
  "15 files + 3 armor". R3 §B6 PIL recount exact; grep-verified
  this session. (R3 also notes the stale ×1.35 "cannot be
  expressed" line at `model_cow_chicken.rs:55` — doc nit, owed
  with D2 sweep.)
- **Compare F1 — still owed.** `horse_brown` at
  `compare_animals.py:88` (above). Verdict-neutral (T2/R4), one
  line, not yet landed.
- **F2 staleness — still owed.** `wave-06-animals.md` still
  marks I7 wiring **PENDING-I7 / "specced, not in tree"**
  (`:9,25,127,137,154,203-206`, all-LIMIT table `:214-228`,
  M-3 `:267`), and `pose_shot.py:29,346` /
  `compare_animals.py:490` carry the same premise — verified
  this session. I7 has landed and is R4-PASS; the live-capture
  half is now T2-done-with-caveats (§3.4). Wording fix owed
  (PENDING-T2 → landed-with-LIMITs), docs-only.
- **F3 LIMIT** stands as spec'd (specimen matched in render by
  position equality; yaw set at spawn only — R4 §A3). R4 overall
  CONDITIONAL PASS is therefore accurate at signature time.

Classification: executable minors are **non-blocking** (gates
green, geometry/logic unaffected); F1/F2/C1-W6/C3-decision are
the signed exceptions in §6.

### 3.6 §14.4 mapping (R1–R4 / PERF / D1 / D2 / Safety)

- **R1 PASS** (I1 atlas 43 sorted, block path diff-empty; I2
  `head_scale` 1.0 bit-identical). Its snapshot clippy FAIL is
  superseded on the settled tree (§3.1).
- **R2 PASS** (I3 sim III, I4 goals III + successor; minors
  R2-1…R2-4 non-blocking; the mid-audit I7 compile error it
  observed is long settled — game 143 green in both gates).
- **R3 PASS** (I5 mooshroom caps-∅ pixel gate; I6 spawn director
  frozen-verbatim + horse arbiter doc-only, zero builder rows).
- **R4 CONDITIONAL PASS** → **PASS-WITH-EXCEPTIONS** (§3.5:
  I7 PASS; I8 F1/F2 open, F3 LIMIT).
- **PERF attempts recorded** (§3.2) — certification itself is
  item 2d, BLOCKED-EXCEPTION. PERF1/PERF2 files landed after
  D2's check, so `TODO.md` Wave-6 "PERF1/PERF2 — PENDING" and
  "T2 — PENDING" bullets are stale at signature time (refresh
  owed, §4.3; the files exist and are assessed above).
- **D1** log in-tree (`wave-06-log.md`) — but written mid-wave:
  its IN PROGRESS/PENDING statuses predate R4/T1/T2/PERF and
  are superseded by those files + this report (its own §5
  tracks exactly those gaps G37–G42).
- **D2** = modified `TODO.md` (Wave-6 section :600ff) +
  `KNOWN_DIFFERENCES.md` (#24/#27/#28 annotations, new
  #29–#32 mooshroom-caps/spawn-detachment/bat-hang) in the
  would-stage set — the W4/W5 D2 mapping, no standalone file.
  Its "no t2/perf/safety/verifier/pose-report in-tree at D2
  check" statements were true then; T2/PERF have since landed,
  pose-report-in-tree and Safety-file remain absent (below).
- **Safety**: no standalone `wave-06-safety.md` in-tree;
  `check_public_tree.py --history` PASSes inside **both** live
  gate runs (§1), standalone re-run exit 0 ("OK: no game
  artifacts in tree or history"), and the §5 scans over the
  would-stage set find no forbidden paths / new TEMP or
  horizon tokens — the gate stage + this report are the
  evidence (W4/W5 precedent). §14.4's explicit public-tree
  check is met.
- **Integrator independent rebuild** (plan gate #5, spec §12):
  still owed at signature — this verifier's gate rebuilds
  (debug + release) are verification evidence, not the
  integrator's countersignature.

## 4. Owed reruns and integrator actions (conditions of the verdict)

### 4.1 Bound certification reruns (item 2d) — close competitor windows

1. Owners close Cascade pids **50795 and 202963** (auditors may
   not touch them); poll to competitor-free + load1 <2.0.
2. Pin RD=3 per runbook §8.2 (full-defaults settings file; verify
   `settings loaded` line **and** `loaded=49` spawn settle;
   record sha256/absence before/after; restore absent→absent).
3. One certifying 90 s release walk + `stream_classify.py`
   (CERTIFIED only on a certifying-condition classifier PASS —
   competitor-free, load-before <2, load-during <3 at every
   sample), RD=3 idle control, radius-6 settle spot-check
   (`502/169/1137728/502` — owed, not re-run in W6), rebuild the
   **stale** debug binary first (`CARGO_BUILD_JOBS<=2`,
   `TMPDIR=/home/ltsber/.cache/mc189-tmp`, `--offline`) then the
   180 s debug walk if load stays <3, the **bare cert** (T2's
   BLOCKED exit-2 run), legacy G5 straight-cross, and a clean
   competitor-free 0-vs-8-animal pair (add a µs probe if
   hitch/tick/mesh attribution is wanted — none exists in-tree;
   pose cost rides the same discarded mesh build).
Until such a run exists, "restated bound certified under §5"
must be recorded for Wave 6 as **BLOCKED-BY-COMPETITOR** for
both PERF1 and PERF2. **No §5 certification is claimed.**

### 4.2 Live retry (item 3)

- Stock-tool pose rerun after the in-tree delay fix (§4.3):
  first pass clean on a contended display; land
  `wave-06-pose-report.md` in-tree with per-kind
  PASS/FIXED-evidence/OPEN-KD verdicts (the /tmp T2 report +
  §3.4 labels are the input, not the deliverable).
- Showcase-III live shot with stew/shear **log lines** captured
  (`gives=282…` / `gives=40…x5`); natural-spawn screenshot that
  actually identifies an animal (framing/seed fix — log half is
  proven); horse extent decision via Rust before/after extents
  (fix placement or record OPEN-KD — parts are present, the
  ±15% tripwire exceedance is +24%/−26%).
- Carried behaviour frames on a workable seed: tempt-follow /
  interact, wolf tame/sit/collar (bone attempt aimed), ocelot
  close-up, horse-coat/markings close-up, squid in water, bat
  hang (ceiling-fixture spawn — open-sky showcase cannot hang
  by construction), live panic (hurt path) and goal-graze.

### 4.3 Paperwork / minor fixes owed at or before signature

- `tools/pose_shot.py`: post-ready present/viewable delay
  (≥1.5 s class) before `import` — stock OKs on contended
  displays are unreliable (T2 §1.1 mechanism).
- `tools/compare_animals.py`: `horse_brown → horse_black` (F1,
  one line) and a **scene-aware background** (sky-only or
  subject-segmented mask) — current §11.3a FAILs are
  meaningless; until then the Rust §11.3b extents are the
  arbiter of record.
- F2 wording sweep: `wave-06-animals.md` PENDING-I7 → landed
  states with T2 LIMITs; same premise strings in
  `pose_shot.py`/`compare_animals.py`; stale ×1.35 line
  (`model_cow_chicken.rs:55`).
- Land `tests/animals_wave6.rs` (§7.3 bridge fixtures:
  confined-600t bounds, 3-block ridge, mooshroom bridge
  settle/wander/bowl/shear×3) **or** the integrator formally
  transfers those scenarios to the unit + `animals_wave5`
  evidence (recorded in TODO/D1, not silent).
- R2 C3 decision recorded (accept collision-bounded descent as
  KD, or add `floor_dist` probe).
- `TODO.md`/`wave-06-log.md` stale pending bullets refreshed
  at signature (T2/PERF landed BLOCKED/PARTIAL; Safety =
  gate-stage evidence; Verifier = this report; pose-report
  in-tree still absent until §4.2).
- Integrator independent rebuild + tally + countersignature
  (plan gate #5). KD#22 (Wave-2 closeout addendum G22) remains
  carried docs debt outside this wave's gate.

## 5. Tree / remote state

- **Workspace membership:** `cargo metadata --offline --no-deps`
  exit 0 → **16 members** (cascade-launcher, mc189-anvil,
  mc189-assets, mc189-audio, mc189-core, mc189-game, mc189-gui,
  mc189-java-math, mc189-nbt, mc189-protocol47, mc189-registry,
  mc189-render, mc189-sim, mc189-testutil, mc189-world,
  mc189-worldgen).
- **Would-stage set (`git add -n -A`, before this file): 31 files**
  — 17 modified tracked: `KNOWN_DIFFERENCES.md`, `TODO.md`,
  `crates/mc189-game/src/play.rs`,
  `crates/mc189-render/src/{atlas,lib,model,model_horse_wolf_ocelot,model_rabbit_squid_bat}.rs`,
  `crates/mc189-sim/src/{animal_cow_chicken,animal_goals,animal_sounds,animals,entities,lib}.rs`,
  `crates/mc189-sim/tests/{animals,animals_wave5}.rs`,
  `docs/PROGRESS.md` (TODO/KD are D2);
  14 untracked: `crates/mc189-render/src/model_mooshroom.rs`,
  `crates/mc189-sim/src/animal_spawn.rs`,
  `docs/waves/wave-06-{animals,log,perf1,perf2,r1,r2,r3,r4,t1,t2}.md`,
  `tools/{compare_animals,pose_shot}.py`.
  Including this verifier file the set is **32**.
  `git diff --stat` (tracked): 17 files, 3017 insertions,
  175 deletions. No other files — note
  `crates/mc189-sim/tests/animals_wave6.rs` and
  `docs/waves/wave-06-pose-report.md` are **absent** (§3.3/§3.4).
- **Forbidden scan over the would-stage set:** forbidden **paths**
  = **0** (no `local-assets/`, `assets/minecraft/`, `.local/`
  paths, no `.jar`/`.class`/`.mca`/`.mcr`/`.png`/`.ogg`, no
  `level.dat*`); `check_public_tree.py --history` PASSes in both
  gate runs and standalone (exit 0). Runtime asset *path strings*
  in code/docs (existing pattern) are not committed assets.
  Word-boundary TEMP scan (case-sensitive `\bTEMP\b`): **3 hits
  over full contents, all pre-existing at HEAD and unchanged**
  (`KNOWN_DIFFERENCES.md` 1 + `TODO.md` 2, the historical
  per-crate TEMP `[workspace]`-tables prose — verified in
  `HEAD:` copies, identical accounting to W4/W5);
  **added-lines scan = 0**, untracked-new-files scan = **0**
  (case-insensitive adds only the pre-existing `temp worlds`
  prose at `TODO.md:151` and `Temp tree helper` at
  `atlas.rs:1149`, both at HEAD; added-ci also 0) — the new
  content is TEMP-clean. (The brief's "TEMP grep empty" holds
  for added/new content, not full contents; recorded exactly.)
  Word-boundary `\bhorizon\b` scan = **0** over the would-stage
  full contents (case-sensitive and case-insensitive), added
  lines, and untracked files alike. (This verifier file is
  excluded from those counts, as in Waves 3–5; its own
  scan-pattern literals would otherwise self-match.)
- **Remote:** `git ls-remote origin HEAD refs/heads/main` →
  `1bdca8048e30cc92c2a9b38e1c8968754be4374c` for both (exit 0),
  identical to local HEAD. HEAD has not advanced beyond
  `1bdca80`; the 31 files above (+ this verifier) are the
  uncommitted Wave-6 working tree awaiting the integrator's
  commit. No commit was made by this verifier.
- **Competitor at verification close:** pids **50795 and 202963**
  (`./target/release/cascade`, winids `0x05600003`/`0x05a00003`)
  still present; untouched.

## 6. Recommended gate verdict (exact wording)

> **Wave 6 gate: PASS-WITH-EXCEPTIONS** — `scripts/gate.sh` and
> `scripts/gate.sh --release` both exit 0 live on HEAD `1bdca80`
> plus the uncommitted Wave-6 tree (Verifier, this report; 849
> tests passed, 0 failed, 6 ignored in both runs, zero lost vs
> the 803 Wave-5 floor — render 110 incl. 5 mooshroom, sim 275 =
> 249 lib incl. spawn 12 + 8 + 18 `animals_wave5`, game 143;
> example tests `golden_hash` 13 / `golden_capture` 10);
> fmt/clippy/public-tree/smokes PASS. Headless scenarios PASS
> (Batch-C 18/18 reproduced in both verifier gate runs; Wave-6
> mooshroom/bounds/PreyAttack/spawn components unit-pinned
> green — formal `tests/animals_wave6.rs` bridge file owed);
> R2 C1's successor half is closed W6, C2 killer-bunny FIXKB is
> fixed in code + tests (`KillerBunnyAttack` at rabbit index 2),
> and C3's bat floor-clamp deviation is documented in-code
> (integrator accept-as-KD still owed); rabbit 854/44 and
> chestnut 4627 header corrections have landed, while compare
> F1 (`horse_brown` vs runtime `horse_black`) and F2
> (PENDING-I7 staleness) fixes remain owed. Restated-bound
> certification is **BLOCKED-EXCEPTION**: PERF1 and PERF2 both
> BLOCKED-BY-COMPETITOR — Cascade **50795 and 202963 present at
> every poll** (481 s/25 polls and 483 s/25 polls; still present
> at verification close) — so no certifying run exists; both
> auditors reproduced the RD=3 oracle exactly (all five centres;
> RD=6 exactness is carried W5 evidence, not re-run in W6), the
> runbook §8.2 G4 radius-parameterization is in-tree (verified
> §3.2), the bare cert was BLOCKED (exit 2, labelled), and the
> owed work is the §4.1 reruns (close 50795+202963 →
> competitor-free + load1<2 poll → RD-pinned certifying release
> walk + classifier PASS + RD3 idle + RD6 spot-check + rebuilt
> debug walk + bare cert + clean 0-vs-8 pair). §14.3 live
> evidence is **PARTIAL-PASS**: natural spawn PASS on
> log/probe (12 in-ring spawns) with screenshot LIMIT; pose set
> PASS only via an out-of-tree delay runner (stock
> `pose_shot.py` present-delay fix owed in-tree);
> `compare_animals` 15/15 FAIL artefact-proven (scene-aware bg
> fix + in-tree pose report owed; horse extent WRONG-EXTENT
> tripwire OPEN-KD); showcase-III stew/shear live logs and the
> carried rabbit-hop/bat-flight PASSes aside, tempt PARTIAL
> and wolf-tame/ocelot/horse-coat/squid-visual/bat-hang LIMITs
> with panic/graze live NOT VERIFIED stand. This is **not** a
> clean PASS and claims **no** §5-bound certification on
> Wave-6 evidence; absent integrator signature on these
> exceptions and the §4 reruns, the verdict reverts to
> **FAIL — stay open**.

Go/no-go to integrator: **GO-WITH-EXCEPTIONS as worded above** —
commit may proceed only with the exceptions signed/recorded and
the §4 reruns carried by name (bound re-certification in a
competitor-free window incl. bare cert; horse extent fix and
compare_animals scene-aware bg + F1; pose_shot in-tree delay +
in-tree pose report; §7.3 bridge file or formal transfer; live
retry for showcase-III logs and carried behaviour frames). Both
gate exits, the 849-test reconciliation, the headless Batch-C
18/18, and the C1-successor/C2 closures are certified by this
verification.

Evidence: `/tmp/opencode/wave06-verifier/gate-default.log` +
`gate-release.log`, `golden_hash.log`, `golden_capture.log`,
`would_stage.txt`; in-tree `wave-06-t1.md`, `wave-06-t2.md`,
`wave-06-perf1.md`, `wave-06-perf2.md`, `wave-06-r1.md`,
`wave-06-r2.md`, `wave-06-r3.md`, `wave-06-r4.md` (F1–F3),
`wave-06-log.md`, `wave-06-animals.md`, runbook §8.2 (`:542-580`).
No code was edited and nothing was committed by the Verifier; the
only in-tree write is this report.
