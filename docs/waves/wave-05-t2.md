# Wave 5 — Tester T2 report (Batch-C integration tests + live verification)

Tester: T2 (independent, Wave 5). Date: 2026-12-15.
Scope per brief: (1) land the Batch-C integration file owed by R2
condition C1 (`crates/mc189-sim/tests/animals_wave5.rs`, spec
§7.3/§15.2 scenarios through the real `AnimalWorld` bridge +
`species_scheduler`), and (2) live verification on the real X
display with `CASCADE_SPAWN_ANIMALS2=1` (own pid-resolved windows
only) incl. a wolf bone-tame attempt. Writes: this file +
`crates/mc189-sim/tests/animals_wave5.rs` only. No commit; no
other file edited by T2 (the tree carries unrelated in-flight
changes from other agents; `docs/waves/wave-05-t1.md` is T1's).

## Commands run

```text
CARGO_BUILD_JOBS=2 TMPDIR=/home/ltsber/.cache/mc189-tmp \
  cargo test -p mc189-sim --test animals_wave5 --offline
  → 18 passed; 0 failed
CARGO_BUILD_JOBS=2 TMPDIR=/home/ltsber/.cache/mc189-tmp \
  cargo test -p mc189-sim --offline
  → 221 lib + 8 (tests/animals.rs) + 18 (tests/animals_wave5.rs)
    = 247 passed; 0 failed
CARGO_BUILD_JOBS=2 TMPDIR=/home/ltsber/.cache/mc189-tmp \
  cargo clippy -p mc189-sim --offline --all-targets -- -D warnings
  → clean (exit 0, no warnings)
cargo fmt -p mc189-sim -- --check
  → clean (no diffs anywhere in the package)
```

Measured values below were captured with a temporary
`--nocapture` probe test over the same fixtures (probe removed
afterwards; assertions and seeds unchanged), in the Wave-4 T2
pattern.

## Part 1 — Headless scenarios (`crates/mc189-sim/tests/animals_wave5.rs`, 18 tests)

Fixtures follow `tests/animals.rs`: `FlatWorld` (top block y=63,
feet y=64), plus a deep unbounded water column (bed top 64,
surface top 80) for the squid, an unbounded floor/ceiling slab
(floor top 64, ceiling bottom 70) for the bat, and a 3-high
walled pen for the rabbit ahead-probe. Every animal gets the
real `species_scheduler(params)` and `persistence_required=true`.
Seeded-roll expectations are pinned both ways in-test: the
replicated `JavaRandom` stream count/variant must equal the
hardcoded number for the chosen seed.

| # | Scenario (brief/spec §7.3) | Verdict | Measured evidence |
|---|---|---|---|
| 1 | Rabbit HopMove: crouch→hop arc, airborne phases, >2 blocks/600t, grounded pattern (seeds 42/1234) | **PASS** | airborne ticks 191/197, landings 21/21, grounds at y=64.0 between hops every cycle, hop apex y=64.832 (+0.83), net displacement 3.86 / 6.74 blocks, walk_phase 73.5/71.0 |
| 2 | Rabbit panic-flee ≥3 blocks in the 30-tick window | **PASS** | attacker distance 3.0 → ≥6.0 within `PANIC_WINDOW_TICKS` (panic speed 0.45) |
| 3 | Rabbit ahead-blocked turn-away (pen) | **PASS** | ≥1 grounded tick with `ahead_blocked` and xz velocity exactly 0 (no hop launch, heading repicked); rabbit contained in the 3-high pen for 600 ticks |
| 4 | Squid swim: rise+sink phases, column band, no surface pin; dry settle | **PASS** | rise ticks 232, sink ticks 346 (post-drag vel_y signs +0.044/−0.068), after settle feet y ∈ [64.000, 70.720] (amplitude 6.72 > 0.8), head max 71.67 < surface top 80 — never surface-pinned; min is the bed top (sink phases settle it on the bed between rises — asymmetric phase durations 10–30t rise vs 20–60t sink give a net sink bias at the spec constants). Dry: pos exactly unchanged, grounded, 60 ticks |
| 5 | Bat: hang snap under ceiling (y invariant), provoked flight, re-hang gating | **PASS** | tick 1: `hanging`, y = 70−0.9 = 69.1 (f32 height: 69.1000000238…), vel 0; 50 ticks invariant incl. render-state `hanging`; player <4 blocks: flight disp_xz 5.388 in 30 ticks, never below floor 64; still flying at ~70 flight ticks (`≥100` gate holds despite ceiling <1.2 overhead), re-hangs snapped to 69.1 at flight tick 118 (bout timer expired) |
| 6 | Wolf wild prey chase (sheep via bridge `prey_pos`, production scheduler) | **PASS** | first `Attack{amount 4.0}` at tick 15, min wolf–sheep distance 1.876 (melee ≤2.0), sheep `Died` at tick 50 (2×4.0 vs 8 hp) — flees (panic), then dies; 600-tick run cap |
| 7 | Wolf tame roll seeded exact count (bone 352, seed 2024) | **PASS** | exactly 3 bones: fail, fail, `TameRoll{success:true, consume:true}`; replicated stream agrees; tamed+sitting, collar stays 14 (no extra draw) |
| 8 | Wolf sit toggle stops follow; unsit follows | **PASS** | tame→sitting: 100 ticks frozen at spawn pos ~10 blocks from player; unsit (`SitToggled{false}`): closes to 2.80 blocks in 24 ticks (≤3 band, probed); re-sit: 20 ticks frozen with player 50 away (no teleport) |
| 9 | Wolf teleport boundary: exactly 32 no-op, >32 teleports | **PASS** | player at spawn+32.0: 1 tick, wolf still at origin side (dist to player >25; FollowOwner step only); player at +40: same tick wolf within ≤2.9 of player, y = player y |
| 10 | Ocelot AvoidPlayer flee <6; sneak+fish approach (tempt); fish-alone control | **PASS** | tick 1 flee velocity exactly panic 0.38 directly away (dist 4.0→4.38), out of the <6 range within 15 ticks (goal disengages ≥6 by design — asserted as threshold, not a 30-tick endpoint); fish-without-sneak tick 1 identical flee; sneak+fish: tempt band reached in 27 ticks at dist 1.90 ∈ (1.4, 2.0] |
| 11 | Ocelot tame seeded morph variant (seed 777) | **PASS** | `Disturbed` first (no draw — count still aligns), then exactly 2 sneaking fish rolls; variant = 2 = replicated `next_int_bound(3)` after the success float; tamed+sitting; `Tamed` event next tick |
| 12 | Pig breeding: love→Born (midpoint, parent_id), cooldown blocks re-feed, `GrownUp` at timer end, continuous baby scale | **PASS** | both fed carrot 391 ⇒ `FedLove`, love 600; 1 tick ⇒ exactly one `Born{Pig}` at the exact post-move parent midpoint, `parent_id` = first parent, `growth_left` 24000, eff. height 0.45 (scale 0.5); parents love 0 / cooldown 6000; re-feed ⇒ `None`; growth set 12000 ⇒ progress 0.5, height 0.675 (scale 0.75); set 1 ⇒ `GrownUp`, adult height 0.9 |
| 13 | Baby follows live parent (R2 C1 successor scenario; see note) | **PASS** | baby with `parent_id`→stationary mother 10 blocks east: first-tick xz speed exactly 1.25 (`FollowParent`, contra Wave-4 inert 0.22), closes to ≤3.5 within 30 ticks |
| 14 | Killer bunny: variant7+named attacks player; controls never | **PASS** | production rabbit scheduler: 9× `Attack{target_id:None, amount:1.0}`, first at tick 33, chases 10 blocks to melee (final dist 0.0 — stands on the static player pos), own health stays 3.0 (no damage applied to anyone — Wave-5 event-only per §6.1.5). Controls (variant 6 named; variant 7 unnamed): 200 ticks each, zero `Attack` events |
| 15 | Horse tame attempts seeded (Bucked then Tamed), saddle/armor outcomes | **PASS** | seed 6: exactly 4 empty-hand attempts (p=.25/.30/.35/.40): 3× `Bucked` outcome with `tame_attempts` 1/2/3, then `TameRoll{success:true, consume:false}`, attempts reset; next tick carries 3× `Bucked` + `Tamed` events. Saddle pre-tame ⇒ `None`; post-tame ⇒ `Saddled{consume:true}` (repeat `None`); armor 418→1, 419→3, 420→2 (tier replaces). Skeleton-horse control: saddle/armor/empty all `NotApplicable`, never tamed/saddled |
| 16 | Horse graze pitch on grass | **PASS** | `head_pitch` reaches `GRAZE_HEAD_PITCH` (0.85) at tick 257 (seed 42) via the production scheduler |
| 17 | Horse foal: born coat/markings draws + growth | **PASS** | seed 99 empty-scheduler pair (documented in-test: a wandering parent's goal draws would interleave the sweep draws): foal variant 4 = `next_int_bound(7)`, markings 1 = `next_int_bound(4)`, replicated exactly (R2 O4 closed); newborn height 0.8; `debug_set_growth_left(1)` ⇒ `GrownUp` |
| 18 | Determinism ×2 seeds with Wave-5 kinds (rabbit/horse/bat/ocelot, 600 ticks) | **PASS** | seeds 42 and 777 each run twice: bit-identical pos/yaw/walk_phase. Fixture note: wolf deliberately absent — its prey aggro legitimately kills the rabbit inside 600 ticks on this fixture (observed during development; prey chase is #6) |

**Part 1 verdict: PASS** — all 18 scenarios green with measured
margins; full sim suite 221+8+18 = 247 passed, clippy clean,
fmt clean.

Note on R2 condition C1's second half: C1 also asked for the
Wave-4 `follow_parent_inert` test in `tests/animals.rs` to be
updated to the live-parent scenario. T2's brief restricts writes
to the two files named above, so `tests/animals.rs` is untouched;
the live-parent scenario lands here as test #13 (its fixture
differs only by wiring `parent_id`, and the Wave-4 inert test
still passes because its baby has `parent_id=None`). The
integrator should either accept #13 as the C1 successor or make
the `tests/animals.rs` edit themselves — flagged, not hidden.

## Part 2 — Live check (real X display, own instances only)

Environment: `xdpyinfo` healthy on `:0` (X.Org 21.1.26) — **real
display, not Xvfb**. Two pre-existing user/integrator cascade
instances were running throughout (pid 50795 window 90177539,
pid 202963 window 94371843, both `CASCADE_SPAWN_ANIMALS=1`); they
were never activated, screenshotted, clicked, or signalled
(verified alive at the end). T2 ran only its own release-binary
instances, windows resolved by pid each time (`xdotool search
--pid`), env `CASCADE_SPAWN_ANIMALS2=1 CASCADE_ANIMALS_LOG=1
CASCADE_TEMPT_ITEM=352 ./target/release/cascade --play --seed 7`
(dry-land hilltop spawn, player y=125), logs in
`/tmp/opencode/t2w5/run{A,B,C}.err`, 56 screenshots in
`/tmp/opencode/t2w5/` (own-window `import -window` captures
only). Mouse capture/look (relative bursts, ~0.132°/px,
HUD yaw/pitch used as feedback), creative fly (F), WASD and
shift-descend were exercised on the own window only.

Boot evidence every run: `spawned 8 Wave-5 showcase animals
(ids 1..8, entity_atlas=true)`; probe lines throughout, e.g.
final Run C: `n=8 tick=3465 pig0=none
kinds=Bat=1,Squid=1,Wolf=1,Ocelot=1,Horse=1,Donkey=1,Rabbit=2`.
Across all three runs (~10,000 animal ticks total): **zero**
`cascade-animals: event/died/interact` lines — all 8 animals
alive the whole time, no wolf kills, no interactions fired.

| Behaviour | Live verdict | Evidence |
|---|---|---|
| Rabbit visibility + hop | **PASS** | Run C t0 (`C_t0.png`): brown adult rabbit in profile with tall ears on the ledge and the white baby rabbit **airborne mid-hop** beside it (legs tucked, off the ground). Run B cap (`B_cap.png`): both rabbits together on the slope. Movement across `B_hop1..6`: rabbits change ledge/pose frame-to-frame (gone from the t0 ledge by hop2, white baby reappears mid-slope in hop4) |
| Bat flying | **PASS** | dark winged silhouette in `A_cap.png`/`B_t0.png` (top-right, wings spread), `B_cap.png` second frame wing pose changed; distant speck tracked in `B_sky.png`. Movement between frames evidenced |
| Bat hanging | **NOT VERIFIED live (by construction)** | showcase spawns the bat +6 in open sky with no ceiling — there is nothing to hang from in this fixture; hang snap/invariance/re-hang proven headless (#5) |
| Squid | **PARTIAL / dry-LIMIT (as brief anticipated)** | seed 7 spawn is dry land: the squid is dry-stranded at its spawn column (no dry locomotion). Located as the dark blue-grey blob on the near slope in fly sweeps (`B_flysweep1.png`, `C_sweep5.png`, `C_sweep6.png`); no close-up obtained (ridge occlusion from ground level, `B_squid1/2.png` show the pocket it sits behind). Swim evidence is the headless pool (#4) per spec §7.3 |
| Wolf visibility + bone tame attempt | **NOT VERIFIED** | the wolf was never visually located in any run (see below), so no RMB bone attempt could be aimed: zero `interact` log lines across all runs. Headless seeded tame/sit/follow/teleport all exact (#7–#9). The attempt method prepared (`CASCADE_TEMPT_ITEM=352` override + held-RMB cycles on the captured own window) was never exercised because the target was never in frame within reach |
| Horse coat / donkey | **PARTIAL** | Run A t0 (`A_t0.png`): a brown quadruped (horse-family rear/body) partially visible at the left frame edge on the slope below spawn — species-level presence only; coat/markings not identifiable, no clean horse frame obtained in any run (animals disperse over the ridge maze within ~30 s of sim time; fly sweeps at y147–159 show at most sub-pixel specks) |
| Ocelot | **NOT VERIFIED live** | never located in sweeps (same dispersion/occlusion); flee/sneak/tame proven headless (#10, #11) |
| Herd wandering (all kinds ticking) | **PASS (log-level)** | `n=8` with correct per-kind counts for 83 probe lines across runs to tick 3465; rabbits/bat directly observed moving; no despawn (showcase persistence) |

Why the wolf/horse/ocelot close-ups failed (recorded honestly,
not as silent skips): seed 7 spawn is a steep alpine ridge maze.
Animals spawn ±2.5–5 blocks around the player but at their own
column surface heights and immediately wander at 4–5 blocks/s in
bouts — within the ~30 s needed to capture/fly/turn they are
10–40 blocks away behind multi-block ridges. Fly-up sweeps
(pitch 52°, 8×45°) from y147–159 cover the spawn ring but render
distant animals as 1–3 px specks indistinguishable by species;
descending puts the camera inside ledge pockets that occlude
everything; blind WASD flight ended inside a hillside
(`C_nav2.png`, pos y107 inside dirt). One navigation attempt
toward the rabbit ledge (the wolf's prey anchor) still found no
wolf. A flat/low-relief seed would very likely have framed all
species — seed 7 was prescribed by the brief and is a
hilltop/ridge seed for this worldgen.

Live observation for the integrator (outside T2's write scope):
in ~10,000 ticks across three seed-7 runs the wild wolf produced
**no** Attack/Hurt/Died events against the rabbits, although the
flat-world headless chase kills in 50 ticks (#6). On steep
terrain the wolf's `move_towards` + 1-block jump-assist against
multi-block ridge faces apparently stalls the hunt (or the
rabbits' panic speed 0.45 > wolf attack speed 0.30 keeps
resetting it). Plausible terrain-pathing limitation, not a
headless-logic failure; worth a look before claiming live
predation.

### Live verdict

**PARTIAL-PASS.** Real-display, own-window evidence for: 8-species
showcase boot + probe kinds, both rabbits (incl. a genuine
airborne hop frame) with inter-frame movement, bat in flight
(two wing poses frames apart), squid dry-stranded speck (LIMIT
as anticipated for the dry seed). **Not verified live:** wolf
(and therefore the bone-tame RMB attempt — never aimed, zero
interact lines), horse coat close-up, ocelot, bat hanging —
the first three because seed-7 ridge terrain disperses and
occludes the spawn ring faster than blind mouse/keyboard
navigation can reacquire targets; bat hanging by showcase
construction (open sky). Every one of those behaviours is
proven headless in Part 1 through the same bridge the live
build runs.

## Summary

- Batch-C file landed: 18 deterministic headless scenarios, all
  PASS (rabbit hop net 3.86/6.74 blocks with 191/197 airborne
  ticks; squid amplitude 6.72 with head ≤71.67 < surface 80;
  bat re-hang at flight tick 118; wolf seeded 3-bone tame,
  follow to 2.80 in 24 ticks, teleport boundary exact;
  ocelot variant-2 morph on seed 777; pig Born→cooldown→
  GrownUp with continuous scale; killer bunny 9 player attacks,
  controls zero; horse 3 Bucked→Tamed on seed 6, foal draws
  4/1 on seed 99; two-seed determinism bit-identical).
- Full `mc189-sim` suite: 221 + 8 + 18 = 247 passed, 0 failed;
  clippy `-D warnings` clean (`--all-targets`); package fmt
  clean. One clippy fix in-file during development
  (identical-block lint in the pen fixture) — final file clean.
- Live (X, own windows only, user instances untouched):
  PASS rabbit hop/visibility, bat flight, showcase probe
  counts; PARTIAL squid (dry speck, LIMIT) + horse-family
  presence; NOT VERIFIED live wolf tame (target never framed),
  ocelot, horse coat, bat hang — all headless-proven. Flagged:
  no live wolf predation in ~10k ticks on seed-7 ridges.
- R2 C1 status: integration file landed here; the
  `tests/animals.rs` follow-parent edit half is deferred to
  the integrator per T2's two-file write constraint (live
  scenario present as test #13).
