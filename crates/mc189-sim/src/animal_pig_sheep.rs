//! Wave-4 I5 — pig + sheep species params, scheduler convenience and the
//! sheep shear stub hook (spec §7).
//!
//! Canonical-home note: I3's [`crate::animals`] already defines
//! `PIG_PARAMS`/`SHEEP_PARAMS` (spec §5 frozen types, returned by
//! `AnimalKind::params()`), and §7 asks I5 to expose pig/sheep params from
//! this file. Both are satisfied without drift: the consts below are
//! defined here per §7 and a test pins them value-equal to the canonical
//! `animals::` consts (same numbers, same tempt-food slices). Spawn with
//! either copy; behaviour is identical (values, not identity, matter to
//! `AnimalWorld::spawn`).
//!
//! Graze: the `Graze` goal (I4, `crate::animal_goals`, sheep only via
//! `species_scheduler`) writes `head_pitch = GRAZE_HEAD_PITCH (0.85)`;
//! the I3 bridge copies it into `AnimalRenderState.head_pitch` and the
//! render-side pose helper (`mc189_render::model_pig_sheep`) pitches the
//! head-group boxes down. [`SHEEP_GRAZE_PITCH`] re-exports that value for
//! sim-side callers.
//!
//! Shear stub (Wave 4, spec §7): [`shear`] flips `sheared` and arms
//! `pending_shear`; `AnimalWorld::tick` (I3) consumes that flag — or the
//! `sheared` edge via `shear_seen` — and emits `AnimalEvent::Shear`
//! exactly once. No wool item, no regrow timer, no inventory interaction
//! in Wave 4 (shears interaction is Wave 5, spec §12). Regrowth is the
//! caller's hook: setting `state.sheared = false` re-arms the edge
//! detector so a later [`shear`] emits again.

use crate::animal_goals::{species_scheduler, GRAZE_HEAD_PITCH};
use crate::animals::{AnimalKind, AnimalState, SpeciesParams};
use crate::entities::AiScheduler;

/// Pig tempt food: carrot (391). Re-exported raw 1.8.9 id (spec §1.4;
/// registry items table is Wave 39+ scope).
pub const ITEM_CARROT: u16 = 391;
/// Pig tempt food: potato (392).
pub const ITEM_POTATO: u16 = 392;
/// Sheep tempt food: wheat (296).
pub const ITEM_WHEAT: u16 = 296;

/// Pig: 0.9x0.9 (MOB_TABLE), health 10 (RECALL-HIGH, spec §7), walk
/// 0.22 / panic 0.35 blocks/tick (F7 candidates), foods carrot+potato
/// (beetroot does not exist in 1.8.9), no fall clamp, baby scale 0.5.
pub const PIG_PARAMS: SpeciesParams = SpeciesParams {
    kind: AnimalKind::Pig,
    spawn_type: 90,
    width: 0.9,
    height: 0.9,
    health: 10.0,
    walk_speed: 0.22,
    panic_speed: 0.35,
    tempt_foods: &[ITEM_CARROT, ITEM_POTATO],
    fall_clamp: 0.0,
    baby_scale: 0.5,
};

/// Sheep: 0.9x1.3 (MOB_TABLE), health 8 (RECALL-HIGH, spec §7), walk
/// 0.20 / panic 0.33 blocks/tick (F7 candidates), food wheat, no fall
/// clamp, baby scale 0.5.
pub const SHEEP_PARAMS: SpeciesParams = SpeciesParams {
    kind: AnimalKind::Sheep,
    spawn_type: 91,
    width: 0.9,
    height: 1.3,
    health: 8.0,
    walk_speed: 0.20,
    panic_speed: 0.33,
    tempt_foods: &[ITEM_WHEAT],
    fall_clamp: 0.0,
    baby_scale: 0.5,
};

/// Sheep graze head pitch (radians, head down) — the I4 Graze goal
/// value, re-exported so sim-side pig/sheep callers share one constant.
pub const SHEEP_GRAZE_PITCH: f32 = GRAZE_HEAD_PITCH;

/// Pig AI scheduler via the shared I4 factory
/// ([`species_scheduler`]): Swim, Panic, one Tempt per food (carrot,
/// potato), FollowParent, WanderLand, IdleLook, WatchClosest. Install
/// into a spawned pig via `state.scheduler = pig_scheduler()` (spawn
/// starts with an empty scheduler).
pub fn pig_scheduler() -> AiScheduler {
    species_scheduler(&PIG_PARAMS)
}

/// Sheep AI scheduler via the shared I4 factory: as pig but with the
/// single wheat Tempt and the sheep-only Graze goal appended last.
pub fn sheep_scheduler() -> AiScheduler {
    species_scheduler(&SHEEP_PARAMS)
}

/// Shear stub hook (spec §7, Wave-4 scope: visual `sheared` flag +
/// `AnimalEvent::Shear` event only, no wool item).
///
/// Sheep only: returns `false` (and changes nothing) for any other
/// species, and `false` if the sheep is already sheared (idempotent —
/// no duplicate event). On success sets `state.sheared = true` and
/// `state.pending_shear = true`; the next `AnimalWorld::tick` consumes
/// the flag and emits `AnimalEvent::Shear { id }` once, after which the
/// renderer drops the wool overlay (`sheep_model(state.sheared)`).
pub fn shear(state: &mut AnimalState) -> bool {
    if state.params.kind != AnimalKind::Sheep {
        return false;
    }
    if state.sheared {
        return false;
    }
    state.sheared = true;
    state.pending_shear = true;
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animals::{AnimalWorld, PIG_PARAMS as CANON_PIG, SHEEP_PARAMS as CANON_SHEEP};
    use crate::player::BlockWorld;
    use mc189_core::{BlockId, BlockState};

    /// Flat fixture matching animals.rs tests: stone below, grass top
    /// block y=63 (surface 64), air above; unbounded x/z.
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
    fn pig_sheep_params_match_canonical_and_mob_table() {
        // Value-equal to I3's canonical consts (no drift between the
        // §5 and §7 homes).
        assert_eq!(PIG_PARAMS, CANON_PIG);
        assert_eq!(SHEEP_PARAMS, CANON_SHEEP);
        assert_eq!(PIG_PARAMS.kind.params(), &CANON_PIG);
        assert_eq!(SHEEP_PARAMS.kind.params(), &CANON_SHEEP);
        // MOB_TABLE sizes + spec §7 numbers.
        for p in [&PIG_PARAMS, &SHEEP_PARAMS] {
            assert_eq!(
                crate::entities::mob_size(p.spawn_type),
                Some((p.width, p.height)),
                "{:?} size",
                p.kind
            );
            assert_eq!(p.baby_scale, 0.5);
            assert_eq!(p.fall_clamp, 0.0);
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
        assert_eq!(PIG_PARAMS.health, 10.0);
        assert_eq!(SHEEP_PARAMS.health, 8.0);
        assert_eq!(PIG_PARAMS.spawn_type, 90);
        assert_eq!(SHEEP_PARAMS.spawn_type, 91);
        assert_eq!(PIG_PARAMS.tempt_foods, &[391, 392]);
        assert_eq!(SHEEP_PARAMS.tempt_foods, &[296]);
        // Graze pitch constant shared with the I4 goal.
        assert_eq!(SHEEP_GRAZE_PITCH, 0.85);
        assert_eq!(SHEEP_GRAZE_PITCH, GRAZE_HEAD_PITCH);
    }

    #[test]
    fn schedulers_reuse_species_factory_counts() {
        // Factory order Swim/Panic/Tempt*n/FollowParent/WanderLand/
        // IdleLook/WatchClosest (+Graze for sheep): pig = 8 (2 foods),
        // sheep = 8 (1 food + Graze). Counts pin the reuse of
        // species_scheduler; goal-level behaviour is I4's test suite.
        assert_eq!(pig_scheduler().goals.len(), 8);
        assert_eq!(sheep_scheduler().goals.len(), 8);
        // Building from the canonical params gives the same shape.
        assert_eq!(
            species_scheduler(&CANON_PIG).goals.len(),
            pig_scheduler().goals.len()
        );
        assert_eq!(
            species_scheduler(&CANON_SHEEP).goals.len(),
            sheep_scheduler().goals.len()
        );
    }

    #[test]
    fn shear_sheep_emits_event_once_via_tick() {
        let world = FlatWorld;
        let mut w = AnimalWorld::new(14);
        let sheep = w.spawn(&SHEEP_PARAMS, [0.5, 64.0, 0.5], false);
        let pig = w.spawn(&PIG_PARAMS, [2.5, 64.0, 0.5], false);

        // Pig: shear is a no-op (sheep only).
        assert!(!shear(w.get_mut(pig).unwrap()));
        assert!(!w.get(pig).unwrap().sheared);
        assert!(!w.get(pig).unwrap().pending_shear);

        // Sheep: first shear hooks, second is idempotent-false.
        let st = w.get_mut(sheep).unwrap();
        assert!(shear(st));
        assert!(st.sheared);
        assert!(st.pending_shear);
        assert!(!shear(w.get_mut(sheep).unwrap()), "already sheared");

        // Render snapshot carries the flag the renderer consumes.
        let rs = w.render_states(PLAYER_NEAR, 10.0);
        let sheep_rs = rs.iter().find(|r| r.kind == AnimalKind::Sheep).unwrap();
        assert!(sheep_rs.sheared);

        // Next tick: exactly one Shear event for the sheep, none for pig.
        let ev = w.tick(&world, PLAYER_NEAR, None);
        assert_eq!(
            ev.iter()
                .filter(|e| matches!(e, crate::animals::AnimalEvent::Shear { .. }))
                .count(),
            1,
            "one shear event: {ev:?}"
        );
        assert!(ev.contains(&crate::animals::AnimalEvent::Shear { id: sheep }));
        assert!(!w.get(sheep).unwrap().pending_shear, "flag consumed");
        assert!(w.get(sheep).unwrap().sheared, "still sheared (wool off)");

        // No repeat while sheared; regrow re-arms and a second shear
        // emits again.
        let ev = w.tick(&world, PLAYER_NEAR, None);
        assert!(
            !ev.iter()
                .any(|e| matches!(e, crate::animals::AnimalEvent::Shear { .. })),
            "no repeat shear: {ev:?}"
        );
        w.get_mut(sheep).unwrap().sheared = false; // regrowth hook (Wave>=5 timer replaces this)
        w.tick(&world, PLAYER_NEAR, None);
        assert!(shear(w.get_mut(sheep).unwrap()), "re-shear after regrow");
        let ev = w.tick(&world, PLAYER_NEAR, None);
        assert!(ev.contains(&crate::animals::AnimalEvent::Shear { id: sheep }));
    }
}
