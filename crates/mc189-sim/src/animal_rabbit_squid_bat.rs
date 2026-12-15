//! Wave-5 I5 — rabbit + squid + bat species data and scheduler
//! convenience (spec `docs/waves/wave-05-spec.md` §8.1–§8.3, foods §3.5).
//!
//! # Canonical-home note (spec F8/§3.1)
//!
//! The canonical `SpeciesParams` consts (`RABBIT_PARAMS`/
//! `SQUID_PARAMS`/`BAT_PARAMS`) live **only** in `crate::animals`
//! (I3) and are re-exported here per spec §8.1. The plain consts
//! below (spawn type, MOB_TABLE size, health, foods, speeds) mirror
//! the canonical fields and are pinned value-equal to them by test
//! (W4 anti-drift pattern), plus against the frozen
//! `crate::entities::mob_size` table.
//!
//! Schedulers delegate to I4's `species_scheduler` factory (§7.2
//! rows); goal-tuning consts (§7.1) are re-exported from
//! `crate::animal_goals` so the goal implementations and this file
//! share one set of numbers (no drift possible).

use crate::animal_goals::species_scheduler;
use crate::entities::AiScheduler;

/// Canonical species params (single home: `crate::animals`, spec F8).
pub use crate::animals::{BAT_PARAMS, RABBIT_PARAMS, SQUID_PARAMS};

// ---------------------------------------------------------------------------
// Common species data (spec §1.1 MOB_TABLE sizes, §3.5 health — RECALL)
// ---------------------------------------------------------------------------

/// Rabbit spawn type id (MOB_TABLE 101).
pub const RABBIT_SPAWN_TYPE: u16 = 101;
/// Squid spawn type id (MOB_TABLE 94).
pub const SQUID_SPAWN_TYPE: u16 = 94;
/// Bat spawn type id (MOB_TABLE 65).
pub const BAT_SPAWN_TYPE: u16 = 65;

/// Rabbit AABB width (MOB_TABLE, frozen).
pub const RABBIT_WIDTH: f32 = 0.6;
/// Rabbit AABB height (MOB_TABLE, frozen).
pub const RABBIT_HEIGHT: f32 = 0.7;
/// Squid AABB width (MOB_TABLE, frozen).
pub const SQUID_WIDTH: f32 = 0.95;
/// Squid AABB height (MOB_TABLE, frozen).
pub const SQUID_HEIGHT: f32 = 0.95;
/// Bat AABB width (MOB_TABLE, frozen).
pub const BAT_WIDTH: f32 = 0.5;
/// Bat AABB height (MOB_TABLE, frozen).
pub const BAT_HEIGHT: f32 = 0.9;

/// Rabbit health (spec §3.5 RECALL candidate).
pub const RABBIT_HEALTH: f32 = 3.0;
/// Squid health (spec §3.5 RECALL candidate).
pub const SQUID_HEALTH: f32 = 10.0;
/// Bat health (spec §3.5 RECALL candidate).
pub const BAT_HEALTH: f32 = 6.0;

/// Rabbit walk/hop speed (canonical `RABBIT_PARAMS.walk_speed` mirror,
/// pinned by test; F7 range 0.20–0.24 blocks/tick).
pub const RABBIT_WALK_SPEED: f32 = 0.20;
/// Rabbit panic speed candidate (spec §8.1).
pub const RABBIT_PANIC_SPEED: f32 = 0.45;

// ---------------------------------------------------------------------------
// Rabbit (§8.1): variants, foods, hop tuning
// ---------------------------------------------------------------------------

/// Rabbit skin variant: brown (id 0; also the out-of-range fallback).
pub const RABBIT_BROWN: u8 = 0;
/// Rabbit skin variant: white (id 1).
pub const RABBIT_WHITE: u8 = 1;
/// Rabbit skin variant: black (id 2).
pub const RABBIT_BLACK: u8 = 2;
/// Rabbit skin variant: white-with-splotches (id 3).
pub const RABBIT_WHITE_SPLOTCHED: u8 = 3;
/// Rabbit skin variant: salt-and-pepper (id 4).
pub const RABBIT_SALT: u8 = 4;
/// Rabbit skin variant: gold (id 5).
pub const RABBIT_GOLD: u8 = 5;
/// Rabbit skin variant: toast (id 6).
pub const RABBIT_TOAST: u8 = 6;
/// Rabbit skin variant: caerbannog (id 7; killer bunny when named).
pub const RABBIT_CAERBANNOG: u8 = 7;

/// Skin file stems by variant id (index = variant). Mirrors the render
/// crate's texture table (`mc189_render::model_rabbit_squid_bat::
/// RABBIT_TEXTURES`, same order — each crate pins it independently, no
/// sim→render dependency edge).
pub const RABBIT_VARIANT_NAMES: [&str; 8] = [
    "brown",
    "white",
    "black",
    "white_splotched",
    "salt",
    "gold",
    "toast",
    "caerbannog",
];

/// Clamp a raw variant to the valid skin range: out-of-range values
/// fall back to brown (0) — never silently to the killer skin.
pub fn clamp_rabbit_variant(variant: u8) -> u8 {
    if variant <= RABBIT_CAERBANNOG {
        variant
    } else {
        RABBIT_BROWN
    }
}

/// Skin file stem for a variant (fallback `"brown"` out of range; same
/// rule as the render crate's `rabbit_texture_name`).
pub fn rabbit_variant_name(variant: u8) -> &'static str {
    RABBIT_VARIANT_NAMES[usize::from(clamp_rabbit_variant(variant))]
}

/// Killer-bunny predicate (spec §6.1.2): variant 7 (caerbannog) **and**
/// named. Pure form — the bridge passes `entity.named` (I3, Wave 5).
pub fn is_killer_bunny(variant: u8, named: bool) -> bool {
    variant == RABBIT_CAERBANNOG && named
}

/// Rabbit tempt foods (spec §3.5): golden carrot 396, carrot 391,
/// dandelion 37.
pub const RABBIT_TEMPT_FOODS: &[u16] = &[391, 396, 37];
/// Rabbit breed (love) foods (spec §3.5): carrot 391, golden carrot 396.
pub const RABBIT_BREED_FOODS: &[u16] = &[391, 396];

// Hop tuning re-exported from the I4 `HopMove` goal (§7.1): launch
// velocity on ground contact, crouch-rest bouts, airborne drift.
/// Airborne horizontal drift factor during a hop (§7.1).
pub use crate::animal_goals::HOP_AIR_DRIFT_FACTOR;
/// Maximum hop-bout ticks (I4 `HopMove`).
pub use crate::animal_goals::HOP_BOUT_MAX_TICKS;
/// Minimum hop-bout ticks (I4 `HopMove`).
pub use crate::animal_goals::HOP_BOUT_MIN_TICKS;
/// Maximum crouch-rest ticks between hop bouts (§7.1).
pub use crate::animal_goals::HOP_CROUCH_MAX_TICKS as HOP_REST_MAX_TICKS;
/// Minimum crouch-rest ticks between hop bouts (§7.1).
pub use crate::animal_goals::HOP_CROUCH_MIN_TICKS as HOP_REST_MIN_TICKS;
pub use crate::animal_goals::HOP_VEL_Y as HOP_LAUNCH_VEL_Y;

/// Rabbit AI scheduler (spec §7.2 row): Swim, Panic, MateNear,
/// Tempt×3 (391/396/37), FollowParent, HopMove, IdleLook,
/// WatchClosest, Graze — via the shared I4 factory. Install via
/// `state.scheduler = rabbit_scheduler()` (spawn starts empty).
pub fn rabbit_scheduler() -> AiScheduler {
    species_scheduler(&RABBIT_PARAMS)
}

// ---------------------------------------------------------------------------
// Squid (§8.2): swim tuning
// ---------------------------------------------------------------------------

// Rise/sink tuning re-exported from the I4 `SquidSwim` goal (§7.1).
/// Maximum rise-bout ticks.
pub use crate::animal_goals::SQUID_RISE_MAX_TICKS;
/// Minimum rise-bout ticks.
pub use crate::animal_goals::SQUID_RISE_MIN_TICKS;
/// Rise-phase horizontal heading speed.
pub use crate::animal_goals::SQUID_RISE_SPEED;
/// Rise-phase vertical velocity (blocks/tick).
pub use crate::animal_goals::SQUID_RISE_VEL_Y;
/// Maximum sink-bout ticks.
pub use crate::animal_goals::SQUID_SINK_MAX_TICKS;
/// Minimum sink-bout ticks.
pub use crate::animal_goals::SQUID_SINK_MIN_TICKS;
/// Sink-phase horizontal heading speed.
pub use crate::animal_goals::SQUID_SINK_SPEED;
/// Sink-phase vertical velocity (blocks/tick).
pub use crate::animal_goals::SQUID_SINK_VEL_Y;

/// Squid AI scheduler (spec §7.2 row: `SquidSwim`, WatchClosest{6};
/// dry-flop is ordinary gravity settle, spec §8.2) via the shared I4
/// factory. Install via `state.scheduler = squid_scheduler()`.
pub fn squid_scheduler() -> AiScheduler {
    species_scheduler(&SQUID_PARAMS)
}

// ---------------------------------------------------------------------------
// Bat (§8.3): hang/flight tuning
// ---------------------------------------------------------------------------

// Hang/flight tuning re-exported from the I4 `BatFlutter` goal (§7.1;
// the bridge owns the hang snap + `hanging` copy-back, spec §6.1).
/// Maximum fly-bout ticks.
pub use crate::animal_goals::BAT_BOUT_MAX_TICKS;
/// Minimum fly-bout ticks before hang re-entry rolls.
pub use crate::animal_goals::BAT_BOUT_MIN_TICKS;
/// Horizontal flight heading speed (blocks/tick).
pub use crate::animal_goals::BAT_FLY_SPEED;
/// `ceiling_dist` below which the bat may hang (blocks).
pub use crate::animal_goals::BAT_HANG_CEILING_DIST;
/// `ceiling_dist` below which a flying bat may land to hang.
pub use crate::animal_goals::BAT_HANG_CLOSE_CEILING_DIST as BAT_LAND_CEILING_DIST;
/// Minimum flight ticks before landing to hang is allowed.
pub use crate::animal_goals::BAT_MIN_FLIGHT_TICKS;
/// Player distance that provokes flight from hang (blocks).
pub use crate::animal_goals::BAT_PROVOKE_DIST;
/// Vertical bob amplitude `sin(tick·0.3)·amp`.
pub use crate::animal_goals::BAT_VEL_Y_AMPLITUDE as BAT_VERT_AMP;

/// Bat AI scheduler (spec §7.2 row: `BatFlutter`, WatchClosest{6})
/// via the shared I4 factory. Install via
/// `state.scheduler = bat_scheduler()`.
pub fn bat_scheduler() -> AiScheduler {
    species_scheduler(&BAT_PARAMS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn species_sizes_match_mob_table_and_canonical() {
        // Anti-drift pin vs the frozen MOB_TABLE (entities.rs) and
        // value-equal to I3's canonical consts (W4 pattern, module docs).
        for (spawn, w, h) in [
            (RABBIT_SPAWN_TYPE, RABBIT_WIDTH, RABBIT_HEIGHT),
            (SQUID_SPAWN_TYPE, SQUID_WIDTH, SQUID_HEIGHT),
            (BAT_SPAWN_TYPE, BAT_WIDTH, BAT_HEIGHT),
        ] {
            assert_eq!(
                crate::entities::mob_size(spawn),
                Some((w, h)),
                "spawn {spawn} size"
            );
        }
        assert_eq!(
            (RABBIT_SPAWN_TYPE, SQUID_SPAWN_TYPE, BAT_SPAWN_TYPE),
            (101, 94, 65)
        );
        assert_eq!((RABBIT_HEALTH, SQUID_HEALTH, BAT_HEALTH), (3.0, 10.0, 6.0));
        // Canonical equality: this module's mirrors == animals.rs fields.
        assert_eq!(RABBIT_PARAMS.spawn_type, RABBIT_SPAWN_TYPE);
        assert_eq!(
            (RABBIT_PARAMS.width, RABBIT_PARAMS.height),
            (RABBIT_WIDTH, RABBIT_HEIGHT)
        );
        assert_eq!(RABBIT_PARAMS.health, RABBIT_HEALTH);
        assert_eq!(RABBIT_PARAMS.walk_speed, RABBIT_WALK_SPEED);
        assert_eq!(RABBIT_PARAMS.panic_speed, RABBIT_PANIC_SPEED);
        assert_eq!(RABBIT_PARAMS.tempt_foods, RABBIT_TEMPT_FOODS);
        assert_eq!(RABBIT_PARAMS.breed_foods, RABBIT_BREED_FOODS);
        assert_eq!(SQUID_PARAMS.spawn_type, SQUID_SPAWN_TYPE);
        assert_eq!(
            (SQUID_PARAMS.width, SQUID_PARAMS.height),
            (SQUID_WIDTH, SQUID_HEIGHT)
        );
        assert_eq!(SQUID_PARAMS.health, SQUID_HEALTH);
        assert_eq!(BAT_PARAMS.spawn_type, BAT_SPAWN_TYPE);
        assert_eq!(
            (BAT_PARAMS.width, BAT_PARAMS.height),
            (BAT_WIDTH, BAT_HEIGHT)
        );
        assert_eq!(BAT_PARAMS.health, BAT_HEALTH);
        // Kind → canonical routing + sprite dims (bat is 64x64).
        assert_eq!(crate::animals::AnimalKind::Rabbit.params(), &RABBIT_PARAMS);
        assert_eq!(crate::animals::AnimalKind::Squid.params(), &SQUID_PARAMS);
        assert_eq!(crate::animals::AnimalKind::Bat.params(), &BAT_PARAMS);
        assert_eq!((RABBIT_PARAMS.tex_w, RABBIT_PARAMS.tex_h), (64, 32));
        assert_eq!((SQUID_PARAMS.tex_w, SQUID_PARAMS.tex_h), (64, 32));
        assert_eq!((BAT_PARAMS.tex_w, BAT_PARAMS.tex_h), (64, 64));
    }

    #[test]
    fn rabbit_variant_table_and_killer_predicate() {
        assert_eq!(
            RABBIT_VARIANT_NAMES,
            [
                "brown",
                "white",
                "black",
                "white_splotched",
                "salt",
                "gold",
                "toast",
                "caerbannog"
            ]
        );
        assert_eq!(RABBIT_CAERBANNOG, 7);
        for v in 0..8u8 {
            assert_eq!(clamp_rabbit_variant(v), v, "variant {v} in range");
            assert_eq!(rabbit_variant_name(v), RABBIT_VARIANT_NAMES[usize::from(v)]);
        }
        // Out-of-range falls back to brown — never the killer skin.
        assert_eq!(clamp_rabbit_variant(8), RABBIT_BROWN);
        assert_eq!(clamp_rabbit_variant(u8::MAX), RABBIT_BROWN);
        assert_eq!(rabbit_variant_name(255), "brown");
        // Killer bunny iff variant 7 AND named (spec §6.1.2).
        assert!(is_killer_bunny(RABBIT_CAERBANNOG, true));
        assert!(!is_killer_bunny(RABBIT_CAERBANNOG, false));
        assert!(!is_killer_bunny(RABBIT_BROWN, true));
        assert!(!is_killer_bunny(0, true));
    }

    #[test]
    fn rabbit_food_tables_match_spec_3_5() {
        assert_eq!(RABBIT_TEMPT_FOODS, &[391, 396, 37]); // carrot, golden carrot, dandelion
        assert_eq!(RABBIT_BREED_FOODS, &[391, 396]);
        // Breed foods are a subset of tempt foods (spec §3.5).
        for f in RABBIT_BREED_FOODS {
            assert!(RABBIT_TEMPT_FOODS.contains(f), "breed food {f} tempts");
        }
        assert!(
            (0.20..=0.24).contains(&RABBIT_WALK_SPEED),
            "walk in F7 range"
        );
        assert_eq!(RABBIT_WALK_SPEED, 0.20);
        assert_eq!(RABBIT_PANIC_SPEED, 0.45);
    }

    #[test]
    fn scheduler_shapes_pinned() {
        // Rabbit via species_scheduler: Swim, Panic, KillerBunnyAttack
        // (R2 C2), MateNear, Tempt*3, FollowParent, HopMove, IdleLook,
        // WatchClosest, Graze = 12 (counts pin the factory delegation).
        assert_eq!(rabbit_scheduler().goals.len(), 12);
        // Squid: SquidSwim + WatchClosest = 2; Bat: BatFlutter +
        // WatchClosest = 2 (shared I4 factory rows, §7.2).
        assert_eq!(squid_scheduler().goals.len(), 2);
        assert_eq!(bat_scheduler().goals.len(), 2);
    }
}
