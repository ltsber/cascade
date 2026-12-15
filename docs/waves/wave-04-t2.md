# Wave 4 — Tester T2 report (Batch-C integration tests + live check)

Tester: T2 (independent, Wave 4). Date: 2026-12-15.
Scope per brief: (1) land the Batch-C integration file owed by the
R2 B13 condition (`crates/mc189-sim/tests/animals.rs`, spec §6/§15.2
scenarios through the real `AnimalWorld` + `species_scheduler`), and
(2) a live `CASCADE_SPAWN_ANIMALS=1` check on the real display.
Writes: this file + `crates/mc189-sim/tests/animals.rs` only. No
commit (integrator owns commits); no other file edited by T2
(the tree carries unrelated in-flight changes from other agents).

## Commands run

```text
CARGO_BUILD_JOBS=2 TMPDIR=/home/ltsber/.cache/mc189-tmp \
  cargo test -p mc189-sim --test animals --offline
  → 8 passed; 0 failed
CARGO_BUILD_JOBS=2 TMPDIR=/home/ltsber/.cache/mc189-tmp \
  cargo test -p mc189-sim --offline
  → 169 lib tests passed; 8 integration tests passed; 0 failed
CARGO_BUILD_JOBS=2 TMPDIR=/home/ltsber/.cache/mc189-tmp \
  cargo clippy -p mc189-sim --offline --all-targets -- -D warnings
  → clean (no warnings)
rustfmt --edition 2021 --check crates/mc189-sim/tests/animals.rs
  → clean. (Package-wide `cargo fmt -p mc189-sim -- --check` reported
    diffs only in pre-existing files — inventory.rs/lib.rs/survival.rs —
    none of them touched by T2.)
```

All runs `--offline`, cargo jobs ≤2, TMPDIR set, as required.
Measured values below were captured with a temporary `--nocapture`
probe pass over the same tests (probe lines removed afterwards;
assertions and seeds unchanged).

## Part 1 — Headless scenarios (`crates/mc189-sim/tests/animals.rs`, 8 tests)

Fixtures copy the `animals.rs` in-file patterns: `FlatWorld`
(top block y=63, feet/surface y=64, unbounded x/z; grass id 2 or
stone id 1 top) and a bounded `PoolWorld` (stone bed top y=64,
water y=64..=67, surface top y=68). Every animal gets the real
`species_scheduler(params)` installed (the caller step the
framework contract requires) and `persistence_required=true` so
600–3000-tick behavioural runs are not ended by the separately
unit-tested despawn band; that flag changes no goal/probe/RNG
behaviour exercised here.

| # | Scenario (spec §6) | Verdict | Measured evidence |
|---|---|---|---|
| 1 | Wander: pig >2 blocks net displacement / 600 ticks, grounded (2 seeds) | **PASS** | seed 42 net 28.95 blocks, seed 1234 net 41.70 blocks; y=64.0 + `on_ground` every tick; walk_phase ≫ 2-block travel bound |
| 2 | Graze: sheep head_pitch=0.85 on grass within 3000 ticks; never on stone | **PASS** | grass: first graze pitch observed at tick 257; stone: 3000 ticks, pitch 0.85 never seen (IdleLook range is ±0.35) |
| 3 | Tempt: cow + wheat 296 follows player to stop band; stone (wrong item) control | **PASS** | wheat: stop dist 1.8625 in 31 ticks (band (1.5, 2.0]); stone: same 31-tick window ends at dist 13.31 — see note (a) |
| 4 | Tempt matrix per species (+ pig/wheat wrong-food control) | **PASS** | pig/carrot 30t→1.75, sheep/wheat 32t→2.00, cow/wheat 31t→1.86, chicken/seeds 27t→1.90; pig with wheat ends at 4.13 (no follow) |
| 5 | Panic: hurt pig flees attacker ≥3 blocks; window expiry | **PASS** | attacker distance 3.0 → 13.5 in the 30-tick window (panic speed 0.35); `panic_ticks==0`, attacker cleared; tick 31 speed back to walk 0.22 |
| 6 | Swim: animal afloat in surface band after 200 ticks, not sunk to bed (600 ticks sampled) | **PASS** | pig spawned on bed (y=64) in 4-deep pool; ticks 201–600 feet y ∈ [67.88, 68.12] around surface top 68 (limit cycle ±0.12 — spec R-6 oscillation is small and bounded, bed is 4 below surface) |
| 7 | Baby: halved AABB; `FollowParent` inert in Wave 4 (`parent_pos=None`) | **PASS (inert as documented)** | baby pig 0.45×0.45 vs adult 0.9×0.9; first active tick speed exactly walk 0.22 (not `FollowParent` 1.25 toward the mother 10 blocks east — bridge sets `parent_pos=None`, animals.rs:489); baby then wanders grounded 600 ticks (walk_phase 399) |
| 8 | Determinism: same seed ⇒ identical pos/yaw/walk_phase after 600 ticks (2 seeds) | **PASS** | seeds 42 and 777, pig+sheep+chicken (chicken spawn egg draw included in the shared-stream order): bit-identical results on re-run; animals demonstrably walked (walk_phase 367–548) |

Notes on test design:

- (a) The wrong-item controls are seed-proof rather than
  lucky-heading: the control runs exactly as long as the
  right-item approach took, and wander (walk speed) can cover at
  most ~80% of the distance tempt (walk×1.25) covered in that
  window, so reaching the ≤2.0 stop band is displacement-
  impossible for any wander heading.
- (b) Tempt assertions stop at first entry into the stop band:
  once within 2.0 the `Tempt` goal disengages and `WanderLand`
  legitimately takes over, so "still in band after N more ticks"
  would be a false requirement.
- (c) Swim asserts a ±1.5 surface band (bed is 4.0 below the
  surface, so bed-sinking is excluded by construction); the
  measured limit cycle is far tighter (±0.12).
- (d) Baby "inert" is asserted by speed on the first active tick
  after a scheduler-less settle, which is direction-independent:
  any `FollowParent` activity would show speed 1.25.

**Part 1 verdict: PASS.** The R2 B13 condition (Batch-C file
covering wander-in-pool-distance, per-species tempt, panic
distance, swim-afloat, baby wander, graze-through-`AnimalWorld`,
species-scheduler determinism) is now landed as executable tests.

## Part 2 — Live check (real X display, own instance only)

Environment: `xdpyinfo` healthy on `:0` (X.Org 21.1.26) — **real
display, not Xvfb** (no XVFB-LIMIT labelling needed). An
integrator-owned cascade instance (pid 50795, window
`0x05600003`) was already running; it was never activated,
screenshotted, or signalled (verified alive throughout). T2 ran
only its own release instances, windows resolved by pid
(`xdotool search --pid`, window `0x05a00003`):

| Run | pid | Seed | Spawn area | Log |
|---|---|---|---|---|
| 1 | 62186 | 42 | ocean (player y=61 underwater) | `/tmp/opencode/t2w4/game.err` |
| 2 | 67269 | 1234 | ocean (same) | `/tmp/opencode/t2w4/game2.err` |
| 3 | 69207 | 7 | land hilltop (player y=125) | `/tmp/opencode/t2w4/game3.err` |

All with `CASCADE_SPAWN_ANIMALS=1 CASCADE_ANIMALS_LOG=1
CASCADE_TEMPT_ITEM=296`, `./target/release/cascade --play`.
Boot evidence each run: `spawned 5 showcase animals (ids
[1..5], entity_atlas=true)`. Screenshots are `import -window`
captures of the own window only, in `/tmp/opencode/t2w4/`
(25 PNGs). Mouse capture/look and WASD were exercised on the
own window only (seed 7 run) to frame the animals.

### Live verdicts per behaviour

| Behaviour | Live verdict | Evidence |
|---|---|---|
| 4 species visible | **PARTIAL** | Pig: full body, seed 42 t0. Chicken: full side profile, seed 42 t0/t5/t15. Cow: multiple frames, seed 7 t0/t6/t20 (body, legs mid-stride, horns). Sheep: wool body+legs foreground, seed 7 look3/look6b/aim1 — head consistently out of frame, so identification rests on wool/legs plus context. All four species are drawn with textures/models; no single frame shows all four cleanly. |
| Baby pig visible | **NOT VERIFIED visually** | n=5 animals ticked live (probe), but no screenshot distinctly identifies the baby pig (a tiny speck beside the seed-42 pig is not claimable). Headless baby scenario passes (Part 1 #7). |
| Wander (movement between shots) | **PASS** (with caveat below) | Seed 7 cow changes position/orientation/leg pose across t0→t6→t20→(gone at t40). Probe `pig0`: tick 595 `[31.4, 73.0, 42.0]` → tick 2896 `[80.9, 70.0, 34.6]` — continuous locomotion far beyond spawn. Caveat: by tick ~3900 pig0 walked off the terrain edge and fell into the void (y −205 → −507 → −7684 by tick 5831, still falling at kill). Wander has no world-edge/floor guard once it leaves generated terrain — flagged for the integrator, outside T2's test-only scope. |
| Tempt-follow (wheat held via env) | **PARTIAL-PASS** | Seed 7: cow and sheep repeatedly converge on the player — cow fills the frame at t20, sheep+cow are back at the player's feet in look6b after being absent in look4/look5 (~40 s apart), consistent with tempt re-engagement after wander. Not isolated quantitative proof: the probe line reports only pig0, and spawn offsets are small (2.5–5 blocks), so individual frames cannot exclude wander. Headless tempt is exact (Part 1 #3/#4). |
| Swim | **PASS** | Seeds 42/1234 spawn the showcase in the ocean: animals spawned on the bed float at the surface (pig+chicken silhouetted at the waterline from the underwater camera; probe pig0 tick 593 `[11.0, 64.1, 11.0]` — xz frozen at spawn, y at surface). Observed side-effect: in water, `Swim` (priority 0) produces no horizontal drive, so tempted/wandering animals stay xz-frozen until they leave the water. |
| Panic | **NOT VERIFIED live** (optional per brief) | No live path exists in Wave 4: `play.rs` never calls `AnimalWorld::hurt` (grep: no matches), so in-game clicks cannot hurt animals; a centred click attempt on the cow produced no Hurt event. Headless panic passes exactly (Part 1 #5). |
| Graze (visual) | **NOT VERIFIED live** | Sheep head is out of frame in every clear seed-7 shot. Headless graze passes (Part 1 #2, first pitch at tick 257). |

Additional live observations (no action taken, recorded for the
integrator):

- At seeds 42 and 1234 the showcase spawns on the seabed
  (`surface_y` returns the bed under water), so the §15.3
  "wandering near spawn" evidence only materializes on land
  spawns (seed 7). Consider whether the showcase should prefer
  dry columns — spec §9 as written accepts any first-solid.
- Frame rate with two instances on `:0` was ~4 fps during chunk
  streaming settle, recovering to ~29–33 fps once settled
  (HUD readings in the seed-7 look-series shots). Animal ticking
  runs at accumulator rate regardless; live tick counts above
  are from the probe log, not wall-clock assumptions.

### Live verdict

**PARTIAL-PASS.** Real, textured, moving animals of all four
species were observed live (own instance, real display), with
wander and swim directly evidenced and tempt consistent with
the headless-proven behaviour. Distinct baby-pig and
graze-head visuals, and any live panic, remain unverified —
panic has no play-layer trigger in Wave 4 by construction.

## Summary

- Batch-C integration file landed: 8 deterministic headless
  scenarios, all PASS with measured margins (wander nets
  28.9/41.7 blocks; graze tick 257; tempt stops 1.75–2.00;
  panic +10.5 blocks; swim band ±0.12; baby speed proof 0.22;
  two-seed determinism bit-identical).
- Full `mc189-sim` suite: 169 + 8 = 177 passed, 0 failed;
  clippy `-D warnings` clean; test file rustfmt-clean.
- Live (X, own window only): PASS wander/swim, PARTIAL-PASS
  tempt + species visibility, NOT VERIFIED baby-visual /
  graze-visual / panic-live (no `hurt` path in play.rs).
  One live defect observed: wanderers can walk off the terrain
  edge and fall forever (pig0 y=−7684 at kill, seed 7).
