# Showcase test triage — `showcase_spawn_installs_schedulers_persistence_and_wanders`

- **Role / scope:** read-only triage (this report is the only repo file
  written). No code edits, no commit. Repo:
  `/home/ltsber/minecraft-1.8.9-rust`, HEAD
  `40120c8` (2026-12-15 13:11:55 +0530) plus the uncommitted Wave-7
  tree.
- **Environment for every cargo run:** `TMPDIR=/home/ltsber/.cache/mc189-tmp`,
  `CARGO_BUILD_JOBS=2`, `-j 2`, `--offline`.
- **Source-stability snapshots:** this triage's runs started
  2026-12-15 16:16:08 +0530 and ended 16:35:13 +0530.
  `crates/mc189-game/src/play.rs` mtime was
  `2026-12-15 16:10:04.133175929 +0530` (290974 B) at both the start
  and end snapshots, and
  `crates/mc189-sim/src/animals.rs` (15:04:57) /
  `animal_spawn.rs` (14:58:18) / `glow_renderer.rs` (15:38:22) were
  likewise unchanged — **no CONCURRENT-SUSPECT**: builds waited on
  cargo package-cache/build-directory locks held by other agents
  (visible in the repro log) but compiled against stable sources.
- **Logs:** `/tmp/opencode/showcase-repro1.log` (single-test repro),
  `/tmp/opencode/showcase-probe.log` (out-of-tree replication probe,
  §3.2), `/tmp/opencode/wave07-t1/02-test-workspace.log` (T1 run).

## Verdict (one paragraph)

The panic is real, deterministic, and caused by the Wave-7 B7 void
guard (`crates/mc189-sim/src/animals.rs:1556`) interacting with the
test fixture, **not** by a bug in the grounded check and **not** by
death or distance despawn. The fixture world is a single 16×16 stone
slab (chunk (0,0) only, air everywhere else); the test ticks with
plain `AnimalWorld::tick` (no walk bounds), so `WanderLand` walks
showcase animals off the slab edge, they fall through the unloaded
air column, and the first tick their feet go below `y = 0` while
airborne the B7 guard silently removes them (full health, no event).
The post-loop `animals.get(id).unwrap()` at
`crates/mc189-game/src/play.rs:6365` then panics on the first missing
id (adult pig, vanished at probe tick 74). Pre-B7 the same
trajectories fell below y=0 forever but stayed `get()`-able, so the
test passed. Recommended fix: **test-side only** — tick this test
with walk bounds over the fixture chunk, exactly as live play does
(option A1, §6). Do not exempt persistent animals from the void
guard, and do not merely make the assertion tolerate disappearance.

## 1. What the test assumes

Test: `crates/mc189-game/src/play.rs:6332`
(`showcase_spawn_installs_schedulers_persistence_and_wanders`).

- Fixture `animal_test_world()` (`play.rs:6275-6289`): **one** chunk,
  `ChunkPos(0,0)`, stone (id 1) for `y in 0..64`, x/z in `0..16`;
  every other column/chunk is unloaded.
- Spawn: `spawn_showcase_animals(&mut animals, &world, [8.5, 64.0, 8.5])`
  (`play.rs:6335`; helper at `play.rs:1396-1415`). Five animals
  (adult pig/sheep/cow/chicken + baby pig, `ANIMAL_SPAWNS`
  `play.rs:1373-1379`) at ±2.5/±5 offsets, feet Y from
  `surface_y()` (`play.rs:1358-1367`) = **64.0** on this fixture
  (stone top y=63; pinned by `surface_y_first_solid_and_fallback`
  at `play.rs:6292-6301`), species scheduler installed via
  `get_mut` (`play.rs:1408`), `persistence_required = true`
  (`play.rs:1409`), yaw facing the centre.
- Pre-tick assertions (`play.rs:6336-6352`): 5 spawned, non-empty
  schedulers, `persistence_required`/`is_persistent()`, feet y=64.0,
  baby pig flag. All pass (failure is later).
- Tick loop (`play.rs:6356-6363`): records start positions, then
  200 × `animals.tick(&world, [8.5, 64.0, 8.5], None)` — events
  discarded with `let _ =`. `tick()` is the shorthand that passes
  `walk_bounds: None` (`animals.rs:1222-1237`).
- Post-loop assertion (`play.rs:6364-6371`): `.any()` over the ids
  requiring `animals.get(id).unwrap()` (`play.rs:6365`) and
  horizontal displacement > 1.0 block from start for at least one
  animal. **This unwrap is a persistence guarantee in disguise:**
  a `persistence_required` showcase animal is expected to still
  exist after 200 ticks.

## 2. Reproduction (exact)

Command (2026-12-15 16:16:08 +0530 start, jobs=2, offline,
`TMPDIR=/home/ltsber/.cache/mc189-tmp`):

```
cargo test -j 2 -p mc189-game --offline showcase_spawn -- --nocapture
```

`--offline` filtered to the single test (1 run, 173 filtered out —
the filter also matches only this test). Exit **101**. Cargo waited
on file locks (concurrent agents), compiled `mc189-worldgen` +
`mc189-game`, finished in 3m45s; the test itself ran 0.05s:

```
thread 'play::tests::showcase_spawn_installs_schedulers_persistence_and_wanders' (1009526) panicked at crates/mc189-game/src/play.rs:6365:37:
called `Option::unwrap()` on a `None` value
test play::tests::showcase_spawn_installs_schedulers_persistence_and_wanders ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 173 filtered out
```

`play.rs:6365` is the `unwrap()` inside the `moved` closure
(§1), i.e. **after** all 200 ticks (`tick_count() == 200` assert at
`play.rs:6363` passed; no tick context is printed by the test
itself — tick context was recovered with the probe in §3.2). This
matches the B5/B6 reports and B6's identical single-test rerun.

Sibling controls run in this triage (same env):

- `cargo test -p mc189-game --offline showcase_tempt` → **ok**
  (the wheat-tempt cow test, `play.rs:6375-6394`, walks toward the
  player at the centre for 100 ticks, never off the slab).
- `cargo test -p mc189-sim --offline animal_over_void` → **ok**
  (B7's own void-guard test, `animals.rs:2885-2915`, passes —
  the guard does what B7 intended in its own fixture).

## 3. Root cause — evidence chain

### 3.1 The only removal path that fits

`AnimalWorld::tick_with_input` (`animals.rs:1242-1702`) removes an
animal in exactly three places:

1. **Death** — `health <= 0` at loop top (`animals.rs:1275-1282`)
   or in step 5 (`animals.rs:1630-1641`): emits `AnimalEvent::Died`.
   Needs a damage source: `hurt()` (never called by the test),
   bridge damage from a goal with `damage_dealt > 0`
   (`animals.rs:1449-1472`). The pig/sheep/cow/chicken schedulers
   (`animal_goals.rs:1628`, `species_scheduler`) contain no
   damage-dealing goal (`aggro_range = 0.0` for all five showcase
   kinds, `animals.rs:360/385/410/438` region params; no fall-damage
   application exists anywhere in the tick — `clamp_fall`
   `animals.rs:2307-2309` only caps velocity). Probe (§3.2): **zero
   events of any kind in 200 ticks**, health full at every vanish.
   → Not death.
2. **Distance despawn** — step 7 (`animals.rs:1695-1700`) via
   `can_despawn(d, persistent, rng)`, which returns `false`
   immediately when `persistent` (`entities.rs:809-812`); here
   `persistent = entity.is_persistent() || tamed`
   (`animals.rs:1696`) and every showcase animal has
   `persistence_required = true`. Player also sits at the spawn
   centre. → Not distance despawn (and no despawn RNG draw occurs).
3. **Void guard (B7)** — `animals.rs:1549-1559`, immediately after
   the bridge move (step 3, `animals.rs:1476-1547`):

   ```rust
   if animals[i].entity.pos[1] < VOID_DESPAWN_Y && !animals[i].entity.on_ground {
       animals.remove(i);
       continue;
   }
   ```

   with `VOID_DESPAWN_Y = 0.0` (`animals.rs:190`). Silent by design:
   no event, no despawn draw, persistence explicitly **not**
   exempt (`animals.rs:1554-1555`: "Persistence does not exempt:
   no ground exists below y=0"). The B7 diff to `animals.rs` adds
   exactly one animal removal — this one (`git diff` grep for
   `.remove(`: only the void guard and a `dropped_items` cleanup).
   → The guard is the only path consistent with a full-health,
   event-less disappearance.

Why feet ever get below y=0 in this fixture: inside the slab the
stone floor stops falls at y=64. Outside chunk (0,0) columns,
`ChunkStore::block` returns `AIR` for unloaded chunks and for
`y ∉ [0,256)` (`crates/mc189-world/src/lib.rs:301-310`), and
`VoxelWorld`'s `BlockWorld` impl is just that store read
(`crates/mc189-game/src/voxel.rs:374-378`) — there is no floor at
any height outside x/z ∈ [0,16). `WanderLand` turns away only for
`ahead_blocked` (solid/liquid 1.0 ahead at feet level,
`animals.rs:2374-2385` — an air column is **not** blocked) or
`ahead_out_of_bounds` (`animal_goals.rs:418`), and the latter is
only true when the caller supplies walk bounds
(`animals.rs:1313-1314`). The test's `tick()` supplies none
(`animals.rs:1234`), so wander headings carry animals straight off
the edge: spawn-to-edge distances are only 2.5 blocks south
(cow/chicken/baby pig at z=13.5 → edge z=16), 5.0 east (adult pig
x=11), 6.0 west (sheep/chicken x=6), at walk speeds ≈0.20–0.22
blocks/tick in 40–120-tick bouts (`animal_goals.rs:355-362,426-431`).

### 3.2 Tick-level trace (out-of-tree replication probe)

To get tick/id context without editing repo code, a throwaway
probe binary was built under `/tmp/opencode/showcase-probe/`
(path-depends on `mc189-sim`/`mc189-core` only; repo untouched).
It replicates the fixture and spawn exactly — same seed 1234,
offsets, surface y=64.0, `species_scheduler`,
`persistence_required = true`, yaw facing centre — with a
`BlockWorld` whose answers are identical to `ChunkStore` for this
fixture (stone y0..63 inside chunk (0,0), AIR elsewhere incl.
y<0/unloaded). It ticks 200 times and prints every disappearance
with last position/health/velocity plus all events. Result
(`/tmp/opencode/showcase-probe.log`, exit 0):

| tick | id | kind | last pos (before vanish tick) | on_ground | health | vel_y |
|---:|---:|---|---|---|---:|---:|
| 61 | 5 | Pig (baby) | [4.52, 2.30, 25.86] | false | 10 | −2.34 |
| 74 | 1 | Pig (adult) | [16.19, 2.30, 25.97] | false | 10 | −2.34 |
| 75 | 2 | Sheep | [4.54, 2.30, 25.53] | false | 8 | −2.34 |
| 186 | 3 | Cow | [−9.47, 2.30, 0.33] | false | 10 | −2.34 |

- **Zero events** emitted in all 200 ticks (no `Died`, no `Hurt`) —
  the silent-removal signature of the void guard, ruling out death
  by direct observation.
- Every vanish: full health, airborne, falling at terminal
  velocity −2.34 (all four kinds have `fall_clamp = 0.0`,
  `animals.rs:355/380/405` params; pinned `animals.rs:2486-2488`),
  last feet y=2.30 — the next tick's step crosses y<0 and the
  guard at `animals.rs:1556` removes it. Positions are all far
  outside the slab (z≈25.5–26.0, x≈16.2, x≈−9.5): they walked off,
  then fell 64 blocks.
- By tick 25 the chicken and baby pig were already off the south
  edge (z≈18.7/18.5) and falling. The chicken (id 4) is the sole
  survivor at tick 200, still airborne at y≈41.7, because its
  `fall_clamp = 0.12` (`animals.rs:459,2485`) limits it to
  −3.0 blocks/25 ticks — it needs >500 ticks to reach y<0.
- Final state matches the panic exactly: the test's `.any()`
  iterates in spawn order, so its first check is id 1 (adult pig,
  gone at tick 74) → `unwrap()` at `play.rs:6365` panics before
  any displacement comparison. (Had id 1 survived with >1.0
  displacement, `.any()` would short-circuit and the test would
  pass despite ids 2/3/5 vanishing — the current failure is
  order-dependent, which is part of its fragility.)

Probe fidelity caveat: this is a replication, not the test binary
itself; but every input that determines the trajectory (seed,
spawn order/params, scheduler construction, world answers,
player pos, held item `None`) is identical by construction, and
its outcome (id 1 gone, panic at the first `.any()` element)
matches the real test's panic line. The integrator's fix
verification (§7) runs the real test regardless.

### 3.3 The other B7 changes are not involved

- **`effective_cap` floor** (`animal_spawn.rs:481-491`, used at
  `animal_spawn.rs:564-566`): only inside `SpawnDirector::tick`.
  The test never calls the director (showcase spawn is direct,
  `play.rs:1406`). No effect possible.
- **Graze pending changes** (`animals.rs:1590-1601`): a completed
  sheep graze on grass (id 2 meta 0) queues a `PendingBlockChange`;
  it never removes an animal, and this fixture's top block is
  stone (id 1), so it never even queues. The `animal_goals.rs`
  diff is comments plus `ctx.arrows_fired += 1` on graze
  completion — no RNG draws, no movement change.
- **Egg `DroppedItem` records** (`animals.rs:1603-1628`): chicken
  egg timer is 6000+ ticks; irrelevant in 200 ticks, and records
  don't remove animals.

## 4. History correlation (was it passing at Wave-7 T1?)

Yes — three independent records agree:

1. **T1 run log:** `docs/waves/wave-07-t1.md:50` records the
   stage-2 workspace run (2026-12-15 14:14:18–14:23:29 +0530)
   as **897 passed, 0 failed**, and
   `/tmp/opencode/wave07-t1/02-test-workspace.log:268` shows
   `test play::tests::showcase_spawn_installs_schedulers_persistence_and_wanders ... ok`.
2. **Tree state at T1:** the T1 header (`wave-07-t1.md:7-15`)
   lists the modified files at that time — `mc189-sim` had only
   `animal_goals.rs` and `lib.rs` modified; `animals.rs` and
   `animal_spawn.rs` were **not** yet modified. Current mtimes
   confirm the order: `animal_spawn.rs` 14:58:18,
   `animals.rs` 15:04:57 — both **after** the passing T1 run
   (14:14–14:23) and still uncommitted (`git status`: `M`).
3. **HEAD baseline:** at HEAD `40120c8` the test and fixture are
   byte-identical in substance (HEAD `play.rs:4584` fixture,
   `:4641` test — same single-chunk slab, same 200-tick loop,
   same unwrap), and HEAD `animals.rs` contains **no**
   `VOID_DESPAWN_Y` at all. Pre-B7, animals that walked off the
   slab fell below y=0 indefinitely (no floor in unloaded
   columns), remained `get()`-able with full health, and their
   horizontal displacement satisfied `moved` — the test passed
   *because* the falling animals counted as "wandered". B7
   documents "No new RNG draws anywhere in these additions"
   (`animals.rs:85`), and the `animal_goals.rs` diff has no draws
   either, so trajectories are unchanged; only the
   below-y=0 existence changed.

Correlation is therefore exact: test green at 14:14–14:23 → B7 sim
edits at 14:58/15:04 → test red deterministically (B5, B6, and
this repro).

## 5. Hypothesis (b) investigated and rejected: grounded check

The guard's grounded exemption is **correct as written**, not the
bug:

- It is evaluated *after* the bridge move copies
  `body.on_ground` into `entity.on_ground` (`animals.rs:1505-1508`
  → guard at `:1556`), so an animal that lands this tick is judged
  grounded. Every probe vanish had `on_ground = false` at full
  health while falling at −2.34 blocks/tick — genuinely airborne
  over a void, exactly what the guard targets.
- Spawn is not implicated: feet y=64.0 on stone (guard needs
  y<0). The lowest legitimate live stance is on the y=0 block:
  feet at 1.0, grounded — guard condition false on both clauses.
  No blocks exist below y=0 in the live world
  (`mc189-world/src/lib.rs:303-305` returns AIR), so no live
  animal can be grounded with feet < 0.
- B7's own control case passes (§2): a pig on FlatWorld ground at
  y=64 stays grounded and alive for 50 ticks
  (`animals.rs:2908-2914`), and this triage re-ran
  `animal_over_void_despawns_within_n_ticks` green.
- Theoretical edge (synthetic worlds only): a `BlockWorld` with a
  floor whose top is below y=−2.34 could let a fast faller cross
  y<0 a tick before landing and be removed — but the post-move
  `on_ground` check saves any faller that actually lands that
  tick, and no such world exists in this repo's live path. Not a
  live bug; no guard change recommended on this basis.

## 6. Fix options, ranked (do not apply here — for the integrator)

### A1 (recommended): tick the test with walk bounds, like live play

Live play never ticks animals unbounded when chunks are loaded:
`tick_animals` computes `walk_bounds_for_loaded_chunks(...)`
(`play.rs:3760-3762`; helper `play.rs:1660-1676`) and passes it
via `tick_with_input` (`play.rs:3799-3807`). `WanderLand` then
turns away 2.0 blocks before the loaded-rect edge
(`animal_goals.rs:418`, probe at `animals.rs:1313-1314`) — the
production behaviour this showcase exists to exercise. The test
at `play.rs:6360-6362` is the odd one out.

Exact integrator edit — `crates/mc189-game/src/play.rs`, test
body only (lines 6360–6362; `AnimalTickInput` and `WalkBounds`
are already imported at `play.rs:52-53`, and
`walk_bounds_for_loaded_chunks` is in the same file):

```rust
for _ in 0..200 {
    let _ = animals.tick(&world, [8.5, 64.0, 8.5], None);
}
```

becomes (bounds for the fixture's single chunk = rect
[0,16]×[0,16], produced by the existing helper):

```rust
for _ in 0..200 {
    let _ = animals.tick_with_input(
        &world,
        AnimalTickInput {
            player_pos: [8.5, 64.0, 8.5],
            held_item: None,
            sneaking: false,
            walk_bounds: walk_bounds_for_loaded_chunks(&[(0, 0)]),
        },
    );
}
```

Keep the `unwrap()` at `play.rs:6365` — with bounds, all five
persistent animals must still exist after 200 ticks *and* at
least one must have wandered >1 block inside the slab (probe
tick-25 positions already show >1-block displacements well
before any edge). Optionally apply the same bounds tick to the
tempt sibling (`play.rs:6386-6388`) for consistency; it passes
today but relies on the cow merely not reaching the edge in
100 ticks.

Why A1 over a bigger floor: it changes the test to match
production input shaping instead of making the fixture less
realistic, touches 3 lines in one test, and leaves the shared
fixture alone (see A2 warning). Integrator must still run the
test (§7) — deterministic seed 1234, but the bounded trajectory
differs from the probe's, so the >1.0 displacement is verified
by execution, not assumed.

### A2 (acceptable alternative): wide floor in a *new* fixture

Give this test (only) a multi-chunk stone floor, e.g. chunks
−2..=2 in x/z (80×80 blocks at y=0..63) via a new helper next to
`animal_test_world()` (`play.rs:6275`), and use it at
`play.rs:6333`. Headroom at walk speed 0.22×200 ≈ 44 blocks
worst-case heading, ~40 blocks to the 5×5 edge from spawn —
sufficient, and trajectory-independent of goal edge logic.

**Warning:** do *not* enlarge the shared `animal_test_world()`
itself. It is used by 8 other tests (`play.rs:5657/5693/5718`
fluid/flow tests, `:6293` surface test, `:6376` tempt, `:6619`
showcase2, `:7096` showcase3, `:7233` spawn-adapter), and at
least `fluid_step_drops_writes_into_unloaded_chunks`
(`play.rs:5688-5710`) asserts chunk (1,0) is unloaded and x=16
is AIR (`play.rs:5707-5708`) — a wider shared slab breaks it
(and likely the spawn-adapter loaded-list/bounds asserts at
`play.rs:7233+`, which comment "chunk (0,0) only"). A2 also
leaves the fixture still finite: a future longer tick loop
re-creates this failure. A1 is preferred; A2 is the fallback if
the integrator wants zero trajectory-logic change.

### C (not recommended alone): tolerate despawn in the assertion

Replace the closure unwrap with e.g.
`animals.get(id).map_or(false, |s| ...disp > 1.0...)`. Smallest
diff and the test goes green (the chicken alone has 47.8 blocks
of horizontal displacement in the probe). Rejected as the sole
fix: the test's purpose includes the persistence guarantee in
its name and pre-assertions (`play.rs:6344-6348`); tolerating
silent disappearance of `persistence_required` animals would
mask exactly the regression class that just bit — a future
distance-despawn or scheduler-removal bug for persistent
showcase animals would pass unnoticed. Acceptable only as a
commented adjunct if the integrator deliberately decides
off-slab falls are expected in this fixture — in which case
A1/A2 is still the honest fix.

### B-variant (not recommended): exempt persistent animals from the void guard

Adding `&& !animals[i].entity.is_persistent()` at
`animals.rs:1556` would restore the test without fixture
changes, but it reintroduces fall-forever for persistent
animals through unloaded edges — the exact headless case B7's
guard exists to close (`animals.rs:80-85`, `1549-1555`) — and
contradicts B7's pinned test
`animal_over_void_despawns_within_n_ticks`, which explicitly
expects a *persistent* pig over void to be removed
(`animals.rs:2884-2906`) and would have to be weakened too.
Live play does not need the exemption (walk bounds, §8). Reject.

## 7. Verification the integrator should run after the fix

With the same env (`TMPDIR=/home/ltsber/.cache/mc189-tmp`,
jobs≤2, `--offline`):

1. `cargo test -p mc189-game --offline showcase_spawn -- --nocapture`
   — the failing test green (and confirm by the added bounds it
   still exercises wander: if in doubt, the existing >1.0-block
   assertion is the check).
2. `cargo test -p mc189-game --offline showcase -- --nocapture`
   — siblings (`showcase_tempt…`, `showcase2…`, `showcase3…`)
   still green, especially if the tempt test gets the same
   bounds treatment.
3. `cargo test -p mc189-sim --offline animal_over_void -- --nocapture`
   — guard behaviour unchanged (no sim edit in A1/A2).
4. Full `cargo test -p mc189-game --offline` before gate, per
   the usual Wave-7 signature counts.

## 8. Blast radius — does the void guard wrongly kill grounded animals live?

**Grounded animals: no.** The guard fires only when *both*
`pos.y < 0.0` (strict) *and* not grounded after this tick's
collision move (`animals.rs:1556`, applied post-move at
`:1505-1508`). In the live world the lowest standable surface is
the y=0 block top (feet y=1.0), so any grounded animal has
y ≥ 1.0 > 0 and cannot trip either clause; a jumping animal on
that block rises from y=1.0, never below 0. Evidence: §5
(control test + probe `on_ground=false` at every vanish). The
guard cannot kill an animal that is standing on any real block.

**Airborne-below-zero animals live: yes, silently — by B7
design, with two consequences the integrator should consciously
accept:**

1. **Silent removal pre-empts play's void sweep.** Any animal
   that becomes airborne below y=0 — i.e. fell through an
   unloaded/air column, since no blocks exist below y=0 live —
   is removed with no `Died` event, no log line, no sound
   (`animals.rs:80-85`). Play's animal void sweep at
   `VOID_FALL_Y = -32.0` (`play.rs:2608`, lethal `hurt(9999)` at
   `play.rs:3925`) therefore never fires for ordinary falls: the
   sim guard at y<0 always wins first. (`prune_animal_ids`,
   `play.rs:3754-3756`, already cleans stale ids, so no
   dangling-id bug results; renders simply stop.) Persistence,
   naming, and taming do not exempt (`animals.rs:1554-1555`) —
   a named/persistent showcase animal knocked into an unloaded
   column vanishes without a `Died` trace. This is B7's stated
   intent; flagged here because it makes the play-side -32
   sweep effectively dead code for falls.
2. **How a live animal reaches that state despite walk bounds:**
   clawing through the *loaded* edge is prevented for the
   primary movers — only `WanderLand` (`animal_goals.rs:418`)
   and `HopMove` (`animal_goals.rs:802`) honour
   `ahead_out_of_bounds`; `Panic` flee, `Tempt` chase,
   `FollowParent`/`FollowOwner` approach movement do not check
   it. So a panicked/tempted animal can cross the loaded-rect
   edge into an unloaded column, fall, and be silently removed
   at y<0. Additional paths: bounds are `None` when no chunks
   are loaded-desired (`play.rs:3762`), and a chunk unloading
   under a falling/walking animal puts it over air. Natural
   director spawns are validated onto real ground in loaded
   chunks (`animal_spawn.rs:346-377,425-454`), so they only
   reach y<0 by such a fall — intended cleanup then. Bats
   (`Mover::Flight`, goal-owned velocity) are not exempt either:
   flight below y=0 airborne is removed the same tick.
3. **Slow fallers linger:** chickens (`fall_clamp = 0.12`,
   `animals.rs:459`) take ~9 s of ticks to fall from y=64 to
   y<0 (probe: still at y≈41.7 after 200 ticks); a chicken that
   falls into an unloaded column remains simulated (and falls
   ever deeper in render distance terms, but is culled from
   meshes beyond 64 blocks) until the guard finally fires.
   Minor, pre-existing fall-clamp behaviour; noted for
   completeness.

None of this requires a guard change for the reported failure:
the live paths above are B7's intended semantics, and the
failing test diverges from live play precisely by ticking
*without* the walk bounds play always supplies. Fix the test's
inputs (A1), not the guard.

## Appendix — method notes

- The test and B7 diff were read directly; `git diff` for
  `animals.rs` shows the void guard as the sole added animal
  removal, `animal_spawn.rs` diff adds only `effective_cap`
  (plus its tests), `animal_goals.rs` diff adds no draws.
- The probe (§3.2) lives entirely outside the repo
  (`/tmp/opencode/showcase-probe/`, source copied from the
  fixture/spawn spec cited above); only its log is evidence.
  No repo file was modified by the probe.
- One shell attempt to run the §2 sibling controls was aborted
  by a harness/server restart; both controls were re-run to
  completion afterwards (§2) with sources unchanged.
