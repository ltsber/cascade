//! Wave-4 Batch-C integration scenarios (spec §6, R2 B13 condition).
//!
//! These drive the real [`AnimalWorld`] bridge with the real
//! [`species_scheduler`] factory on sparse headless fixtures — the
//! end-to-end runs the in-file unit tests (goal-ctx and empty-scheduler
//! bridge level) deliberately do not cover: wander displacement through
//! the collision bridge, graze pitch via render pose, tempt approach per
//! species, panic flee distance, swim surface band, baby AABB halved
//! with the live-parent `FollowParent` wiring (Wave-6 successor to the
//! Wave-4 inert wiring), and two-seed determinism.
//!
//! Fixtures mirror `animals.rs`'s own test worlds: `FlatWorld` has its
//! top solid block at y=63 (surface/feet y=64), unbounded in x/z;
//! `PoolWorld` is a bounded 4-deep pool (stone bed top y=64, water
//! y=64..=67, surface top y=68). Showcase-style animals are marked
//! `persistence_required` so long behavioural runs are not ended by the
//! (separately unit-tested) despawn band — that flag changes no goal,
//! probe or RNG-draw behaviour exercised here beyond skipping despawn.

use mc189_core::{BlockId, BlockState};
use mc189_sim::animal_goals::{species_scheduler, GRAZE_HEAD_PITCH};
use mc189_sim::animals::{AnimalEvent, AnimalKind, AnimalWorld, PANIC_WINDOW_TICKS};
use mc189_sim::player::BlockWorld;

/// Flat unbounded world: stone at y<63, `top_id` block at y=63
/// (grass 2 or stone 1), air above. Feet rest at y=64.
struct FlatWorld {
    top_id: u8,
}

impl FlatWorld {
    const GRASS: Self = Self { top_id: 2 };
    const STONE: Self = Self { top_id: 1 };
}

impl BlockWorld for FlatWorld {
    fn block_at(&self, _x: i32, y: i32, _z: i32) -> BlockState {
        if y < 63 {
            BlockState::new(BlockId(1), 0)
        } else if y == 63 {
            BlockState::new(BlockId(self.top_id), 0)
        } else {
            BlockState::AIR
        }
    }
}

/// Bounded deep pool over x/z in -4..=4: stone bed with top at y=64,
/// water blocks y=64..=67 (surface top y=68), air above and outside.
struct PoolWorld;

const POOL_BED_TOP: f64 = 64.0;
const POOL_SURFACE_TOP: f64 = 68.0;

impl BlockWorld for PoolWorld {
    fn block_at(&self, x: i32, y: i32, z: i32) -> BlockState {
        if (-4..=4).contains(&x) && (-4..=4).contains(&z) {
            if y <= 63 {
                BlockState::new(BlockId(1), 0)
            } else if (64..=67).contains(&y) {
                BlockState::new(BlockId(9), 0)
            } else {
                BlockState::AIR
            }
        } else {
            BlockState::AIR
        }
    }
}

const SURFACE_Y: f64 = 64.0;
const SPAWN: [f64; 3] = [0.5, SURFACE_Y, 0.5];

/// Spawn with the species scheduler installed (the caller step the
/// framework contract requires) and persistence set (see module docs).
fn spawn_animal(w: &mut AnimalWorld, kind: AnimalKind, pos: [f64; 3], baby: bool) -> u32 {
    let id = w.spawn(kind.params(), pos, baby);
    let state = w.get_mut(id).expect("just spawned");
    state.scheduler = species_scheduler(state.params);
    state.entity.persistence_required = true;
    id
}

fn pos_of(w: &AnimalWorld, id: u32) -> [f64; 3] {
    w.get(id).expect("animal still present").entity.pos
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

fn dist_xz(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dz = a[2] - b[2];
    (dx * dx + dz * dz).sqrt()
}

fn approx(a: f64, b: f64, eps: f64) -> bool {
    (a - b).abs() <= eps
}

// ---------------------------------------------------------------------------
// Wander (spec §6: displacement >2 blocks / 600 ticks, stays grounded)
// ---------------------------------------------------------------------------

#[test]
fn wander_pig_displaces_over_two_blocks_in_600_ticks() {
    let world = FlatWorld::GRASS;
    // Two seeds (exit-gate §15.2): the net displacement is the sum of
    // several 40-120 tick straight bouts at walk speed, so >2 blocks
    // is a strong bound for any seed whose bouts do not nearly cancel.
    for seed in [42_i64, 1234] {
        let mut w = AnimalWorld::new(seed);
        let pig = spawn_animal(&mut w, AnimalKind::Pig, SPAWN, false);
        let mut always_ground_level = true;
        for _ in 0..600 {
            w.tick(&world, SPAWN, None);
            let a = w.get(pig).expect("pig present");
            always_ground_level &= approx(a.entity.pos[1], SURFACE_Y, 1e-9) && a.entity.on_ground;
        }
        let a = w.get(pig).unwrap();
        let net = dist_xz(a.entity.pos, SPAWN);
        assert!(
            always_ground_level,
            "seed {seed}: pig must stay grounded at y={SURFACE_Y} every tick, final {:?}",
            a.entity.pos
        );
        assert!(
            net > 2.0,
            "seed {seed}: wander net displacement {net} blocks in 600 ticks (pos {:?}, walk_phase {})",
            a.entity.pos,
            a.walk_phase
        );
        // Total travelled path (walk_phase / WALK_PHASE_PER_BLOCK) is
        // far larger than the net; assert it too so a frozen animal
        // can never pass by luck.
        assert!(
            a.walk_phase > 2.0 * 5.2,
            "seed {seed}: walk_phase {} must show >2 blocks of travel",
            a.walk_phase
        );
    }
}

// ---------------------------------------------------------------------------
// Graze (spec §6.8: pitch on grass within the run, never on stone)
// ---------------------------------------------------------------------------

#[test]
fn sheep_grazes_on_grass_never_on_stone() {
    // On grass: the 0.85 graze pitch must be observed via the pose the
    // bridge copies into AnimalState (render_states reads the same
    // field) within 3000 ticks.
    let grass = FlatWorld::GRASS;
    let mut w = AnimalWorld::new(42);
    let sheep = spawn_animal(&mut w, AnimalKind::Sheep, SPAWN, false);
    let mut first_graze_tick = None;
    for t in 1..=3000u64 {
        w.tick(&grass, SPAWN, None);
        let pitch = w.get(sheep).expect("sheep present").head_pitch;
        if approx(f64::from(pitch), f64::from(GRAZE_HEAD_PITCH), 1e-6) {
            first_graze_tick = Some(t);
            break;
        }
    }
    assert!(
        first_graze_tick.is_some(),
        "sheep on grass must graze (head_pitch={GRAZE_HEAD_PITCH}) within 3000 ticks"
    );

    // On stone: head_pitch=0.85 must never appear (IdleLook's own pitch
    // range is ±0.35, so 0.85 is graze-unique).
    let stone = FlatWorld::STONE;
    let mut w = AnimalWorld::new(42);
    let sheep = spawn_animal(&mut w, AnimalKind::Sheep, SPAWN, false);
    for _ in 0..3000 {
        w.tick(&stone, SPAWN, None);
        let pitch = w.get(sheep).expect("sheep present").head_pitch;
        assert!(
            !approx(f64::from(pitch), f64::from(GRAZE_HEAD_PITCH), 1e-6),
            "sheep on stone must never graze, saw pitch {pitch}"
        );
    }
}

// ---------------------------------------------------------------------------
// Tempt (spec §6.3: approaches holder, stops at stop_dist, wrong item inert)
// ---------------------------------------------------------------------------

/// Run a tempt approach eastward until the animal reaches the stop
/// band (dist <= 2.0) or `max_ticks` elapse. Returns (ticks, final pos).
fn tempt_run(
    kind: AnimalKind,
    held: Option<u16>,
    seed: i64,
    max_ticks: usize,
) -> (usize, [f64; 3], [f64; 3]) {
    let world = FlatWorld::GRASS;
    let player = [10.5, SURFACE_Y, 0.5];
    let mut w = AnimalWorld::new(seed);
    let id = spawn_animal(&mut w, kind, SPAWN, false);
    for t in 1..=max_ticks {
        w.tick(&world, player, held);
        let p = pos_of(&w, id);
        if dist(p, player) <= 2.0 {
            return (t, p, player);
        }
    }
    (max_ticks, pos_of(&w, id), player)
}

#[test]
fn cow_tempt_follows_wheat_wrong_item_control() {
    // Right item (wheat 296): cow closes 10 blocks to the stop band
    // and rests in (1.5, 2.0] — Tempt engages while dist > 2.0 at
    // tempt speed walk*1.25, so the resting distance overshoots by at
    // most one step from just above 2.0.
    let (ticks, end, player) = tempt_run(AnimalKind::Cow, Some(296), 42, 200);
    let d = dist(end, player);
    assert!(
        d <= 2.0 && d > 1.5,
        "cow must stop in the tempt band, dist {d} after {ticks} ticks"
    );
    assert!(ticks < 200, "cow reached the stop band in {ticks} ticks");

    // Wrong item (stone 1): no follow. Run exactly as long as the
    // wheat approach took. In that window wander (walk speed, the
    // tempt factor is 1.25x) can cover at most ~80% of the distance
    // the tempt approach covered, so reaching the <=2.0 stop band is
    // displacement-impossible for any wander heading — a seed-proof
    // control, not a lucky-heading assertion.
    let world = FlatWorld::GRASS;
    let mut w = AnimalWorld::new(42);
    let cow = spawn_animal(&mut w, AnimalKind::Cow, SPAWN, false);
    for _ in 0..ticks {
        w.tick(&world, player, Some(1));
    }
    let end = pos_of(&w, cow);
    let d_wrong = dist(end, player);
    assert!(
        d_wrong > 2.5,
        "cow holding stone must not follow to the stop band, dist {d_wrong} \
         (wheat control stopped at {d} in {ticks} ticks)"
    );
}

#[test]
fn tempt_foods_approach_per_species() {
    // One right food per species (spec §6 matrix): pig carrot,
    // sheep/cow wheat, chicken wheat seeds.
    for (kind, food) in [
        (AnimalKind::Pig, 391_u16),
        (AnimalKind::Sheep, 296),
        (AnimalKind::Cow, 296),
        (AnimalKind::Chicken, 295),
    ] {
        let (ticks, end, player) = tempt_run(kind, Some(food), 99, 300);
        let d = dist(end, player);
        assert!(
            d <= 2.0 && d > 1.5,
            "{kind:?} with food {food} must stop in band, dist {d} after {ticks} ticks"
        );
    }
    // Pig wrong-food control at bridge level: wheat does not tempt a
    // pig (its foods are carrot/potato). Same displacement bound as
    // the cow control: short of the stop band in the approach window.
    let (ticks, _, player) = tempt_run(AnimalKind::Pig, Some(391), 99, 300);
    let world = FlatWorld::GRASS;
    let mut w = AnimalWorld::new(99);
    let pig = spawn_animal(&mut w, AnimalKind::Pig, SPAWN, false);
    for _ in 0..ticks {
        w.tick(&world, player, Some(296));
    }
    let d = dist(pos_of(&w, pig), player);
    assert!(
        d > 2.5,
        "pig with wheat (wrong food) must not follow, dist {d}"
    );
}

// ---------------------------------------------------------------------------
// Panic (spec §6: flees attacker; bridge window 30 ticks then expiry)
// ---------------------------------------------------------------------------

#[test]
fn hurt_pig_panics_flees_attacker_and_expires() {
    let world = FlatWorld::GRASS;
    let attacker = [3.5, SURFACE_Y, 0.5]; // 3 blocks east of the pig
    let mut w = AnimalWorld::new(42);
    let pig = spawn_animal(&mut w, AnimalKind::Pig, SPAWN, false);
    assert!(w.hurt(pig, 1.0, Some(attacker)));
    let d0 = dist(SPAWN, attacker);
    // The queued Hurt event rides the first tick.
    let ev = w.tick(&world, SPAWN, None);
    assert!(
        ev.contains(&AnimalEvent::Hurt {
            id: pig,
            amount: 1.0
        }),
        "first tick must carry the Hurt event: {ev:?}"
    );
    // Remaining panic-window ticks (30 total including the one above).
    for _ in 1..PANIC_WINDOW_TICKS {
        w.tick(&world, SPAWN, None);
    }
    let a = w.get(pig).expect("pig survives 1 damage");
    let d1 = dist(a.entity.pos, attacker);
    assert!(
        d1 >= d0 + 3.0,
        "panic must flee >=3 blocks in the window: dist {d0} -> {d1}, pos {:?}",
        a.entity.pos
    );
    assert_eq!(a.panic_ticks, 0, "panic window expired after 30 ticks");
    assert_eq!(a.attacker_pos, None, "attacker cleared at expiry");
    // One tick past expiry the panic speed (0.35) is gone: whatever
    // runs next moves at most at walk speed (WanderLand 0.22) or not
    // at all (LOOK goals).
    w.tick(&world, SPAWN, None);
    let a = w.get(pig).unwrap();
    let speed_xz = (a.entity.vel[0] * a.entity.vel[0] + a.entity.vel[2] * a.entity.vel[2]).sqrt();
    assert!(
        speed_xz <= f64::from(a.params.walk_speed) + 1e-9,
        "post-expiry horizontal speed {speed_xz} must not exceed walk speed {}",
        a.params.walk_speed
    );
}

// ---------------------------------------------------------------------------
// Swim (spec §6/R-6: afloat in the surface band, never sunk to the bed)
// ---------------------------------------------------------------------------

#[test]
fn swim_pig_floats_in_surface_band_not_bed() {
    let world = PoolWorld;
    let mut w = AnimalWorld::new(42);
    // Spawn on the bed inside the water, scheduler installed: Swim
    // (vel_y=0.12 pre-move) + bridge liquid drag must buoy the pig to
    // the surface and hold it there (spec R-6 oscillation, bounded).
    let pig = spawn_animal(&mut w, AnimalKind::Pig, [0.5, POOL_BED_TOP, 0.5], false);
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for t in 1..=600 {
        w.tick(&world, SPAWN, None);
        let y = pos_of(&w, pig)[1];
        if t > 200 {
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        }
    }
    let end_y = pos_of(&w, pig)[1];
    // Surface band ±1.5 around the water surface top; the bed is 4
    // blocks below the surface, so this band excludes bed-sinking by
    // construction while tolerating the Swim/drag limit cycle.
    assert!(
        min_y >= POOL_SURFACE_TOP - 1.5 && max_y <= POOL_SURFACE_TOP + 1.5,
        "after settling, pig must stay in surface band [{},{min_y},{max_y}] band, \
         bed top {POOL_BED_TOP}, surface top {POOL_SURFACE_TOP}, end y {end_y}",
        POOL_SURFACE_TOP - 1.5
    );
    assert!(
        end_y > POOL_BED_TOP + 2.0,
        "pig floats well above the bed, end y {end_y}"
    );
}

// ---------------------------------------------------------------------------
// Baby (spec §5: AABB halved; Wave-6 successor — FollowParent follows
// the live parent, superseding the Wave-4 inert-parent wiring)
// ---------------------------------------------------------------------------

#[test]
fn baby_pig_halved_aabb_follows_live_parent_wave6() {
    let world = FlatWorld::GRASS;
    let mut w = AnimalWorld::new(7);
    let mother = w.spawn(AnimalKind::Pig.params(), [10.5, SURFACE_Y, 0.5], false);
    let baby = w.spawn(AnimalKind::Pig.params(), SPAWN, true);
    let (adult_w, adult_h) = {
        let m = w.get(mother).unwrap();
        (m.effective_width(), m.effective_height())
    };
    let (baby_w, baby_h) = {
        let b = w.get(baby).unwrap();
        (b.effective_width(), b.effective_height())
    };
    assert!(
        approx(f64::from(baby_w), f64::from(adult_w) * 0.5, 1e-6)
            && approx(f64::from(baby_h), f64::from(adult_h) * 0.5, 1e-6),
        "baby AABB must be halved both dims: adult {adult_w}x{adult_h}, baby {baby_w}x{baby_h}"
    );
    // Settle both on the ground with empty schedulers, then install
    // the baby's species scheduler and wire the live parent (the
    // Wave-5 breeding/`parent_id` path — mirrors the live-parent
    // scenario in tests/animals_wave5.rs). On the first active tick
    // the baby must follow the mother 10 blocks east at
    // FollowParent's 1.25: velocity toward her must exceed walk
    // speed (0.22), superseding the Wave-4 inert-parent assertion
    // (parent_pos=None) this test used to pin.
    for _ in 0..5 {
        w.tick(&world, SPAWN, None);
    }
    {
        let b = w.get_mut(baby).unwrap();
        let params = *b.params;
        b.scheduler = species_scheduler(&params);
        b.entity.persistence_required = true;
        b.parent_id = Some(mother);
    }
    w.tick(&world, SPAWN, None);
    let b = w.get(baby).unwrap();
    let speed_xz = (b.entity.vel[0] * b.entity.vel[0] + b.entity.vel[2] * b.entity.vel[2]).sqrt();
    assert!(
        b.entity.vel[0] > f64::from(b.params.walk_speed),
        "baby first active tick velocity toward the live mother (+x) must exceed \
         walk speed {} (got vel {:?})",
        b.params.walk_speed,
        b.entity.vel
    );
    assert!(
        approx(speed_xz, 1.25, 1e-9),
        "baby first active tick speed {speed_xz} must be FollowParent 1.25 \
         toward the live mother, not walk speed {}",
        b.params.walk_speed
    );
    // The baby then lives a normal wander life at the halved AABB:
    // grounded at surface level and accumulating walk phase.
    for _ in 0..600 {
        w.tick(&world, SPAWN, None);
    }
    let b = w.get(baby).expect("baby present");
    assert!(
        b.walk_phase > 0.0,
        "baby must wander (walk_phase {})",
        b.walk_phase
    );
    assert!(
        approx(b.entity.pos[1], SURFACE_Y, 1e-9) && b.entity.on_ground,
        "baby settles grounded at surface, pos {:?}",
        b.entity.pos
    );
    let rs = w.render_states(b.entity.pos, 1.0);
    assert!(
        rs.iter().any(|r| r.is_baby && r.kind == AnimalKind::Pig),
        "render state must report the baby pig: {rs:?}"
    );
}

// ---------------------------------------------------------------------------
// Determinism (F5: same seed + world + inputs => identical trajectories)
// ---------------------------------------------------------------------------

#[test]
fn determinism_same_seed_same_positions_after_600_ticks() {
    let world = FlatWorld::GRASS;
    let run = |seed: i64| -> Vec<([f64; 3], f32, f64)> {
        let mut w = AnimalWorld::new(seed);
        let ids = [
            spawn_animal(&mut w, AnimalKind::Pig, SPAWN, false),
            spawn_animal(&mut w, AnimalKind::Sheep, [5.5, SURFACE_Y, 0.5], false),
            spawn_animal(&mut w, AnimalKind::Chicken, [-3.5, SURFACE_Y, 0.5], false),
        ];
        for _ in 0..600 {
            w.tick(&world, SPAWN, None);
        }
        ids.iter()
            .map(|&id| {
                let a = w.get(id).expect("animal present");
                (a.entity.pos, a.entity.yaw, a.walk_phase)
            })
            .collect()
    };
    // Two seeds (exit-gate §15.2), each run twice: bit-identical pos,
    // yaw and walk_phase. The chicken's spawn egg-timer draw makes
    // the shared-stream order part of what is being pinned.
    for seed in [42_i64, 777] {
        let a = run(seed);
        let b = run(seed);
        assert_eq!(a, b, "seed {seed}: same seed must reproduce exactly");
        assert!(
            a.iter().any(|(_, _, phase)| *phase > 0.0),
            "seed {seed}: animals must actually have walked: {a:?}"
        );
    }
}
