//! Wave-6 Batch-C integration scenarios (wave-07-spec §9, I6).
//!
//! These drive the real [`AnimalWorld`] bridge with the real
//! [`species_scheduler`] factory on sparse headless fixtures — the
//! end-to-end runs for the Wave-6 additions the in-file unit tests
//! cover only at goal/ctx level: mooshroom settle/wander/tempt/
//! breed/bowl/shear/bucket through the production cow-row scheduler,
//! authoritative `WalkBounds` confinement through
//! `tick_with_input` (plus the `None`-bounds exit control), and the
//! KD#28 3-block ridge stall through the production wild-wolf
//! `PreyAttack` row (with a flat control kill).
//!
//! Fixture worlds mirror `tests/animals_wave5.rs`: `FlatWorld` top
//! block y=63 (feet y=64), plus a ridge world (below). Animals get
//! `species_scheduler` installed and `persistence_required=true`
//! so long runs are not ended by the (separately unit-tested)
//! despawn band — the one exception is the ridge prey, held
//! stationary on purpose (below).
//!
//! The ridge fixture holds the prey sheep stationary east of the
//! ridge (empty scheduler — see the ridge test) and places it near
//! the wolf's aggro edge: the stall tracker defines progress solely
//! by 3D target-distance decrease >0.05/tick, and a face-pressed
//! wolf hop-cycles via the bridge jump assist (measured: ~12-tick
//! hops, feet up to y=65.17 against the 3-high ridge), whose descent
//! ticks reset the tracker at close prey range. At ~14 blocks of
//! horizontal separation the hop's vertical component contributes
//! <0.05/tick to the distance while the horizontal component is
//! zero (pressed at the ridge face), so the tracker stalls as
//! spec'd. The wolf's west compartment is walled (with the ridge
//! as its east boundary) so that during the stall cooldown its
//! fall-through wander cannot leave aggro range — suppression is
//! then observable as `running_goal != 1` (wild-wolf row index 1 =
//! `PreyAttack`) while the prey is still in range.
//!
//! Seeded expectations are pinned to values measured on this exact
//! fixture/seed combination (the bridge is deterministic); measured
//! ticks are recorded in the assert messages/comments.

use mc189_core::{BlockId, BlockState};
use mc189_sim::animal_goals::species_scheduler;
use mc189_sim::animals::{
    debug_set_growth_left, AnimalEvent, AnimalKind, AnimalTickInput, AnimalWorld, InteractOutcome,
    WalkBounds, BREED_COOLDOWN_TICKS, ITEM_BOWL, ITEM_BUCKET, ITEM_SHEARS,
};
use mc189_sim::player::BlockWorld;

/// Flat unbounded world: stone below, grass top block y=63, air above.
struct FlatWorld;

impl BlockWorld for FlatWorld {
    fn block_at(&self, _x: i32, y: i32, _z: i32) -> BlockState {
        if y < 63 {
            BlockState::new(BlockId(1), 0)
        } else if y == 63 {
            BlockState::new(BlockId(2), 0)
        } else {
            BlockState::AIR
        }
    }
}

/// Flat grass plus the KD#28 ridge fixture: a 3-block-high stone
/// ridge wall at x=4 (blocks y=64..=66, top face y=67) spanning
/// z=-8..=8, and a small walled west compartment for the wolf
/// (west wall x=1, side walls z=+-2, ridge as the east boundary)
/// sized so cooldown wander stays within aggro range of the prey
/// placed east of the ridge. See the module docs for the geometry
/// rationale.
struct RidgeWorld;

impl RidgeWorld {
    fn is_wall(x: i32, z: i32) -> bool {
        // The 3-block ridge itself.
        (x == 4 && (-8..=8).contains(&z))
        // Wolf compartment: west wall and side walls (3 high).
        || (x == 1 && (-2..=2).contains(&z))
        || ((z == -2 || z == 2) && (1..=4).contains(&x))
    }
}

impl BlockWorld for RidgeWorld {
    fn block_at(&self, x: i32, y: i32, z: i32) -> BlockState {
        if y < 63 {
            BlockState::new(BlockId(1), 0)
        } else if y == 63 {
            BlockState::new(BlockId(2), 0)
        } else if (64..=66).contains(&y) && Self::is_wall(x, z) {
            BlockState::new(BlockId(1), 0)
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

fn tick_in(
    w: &mut AnimalWorld,
    world: &dyn BlockWorld,
    player: [f64; 3],
    held: Option<u16>,
    walk_bounds: Option<WalkBounds>,
) -> Vec<AnimalEvent> {
    w.tick_with_input(
        world,
        AnimalTickInput {
            player_pos: player,
            held_item: held,
            sneaking: false,
            walk_bounds,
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

fn inside_bounds(pos: [f64; 3], b: &WalkBounds, tol: f64) -> bool {
    pos[0] >= b.min_x - tol
        && pos[0] <= b.max_x + tol
        && pos[2] >= b.min_z - tol
        && pos[2] <= b.max_z + tol
}

// ---------------------------------------------------------------------------
// Mooshroom (wave-06 §7.3): settle/wander, tempt, breed, bowl, shear, bucket
// ---------------------------------------------------------------------------

#[test]
fn mooshroom_settles_and_wanders_flat_200_ticks() {
    let world = FlatWorld;
    let mut w = AnimalWorld::new(42);
    let cow = spawn_animal(&mut w, AnimalKind::Mooshroom, SPAWN, false);
    let mut always_grounded = true;
    for _ in 0..200 {
        w.tick(&world, SPAWN, None);
        let a = w.get(cow).expect("mooshroom present");
        always_grounded &= approx(a.entity.pos[1], SURFACE_Y, 1e-9) && a.entity.on_ground;
    }
    let a = w.get(cow).unwrap();
    // Measured on this seed/fixture: net 25.63 blocks, walk_phase 176.90.
    let net = dist_xz(a.entity.pos, SPAWN);
    assert!(
        always_grounded,
        "mooshroom must stay grounded at y={SURFACE_Y} every tick, final {:?}",
        a.entity.pos
    );
    assert!(
        net > 1.0,
        "mooshroom must wander off spawn in 200 ticks: net {net}, pos {:?}",
        a.entity.pos
    );
    assert!(
        a.walk_phase > 2.0 * 5.2,
        "walk_phase {} must show >2 blocks of travel",
        a.walk_phase
    );
    assert_eq!(a.params.kind, AnimalKind::Mooshroom);
    assert_eq!(a.entity.health, 10.0);
}

#[test]
fn mooshroom_tempt_wheat_closes_to_stop_band() {
    let world = FlatWorld;
    let player = [10.5, SURFACE_Y, 0.5];
    let mut w = AnimalWorld::new(42);
    let cow = spawn_animal(&mut w, AnimalKind::Mooshroom, SPAWN, false);
    let mut reached = None;
    for t in 1..=200usize {
        w.tick(&world, player, Some(296));
        if dist(pos_of(&w, cow), player) <= 2.0 {
            reached = Some(t);
            break;
        }
    }
    let t = reached.expect("mooshroom must close on wheat tempt");
    // Measured: closes in 31 ticks, resting dist 1.8625.
    assert_eq!(t, 31, "measured tempt close tick for this seed/fixture");
    let d = dist(pos_of(&w, cow), player);
    assert!(
        d <= 2.0 && d > 1.5,
        "mooshroom must stop in the tempt band (1.5, 2.0], dist {d} after {t} ticks"
    );
}

#[test]
fn mooshroom_breed_born_growth_cooldown_full_cycle() {
    let world = FlatWorld;
    let mut w = AnimalWorld::new(42);
    let a = spawn_animal(&mut w, AnimalKind::Mooshroom, [0.5, SURFACE_Y, 0.5], false);
    let b = spawn_animal(&mut w, AnimalKind::Mooshroom, [1.5, SURFACE_Y, 0.5], false);
    for pid in [a, b] {
        assert_eq!(
            w.interact(pid, Some(296), false),
            InteractOutcome::FedLove { consume: true }
        );
        assert_eq!(w.get(pid).unwrap().love_ticks, 600);
    }
    let ev = w.tick(&world, SPAWN, None);
    let born: Vec<u32> = ev
        .iter()
        .filter_map(|e| match e {
            AnimalEvent::Born { id, kind } if *kind == AnimalKind::Mooshroom => Some(*id),
            _ => None,
        })
        .collect();
    assert_eq!(born.len(), 1, "exactly one mooshroom baby: {ev:?}");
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
        assert_eq!(baby.params.kind, AnimalKind::Mooshroom);
        assert_eq!(baby.entity.pos, mid, "baby spawns at the parents' midpoint");
        assert_eq!(baby.parent_id, Some(a), "first parent recorded");
        assert_eq!(baby.growth_left_ticks, 24000);
        assert_eq!(baby.growth_progress(), 0.0);
        assert!(
            approx(f64::from(baby.effective_height()), 1.3 * 0.5, 1e-6),
            "newborn scale 0.5 -> height 0.65, got {}",
            baby.effective_height()
        );
    }
    for pid in [a, b] {
        let p = w.get(pid).unwrap();
        assert_eq!(p.love_ticks, 0, "parent love consumed by the sweep");
        assert_eq!(p.breed_cooldown_ticks, BREED_COOLDOWN_TICKS);
    }
    assert_eq!(BREED_COOLDOWN_TICKS, 6000);
    // Cooldown blocks re-feeding love.
    assert_eq!(w.interact(a, Some(296), false), InteractOutcome::None);
    assert_eq!(w.get(a).unwrap().love_ticks, 0);

    // Growth: halfway is exactly 0.75 scale; timer end fires GrownUp.
    debug_set_growth_left(w.get_mut(baby_id).unwrap(), 12000);
    {
        let baby = w.get(baby_id).unwrap();
        assert_eq!(baby.growth_progress(), 0.5);
        assert!(approx(f64::from(baby.effective_height()), 1.3 * 0.75, 1e-6));
    }
    debug_set_growth_left(w.get_mut(baby_id).unwrap(), 1);
    let ev = w.tick(&world, SPAWN, None);
    assert!(
        ev.contains(&AnimalEvent::GrownUp { id: baby_id }),
        "growth completion must emit GrownUp: {ev:?}"
    );
    let baby = w.get(baby_id).unwrap();
    assert!(!baby.is_baby);
    assert_eq!(baby.growth_progress(), 1.0);
    assert!(approx(f64::from(baby.effective_height()), 1.3, 1e-6));
}

#[test]
fn mooshroom_bowl_stews_and_queues_milked() {
    assert_eq!(ITEM_BOWL, 320);
    let world = FlatWorld;
    let mut w = AnimalWorld::new(42);
    let cow = spawn_animal(&mut w, AnimalKind::Mooshroom, SPAWN, false);
    for _ in 0..10 {
        w.tick(&world, SPAWN, None);
    }
    assert_eq!(
        w.interact(cow, Some(320), false),
        InteractOutcome::Stewed { consume: true }
    );
    let ev = w.tick(&world, SPAWN, None);
    let milked = ev
        .iter()
        .filter(|e| matches!(e, AnimalEvent::Milked { id } if *id == cow))
        .count();
    assert_eq!(milked, 1, "bowl must queue exactly one Milked: {ev:?}");
    let a = w.get(cow).unwrap();
    assert_eq!(a.params.kind, AnimalKind::Mooshroom);
    assert_eq!(a.entity.health, 10.0);
}

#[test]
fn mooshroom_shears_thrice_stays_mooshroom() {
    assert_eq!(ITEM_SHEARS, 359);
    let world = FlatWorld;
    let mut w = AnimalWorld::new(42);
    let cow = spawn_animal(&mut w, AnimalKind::Mooshroom, SPAWN, false);
    for _ in 0..10 {
        w.tick(&world, SPAWN, None);
    }
    for i in 0..3 {
        assert_eq!(
            w.interact(cow, Some(359), false),
            InteractOutcome::MooshroomSheared { consume: false },
            "shear #{i}"
        );
        let ev = w.tick(&world, SPAWN, None);
        assert!(
            ev.contains(&AnimalEvent::Shear { id: cow }),
            "shear #{i} must queue Shear: {ev:?}"
        );
        let a = w.get(cow).unwrap();
        assert_eq!(
            a.params.kind,
            AnimalKind::Mooshroom,
            "shear #{i} keeps kind"
        );
        assert!(!a.sheared, "shear #{i} sets no sheared state");
        assert_eq!(a.wool_regrow_ticks, 0, "no regrow timer");
        assert_eq!(a.entity.health, 10.0);
    }
}

#[test]
fn mooshroom_bucket_not_applicable_adult_and_baby() {
    assert_eq!(ITEM_BUCKET, 325);
    let world = FlatWorld;
    let mut w = AnimalWorld::new(42);
    let adult = spawn_animal(&mut w, AnimalKind::Mooshroom, SPAWN, false);
    let baby = spawn_animal(&mut w, AnimalKind::Mooshroom, [2.5, SURFACE_Y, 0.5], true);
    assert_eq!(
        w.interact(adult, Some(325), false),
        InteractOutcome::NotApplicable
    );
    assert_eq!(
        w.interact(baby, Some(325), false),
        InteractOutcome::NotApplicable
    );
    let ev = w.tick(&world, SPAWN, None);
    assert!(
        !ev.iter().any(|e| matches!(e, AnimalEvent::Milked { .. })),
        "bucket must queue no Milked for a mooshroom: {ev:?}"
    );
    assert!(w.get(adult).is_some() && w.get(baby).is_some());
}

// ---------------------------------------------------------------------------
// WalkBounds (wave-06 §3.3/§7.1): confined run + None-bounds exit control
// ---------------------------------------------------------------------------

fn confined_bounds() -> WalkBounds {
    WalkBounds {
        min_x: -4.0,
        max_x: 4.0,
        min_z: -4.0,
        max_z: 4.0,
    }
}

#[test]
fn walk_bounds_confined_600_ticks_stays_in_rect_and_moves() {
    // The bounds probe is 2.0 blocks ahead of the feet centre along
    // yaw: WanderLand repicks its heading and zeroes velocity for
    // that tick when the probe point leaves the rect. Because a
    // stuck-repick can select a new outward heading whose probe was
    // computed along the old yaw, the centre may step up to one
    // walk step past an edge — hence the spec's +0.25 tolerance on
    // the centre-in-rect assertion (the probe itself is exact; the
    // step past it is bounded by one tick of walk speed, 0.21).
    let world = FlatWorld;
    let bounds = confined_bounds();
    let far_player = [0.5, SURFACE_Y, 30.5];
    let mut w = AnimalWorld::new(42);
    let cow = spawn_animal(&mut w, AnimalKind::Mooshroom, SPAWN, false);
    let mut max_excursion = 0.0f64;
    let mut max_dist_from_spawn = 0.0f64;
    for _ in 0..600 {
        tick_in(&mut w, &world, far_player, None, Some(bounds));
        let a = w.get(cow).expect("mooshroom present");
        let p = a.entity.pos;
        assert!(
            inside_bounds(p, &bounds, 0.25),
            "centre must stay in rect+0.25, pos {p:?} bounds {bounds:?}"
        );
        assert!(
            approx(p[1], SURFACE_Y, 1e-9) && a.entity.on_ground,
            "confined mooshroom stays grounded, pos {p:?}"
        );
        max_excursion = max_excursion
            .max((bounds.min_x - p[0]).max(p[0] - bounds.max_x))
            .max((bounds.min_z - p[2]).max(p[2] - bounds.max_z));
        max_dist_from_spawn = max_dist_from_spawn.max(dist_xz(p, SPAWN));
    }
    let a = w.get(cow).unwrap();
    // Measured on this seed/fixture: the centre never left the
    // unexpanded rect at all (max excursion 0.0, i.e. the running
    // max of the outside distance stayed at its 0.0 floor) and the
    // furthest excursion from spawn was 4.115 blocks.
    assert!(
        max_excursion <= 0.25,
        "centre excursion beyond the rect {max_excursion} must stay within +0.25"
    );
    assert!(
        max_dist_from_spawn > 2.0,
        "confined mooshroom must actually wander (max dist {max_dist_from_spawn})"
    );
    assert!(
        a.walk_phase > 0.0,
        "confined mooshroom must accumulate walk phase {}",
        a.walk_phase
    );
}

#[test]
fn walk_bounds_none_control_exits_rect_within_600_same_seed() {
    let world = FlatWorld;
    let bounds = confined_bounds();
    let far_player = [0.5, SURFACE_Y, 30.5];
    let mut w = AnimalWorld::new(42);
    let cow = spawn_animal(&mut w, AnimalKind::Mooshroom, SPAWN, false);
    let mut exit_tick = None;
    for t in 1..=600usize {
        tick_in(&mut w, &world, far_player, None, None);
        let p = pos_of(&w, cow);
        if !inside_bounds(p, &bounds, 0.0) {
            exit_tick = Some(t);
            break;
        }
    }
    let t = exit_tick.expect("unbounded control must exit the rect within 600 ticks");
    // Measured on this seed/fixture: exits at tick 19 (spec bound: <=600).
    assert_eq!(t, 19, "measured exit tick for this seed/fixture");
    assert!(t <= 600, "exit tick {t} must be <= 600");
}

// ---------------------------------------------------------------------------
// Ridge stall (KD#28): wolf vs stationary sheep behind a 3-block
// ridge; flat control kill.
// ---------------------------------------------------------------------------

/// Wild-wolf production row index of `PreyAttack`
/// (`Swim, PreyAttack, WanderLand, IdleLook, WatchClosest`).
const WOLF_PREY_ATTACK_GOAL: Option<usize> = Some(1);

#[test]
fn ridge_wolf_no_damage_200_then_cooldown_suppresses() {
    let world = RidgeWorld;
    let mut w = AnimalWorld::new(42);
    let wolf = spawn_animal(&mut w, AnimalKind::Wolf, [3.7, SURFACE_Y, 0.5], false);
    // Prey held stationary on purpose (empty scheduler, the Wave-5
    // foal-fixture pattern): the stall tracker counts any >0.05
    // distance decrease as progress, and a wandering sheep would
    // reset it by walking toward the ridge. The wolf — the unit
    // under test — runs the production row. The prey sits ~14
    // blocks east of the wolf's ridge-face position (inside its
    // 16-block aggro range): see module docs for the jump-assist
    // hop / epsilon geometry.
    let sheep = w.spawn(AnimalKind::Sheep.params(), [17.7, SURFACE_Y, 0.5], false);
    w.get_mut(sheep).unwrap().entity.persistence_required = true;
    let player = [3.5, SURFACE_Y, 20.5];
    let mut attacks = 0usize;
    let mut first_suppressed: Option<usize> = None;
    let mut resume: Option<usize> = None;
    let mut max_dist_while_suppressed = 0.0f64;
    let mut health_at_200 = None;
    for t in 1..=360usize {
        let ev = w.tick(&world, player, None);
        attacks += ev
            .iter()
            .filter(|e| {
                matches!(
                    e,
                    AnimalEvent::Attack {
                        id,
                        target_id: Some(tid),
                        ..
                    } if *id == wolf && *tid == sheep
                )
            })
            .count();
        let (running, wolf_pos, sheep_pos, sheep_health) = {
            let wv = w.get(wolf).expect("wolf present");
            let sv = w.get(sheep).expect("sheep present");
            (
                wv.scheduler.running_goal,
                wv.entity.pos,
                sv.entity.pos,
                sv.entity.health,
            )
        };
        // The ridge face at x=4 and the wolf half-width 0.3 cap the
        // centre at x=3.7 (the wolf hop-cycles against the face via
        // the jump assist but never crosses it).
        assert!(
            wolf_pos[0] <= 3.7 + 1e-9,
            "tick {t}: wolf must never cross the ridge face, pos {wolf_pos:?}"
        );
        assert_eq!(
            sheep_pos,
            [17.7, SURFACE_Y, 0.5],
            "tick {t}: stationary prey must not move, pos {sheep_pos:?}"
        );
        if t == 200 {
            health_at_200 = Some(sheep_health);
            assert_eq!(
                running, WOLF_PREY_ATTACK_GOAL,
                "tick 200: wolf must still be chasing (stall budget not yet spent)"
            );
        }
        if first_suppressed.is_none() && running != WOLF_PREY_ATTACK_GOAL {
            first_suppressed = Some(t);
        }
        if first_suppressed.is_some() && resume.is_none() {
            max_dist_while_suppressed = max_dist_while_suppressed.max(dist(wolf_pos, sheep_pos));
            if running == WOLF_PREY_ATTACK_GOAL {
                resume = Some(t);
            }
        }
    }
    let fs = first_suppressed.expect("cooldown suppression must occur");
    let rs = resume.expect("chase must resume after the cooldown");
    // Measured on this seed/fixture: the stall triggers on bridge
    // tick 202 (the goal runs that tick, zeroes velocity and does
    // not delegate), suppression is observable as running_goal != 1
    // on ticks 203..=301 (99 ticks; 100 non-chasing ticks including
    // the trigger tick), and the chase resumes at tick 302 =
    // trigger + 100, matching `cooldown_until = tick + 100`.
    assert_eq!(
        (fs, rs),
        (203, 302),
        "measured suppression window for this seed/fixture (trigger tick 202)"
    );
    assert_eq!(
        health_at_200,
        Some(8.0),
        "sheep health must be full (8.0) at tick 200"
    );
    assert_eq!(attacks, 0, "wolf must deal no damage behind the ridge");
    assert!(
        fs > 200 && fs <= 210,
        "suppression must begin just after tick 200, first suppressed tick {fs}"
    );
    assert_eq!(
        rs - fs,
        99,
        "suppressed scheduler ticks 203..=301 (plus the zeroing trigger tick = 100)"
    );
    assert!(
        max_dist_while_suppressed <= 16.0,
        "prey must stay in aggro range during suppression (max dist \
         {max_dist_while_suppressed}), so suppression is the cooldown, not target loss"
    );
    let sv = w.get(sheep).unwrap();
    assert_eq!(sv.entity.health, 8.0, "sheep unscathed at end of run");
}

#[test]
fn flat_control_wolf_kills_sheep_within_50_ticks() {
    let world = FlatWorld;
    let mut w = AnimalWorld::new(42);
    let wolf = spawn_animal(&mut w, AnimalKind::Wolf, SPAWN, false);
    let sheep = spawn_animal(&mut w, AnimalKind::Sheep, [1.5, SURFACE_Y, 0.5], false);
    let player = [0.5, SURFACE_Y, 20.5];
    let mut attacks = 0usize;
    let mut died_tick = None;
    for t in 1..=50usize {
        let ev = w.tick(&world, player, None);
        for e in &ev {
            if matches!(
                e,
                AnimalEvent::Attack {
                    id,
                    target_id: Some(tid),
                    amount: 4.0
                } if *id == wolf && *tid == sheep
            ) {
                attacks += 1;
            }
            if matches!(e, AnimalEvent::Died { id, kind: AnimalKind::Sheep } if *id == sheep) {
                died_tick = Some(t);
            }
        }
        if died_tick.is_some() {
            break;
        }
    }
    let t = died_tick.expect("sheep must die within 50 ticks on flat ground");
    // Measured on this seed/fixture: kill tick 21 (spec bound: <=50)
    // from exactly 2 attacks (the 20-tick inner cooldown cadence).
    assert_eq!(t, 21, "measured flat-control kill tick");
    assert!(t <= 50, "kill tick {t} must be <= 50");
    assert_eq!(attacks, 2, "two 4.0 hits kill an 8 hp sheep");
    assert!(w.get(sheep).is_none(), "dead sheep removed by the bridge");
}

// ---------------------------------------------------------------------------
// Determinism twins (wave-06 §7.3): mixed species, seeds 42/777, 600 ticks
// ---------------------------------------------------------------------------

#[test]
fn determinism_twins_mixed_species_seeds_42_777_600_ticks() {
    let world = FlatWorld;
    let run = |seed: i64| -> Vec<([f64; 3], f32, f64)> {
        let mut w = AnimalWorld::new(seed);
        let ids = [
            spawn_animal(&mut w, AnimalKind::Mooshroom, SPAWN, false),
            spawn_animal(&mut w, AnimalKind::Pig, [6.5, SURFACE_Y, 0.5], false),
            spawn_animal(&mut w, AnimalKind::Sheep, [-6.5, SURFACE_Y, 0.5], false),
            spawn_animal(&mut w, AnimalKind::Chicken, [0.5, SURFACE_Y, -6.5], false),
            spawn_animal(&mut w, AnimalKind::Rabbit, [6.5, SURFACE_Y, -6.5], false),
            spawn_animal(&mut w, AnimalKind::Horse, [-6.5, SURFACE_Y, -6.5], false),
        ];
        for _ in 0..600 {
            w.tick(&world, [0.5, SURFACE_Y, 20.5], None);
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
            "seed {seed}: mixed-species twins must reproduce bit-identically over 600 ticks"
        );
        // Measured final walk phases are all >70 (seed 42 minimum
        // 79.30 for the rabbit; seed 777 minimum 71.40), so the
        // moved-check below is a strong bound, not a bare >0.
        assert!(
            a.iter().all(|(_, _, phase)| *phase > 70.0),
            "seed {seed}: every animal must actually have travelled: {a:?}"
        );
    }
}
