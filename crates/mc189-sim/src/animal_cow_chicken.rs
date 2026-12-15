//! Wave-4 I6 — cow + chicken species params, scheduler convenience
//! and the chicken egg-timer test hook (spec §8).
//!
//! Canonical-home note: I3's [`crate::animals`] already defines
//! `COW_PARAMS`/`CHICKEN_PARAMS` (spec §5 frozen types, returned by
//! `AnimalKind::params()`), and §8 asks I6 to expose cow/chicken
//! params from this file. Both are satisfied without drift: the
//! consts below are defined here per §8 and a test pins them
//! value-equal to the canonical `animals::` consts (same numbers,
//! same tempt-food slices; same pattern as I5's
//! `animal_pig_sheep.rs`). Spawn with either copy; behaviour is
//! identical (values, not identity, matter to `AnimalWorld::spawn`).
//!
//! Egg timer (spec §8 ownership): the countdown, `LayEgg` emission
//! and reset live in I3's `AnimalWorld::tick` (`animals.rs` —
//! chicken-only, init `6000 + rng.next_int_bound(6000)` at spawn,
//! reset to the same range after a lay; no item entity until
//! Wave 5). This file owns the §8 test hook
//! [`debug_set_egg_timer`] (the copy in `animals.rs` is the same
//! one-liner, kept there so I3's own tests do not reach into this
//! module). Wiring is pinned by the `LayEgg`-with-position
//! integration test below.
//!
//! Chicken falling: §8's `fall_clamp = 0.12` here is the params
//! value I3's bridge clamps `vel_y >= -0.12` with while airborne;
//! the render-side flap consumes the resulting falling state
//! (`AnimalRenderState::falling = !on_ground && vel_y < 0`,
//! `mc189_render::model_cow_chicken::chicken_pose`).

use crate::animal_goals::species_scheduler;
use crate::animals::AnimalState;
use crate::entities::AiScheduler;

/// Cow tempt food: wheat (296). Raw 1.8.9 id (spec §1.4; registry
/// items table is Wave 39+ scope).
pub const ITEM_WHEAT: u16 = 296;
/// Chicken tempt food: wheat seeds (295).
pub const ITEM_WHEAT_SEEDS: u16 = 295;
/// Chicken tempt food: pumpkin seeds (361).
pub const ITEM_PUMPKIN_SEEDS: u16 = 361;
/// Chicken tempt food: melon seeds (362).
pub const ITEM_MELON_SEEDS: u16 = 362;

/// Cow/chicken/mooshroom params: single-home re-exports of the
/// canonical consts in `crate::animals` (Wave-5 §3.1 / Wave-6
/// §3.1 fields live there; integrator dedupe). `MOOSHROOM_PARAMS`
/// re-export is Wave-6 §8.1 (I5; F8 canonical home is
/// `animals.rs` only).
pub use crate::animals::{CHICKEN_PARAMS, COW_PARAMS, MOOSHROOM_PARAMS};

/// Cow AI scheduler via the shared I4 factory
/// ([`species_scheduler`]): Swim, Panic, Tempt (wheat),
/// FollowParent, WanderLand, IdleLook, WatchClosest. Install into
/// a spawned cow via `state.scheduler = cow_scheduler()` (spawn
/// starts with an empty scheduler).
pub fn cow_scheduler() -> AiScheduler {
    species_scheduler(&COW_PARAMS)
}

/// Chicken AI scheduler via the shared I4 factory: Swim, Panic,
/// one Tempt per seed food (295/361/362), FollowParent,
/// WanderLand, IdleLook, WatchClosest.
pub fn chicken_scheduler() -> AiScheduler {
    species_scheduler(&CHICKEN_PARAMS)
}

/// Egg-timer test hook (spec §8 canonical home): set a chicken's
/// egg countdown directly. `AnimalWorld::tick` counts it down and,
/// at 0, emits `AnimalEvent::LayEgg { id, pos }` and resets it to
/// `6000 + rng.next_int_bound(6000)`. Setting 0 fires on the next
/// tick. Meaningless for non-chickens (their timer never counts
/// down or fires — pinned by test).
pub fn debug_set_egg_timer(state: &mut AnimalState, t: u32) {
    state.egg_timer = t;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animals::{
        AnimalEvent, AnimalKind, AnimalWorld, CHICKEN_PARAMS as CANON_CHICKEN,
        COW_PARAMS as CANON_COW, MOOSHROOM_PARAMS as CANON_MOOSHROOM,
    };
    use crate::player::BlockWorld;
    use mc189_core::{BlockId, BlockState};

    /// Flat fixture matching animals.rs tests: stone below, grass
    /// top block y=63 (surface 64), air above; unbounded x/z.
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

    const PLAYER_NEAR: [f64; 3] = [0.5, 64.0, 0.5];

    #[test]
    fn cow_chicken_params_match_canonical_and_mob_table() {
        // Value-equal to I3's canonical consts (no drift between the
        // §5 and §8 homes).
        assert_eq!(COW_PARAMS, CANON_COW);
        assert_eq!(CHICKEN_PARAMS, CANON_CHICKEN);
        assert_eq!(COW_PARAMS.kind.params(), &CANON_COW);
        assert_eq!(CHICKEN_PARAMS.kind.params(), &CANON_CHICKEN);
        // MOB_TABLE sizes + spec §8 numbers.
        for p in [&COW_PARAMS, &CHICKEN_PARAMS] {
            assert_eq!(
                crate::entities::mob_size(p.spawn_type),
                Some((p.width, p.height)),
                "{:?} size",
                p.kind
            );
            assert_eq!(p.baby_scale, 0.5);
            assert!(
                (0.20..=0.24).contains(&p.walk_speed),
                "walk speed in F7 range: {}",
                p.walk_speed
            );
            assert!(
                (0.33..=0.38).contains(&p.panic_speed),
                "panic speed in F7 range: {}",
                p.panic_speed
            );
        }
        assert_eq!(COW_PARAMS.health, 10.0);
        assert_eq!(CHICKEN_PARAMS.health, 4.0);
        assert_eq!(COW_PARAMS.spawn_type, 92);
        assert_eq!(CHICKEN_PARAMS.spawn_type, 93);
        assert_eq!(COW_PARAMS.tempt_foods, &[296]);
        assert_eq!(CHICKEN_PARAMS.tempt_foods, &[295, 361, 362]);
        assert_eq!(COW_PARAMS.fall_clamp, 0.0);
        assert_eq!(
            CHICKEN_PARAMS.fall_clamp, 0.12,
            "spec §8 chicken fall clamp"
        );
        // Wave-6 §8.1 (I5): the mooshroom re-export is value-equal
        // to I3's canonical const in `animals.rs` (F8 single home).
        assert_eq!(MOOSHROOM_PARAMS, CANON_MOOSHROOM);
        assert_eq!(MOOSHROOM_PARAMS.kind, AnimalKind::Mooshroom);
        assert_eq!(MOOSHROOM_PARAMS.spawn_type, 96);
        assert_eq!(MOOSHROOM_PARAMS.health, 10.0);
        assert_eq!(MOOSHROOM_PARAMS.tempt_foods, &[296]);
        assert_eq!(MOOSHROOM_PARAMS.breed_foods, &[296]);
        assert_eq!(
            crate::entities::mob_size(MOOSHROOM_PARAMS.spawn_type),
            Some((MOOSHROOM_PARAMS.width, MOOSHROOM_PARAMS.height)),
            "mooshroom MOB_TABLE 0.9x1.3"
        );
        assert_eq!(MOOSHROOM_PARAMS.tex_w, 64);
        assert_eq!(MOOSHROOM_PARAMS.tex_h, 32);
    }

    #[test]
    fn schedulers_reuse_species_factory_counts() {
        // Factory order Swim/Panic/Tempt*n/FollowParent/WanderLand/
        // IdleLook/WatchClosest: cow = 8 (1 food), chicken = 10
        // (3 seed foods) since Wave-5 MateNear insertion. No Graze.
        assert_eq!(cow_scheduler().goals.len(), 8);
        assert_eq!(chicken_scheduler().goals.len(), 10);
        // Building from the canonical params gives the same shape.
        assert_eq!(
            species_scheduler(&CANON_COW).goals.len(),
            cow_scheduler().goals.len()
        );
        assert_eq!(
            species_scheduler(&CANON_CHICKEN).goals.len(),
            chicken_scheduler().goals.len()
        );
    }

    #[test]
    fn egg_timer_hook_fires_layegg_with_pos() {
        let world = FlatWorld;
        let mut w = AnimalWorld::new(9);
        let id = w.spawn(&CHICKEN_PARAMS, [0.5, 64.0, 0.5], false);
        // Spawn draws the initial timer (I3): 6000 + bound(6000).
        let initial = w.get(id).unwrap().egg_timer;
        assert!(
            (6000..12000).contains(&initial),
            "initial egg timer {initial}"
        );
        // The I3 copy of the hook sets the same field (§8 home here).
        crate::animals::debug_set_egg_timer(w.get_mut(id).unwrap(), 5);
        assert_eq!(w.get(id).unwrap().egg_timer, 5);

        // I6 hook: 2 ticks to fire (countdown reached 0 on tick 2).
        debug_set_egg_timer(w.get_mut(id).unwrap(), 2);
        assert_eq!(w.get(id).unwrap().egg_timer, 2);
        let ev1 = w.tick(&world, PLAYER_NEAR, None);
        assert!(
            !ev1.iter().any(|e| matches!(e, AnimalEvent::LayEgg { .. })),
            "no egg after 1 tick: {ev1:?}"
        );
        let ev2 = w.tick(&world, PLAYER_NEAR, None);
        let pos = w.get(id).unwrap().entity.pos;
        assert_eq!(pos, [0.5, 64.0, 0.5], "chicken settled on the floor");
        assert!(
            ev2.contains(&AnimalEvent::LayEgg { id, pos }),
            "LayEgg with pos: {ev2:?} pos {pos:?}"
        );
        let reset = w.get(id).unwrap().egg_timer;
        assert!((6000..12000).contains(&reset), "reset egg timer {reset}");

        // Timer 0 fires on the very next tick (documented edge).
        debug_set_egg_timer(w.get_mut(id).unwrap(), 0);
        let ev3 = w.tick(&world, PLAYER_NEAR, None);
        assert!(
            ev3.contains(&AnimalEvent::LayEgg { id, pos }),
            "timer 0 fires next tick: {ev3:?}"
        );
    }

    #[test]
    fn cow_never_lays_egg() {
        let world = FlatWorld;
        let mut w = AnimalWorld::new(9);
        let id = w.spawn(&COW_PARAMS, [0.5, 64.0, 0.5], false);
        assert_eq!(w.get(id).unwrap().egg_timer, 0, "non-chicken spawn timer");
        debug_set_egg_timer(w.get_mut(id).unwrap(), 1);
        for _ in 0..3 {
            let ev = w.tick(&world, PLAYER_NEAR, None);
            assert!(
                !ev.iter().any(|e| matches!(e, AnimalEvent::LayEgg { .. })),
                "cow must never lay: {ev:?}"
            );
        }
        assert_eq!(
            w.get(id).unwrap().egg_timer,
            1,
            "cow timer never counts down"
        );
    }

    #[test]
    fn chicken_fall_clamp_and_falling_render_state() {
        let world = FlatWorld;
        let mut w = AnimalWorld::new(5);
        let id = w.spawn(&CHICKEN_PARAMS, [0.5, 90.0, 0.5], false);
        for _ in 0..10 {
            w.tick(&world, PLAYER_NEAR, None);
        }
        let c = w.get(id).unwrap();
        assert!(!c.entity.on_ground, "still airborne");
        assert!(
            (c.entity.vel[1] + 0.12).abs() < 1e-6,
            "vy {} must clamp at -fall_clamp (-0.12)",
            c.entity.vel[1]
        );
        // The render snapshot the flap pose consumes reports falling.
        let rs = w.render_states(PLAYER_NEAR, 100.0);
        let chick = rs.iter().find(|r| r.kind == AnimalKind::Chicken).unwrap();
        assert!(chick.falling, "render state must report falling");
        // ... and it lands eventually, then no longer reports it.
        for _ in 0..300 {
            w.tick(&world, PLAYER_NEAR, None);
        }
        let c = w.get(id).unwrap();
        assert_eq!(c.entity.pos[1], 64.0);
        assert!(c.entity.on_ground);
        let rs = w.render_states(PLAYER_NEAR, 100.0);
        assert!(!rs[0].falling, "landed: not falling");
    }
}
