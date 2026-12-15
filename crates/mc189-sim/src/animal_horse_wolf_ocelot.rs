//! Wave-5 I6 — horse family + wolf + ocelot/cat sim-side tables:
//! scheduler wrappers, tame-roll mirrors, horse-stat rolls and lookup
//! helpers (spec `docs/waves/wave-05-spec.md` §9, §3.5, §6.3, §9.3).
//!
//! Canonical-home note (F8): I3's [`crate::animals`] owns the frozen
//! `SpeciesParams` consts (`HORSE_PARAMS` … `OCELOT_PARAMS`, returned
//! by `AnimalKind::params()`); this file re-exports them (single
//! home, no W4-style duplicates for the new species) and adds the
//! §9.2 wrappers/helpers. Tests pin the re-exported numbers against
//! `MOB_TABLE` sizes and the §3.5 tables.
//!
//! Bridge ownership (unchanged): the actual rolls happen inside
//! `AnimalWorld::interact` (§6.3) on the world's single `JavaRandom`
//! stream (F5) — [`roll_horse_tame`]/[`roll_tame`] here are the
//! documented mirrors of those formulas for callers/tests that hold
//! their own stream (draw shapes: one `next_float()` per roll; cat
//! morph: one `next_int_bound(3)` on tame success, §9.2).
//!
//! Horse stats: vanilla 1.8.9 horses roll per-instance movement
//! attributes at spawn. Spec §3.2 froze no stat fields on
//! `AnimalState`, so [`HorseStats`] is a standalone roll helper here
//! (draw order speed → jump → health, one `next_float()` each);
//! wiring it into spawn needs an I3 `AnimalState` addition — noted
//! deviation, ranges are RECALL candidates (see [`HorseStats::roll`]).

use crate::animal_goals::{species_scheduler, tamed_scheduler};
use crate::animals::AnimalKind;
use crate::entities::AiScheduler;
use mc189_java_math::JavaRandom;

/// Canonical donkey params.
pub use crate::animals::DONKEY_PARAMS;
/// Canonical horse params (single home: `animals.rs`, F8).
pub use crate::animals::HORSE_PARAMS;
/// Canonical mule params.
pub use crate::animals::MULE_PARAMS;
/// Canonical ocelot params.
pub use crate::animals::OCELOT_PARAMS;
/// Canonical skeleton-horse params.
pub use crate::animals::SKELETON_HORSE_PARAMS;
/// Canonical wolf params.
pub use crate::animals::WOLF_PARAMS;
/// Canonical zombie-horse params.
pub use crate::animals::ZOMBIE_HORSE_PARAMS;

// ---------------------------------------------------------------------------
// Item ids (raw 1.8.9 registry ids, spec §3.5 HIGH)
// ---------------------------------------------------------------------------

/// Bone (wolf tame item).
pub const ITEM_BONE: u16 = 352;
/// Raw fish (ocelot tempt/breed/tame/heal).
pub const ITEM_RAW_FISH: u16 = 349;
/// Raw salmon (ocelot tempt/breed/heal).
pub const ITEM_RAW_SALMON: u16 = 460;
/// Saddle (equip flag only in W5 — no saddle texture exists, §9.1).
pub const ITEM_SADDLE: u16 = 329;
/// Iron horse armor.
pub const ITEM_IRON_HORSE_ARMOR: u16 = 418;
/// Diamond horse armor.
pub const ITEM_DIAMOND_HORSE_ARMOR: u16 = 419;
/// Gold horse armor.
pub const ITEM_GOLD_HORSE_ARMOR: u16 = 420;
/// Dye (wolf collar cycle item, §6.3).
pub const ITEM_DYE: u16 = 351;

// ---------------------------------------------------------------------------
// Variant / markings / armor / morph indices (spec §3.2)
// ---------------------------------------------------------------------------

/// Horse coat variant (render-side mirror of `mc189_render`'s
/// `HORSE_COAT_TEXTURES` order — keep in sync manually, W4 graze-pitch
/// precedent; render tests pin the render half).
pub const HORSE_COAT_BLACK: u8 = 0;
/// Coat: brown (derivation-reference coat).
pub const HORSE_COAT_BROWN: u8 = 1;
/// Coat: chestnut.
pub const HORSE_COAT_CHESTNUT: u8 = 2;
/// Coat: creamy.
pub const HORSE_COAT_CREAMY: u8 = 3;
/// Coat: dark brown.
pub const HORSE_COAT_DARKBROWN: u8 = 4;
/// Coat: gray.
pub const HORSE_COAT_GRAY: u8 = 5;
/// Coat: white.
pub const HORSE_COAT_WHITE: u8 = 6;

/// Horse markings variant 0 = none.
pub const MARKINGS_NONE: u8 = 0;
/// Markings 1 = white (socks/blaze).
pub const MARKINGS_WHITE: u8 = 1;
/// Markings 2 = whitefield.
pub const MARKINGS_WHITEFIELD: u8 = 2;
/// Markings 3 = whitedots.
pub const MARKINGS_WHITEDOTS: u8 = 3;
/// Markings 4 = blackdots.
pub const MARKINGS_BLACKDOTS: u8 = 4;

/// Horse armor tier 0 = none.
pub const ARMOR_NONE: u8 = 0;
/// Armor tier 1 = iron (item 418).
pub const ARMOR_IRON: u8 = 1;
/// Armor tier 2 = gold (item 420).
pub const ARMOR_GOLD: u8 = 2;
/// Armor tier 3 = diamond (item 419).
pub const ARMOR_DIAMOND: u8 = 3;

/// Tamed-cat morph 0 = black (tame roll `next_int_bound(3)` result;
/// render mirror of `CAT_MORPH_TEXTURES` order).
pub const CAT_MORPH_BLACK: u8 = 0;
/// Cat morph 1 = red/tabby.
pub const CAT_MORPH_RED: u8 = 1;
/// Cat morph 2 = siamese.
pub const CAT_MORPH_SIAMESE: u8 = 2;

// ---------------------------------------------------------------------------
// Scheduler wrappers (spec §7.2 rows via the I4 factories)
// ---------------------------------------------------------------------------

/// Horse AI scheduler via the I4 factory: Swim, Panic, MateNear,
/// Tempt (golden carrot), FollowParent, WanderLand, IdleLook,
/// WatchClosest, Graze. Install via `state.scheduler = horse_scheduler()`
/// (spawn starts with an empty scheduler).
pub fn horse_scheduler() -> AiScheduler {
    species_scheduler(&HORSE_PARAMS)
}

/// Donkey AI scheduler (factory horse-family row; tempt golden
/// carrot/golden apple): Swim, Panic, MateNear, Tempt×2,
/// FollowParent, WanderLand, IdleLook, WatchClosest, Graze.
pub fn donkey_scheduler() -> AiScheduler {
    species_scheduler(&DONKEY_PARAMS)
}

/// Mule AI scheduler (sterile — no MateNear; tempt golden carrot):
/// Swim, Panic, Tempt, FollowParent, WanderLand, IdleLook,
/// WatchClosest, Graze.
pub fn mule_scheduler() -> AiScheduler {
    species_scheduler(&MULE_PARAMS)
}

/// Skeleton-horse AI scheduler (undead row: no MateNear/Tempt):
/// Swim, Panic, FollowParent, WanderLand, IdleLook, WatchClosest,
/// Graze.
pub fn skeleton_horse_scheduler() -> AiScheduler {
    species_scheduler(&SKELETON_HORSE_PARAMS)
}

/// Zombie-horse AI scheduler (undead row, as skeleton horse).
pub fn zombie_horse_scheduler() -> AiScheduler {
    species_scheduler(&ZOMBIE_HORSE_PARAMS)
}

/// Wild-wolf AI scheduler: Swim, AttackOnCollide (prey/attacker),
/// WanderLand, IdleLook, WatchClosest.
pub fn wolf_scheduler() -> AiScheduler {
    species_scheduler(&WOLF_PARAMS)
}

/// Tamed-wolf AI scheduler (installed by the bridge on tame, §6.3):
/// Swim, AttackOnCollide, FollowOwner, WanderLand, IdleLook,
/// WatchClosest.
pub fn wolf_tamed_scheduler() -> AiScheduler {
    tamed_scheduler(&WOLF_PARAMS)
}

/// Wild-ocelot AI scheduler: Swim, AvoidPlayer, Panic, Tempt×2
/// (raw fish/salmon), AttackOnCollide, WanderLand, IdleLook,
/// WatchClosest.
pub fn ocelot_scheduler() -> AiScheduler {
    species_scheduler(&OCELOT_PARAMS)
}

/// Tamed-ocelot (cat) AI scheduler: Swim, AttackOnCollide,
/// FollowOwner, MateNear, Tempt×2, WanderLand, IdleLook,
/// WatchClosest.
pub fn ocelot_tamed_scheduler() -> AiScheduler {
    tamed_scheduler(&OCELOT_PARAMS)
}

// ---------------------------------------------------------------------------
// Kind classification helpers (spec §6.3/§9.1/§9.3)
// ---------------------------------------------------------------------------

/// True for the five spawn-100 horse-family kinds.
pub fn is_horse_family(kind: AnimalKind) -> bool {
    matches!(
        kind,
        AnimalKind::Horse
            | AnimalKind::Donkey
            | AnimalKind::Mule
            | AnimalKind::SkeletonHorse
            | AnimalKind::ZombieHorse
    )
}

/// True for the undead horse kinds (skeleton/zombie: not tameable,
/// not saddle/armor-equippable in W5 — spec §9.3 KD).
pub fn is_undead_horse(kind: AnimalKind) -> bool {
    matches!(kind, AnimalKind::SkeletonHorse | AnimalKind::ZombieHorse)
}

/// True when the saddle item applies (living horse family only; the
/// equip itself is state-only in W5 — no saddle texture exists).
pub fn can_saddle_kind(kind: AnimalKind) -> bool {
    is_horse_family(kind) && !is_undead_horse(kind)
}

/// True when horse-armor items apply (living horse family only).
pub fn can_armor_kind(kind: AnimalKind) -> bool {
    can_saddle_kind(kind)
}

/// Horse-armor tier for an armor item id (418 iron → 1, 420 gold →
/// 2, 419 diamond → 3); `None` for non-armor items. Mirrors the
/// §6.3 `Armored` mapping.
pub fn armor_tier_for_item(item: u16) -> Option<u8> {
    match item {
        ITEM_IRON_HORSE_ARMOR => Some(ARMOR_IRON),
        ITEM_GOLD_HORSE_ARMOR => Some(ARMOR_GOLD),
        ITEM_DIAMOND_HORSE_ARMOR => Some(ARMOR_DIAMOND),
        _ => None,
    }
}

/// HP restored by `item` under `params.heal_foods` (§3.5), if any.
pub fn heal_for(params: &crate::animals::SpeciesParams, item: u16) -> Option<f32> {
    params
        .heal_foods
        .iter()
        .find(|(id, _)| *id == item)
        .map(|(_, hp)| *hp)
}

/// Next wolf collar colour after a dye use: deterministic meta-less
/// cycle `(c + 1) % 16` (spec §6.3 KD; real item meta is Wave 39+).
pub fn wolf_collar_next(collar_color: u8) -> u8 {
    (collar_color.wrapping_add(1)) % 16
}

// ---------------------------------------------------------------------------
// Tame rolls (documented mirrors of the bridge formulas, spec §6.3/§9.3)
// ---------------------------------------------------------------------------

/// Horse tame success probability for the `attempts`-th try (§9.3):
/// `p = min(0.85, 0.25 + 0.05 * attempts)` — base is the canonical
/// `tame_chance` (0.25) on the horse-family params. `attempts` is
/// incremented per failed try and reset on success (bridge-side).
pub fn horse_tame_chance(attempts: u32) -> f32 {
    (HORSE_PARAMS.tame_chance + 0.05 * attempts as f32).min(0.85)
}

/// One horse tame roll: a single `next_float()` draw compared
/// against [`horse_tame_chance`]. Mirrors the bridge's empty-hand /
/// food interact attempt (§9.3).
pub fn roll_horse_tame(rng: &mut JavaRandom, attempts: u32) -> bool {
    rng.next_float() < horse_tame_chance(attempts)
}

/// One generic tame roll (wolf bone / ocelot fish, `p = tame_chance`
/// from the canonical params, 1/3 each): a single `next_float()`
/// draw. Mirrors the §6.3 tame-item branch.
pub fn roll_tame(rng: &mut JavaRandom, chance: f32) -> bool {
    rng.next_float() < chance
}

/// Cat morph chosen at tame success (§9.2): one
/// `next_int_bound(3)` draw → [`CAT_MORPH_BLACK`] /
/// [`CAT_MORPH_RED`] / [`CAT_MORPH_SIAMESE`]. Mirrors the bridge
/// tame-success draw.
pub fn roll_cat_morph(rng: &mut JavaRandom) -> u8 {
    rng.next_int_bound(3) as u8
}

// ---------------------------------------------------------------------------
// Per-instance horse stats (RECALL candidates; see module docs)
// ---------------------------------------------------------------------------

/// Rolled-at-spawn horse attributes (vanilla horses vary per
/// instance). Ranges are RECALL-LOW candidates pinned here as our
/// deterministic rule (spec R-5): speed factor 0.7..1.3 of the
/// species walk speed, jump strength 0.4..1.0, max health 15..30.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HorseStats {
    /// Multiplier on the species walk speed (0.7..=1.3).
    pub speed_factor: f32,
    /// Jump strength (0.4..=1.0, blocks-ish units of the W39 ride
    /// system that will consume it).
    pub jump_strength: f32,
    /// Rolled max health (15..=30).
    pub max_health: f32,
}

impl HorseStats {
    /// Roll one instance's stats from `rng`. Draw order (documented,
    /// F5): speed `next_float()`, jump `next_float()`, health
    /// `next_float()` — three draws, always in this order.
    pub fn roll(rng: &mut JavaRandom) -> Self {
        let speed = 0.7 + 0.6 * rng.next_float();
        let jump = 0.4 + 0.6 * rng.next_float();
        let health = 15.0 + 15.0 * rng.next_float();
        Self {
            speed_factor: speed,
            jump_strength: jump,
            max_health: health,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animals::{
        AnimalKind, DONKEY_PARAMS as CANON_DONKEY, HORSE_PARAMS as CANON_HORSE,
        MULE_PARAMS as CANON_MULE, OCELOT_PARAMS as CANON_OCELOT,
        SKELETON_HORSE_PARAMS as CANON_SKELETON, WOLF_PARAMS as CANON_WOLF,
        ZOMBIE_HORSE_PARAMS as CANON_ZOMBIE,
    };

    #[test]
    fn reexported_params_match_canonical_and_mob_table() {
        // Single-home re-exports are the canonical consts themselves.
        assert_eq!(HORSE_PARAMS, CANON_HORSE);
        assert_eq!(DONKEY_PARAMS, CANON_DONKEY);
        assert_eq!(MULE_PARAMS, CANON_MULE);
        assert_eq!(SKELETON_HORSE_PARAMS, CANON_SKELETON);
        assert_eq!(ZOMBIE_HORSE_PARAMS, CANON_ZOMBIE);
        assert_eq!(WOLF_PARAMS, CANON_WOLF);
        assert_eq!(OCELOT_PARAMS, CANON_OCELOT);
        // MOB_TABLE sizes + spec §3.5 numbers for every I6 species.
        for p in [
            &HORSE_PARAMS,
            &DONKEY_PARAMS,
            &MULE_PARAMS,
            &SKELETON_HORSE_PARAMS,
            &ZOMBIE_HORSE_PARAMS,
        ] {
            assert_eq!(p.spawn_type, 100);
            assert_eq!(crate::entities::mob_size(p.spawn_type), Some((1.4, 1.6)));
            assert_eq!((p.width, p.height), (1.4, 1.6));
            assert_eq!((p.tex_w, p.tex_h), (128, 128));
            assert_eq!(p.baby_scale, 0.5);
            assert_eq!(p.growth_ticks, 24000);
        }
        assert_eq!(HORSE_PARAMS.health, 20.0);
        assert_eq!(DONKEY_PARAMS.health, 20.0);
        assert_eq!(MULE_PARAMS.health, 20.0);
        assert_eq!(SKELETON_HORSE_PARAMS.health, 15.0);
        assert_eq!(ZOMBIE_HORSE_PARAMS.health, 20.0);
        assert_eq!(WOLF_PARAMS.health, 8.0);
        assert_eq!(OCELOT_PARAMS.health, 10.0);
        assert_eq!(crate::entities::mob_size(95), Some((0.6, 0.8)));
        assert_eq!(crate::entities::mob_size(98), Some((0.6, 0.8)));
        assert_eq!((WOLF_PARAMS.tex_w, WOLF_PARAMS.tex_h), (64, 32));
        assert_eq!((OCELOT_PARAMS.tex_w, OCELOT_PARAMS.tex_h), (64, 32));
        // Food tables (spec §3.5).
        assert_eq!(HORSE_PARAMS.tempt_foods, &[396]);
        assert_eq!(HORSE_PARAMS.breed_foods, &[296, 353, 260, 322, 396]);
        assert_eq!(
            HORSE_PARAMS.heal_foods,
            &[(296, 1.0), (353, 2.0), (260, 3.0), (396, 4.0), (322, 10.0)]
        );
        assert_eq!(DONKEY_PARAMS.tempt_foods, &[396, 322]);
        assert_eq!(DONKEY_PARAMS.breed_foods, &[322, 396]);
        assert_eq!(MULE_PARAMS.tempt_foods, &[396]);
        assert_eq!(MULE_PARAMS.breed_foods, &[], "mules are sterile");
        assert!(SKELETON_HORSE_PARAMS.tempt_foods.is_empty());
        assert!(ZOMBIE_HORSE_PARAMS.breed_foods.is_empty());
        assert_eq!(WOLF_PARAMS.tame_item, Some(ITEM_BONE));
        assert!((WOLF_PARAMS.tame_chance - 1.0 / 3.0).abs() < 1e-6);
        assert_eq!(
            WOLF_PARAMS.prey_kinds,
            &[AnimalKind::Sheep, AnimalKind::Rabbit, AnimalKind::Chicken]
        );
        assert_eq!(WOLF_PARAMS.aggro_range, 16.0);
        assert_eq!(heal_for(&WOLF_PARAMS, 364), Some(4.0));
        assert_eq!(heal_for(&WOLF_PARAMS, 389), None);
        assert_eq!(OCELOT_PARAMS.tame_item, Some(ITEM_RAW_FISH));
        let ocelot = *AnimalKind::Ocelot.params();
        assert!(ocelot.tempt_requires_sneak, "ocelot tempt is sneak-gated");
        assert_eq!(OCELOT_PARAMS.tempt_foods, &[ITEM_RAW_FISH, ITEM_RAW_SALMON]);
        assert_eq!(heal_for(&OCELOT_PARAMS, ITEM_RAW_FISH), Some(1.0));
        assert_eq!(heal_for(&HORSE_PARAMS, ITEM_SADDLE), None);
        // Horse-family tame base + undead exclusions (spec §9.3).
        assert_eq!(HORSE_PARAMS.tame_chance, 0.25);
        assert_eq!(SKELETON_HORSE_PARAMS.tame_chance, 0.0);
        assert_eq!(ZOMBIE_HORSE_PARAMS.tame_item, None);
    }

    #[test]
    fn scheduler_wrappers_match_factory_counts() {
        // Factory rows (§7.2): Swim/Panic/[MateNear]/Tempt*n/
        // FollowParent/WanderLand/IdleLook/WatchClosest/Graze.
        assert_eq!(
            horse_scheduler().goals.len(),
            9,
            "1 tempt + MateNear + Graze"
        );
        assert_eq!(
            donkey_scheduler().goals.len(),
            10,
            "2 tempts + MateNear + Graze"
        );
        assert_eq!(mule_scheduler().goals.len(), 8, "1 tempt, no MateNear");
        assert_eq!(
            skeleton_horse_scheduler().goals.len(),
            7,
            "undead: no MateNear/Tempt"
        );
        assert_eq!(zombie_horse_scheduler().goals.len(), 7);
        // Wolf wild 5 / tamed 6; ocelot wild 9 / tamed 9 (§7.2).
        assert_eq!(wolf_scheduler().goals.len(), 5);
        assert_eq!(wolf_tamed_scheduler().goals.len(), 6);
        assert_eq!(ocelot_scheduler().goals.len(), 9);
        assert_eq!(ocelot_tamed_scheduler().goals.len(), 9);
        // Wrappers delegate to the factories: same shapes.
        assert_eq!(
            horse_scheduler().goals.len(),
            species_scheduler(&HORSE_PARAMS).goals.len()
        );
        assert_eq!(
            wolf_tamed_scheduler().goals.len(),
            tamed_scheduler(&WOLF_PARAMS).goals.len()
        );
        assert_eq!(
            ocelot_tamed_scheduler().goals.len(),
            tamed_scheduler(&OCELOT_PARAMS).goals.len()
        );
    }

    #[test]
    fn horse_tame_chance_curve_and_seeded_rolls() {
        // §9.3 curve: p = min(0.85, 0.25 + 0.05 * attempts).
        assert!((horse_tame_chance(0) - 0.25).abs() < 1e-6);
        assert!((horse_tame_chance(1) - 0.30).abs() < 1e-6);
        assert!((horse_tame_chance(11) - 0.80).abs() < 1e-6);
        assert!((horse_tame_chance(12) - 0.85).abs() < 1e-6, "cap at 12");
        assert_eq!(horse_tame_chance(1000), 0.85);
        // Seeded attempt sequence (attempts reset on success, caller
        // side): deterministic, reaches tamed well within 40 tries.
        let run = |seed: i64| -> (u32, bool) {
            let mut rng = JavaRandom::new(seed);
            let mut attempts = 0u32;
            for _ in 0..40 {
                if roll_horse_tame(&mut rng, attempts) {
                    return (attempts + 1, true);
                }
                attempts += 1;
            }
            (attempts, false)
        };
        let (tries, ok) = run(42);
        assert!(ok, "seed 42 must tame within 40 tries");
        assert_eq!(run(42), (tries, ok), "same seed => same sequence");
        runs_deterministic();
        // Generic roll: same seed => same outcome, chance 0 never,
        // chance 1 always.
        assert!(!roll_tame(&mut JavaRandom::new(7), 0.0));
        assert!(roll_tame(&mut JavaRandom::new(7), 1.0));
        assert_eq!(
            roll_tame(&mut JavaRandom::new(99), 1.0 / 3.0),
            roll_tame(&mut JavaRandom::new(99), 1.0 / 3.0)
        );
    }

    fn runs_deterministic() {
        let seq = |seed: i64| -> Vec<bool> {
            let mut rng = JavaRandom::new(seed);
            (0..20).map(|a| roll_horse_tame(&mut rng, a)).collect()
        };
        assert_eq!(seq(1234), seq(1234));
    }

    #[test]
    fn horse_stats_ranges_and_determinism() {
        let roll_seq = |seed: i64, n: usize| -> Vec<HorseStats> {
            let mut rng = JavaRandom::new(seed);
            (0..n).map(|_| HorseStats::roll(&mut rng)).collect()
        };
        let a = roll_seq(2024, 200);
        let b = roll_seq(2024, 200);
        assert_eq!(a, b, "same seed + same draw order => same stats");
        for s in &a {
            assert!(
                (0.7..=1.3).contains(&s.speed_factor),
                "speed {} out of 0.7..=1.3",
                s.speed_factor
            );
            assert!(
                (0.4..=1.0).contains(&s.jump_strength),
                "jump {} out of 0.4..=1.0",
                s.jump_strength
            );
            assert!(
                (15.0..=30.0).contains(&s.max_health),
                "health {} out of 15..=30",
                s.max_health
            );
        }
        // Variance actually varies (not a constant roll).
        assert!(a
            .iter()
            .any(|s| (s.speed_factor - a[0].speed_factor).abs() > 0.05));
        assert!(a
            .iter()
            .any(|s| (s.max_health - a[0].max_health).abs() > 1.0));
        // Different seed, different stream (first roll differs for
        // this pinned pair — deterministic, verified by execution).
        assert_ne!(roll_seq(1, 1), roll_seq(2, 1));
    }

    #[test]
    fn kind_classification_and_lookup_helpers() {
        for k in [
            AnimalKind::Horse,
            AnimalKind::Donkey,
            AnimalKind::Mule,
            AnimalKind::SkeletonHorse,
            AnimalKind::ZombieHorse,
        ] {
            assert!(is_horse_family(k), "{k:?}");
        }
        assert!(!is_horse_family(AnimalKind::Wolf));
        assert!(!is_horse_family(AnimalKind::Pig));
        assert!(is_undead_horse(AnimalKind::SkeletonHorse));
        assert!(is_undead_horse(AnimalKind::ZombieHorse));
        assert!(!is_undead_horse(AnimalKind::Horse));
        assert!(can_saddle_kind(AnimalKind::Horse));
        assert!(can_saddle_kind(AnimalKind::Donkey));
        assert!(can_saddle_kind(AnimalKind::Mule));
        assert!(!can_saddle_kind(AnimalKind::SkeletonHorse));
        assert!(!can_armor_kind(AnimalKind::ZombieHorse));
        assert!(!can_saddle_kind(AnimalKind::Wolf));
        assert_eq!(armor_tier_for_item(ITEM_IRON_HORSE_ARMOR), Some(ARMOR_IRON));
        assert_eq!(armor_tier_for_item(ITEM_GOLD_HORSE_ARMOR), Some(ARMOR_GOLD));
        assert_eq!(
            armor_tier_for_item(ITEM_DIAMOND_HORSE_ARMOR),
            Some(ARMOR_DIAMOND)
        );
        assert_eq!(armor_tier_for_item(ITEM_SADDLE), None);
        assert_eq!(armor_tier_for_item(ITEM_BONE), None);
        // Collar dye cycle (§6.3): +1 mod 16.
        assert_eq!(wolf_collar_next(14), 15);
        assert_eq!(wolf_collar_next(15), 0);
        assert_eq!(wolf_collar_next(0), 1);
        // Cat morph roll: in range, deterministic per seed.
        let seq = |seed: i64| -> Vec<u8> {
            let mut rng = JavaRandom::new(seed);
            (0..30).map(|_| roll_cat_morph(&mut rng)).collect()
        };
        let s = seq(555);
        assert_eq!(s, seq(555));
        assert!(s.iter().all(|&m| m <= CAT_MORPH_SIAMESE));
        assert!(s.contains(&CAT_MORPH_BLACK) && s.contains(&CAT_MORPH_SIAMESE));
    }
}
