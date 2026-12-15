//! Wave-5 Batch-C integration scenarios (spec §7.3, R2 condition C1).
//!
//! These drive the real [`AnimalWorld`] bridge with the real
//! [`species_scheduler`] factory on sparse headless fixtures — the
//! end-to-end runs R2 B5 found missing: real-goal `HopMove` /
//! `SquidSwim` / `BatFlutter` composition through the movers, wolf
//! prey damage through the production scheduler, ocelot
//! flee-vs-sneak-approach, pig breeding `Born` → cooldown →
//! `GrownUp`, killer-bunny player attacks (R2 C2 goal now in the
//! rabbit row), seeded horse tame/bucked + saddle/armor, and the
//! live-parent `FollowParent` path (the Wave-4 inert test's
//! successor — its `parent_id=None` fixture is untouched in
//! `tests/animals.rs`; here a bred-style `parent_id` is wired).
//!
//! Fixtures mirror `tests/animals.rs`: `FlatWorld` top block y=63
//! (feet y=64), plus a deep unbounded water column for the squid,
//! an unbounded floor/ceiling slab (surface 64, ceiling bottom 70)
//! for the bat, and a 3-high walled pen for the rabbit
//! ahead-blocked probe. Every animal gets `species_scheduler`
//! installed and `persistence_required=true` so long runs are not
//! ended by the (separately unit-tested) despawn band.
//!
//! Seeded roll expectations were derived by replicating the
//! single `JavaRandom` stream (`mc189_java_math`) and are pinned
//! both ways in-test: the replicated count/variant must equal the
//! hardcoded number for the chosen seed.

use mc189_core::{BlockId, BlockState};
use mc189_java_math::JavaRandom;
use mc189_sim::animal_goals::{species_scheduler, GRAZE_HEAD_PITCH};
use mc189_sim::animals::{
    debug_set_growth_left, AnimalEvent, AnimalKind, AnimalTickInput, AnimalWorld, InteractOutcome,
    PANIC_WINDOW_TICKS,
};
use mc189_sim::player::BlockWorld;

/// Flat unbounded world: stone below, `top_id` at y=63, air above.
struct FlatWorld {
    top_id: u8,
}

impl FlatWorld {
    const GRASS: Self = Self { top_id: 2 };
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

/// Unbounded deep water: stone bed top y=64, water y=64..=79
/// (surface top y=80), air above. Horizontal unboundedness keeps
/// the squid in water for the whole run wherever it drifts.
struct DeepWaterWorld;

const DEEP_BED_TOP: f64 = 64.0;
const DEEP_SURFACE_TOP: f64 = 80.0;

impl BlockWorld for DeepWaterWorld {
    fn block_at(&self, _x: i32, y: i32, _z: i32) -> BlockState {
        if y <= 63 {
            BlockState::new(BlockId(1), 0)
        } else if (64..=79).contains(&y) {
            BlockState::new(BlockId(9), 0)
        } else {
            BlockState::AIR
        }
    }
}

/// Unbounded cave slab: floor top y=64, solid ceiling with bottom
/// face y=70, air between. The bat can fly forever without leaving
/// the ceiling probe's reach.
struct SlabWorld;

const SLAB_FLOOR_TOP: f64 = 64.0;
const SLAB_CEILING_BOTTOM: f64 = 70.0;

impl BlockWorld for SlabWorld {
    fn block_at(&self, _x: i32, y: i32, _z: i32) -> BlockState {
        if y <= 63 || y >= 70 {
            BlockState::new(BlockId(1), 0)
        } else {
            BlockState::AIR
        }
    }
}

/// Grass flat with a 3-block-high stone ring at |x|==2 / |z|==2
/// (cells), corralling a rabbit in the central 3×3 cells. Three
/// high cannot be hopped (hop apex ≈1 block above the floor).
struct PenWorld;

impl BlockWorld for PenWorld {
    fn block_at(&self, x: i32, y: i32, z: i32) -> BlockState {
        if y < 63
            || ((64..=66).contains(&y)
                && (-2..=2).contains(&x)
                && (-2..=2).contains(&z)
                && (x.abs() == 2 || z.abs() == 2))
        {
            BlockState::new(BlockId(1), 0)
        } else if y == 63 {
            BlockState::new(BlockId(2), 0)
        } else {
            BlockState::AIR
        }
    }
}

const SURFACE_Y: f64 = 64.0;
const SPAWN: [f64; 3] = [0.5, SURFACE_Y, 0.5];

/// Spawn with the species scheduler installed and persistence set
/// (see module docs).
fn spawn_animal(w: &mut AnimalWorld, kind: AnimalKind, pos: [f64; 3], baby: bool) -> u32 {
    let id = w.spawn(kind.params(), pos, baby);
    let state = w.get_mut(id).expect("just spawned");
    state.scheduler = species_scheduler(state.params);
    state.entity.persistence_required = true;
    id
}

/// Spawn with explicit variant/markings + species scheduler.
fn spawn_variant(
    w: &mut AnimalWorld,
    kind: AnimalKind,
    pos: [f64; 3],
    baby: bool,
    variant: u8,
    markings: u8,
) -> u32 {
    let id = w.spawn_with_variant(kind.params(), pos, baby, variant, markings);
    let state = w.get_mut(id).expect("just spawned");
    state.scheduler = species_scheduler(state.params);
    state.entity.persistence_required = true;
    id
}

fn tick_in(
    w: &mut AnimalWorld,
    world: &dyn BlockWorld,
    player: [f64; 3],
    held: Option<u16>,
    sneaking: bool,
) -> Vec<AnimalEvent> {
    w.tick_with_input(
        world,
        AnimalTickInput {
            player_pos: player,
            held_item: held,
            sneaking,
            walk_bounds: None,
        },
    )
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

fn speed_xz(w: &AnimalWorld, id: u32) -> f64 {
    let v = w.get(id).expect("present").entity.vel;
    (v[0] * v[0] + v[2] * v[2]).sqrt()
}

// ---------------------------------------------------------------------------
// Rabbit HopMove (spec §7.1/§7.3): crouch→hop arc, grounded pattern
// ---------------------------------------------------------------------------

#[test]
fn rabbit_hop_arc_airborne_phases_and_displacement() {
    let world = FlatWorld::GRASS;
    for seed in [42_i64, 1234] {
        let mut w = AnimalWorld::new(seed);
        let rabbit = spawn_animal(&mut w, AnimalKind::Rabbit, SPAWN, false);
        let mut airborne_ticks = 0usize;
        let mut crouch_ticks = 0usize;
        let mut max_y = SURFACE_Y;
        let mut prev_was_airborne = false;
        let mut landings = 0usize;
        for _ in 0..600 {
            w.tick(&world, SPAWN, None);
            let a = w.get(rabbit).expect("rabbit present");
            if a.entity.on_ground {
                if approx(a.entity.pos[1], SURFACE_Y, 1e-9) {
                    crouch_ticks += 1;
                }
                if prev_was_airborne {
                    landings += 1;
                }
                prev_was_airborne = false;
            } else {
                airborne_ticks += 1;
                prev_was_airborne = true;
                max_y = max_y.max(a.entity.pos[1]);
            }
        }
        let a = w.get(rabbit).unwrap();
        let net = dist_xz(a.entity.pos, SPAWN);
        assert!(
            airborne_ticks >= 20 && landings >= 3,
            "seed {seed}: hop arcs must recur (airborne {airborne_ticks} ticks, landings {landings})"
        );
        assert!(
            crouch_ticks >= 20,
            "seed {seed}: grounded crouch/settle ticks between hops ({crouch_ticks})"
        );
        assert!(
            max_y > SURFACE_Y + 0.3,
            "seed {seed}: hop arc must leave the ground, max_y {max_y}"
        );
        assert!(
            net > 2.0,
            "seed {seed}: hop displacement {net} blocks in 600 ticks, pos {:?}",
            a.entity.pos
        );
        assert!(
            a.walk_phase > 2.0 * 5.2,
            "seed {seed}: walk_phase {} must show >2 blocks of hop travel",
            a.walk_phase
        );
    }
}

#[test]
fn rabbit_panic_flees_attacker_three_blocks() {
    let world = FlatWorld::GRASS;
    let attacker = [3.5, SURFACE_Y, 0.5];
    let mut w = AnimalWorld::new(42);
    let rabbit = spawn_animal(&mut w, AnimalKind::Rabbit, SPAWN, false);
    assert!(w.hurt(rabbit, 1.0, Some(attacker)));
    let d0 = dist(SPAWN, attacker);
    // Full panic window (30 ticks incl. the event-carrying tick).
    for _ in 0..PANIC_WINDOW_TICKS {
        w.tick(&world, SPAWN, None);
    }
    let d1 = dist(pos_of(&w, rabbit), attacker);
    assert!(
        d1 >= d0 + 3.0,
        "rabbit panic must flee >=3 blocks: {d0} -> {d1}, pos {:?}",
        pos_of(&w, rabbit)
    );
}

#[test]
fn rabbit_ahead_blocked_turns_away_in_pen() {
    let world = PenWorld;
    let mut w = AnimalWorld::new(42);
    // Yaw 0 (+z) faces the ring wall; the pen keeps every probe
    // honest over a long run.
    let rabbit = spawn_animal(&mut w, AnimalKind::Rabbit, SPAWN, false);
    let mut blocked_zero_ticks = 0usize;
    for _ in 0..600 {
        w.tick(&world, SPAWN, None);
        let a = w.get(rabbit).expect("rabbit present");
        // Containment: never over the 3-high ring.
        assert!(
            a.entity.pos[0] > -1.0
                && a.entity.pos[0] < 2.0
                && a.entity.pos[2] > -1.0
                && a.entity.pos[2] < 2.0,
            "rabbit must stay inside the pen, pos {:?}",
            a.entity.pos
        );
        if a.ahead_blocked && a.entity.on_ground && speed_xz(&w, rabbit) < 1e-9 {
            // Blocked grounded tick: HopMove turned away and did
            // not launch a hop (velocity zeroed, bout clock held).
            blocked_zero_ticks += 1;
        }
    }
    assert!(
        blocked_zero_ticks >= 1,
        "at least one ahead-blocked grounded tick must zero the hop (turn-away), got {blocked_zero_ticks}"
    );
}

// ---------------------------------------------------------------------------
// Squid (spec §7.1/§7.3): rise/sink phases, column band, dry settle
// ---------------------------------------------------------------------------

#[test]
fn squid_swim_rise_sink_amplitude_band_and_dry_settle() {
    let world = DeepWaterWorld;
    let mut w = AnimalWorld::new(42);
    let squid = spawn_animal(&mut w, AnimalKind::Squid, [0.5, 70.0, 0.5], false);
    let mut rise_ticks = 0usize;
    let mut sink_ticks = 0usize;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for t in 1..=600 {
        w.tick(&world, SPAWN, None);
        let a = w.get(squid).expect("squid present");
        if a.entity.vel[1] > 0.03 {
            rise_ticks += 1;
        } else if a.entity.vel[1] < -0.04 {
            sink_ticks += 1;
        }
        if t > 50 {
            min_y = min_y.min(a.entity.pos[1]);
            max_y = max_y.max(a.entity.pos[1]);
        }
    }
    assert!(
        rise_ticks >= 20 && sink_ticks >= 20,
        "both swim phases must run through the bridge (rise {rise_ticks}, sink {sink_ticks})"
    );
    assert!(
        max_y - min_y > 0.8,
        "rise/sink amplitude {} must exceed 0.8 blocks (band [{min_y},{max_y}])",
        max_y - min_y
    );
    // Column band: never below the bed, head never pins the surface.
    assert!(
        min_y >= DEEP_BED_TOP - 1e-9,
        "squid feet {min_y} must stay at/above bed top {DEEP_BED_TOP}"
    );
    assert!(
        max_y + 0.95 < DEEP_SURFACE_TOP,
        "squid head {} must stay below surface top {DEEP_SURFACE_TOP} (no surface pin), max feet {max_y}",
        max_y + 0.95
    );

    // Dry: SquidSwim unusable, ordinary gravity settles it in place.
    let dry = FlatWorld::GRASS;
    let mut w = AnimalWorld::new(42);
    let squid = spawn_animal(&mut w, AnimalKind::Squid, SPAWN, false);
    for _ in 0..60 {
        w.tick(&dry, SPAWN, None);
    }
    let a = w.get(squid).unwrap();
    assert_eq!(
        a.entity.pos, SPAWN,
        "dry squid must settle exactly in place, pos {:?}",
        a.entity.pos
    );
    assert!(a.entity.on_ground, "dry squid settles grounded");
}

// ---------------------------------------------------------------------------
// Bat (spec §7.1/§7.3): hang snap invariant, provoked flight, re-hang gate
// ---------------------------------------------------------------------------

#[test]
fn bat_hang_invariant_provoked_flight_and_rehang_gating() {
    let world = SlabWorld;
    let mut w = AnimalWorld::new(42);
    let far_player = [0.5, SURFACE_Y, 60.5];
    let bat = spawn_animal(&mut w, AnimalKind::Bat, [0.5, 68.5, 0.5], false);
    let hang_y = SLAB_CEILING_BOTTOM - 0.9; // ceiling bottom - eff height

    // Hang entry + bridge snap on the first tick, then invariance.
    w.tick(&world, far_player, None);
    {
        let a = w.get(bat).unwrap();
        assert!(a.hanging, "never-flown bat under a close ceiling must hang");
        assert!(
            approx(a.entity.pos[1], hang_y, 1e-6),
            "hang snap pos_y {} must be ceiling_bottom - height = {hang_y}",
            a.entity.pos[1]
        );
        assert_eq!(a.entity.vel, [0.0; 3], "hanging velocity must be zero");
    }
    let hang_pos = pos_of(&w, bat);
    for _ in 0..50 {
        w.tick(&world, far_player, None);
        let a = w.get(bat).unwrap();
        assert!(a.hanging, "bat stays hanging while unprovoked");
        assert_eq!(a.entity.pos, hang_pos, "hang position invariant");
        assert_eq!(a.entity.vel, [0.0; 3]);
    }
    let rs = w.render_states(hang_pos, 2.0);
    assert!(
        rs.iter().any(|r| r.kind == AnimalKind::Bat && r.hanging),
        "render state must report the hanging bat: {rs:?}"
    );

    // Provoked flight: player within 4 blocks breaks the hang.
    let provoke_player = [hang_pos[0], hang_pos[1], hang_pos[2] + 3.0];
    let mut saw_flying = false;
    for _ in 0..30 {
        w.tick(&world, provoke_player, None);
        let a = w.get(bat).unwrap();
        assert!(
            a.entity.pos[1] >= SLAB_FLOOR_TOP - 1e-9,
            "bat must never sink below the floor, y={}",
            a.entity.pos[1]
        );
        saw_flying |= !a.hanging;
    }
    assert!(saw_flying, "provoked bat must leave the hang");
    let flown = pos_of(&w, bat);
    assert!(
        dist_xz(flown, hang_pos) > 2.0,
        "provoked flight must displace >2 blocks in 30 ticks: {:?} -> {:?}",
        hang_pos,
        flown
    );

    // Re-hang gating: ≥100 flight ticks required. ~30 flight ticks
    // so far; 40 more (player far) must still be flying even though
    // the ceiling is close overhead the whole time.
    let very_far = [200.5, SURFACE_Y, 200.5];
    for _ in 0..40 {
        w.tick(&world, very_far, None);
    }
    assert!(
        !w.get(bat).unwrap().hanging,
        "re-hang is gated on ≥100 flight ticks (still flying at ~70)"
    );
    // Given enough flight time the bout timer expires and the bat
    // re-hangs under the slab ceiling, snapped to hang_y.
    let mut rehung = false;
    for _ in 0..400 {
        w.tick(&world, very_far, None);
        let a = w.get(bat).unwrap();
        if a.hanging {
            assert!(
                approx(a.entity.pos[1], hang_y, 1e-6),
                "re-hang snap must pin y to {hang_y}, got {}",
                a.entity.pos[1]
            );
            rehung = true;
            break;
        }
    }
    assert!(rehung, "bat must re-hang after flight+bout gates expire");
}

// ---------------------------------------------------------------------------
// Wolf (spec §7.2/§7.3): prey chase, seeded tame, sit/follow, teleport
// ---------------------------------------------------------------------------

#[test]
fn wolf_wild_prey_chase_damages_sheep() {
    let world = FlatWorld::GRASS;
    let mut w = AnimalWorld::new(42);
    let player = [0.5, SURFACE_Y, 20.5];
    let wolf = spawn_animal(&mut w, AnimalKind::Wolf, SPAWN, false);
    let sheep = spawn_animal(&mut w, AnimalKind::Sheep, [6.5, SURFACE_Y, 0.5], false);
    let mut attacks = 0usize;
    let mut min_dist = f64::INFINITY;
    let mut died = false;
    for _ in 0..600 {
        let ev = w.tick(&world, player, None);
        for e in &ev {
            if matches!(
                e,
                AnimalEvent::Attack {
                    id,
                    target_id: Some(t),
                    amount: 4.0
                } if *id == wolf && *t == sheep
            ) {
                attacks += 1;
            }
            if matches!(e, AnimalEvent::Died { id, kind: AnimalKind::Sheep } if *id == sheep) {
                died = true;
            }
        }
        if let (Some(wv), Some(sv)) = (w.get(wolf), w.get(sheep)) {
            min_dist = min_dist.min(dist(wv.entity.pos, sv.entity.pos));
        }
        if attacks >= 1 && (died || w.get(sheep).map_or(true, |s| s.entity.health < 8.0)) {
            break;
        }
    }
    assert!(
        attacks >= 1,
        "wild wolf (production scheduler) must land prey damage on the sheep"
    );
    assert!(
        min_dist <= 2.0,
        "wolf must close to melee range (min dist {min_dist})"
    );
    assert!(
        died || w.get(sheep).map_or(true, |s| s.entity.health < 8.0),
        "sheep must be damaged or dead after the chase"
    );
}

/// Wolf bone rolls on seed 2024: replicated stream needs exactly 3.
const WOLF_TAME_SEED: i64 = 2024;
const WOLF_TAME_TRIES: usize = 3;

fn wolf_tame_replicated_tries(seed: i64) -> usize {
    let mut r = JavaRandom::new(seed);
    let mut n = 0usize;
    loop {
        n += 1;
        if r.next_float() < 1.0 / 3.0 {
            return n;
        }
    }
}

#[test]
fn wolf_tame_roll_seeded_exact_count() {
    assert_eq!(wolf_tame_replicated_tries(WOLF_TAME_SEED), WOLF_TAME_TRIES);
    let mut w = AnimalWorld::new(WOLF_TAME_SEED);
    let wolf = spawn_animal(&mut w, AnimalKind::Wolf, SPAWN, false);
    let mut tries = 0usize;
    loop {
        tries += 1;
        let out = w.interact(wolf, Some(352), false);
        assert_eq!(
            out,
            InteractOutcome::TameRoll {
                success: tries == WOLF_TAME_TRIES,
                consume: true
            },
            "bone roll {tries} outcome"
        );
        if w.get(wolf).unwrap().tamed {
            break;
        }
        assert!(tries <= 30, "wolf must tame within 30 bones");
    }
    assert_eq!(tries, WOLF_TAME_TRIES, "exact seeded bone count");
    let a = w.get(wolf).unwrap();
    assert!(a.tamed && a.sitting, "tame success tames and sits");
    assert_eq!(a.collar_color, 14, "wolf tame draws no collar/morph change");
}

#[test]
fn wolf_sit_toggle_freezes_and_unsit_follows() {
    let world = FlatWorld::GRASS;
    let mut w = AnimalWorld::new(WOLF_TAME_SEED);
    let wolf = spawn_animal(&mut w, AnimalKind::Wolf, SPAWN, false);
    // Tame through the real roll (3 bones on this seed).
    for _ in 0..WOLF_TAME_TRIES {
        w.interact(wolf, Some(352), false);
    }
    assert!(w.get(wolf).unwrap().tamed);
    let ev = w.tick(&world, SPAWN, None);
    assert!(ev.contains(&AnimalEvent::Tamed { id: wolf }), "{ev:?}");

    // Sitting: 100 ticks frozen ~10 blocks from the player.
    let player = [10.5, SURFACE_Y, 0.5];
    let sit_pos = pos_of(&w, wolf);
    for _ in 0..100 {
        w.tick(&world, player, None);
    }
    assert_eq!(
        pos_of(&w, wolf),
        sit_pos,
        "sitting wolf must not move (no follow, no teleport)"
    );
    assert!(
        dist(pos_of(&w, wolf), player) > 3.0,
        "sitting wolf stays put instead of following"
    );

    // Unsit: FollowOwner closes to ≤3 blocks.
    assert_eq!(
        w.interact(wolf, None, false),
        InteractOutcome::SitToggled { sitting: false }
    );
    let mut followed = false;
    for _ in 0..100 {
        w.tick(&world, player, None);
        if dist(pos_of(&w, wolf), player) <= 3.0 {
            followed = true;
            break;
        }
    }
    assert!(followed, "unsat tamed wolf must follow to ≤3 blocks");

    // Re-sit: frozen again even with the player 50 blocks away
    // (sitting also blocks the owner teleport).
    assert_eq!(
        w.interact(wolf, None, false),
        InteractOutcome::SitToggled { sitting: true }
    );
    let far = [60.5, SURFACE_Y, 0.5];
    let p2 = pos_of(&w, wolf);
    for _ in 0..20 {
        w.tick(&world, far, None);
    }
    assert_eq!(pos_of(&w, wolf), p2, "re-sat wolf frozen, no teleport");
}

#[test]
fn wolf_teleport_boundary_exact32_noop_over32_teleports() {
    let world = FlatWorld::GRASS;
    let mut w = AnimalWorld::new(WOLF_TAME_SEED);
    let wolf = spawn_animal(&mut w, AnimalKind::Wolf, SPAWN, false);
    for _ in 0..WOLF_TAME_TRIES {
        w.interact(wolf, Some(352), false);
    }
    // Unsit via the real toggle so the tamed scheduler runs.
    assert!(matches!(
        w.interact(wolf, None, false),
        InteractOutcome::SitToggled { sitting: false }
    ));
    // Exactly 32.0 blocks east: strictly-greater rule → no teleport.
    w.tick(&world, [32.5, SURFACE_Y, 0.5], None);
    let p = pos_of(&w, wolf);
    assert!(
        dist(p, [32.5, SURFACE_Y, 0.5]) > 25.0 && p[0] < 5.0,
        "exactly 32 blocks must not teleport (pos {p:?}); follow step only"
    );
    // 40 blocks east that tick: teleports beside the player.
    let player = [40.5, SURFACE_Y, 0.5];
    w.tick(&world, player, None);
    let p = pos_of(&w, wolf);
    assert!(
        dist(p, player) <= 2.9,
        ">32 blocks must teleport within ±2/±2 of the player, pos {p:?} dist {}",
        dist(p, player)
    );
    assert!(
        approx(p[1], SURFACE_Y, 1e-9),
        "teleport y = player y, got {}",
        p[1]
    );
}

// ---------------------------------------------------------------------------
// Ocelot (spec §7.2/§7.3): flee, sneak+fish approach, seeded tame morph
// ---------------------------------------------------------------------------

#[test]
fn ocelot_avoid_player_flees_and_sneak_fish_approach_succeeds() {
    let world = FlatWorld::GRASS;
    // Flee: player 4 blocks east, no sneak. Tick 1 is the precise
    // bridge evidence (AvoidPlayer vel = panic speed 0.38 directly
    // away); the goal then disengages at dist >= 6.0 by design, so
    // the run asserts reaching that threshold quickly rather than
    // an arbitrary 30-tick endpoint wander would undo.
    let mut w = AnimalWorld::new(42);
    let oc = spawn_animal(&mut w, AnimalKind::Ocelot, SPAWN, false);
    let player = [4.5, SURFACE_Y, 0.5];
    w.tick(&world, player, None);
    let p1 = pos_of(&w, oc);
    assert!(
        p1[0] < SPAWN[0] && approx(dist(p1, player), 4.0 + 0.38, 1e-6),
        "tick 1 must flee directly away at panic speed: pos {p1:?} dist {}",
        dist(p1, player)
    );
    let mut reached6 = false;
    for _ in 0..14 {
        w.tick(&world, player, None);
        if dist(pos_of(&w, oc), player) >= 6.0 {
            reached6 = true;
            break;
        }
    }
    assert!(
        reached6,
        "ocelot must flee out of the <6 range within 15 ticks (pos {:?})",
        pos_of(&w, oc)
    );

    // Fish without sneak still flees (the exception needs both):
    // tick 1 moves directly away exactly as in the no-item run.
    let mut w = AnimalWorld::new(42);
    let oc = spawn_animal(&mut w, AnimalKind::Ocelot, SPAWN, false);
    tick_in(&mut w, &world, player, Some(349), false);
    let p1 = pos_of(&w, oc);
    assert!(
        p1[0] < SPAWN[0] && approx(dist(p1, player), 4.0 + 0.38, 1e-6),
        "fish alone (not sneaking) must still flee on tick 1: pos {p1:?}"
    );

    // Sneak + fish: AvoidPlayer stands down, Tempt closes to the band.
    let mut w = AnimalWorld::new(42);
    let oc = spawn_animal(&mut w, AnimalKind::Ocelot, SPAWN, false);
    let far_player = [10.5, SURFACE_Y, 0.5];
    let mut reached: Option<usize> = None;
    for t in 1..=150 {
        tick_in(&mut w, &world, far_player, Some(349), true);
        if dist(pos_of(&w, oc), far_player) <= 2.0 {
            reached = Some(t);
            break;
        }
    }
    let t = reached.expect("sneak+fish ocelot must approach into the tempt band");
    let d = dist(pos_of(&w, oc), far_player);
    assert!(
        d <= 2.0 && d > 1.4,
        "ocelot stops in the tempt band: dist {d} after {t} ticks"
    );
}

/// Ocelot fish rolls on seed 777: 2 tries, morph variant 2.
const OCELOT_TAME_SEED: i64 = 777;
const OCELOT_TAME_TRIES: usize = 2;
const OCELOT_TAME_VARIANT: u8 = 2;

#[test]
fn ocelot_tame_roll_seeded_morph_variant() {
    // Replicate the stream: floats until success, then int_bound(3).
    let mut expect = JavaRandom::new(OCELOT_TAME_SEED);
    let mut exp_tries = 0usize;
    loop {
        exp_tries += 1;
        if expect.next_float() < 1.0 / 3.0 {
            break;
        }
    }
    let exp_variant = expect.next_int_bound(3) as u8;
    assert_eq!(exp_tries, OCELOT_TAME_TRIES);
    assert_eq!(exp_variant, OCELOT_TAME_VARIANT);

    let world = FlatWorld::GRASS;
    let mut w = AnimalWorld::new(OCELOT_TAME_SEED);
    let oc = spawn_animal(&mut w, AnimalKind::Ocelot, SPAWN, false);
    // Non-sneak fish: Disturbed, no draw — the seeded count below
    // must still align with the fresh-stream replication.
    assert_eq!(w.interact(oc, Some(349), false), InteractOutcome::Disturbed);
    assert!(!w.get(oc).unwrap().tamed);
    let mut tries = 0usize;
    loop {
        tries += 1;
        let out = w.interact(oc, Some(349), true);
        assert_eq!(
            out,
            InteractOutcome::TameRoll {
                success: tries == OCELOT_TAME_TRIES,
                consume: true
            }
        );
        if w.get(oc).unwrap().tamed {
            break;
        }
        assert!(tries <= 30);
    }
    assert_eq!(tries, OCELOT_TAME_TRIES);
    let a = w.get(oc).unwrap();
    assert!(a.tamed && a.sitting);
    assert_eq!(a.variant, OCELOT_TAME_VARIANT, "tame morph variant draw");
    assert!(a.variant <= 2, "cat morphs are 0..=2 in the draw bound");
    let ev = w.tick(&world, SPAWN, None);
    assert!(ev.contains(&AnimalEvent::Tamed { id: oc }), "{ev:?}");
    // Unsit toggles back off through the real empty-hand path.
    assert_eq!(
        w.interact(oc, None, false),
        InteractOutcome::SitToggled { sitting: false }
    );
}

// ---------------------------------------------------------------------------
// Breeding (spec §6.1.7/§7.3): pig Born, cooldown, continuous growth;
// live-parent FollowParent (supersedes the Wave-4 inert wiring)
// ---------------------------------------------------------------------------

#[test]
fn pig_breeding_love_born_midpoint_cooldown_and_growth() {
    let world = FlatWorld::GRASS;
    let mut w = AnimalWorld::new(42);
    let a = spawn_animal(&mut w, AnimalKind::Pig, [0.5, SURFACE_Y, 0.5], false);
    let b = spawn_animal(&mut w, AnimalKind::Pig, [1.5, SURFACE_Y, 0.5], false);
    for pid in [a, b] {
        assert_eq!(
            w.interact(pid, Some(391), false),
            InteractOutcome::FedLove { consume: true }
        );
        assert_eq!(w.get(pid).unwrap().love_ticks, 600);
    }
    let ev = w.tick(&world, SPAWN, None);
    let born: Vec<u32> = ev
        .iter()
        .filter_map(|e| match e {
            AnimalEvent::Born { id, kind } if *kind == AnimalKind::Pig => Some(*id),
            _ => None,
        })
        .collect();
    assert_eq!(born.len(), 1, "exactly one piglet: {ev:?}");
    let baby_id = born[0];
    let pa = pos_of(&w, a);
    let pb = pos_of(&w, b);
    let mid = [
        (pa[0] + pb[0]) * 0.5,
        (pa[1] + pb[1]) * 0.5,
        (pa[2] + pb[2]) * 0.5,
    ];
    {
        let baby = w.get(baby_id).unwrap();
        assert!(baby.is_baby);
        assert_eq!(baby.entity.pos, mid, "baby spawns at the parents' midpoint");
        assert_eq!(baby.parent_id, Some(a), "first parent recorded");
        assert_eq!(baby.growth_left_ticks, 24000);
        assert_eq!(baby.growth_progress(), 0.0);
        assert!(
            approx(f64::from(baby.effective_height()), 0.45, 1e-6),
            "newborn scale 0.5 → height 0.45, got {}",
            baby.effective_height()
        );
    }
    for pid in [a, b] {
        let p = w.get(pid).unwrap();
        assert_eq!(p.love_ticks, 0, "parent love consumed by the sweep");
        assert_eq!(p.breed_cooldown_ticks, 6000, "parent breed cooldown armed");
    }
    // Cooldown blocks re-feeding love.
    assert_eq!(w.interact(a, Some(391), false), InteractOutcome::None);
    assert_eq!(w.get(a).unwrap().love_ticks, 0);

    // Continuous scale: halfway grown is exactly 0.75 scale.
    debug_set_growth_left(w.get_mut(baby_id).unwrap(), 12000);
    {
        let baby = w.get(baby_id).unwrap();
        assert_eq!(baby.growth_progress(), 0.5);
        assert!(
            approx(f64::from(baby.effective_height()), 0.9 * 0.75, 1e-6),
            "mid-growth height {}, want 0.675",
            baby.effective_height()
        );
    }
    // Timer end: GrownUp fires and the baby becomes an adult.
    debug_set_growth_left(w.get_mut(baby_id).unwrap(), 1);
    let ev = w.tick(&world, SPAWN, None);
    assert!(
        ev.contains(&AnimalEvent::GrownUp { id: baby_id }),
        "growth completion must emit GrownUp: {ev:?}"
    );
    let baby = w.get(baby_id).unwrap();
    assert!(!baby.is_baby);
    assert_eq!(baby.growth_progress(), 1.0);
    assert!(approx(f64::from(baby.effective_height()), 0.9, 1e-6));
}

#[test]
fn baby_follows_live_parent_at_follow_parent_speed() {
    let world = FlatWorld::GRASS;
    let mut w = AnimalWorld::new(7);
    // Stationary mother (empty scheduler): the live-parent probe
    // target. Baby carries the real species row.
    let mother = w.spawn(AnimalKind::Pig.params(), [10.5, SURFACE_Y, 0.5], false);
    w.get_mut(mother).unwrap().entity.persistence_required = true;
    let baby = spawn_animal(&mut w, AnimalKind::Pig, SPAWN, true);
    w.get_mut(baby).unwrap().parent_id = Some(mother);
    // First active tick: FollowParent speed 1.25 (not walk 0.22) —
    // the Wave-5 live wiring, contra the Wave-4 inert fixture.
    w.tick(&world, SPAWN, None);
    let sp = speed_xz(&w, baby);
    assert!(
        approx(sp, 1.25, 1e-9),
        "baby with a live parent must move at FollowParent 1.25, got {sp}"
    );
    // And it closes on the mother to the ≤3 follow band.
    let mut closed = false;
    for _ in 0..30 {
        w.tick(&world, SPAWN, None);
        if dist(pos_of(&w, baby), pos_of(&w, mother)) <= 3.5 {
            closed = true;
            break;
        }
    }
    assert!(closed, "baby must close on its live parent within 30 ticks");
}

// ---------------------------------------------------------------------------
// Killer bunny (R2 C2): variant 7 + named chases/attacks the player
// ---------------------------------------------------------------------------

#[test]
fn killer_bunny_chases_and_attacks_player_controls_never_do() {
    let world = FlatWorld::GRASS;
    // Killer: variant 7 + named, production rabbit scheduler.
    let mut w = AnimalWorld::new(37);
    let bunny = spawn_variant(&mut w, AnimalKind::Rabbit, SPAWN, false, 7, 0);
    w.get_mut(bunny).unwrap().entity.named = true;
    let player = [10.5, SURFACE_Y, 0.5];
    let mut attacks = 0usize;
    let mut min_dist = f64::INFINITY;
    for _ in 0..200 {
        let ev = w.tick(&world, player, None);
        attacks += ev
            .iter()
            .filter(|e| {
                matches!(
                    e,
                    AnimalEvent::Attack { id, target_id: None, amount: 1.0 } if *id == bunny
                )
            })
            .count();
        min_dist = min_dist.min(dist(pos_of(&w, bunny), player));
    }
    assert!(
        attacks >= 1,
        "killer bunny must land Attack{{None}} (player) via the production scheduler"
    );
    assert!(
        min_dist <= 2.0,
        "killer bunny must chase the player to melee range (min {min_dist})"
    );
    assert_eq!(
        w.get(bunny).unwrap().entity.health,
        3.0,
        "player-target attacks apply no damage to any animal (self-damage check)"
    );

    // Controls: variant 6 named, and variant 7 unnamed — neither
    // may ever produce an Attack event toward the player.
    for (variant, named) in [(6_u8, true), (7_u8, false)] {
        let mut w = AnimalWorld::new(37);
        let calm = spawn_variant(&mut w, AnimalKind::Rabbit, SPAWN, false, variant, 0);
        w.get_mut(calm).unwrap().entity.named = named;
        let near_player = [3.5, SURFACE_Y, 0.5];
        let mut any_attack = false;
        for _ in 0..200 {
            let ev = w.tick(&world, near_player, None);
            any_attack |= ev.iter().any(|e| {
                matches!(
                    e,
                    AnimalEvent::Attack { id, .. } if *id == calm
                )
            });
        }
        assert!(
            !any_attack,
            "control rabbit (variant {variant}, named={named}) must never attack"
        );
        assert!(w.get(calm).is_some(), "control rabbit survives its run");
    }
}

// ---------------------------------------------------------------------------
// Horse (spec §9.3/§7.3): seeded tame sequence, saddle/armor, foal draws
// ---------------------------------------------------------------------------

/// Horse empty-hand rolls on seed 6: p grows .25/.30/.35/.40 per
/// attempt; replicated stream first succeeds on try 4 (3 Bucked).
const HORSE_TAME_SEED: i64 = 6;
const HORSE_TAME_TRIES: usize = 4;

fn horse_replicated_tries(seed: i64) -> usize {
    let mut r = JavaRandom::new(seed);
    let mut attempts = 0u32;
    loop {
        let p = (0.25_f32 + 0.05 * attempts as f32).min(0.85);
        attempts += 1;
        if r.next_float() < p {
            return attempts as usize;
        }
    }
}

#[test]
fn horse_tame_attempts_seeded_bucked_then_tamed_saddle_armor() {
    assert_eq!(horse_replicated_tries(HORSE_TAME_SEED), HORSE_TAME_TRIES);
    let world = FlatWorld::GRASS;
    let mut w = AnimalWorld::new(HORSE_TAME_SEED);
    let horse = spawn_animal(&mut w, AnimalKind::Horse, SPAWN, false);
    // Saddle before taming: recognised but blocked (no consume).
    assert_eq!(w.interact(horse, Some(329), false), InteractOutcome::None);
    assert!(!w.get(horse).unwrap().saddled);

    let mut tries = 0usize;
    loop {
        tries += 1;
        let out = w.interact(horse, None, false);
        if tries < HORSE_TAME_TRIES {
            assert_eq!(out, InteractOutcome::Bucked, "attempt {tries} must buck");
            assert_eq!(
                w.get(horse).unwrap().tame_attempts as usize,
                tries,
                "attempts counter after buck {tries}"
            );
            assert!(!w.get(horse).unwrap().tamed);
        } else {
            assert_eq!(
                out,
                InteractOutcome::TameRoll {
                    success: true,
                    consume: false
                },
                "final attempt tames (empty hand, no consume)"
            );
        }
        if w.get(horse).unwrap().tamed {
            break;
        }
        assert!(tries <= 40, "horse must tame within 40 attempts");
    }
    assert_eq!(tries, HORSE_TAME_TRIES, "exact seeded attempt count");
    {
        let a = w.get(horse).unwrap();
        assert!(a.tamed);
        assert_eq!(a.tame_attempts, 0, "attempts reset on success");
    }
    // Queued events surface on the next tick: 3 Bucked then Tamed.
    let ev = w.tick(&world, SPAWN, None);
    let bucked = ev
        .iter()
        .filter(|e| matches!(e, AnimalEvent::Bucked { id } if *id == horse))
        .count();
    assert_eq!(
        bucked,
        HORSE_TAME_TRIES - 1,
        "one Bucked per failed attempt: {ev:?}"
    );
    assert!(ev.contains(&AnimalEvent::Tamed { id: horse }), "{ev:?}");

    // Saddle + armor on the tamed horse; armor tier replaces.
    assert_eq!(
        w.interact(horse, Some(329), false),
        InteractOutcome::Saddled { consume: true }
    );
    assert!(w.get(horse).unwrap().saddled);
    assert_eq!(w.interact(horse, Some(329), false), InteractOutcome::None);
    for (item, tier) in [(418_u16, 1_u8), (419, 3), (420, 2)] {
        assert_eq!(
            w.interact(horse, Some(item), false),
            InteractOutcome::Armored { consume: true }
        );
        assert_eq!(
            w.get(horse).unwrap().armor,
            tier,
            "armor tier for item {item}"
        );
    }

    // Undead control: saddle/armor/ride-attempt all NotApplicable.
    let skel = spawn_animal(
        &mut w,
        AnimalKind::SkeletonHorse,
        [5.5, SURFACE_Y, 0.5],
        false,
    );
    for item in [Some(329_u16), Some(418), None] {
        assert_eq!(
            w.interact(skel, item, false),
            InteractOutcome::NotApplicable,
            "skeleton horse item {item:?} must be NotApplicable"
        );
    }
    assert!(!w.get(skel).unwrap().tamed && !w.get(skel).unwrap().saddled);
}

#[test]
fn horse_grazes_on_grass_within_run() {
    let world = FlatWorld::GRASS;
    let mut w = AnimalWorld::new(42);
    let horse = spawn_animal(&mut w, AnimalKind::Horse, SPAWN, false);
    let mut grazed = false;
    for _ in 0..3000 {
        w.tick(&world, SPAWN, None);
        if approx(
            f64::from(w.get(horse).unwrap().head_pitch),
            f64::from(GRAZE_HEAD_PITCH),
            1e-6,
        ) {
            grazed = true;
            break;
        }
    }
    assert!(
        grazed,
        "horse on grass must show the graze pitch within 3000 ticks"
    );
}

/// Horse foal draws on seed 99: coat next_int_bound(7) then
/// markings next_int_bound(4) — replicated as (4, 1).
const FOAL_SEED: i64 = 99;
const FOAL_COAT: u8 = 4;
const FOAL_MARKINGS: u8 = 1;

#[test]
fn horse_foal_born_coat_draws_and_growth() {
    // Empty schedulers here on purpose: the in-file horse-row test
    // pins the two sweep draws, which a wandering parent's goal
    // draws would interleave. The bridge + sweep stay real.
    let mut expect = JavaRandom::new(FOAL_SEED);
    assert_eq!(expect.next_int_bound(7) as u8, FOAL_COAT);
    assert_eq!(expect.next_int_bound(4) as u8, FOAL_MARKINGS);

    let world = FlatWorld::GRASS;
    let mut w = AnimalWorld::new(FOAL_SEED);
    let a = w.spawn(AnimalKind::Horse.params(), [0.5, SURFACE_Y, 0.5], false);
    let b = w.spawn(AnimalKind::Horse.params(), [1.5, SURFACE_Y, 0.5], false);
    for pid in [a, b] {
        w.get_mut(pid).unwrap().entity.persistence_required = true;
        w.get_mut(pid).unwrap().love_ticks = 600;
    }
    let ev = w.tick(&world, SPAWN, None);
    let baby_id = ev
        .iter()
        .find_map(|e| match e {
            AnimalEvent::Born { id, kind } if *kind == AnimalKind::Horse => Some(*id),
            _ => None,
        })
        .expect("horse pair in love must foal");
    {
        let foal = w.get(baby_id).unwrap();
        assert!(foal.is_baby);
        assert_eq!(foal.parent_id, Some(a));
        assert_eq!(foal.variant, FOAL_COAT, "foal coat draw");
        assert_eq!(foal.markings, FOAL_MARKINGS, "foal markings draw");
        assert!(
            approx(f64::from(foal.effective_height()), 1.6 * 0.5, 1e-6),
            "foal newborn height {}, want 0.8",
            foal.effective_height()
        );
    }
    debug_set_growth_left(w.get_mut(baby_id).unwrap(), 1);
    let ev = w.tick(&world, SPAWN, None);
    assert!(ev.contains(&AnimalEvent::GrownUp { id: baby_id }), "{ev:?}");
    assert!(
        !w.get(baby_id).unwrap().is_baby,
        "foal grows up at timer end"
    );
}

// ---------------------------------------------------------------------------
// Determinism with Wave-5 kinds (spec §7.3/§14.2: ×2 seeds)
// ---------------------------------------------------------------------------

#[test]
fn determinism_wave5_kinds_two_seeds() {
    let world = FlatWorld::GRASS;
    let run = |seed: i64| -> Vec<([f64; 3], f32, f64)> {
        let mut w = AnimalWorld::new(seed);
        // No wolf here: its prey aggro legitimately hunts the
        // rabbit over 600 ticks (covered in the prey-chase test);
        // the bat exercises the Flight mover deterministically.
        let ids = [
            spawn_animal(&mut w, AnimalKind::Rabbit, SPAWN, false),
            spawn_animal(&mut w, AnimalKind::Horse, [12.5, SURFACE_Y, 0.5], false),
            spawn_animal(&mut w, AnimalKind::Bat, [0.5, 70.0, -12.5], false),
            spawn_animal(&mut w, AnimalKind::Ocelot, [10.5, SURFACE_Y, 10.5], false),
        ];
        for _ in 0..600 {
            // Player far from the ocelot so flee behaviour (also
            // deterministic) is exercised at a fixed range.
            w.tick(&world, [0.5, SURFACE_Y, 6.5], None);
        }
        ids.iter()
            .map(|&id| {
                let a = w.get(id).expect("animal present");
                (a.entity.pos, a.entity.yaw, a.walk_phase)
            })
            .collect()
    };
    for seed in [42_i64, 777] {
        let a = run(seed);
        let b = run(seed);
        assert_eq!(
            a, b,
            "seed {seed}: Wave-5 kinds must reproduce bit-identically"
        );
        assert!(
            a.iter().any(|(_, _, phase)| *phase > 0.0),
            "seed {seed}: animals must actually have moved: {a:?}"
        );
    }
}
