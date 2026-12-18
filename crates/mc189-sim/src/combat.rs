//! Melee combat rules for Minecraft 1.8.9 (player attack path).
//!
//! Pure functions and constants only; stateful application lives in
//! [`crate::animals::AnimalWorld::apply_player_hit`]. Values are the
//! exact 1.8.9 numbers from the decompiled MCP source (see
//! `docs/modresearch/cycle3-combat.md` for the source-level derivation):
//!
//! - Crit predicate (`EntityPlayer.attackTargetEntityWithCurrentItem`):
//!   `fallDistance > 0 && !onGround && !isOnLadder && !isInWater
//!   && !blindness && ridingEntity == null && target instanceof
//!   EntityLivingBase`. The 1.8.9 source does **not** include a
//!   `!isSprinting()` clause (that gate is a 1.9+ change), so a
//!   sprinting jump-attack can crit *and* apply sprint knockback;
//!   [`CritInput::sprinting`] is carried for the knockback side only
//!   and never gates the crit.
//! - Damage: `f = base attack attribute; if crit { f *= 1.5 } ;
//!   f += enchant_bonus`. The multiplier applies to the base weapon
//!   value only, not to the enchantment bonus.
//! - Per-hit knockback (`EntityLivingBase.knockBack`): existing motion
//!   is halved on every axis, then `motion -= dir * 0.4` horizontally
//!   (direction away from the attacker) and `motionY += 0.4` capped
//!   at `0.4`.
//! - Sprint knockback: if the attack landed while sprinting, an extra
//!   `addVelocity(-sin(yaw) * i * 0.5, 0.1, cos(yaw) * i * 0.5)` with
//!   `i = 1 + knockback-enchant level` and yaw in radians (0 = +Z).
//! - Hurt resistance: `maxHurtResistantTime` is 20 ticks; while more
//!   than half (10) remains, only damage above `lastDamage` applies
//!   (excess only, no knockback) — see [`hurt_window`].
//! - Reach: survival/adventure entity reach is 3.0 blocks (the entity
//!   ray is cast to block reach but hits past 3.0 are discarded),
//!   creative is 6.0; entity AABBs are expanded by the 0.1 collision
//!   border. Block reach (4.5 / 5.0 creative) stays in
//!   [`crate::gamemode::GameMode::reach`].

use crate::gamemode::GameMode;

/// Survival/Adventure entity (melee) reach in blocks.
pub const ENTITY_REACH_SURVIVAL: f64 = 3.0;
/// Creative entity reach in blocks (`extendedReach()` path).
pub const ENTITY_REACH_CREATIVE: f64 = 6.0;
/// Entity AABB expansion for picking (`getCollisionBorderSize`).
pub const ENTITY_COLLISION_BORDER: f64 = 0.1;

/// Critical-hit damage multiplier applied to the base attack value.
pub const CRIT_MULTIPLIER: f32 = 1.5;
/// Horizontal/vertical amount passed to `knockBack` per landed hit.
pub const KNOCKBACK_STRENGTH: f64 = 0.4;
/// Cap on vertical motion after a knockback.
pub const KNOCKBACK_VERTICAL_CAP: f64 = 0.4;
/// Sprint-knockback horizontal strength per level.
pub const SPRINT_KNOCKBACK_PER_LEVEL: f64 = 0.5;
/// Sprint-knockback vertical pop.
pub const SPRINT_KNOCKBACK_VERTICAL: f64 = 0.1;
/// Attacker horizontal motion multiplier after a sprint hit.
pub const SPRINT_ATTACKER_DRAG: f64 = 0.6;

/// `maxHurtResistantTime`: ticks a victim stays damage-resistant
/// after a full-window hit.
pub const MAX_HURT_RESISTANT_TIME: u32 = 20;

/// Melee reach for `mode`: creative 6.0 (`extendedReach`), everything
/// else 3.0 (spectator included as the non-creative baseline; the
/// game loop refuses spectator attacks before consulting this).
pub const fn entity_reach(mode: GameMode) -> f64 {
    match mode {
        GameMode::Creative => ENTITY_REACH_CREATIVE,
        _ => ENTITY_REACH_SURVIVAL,
    }
}

/// Inputs to the 1.8.9 crit predicate. `sprinting` is documented on
/// the module: it is *not* part of the predicate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CritInput {
    /// Blocks fallen since leaving the ground (> 0 required).
    pub fall_distance: f32,
    pub on_ground: bool,
    pub on_ladder: bool,
    pub in_water: bool,
    pub has_blindness: bool,
    pub is_riding: bool,
    pub target_is_living: bool,
    /// Carried for the sprint-knockback side; never gates the crit.
    pub sprinting: bool,
}

impl CritInput {
    /// Grounded, dry, no effects: every gate open except the fall.
    pub const fn airborne(fall_distance: f32) -> Self {
        Self {
            fall_distance,
            on_ground: false,
            on_ladder: false,
            in_water: false,
            has_blindness: false,
            is_riding: false,
            target_is_living: true,
            sprinting: false,
        }
    }
}

/// The exact 1.8.9 crit boolean (sprinting excluded by design).
pub const fn is_critical_hit(input: &CritInput) -> bool {
    input.fall_distance > 0.0
        && !input.on_ground
        && !input.on_ladder
        && !input.in_water
        && !input.has_blindness
        && !input.is_riding
        && input.target_is_living
}

/// Total melee damage: `base * (crit ? 1.5 : 1) + enchant_bonus`.
/// Non-finite or negative components sanitize to 0 (vanilla never
/// produces them; the game loop passes plain item-table values).
pub fn attack_damage(base: f32, enchant_bonus: f32, crit: bool) -> f32 {
    let base = if base.is_finite() && base > 0.0 {
        base
    } else {
        0.0
    };
    let bonus = if enchant_bonus.is_finite() && enchant_bonus > 0.0 {
        enchant_bonus
    } else {
        0.0
    };
    let scaled = if crit { base * CRIT_MULTIPLIER } else { base };
    scaled + bonus
}

/// Base attack damage of a held item id (total attribute value the
/// player swings with; hand = 1.0). Swords, axes, pickaxes, shovels
/// and hoes by vanilla 1.8.9 material tiers:
/// swords wood/stone/iron/diamond/gold = 4/5/6/7/4, axes 3/4/5/6/3,
/// pickaxes 2/3/4/5/2, shovels and hoes 1/2/3/4/1. Every other id
/// (blocks, food, shears, unknown) is the bare hand at 1.0.
pub const fn base_attack_damage(item_id: u16) -> f32 {
    match item_id {
        // swords
        268 | 283 => 4.0, // wooden, golden
        272 => 5.0,       // stone
        267 => 6.0,       // iron
        276 => 7.0,       // diamond
        // axes
        271 | 286 => 3.0, // wooden, golden
        275 => 4.0,       // stone
        258 => 5.0,       // iron
        279 => 6.0,       // diamond
        // pickaxes
        270 | 285 => 2.0, // wooden, golden
        274 => 3.0,       // stone
        257 => 4.0,       // iron
        278 => 5.0,       // diamond
        // shovels
        269 | 284 => 1.0, // wooden, golden
        273 => 2.0,       // stone
        256 => 3.0,       // iron
        277 => 4.0,       // diamond
        // hoes (same damage as the shovel tier)
        290 | 294 => 1.0, // wooden, golden
        291 => 2.0,       // stone
        292 => 3.0,       // iron
        293 => 4.0,       // diamond
        _ => 1.0,
    }
}

/// [`attack_damage`] with the base resolved from `item_id`.
pub fn attack_damage_for_item(item_id: u16, enchant_bonus: f32, crit: bool) -> f32 {
    attack_damage(base_attack_damage(item_id), enchant_bonus, crit)
}

/// Per-hit knockback velocity for a victim at `victim_pos` (feet
/// centre) struck by an attacker at `attacker_pos` (feet centre):
/// current motion halved, pushed away from the attacker by
/// [`KNOCKBACK_STRENGTH`] horizontally, `+0.4` vertical capped at
/// [`KNOCKBACK_VERTICAL_CAP`]. The near-zero-delta case is randomized
/// in vanilla; here it is a deterministic away-from-(-X) fallback
/// (the caller supplies the delta, and coincident centres have no
/// meaningful direction).
pub fn knockback_velocity(
    current_vel: [f64; 3],
    attacker_pos: [f64; 3],
    victim_pos: [f64; 3],
) -> [f64; 3] {
    let mut dx = attacker_pos[0] - victim_pos[0];
    let mut dz = attacker_pos[2] - victim_pos[2];
    if dx * dx + dz * dz < 1.0e-4 {
        dx = 1.0;
        dz = 0.0;
    }
    let dist = (dx * dx + dz * dz).sqrt();
    let (ux, uz) = (dx / dist, dz / dist);
    [
        current_vel[0] * 0.5 - ux * KNOCKBACK_STRENGTH,
        (current_vel[1] * 0.5 + KNOCKBACK_STRENGTH).min(KNOCKBACK_VERTICAL_CAP),
        current_vel[2] * 0.5 - uz * KNOCKBACK_STRENGTH,
    ]
}

/// Sprint-knockback `addVelocity` for `level` total (1 for a plain
/// sprint hit, plus the knockback-enchant level): yaw in radians,
/// 0 = +Z (south), forward = `(-sin(yaw), cos(yaw))`. Level 0 is the
/// zero vector (vanilla only calls this when the level is positive).
pub fn sprint_knockback_velocity(attacker_yaw_rad: f32, level: i32) -> [f64; 3] {
    if level <= 0 {
        return [0.0; 3];
    }
    let i = f64::from(level);
    let (sin, cos) = f64::from(attacker_yaw_rad).sin_cos();
    [
        -sin * i * SPRINT_KNOCKBACK_PER_LEVEL,
        SPRINT_KNOCKBACK_VERTICAL,
        cos * i * SPRINT_KNOCKBACK_PER_LEVEL,
    ]
}

/// Total knockback level `i`: the enchantment level, plus 1 while
/// sprinting (the vanilla `if (isSprinting()) i++`).
pub const fn sprint_knockback_level(sprinting: bool, knockback_enchant_level: i32) -> i32 {
    let enchant = if knockback_enchant_level > 0 {
        knockback_enchant_level
    } else {
        0
    };
    enchant + if sprinting { 1 } else { 0 }
}

/// Attacker velocity after a landed sprint hit: horizontal motion
/// scaled by [`SPRINT_ATTACKER_DRAG`] (vanilla zeroes the sprint;
/// the caller owns that flag).
pub fn attacker_velocity_after_sprint_hit(vel: [f64; 3], sprinting: bool) -> [f64; 3] {
    if sprinting {
        [
            vel[0] * SPRINT_ATTACKER_DRAG,
            vel[1],
            vel[2] * SPRINT_ATTACKER_DRAG,
        ]
    } else {
        vel
    }
}

/// What a hit may do given the victim's hurt-resistance state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HurtWindow {
    /// First window (or resistance at/below half): full damage.
    Full,
    /// Inside the window but stronger than `last_damage`: only the
    /// excess applies, with no knockback.
    ExcessOnly(f32),
    /// Inside the window and not stronger: nothing applies.
    Blocked,
}

/// Hurt-resistance decision for an incoming `amount` against a victim
/// with `resistant_ticks_left` of the [`MAX_HURT_RESISTANT_TIME`]
/// window remaining and the last full-window `last_damage` taken.
pub fn hurt_window(resistant_ticks_left: u32, amount: f32, last_damage: f32) -> HurtWindow {
    if resistant_ticks_left > MAX_HURT_RESISTANT_TIME / 2 {
        if amount <= last_damage {
            HurtWindow::Blocked
        } else {
            HurtWindow::ExcessOnly(amount - last_damage)
        }
    } else {
        HurtWindow::Full
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64, eps: f64, what: &str) {
        assert!((a - b).abs() <= eps, "{what}: {a} vs {b} (eps {eps})");
    }

    #[test]
    fn damage_table_hand_swords_tools() {
        // Hand 1.0, crit 1.5; iron sword 6.0, crit 9.0 (checkpoint values).
        assert_eq!(attack_damage_for_item(0, 0.0, false), 1.0);
        assert_eq!(attack_damage_for_item(0, 0.0, true), 1.5);
        assert_eq!(attack_damage_for_item(267, 0.0, false), 6.0);
        assert_eq!(attack_damage_for_item(267, 0.0, true), 9.0);
        // Full sword tier.
        assert_eq!(base_attack_damage(268), 4.0, "wood sword");
        assert_eq!(base_attack_damage(272), 5.0, "stone sword");
        assert_eq!(base_attack_damage(276), 7.0, "diamond sword");
        assert_eq!(base_attack_damage(283), 4.0, "gold sword");
        assert_eq!(attack_damage_for_item(276, 0.0, true), 10.5);
        // Tool tiers.
        assert_eq!(base_attack_damage(258), 5.0, "iron axe");
        assert_eq!(base_attack_damage(279), 6.0, "diamond axe");
        assert_eq!(base_attack_damage(271), 3.0, "wood axe");
        assert_eq!(base_attack_damage(257), 4.0, "iron pick");
        assert_eq!(base_attack_damage(278), 5.0, "diamond pick");
        assert_eq!(base_attack_damage(270), 2.0, "wood pick");
        assert_eq!(base_attack_damage(256), 3.0, "iron shovel");
        assert_eq!(base_attack_damage(277), 4.0, "diamond shovel");
        assert_eq!(base_attack_damage(292), 3.0, "iron hoe");
        assert_eq!(base_attack_damage(293), 4.0, "diamond hoe");
        // Non-weapons are the bare hand.
        for id in [1u16, 260, 297, 359, 9999] {
            assert_eq!(base_attack_damage(id), 1.0, "id {id}");
        }
    }

    #[test]
    fn damage_formula_crit_scales_base_only() {
        // Exact 1.8.9: base*1.5 + enchant (not (base+enchant)*1.5).
        assert_eq!(attack_damage(6.0, 2.0, false), 8.0);
        assert_eq!(attack_damage(6.0, 2.0, true), 11.0); // 9 + 2, not 12
        assert_eq!(attack_damage(1.0, 0.5, true), 2.0);
        // Sanitizing: negative/non-finite never yields negative damage.
        assert_eq!(attack_damage(-3.0, -1.0, true), 0.0);
        assert_eq!(attack_damage(f32::NAN, 1.0, false), 1.0);
        assert_eq!(attack_damage(2.0, f32::INFINITY, false), 2.0);
    }

    #[test]
    fn crit_truth_table_each_gate() {
        let ok = CritInput::airborne(0.5);
        assert!(is_critical_hit(&ok), "all gates open");
        // Fall distance must be strictly positive.
        assert!(!is_critical_hit(&CritInput::airborne(0.0)));
        assert!(!is_critical_hit(&CritInput::airborne(-0.5)));
        assert!(is_critical_hit(&CritInput::airborne(f32::MIN_POSITIVE)));
        // Each blocking gate closes the crit on its own.
        let mut c = ok;
        c.on_ground = true;
        assert!(!is_critical_hit(&c), "on ground");
        let mut c = ok;
        c.on_ladder = true;
        assert!(!is_critical_hit(&c), "on ladder");
        let mut c = ok;
        c.in_water = true;
        assert!(!is_critical_hit(&c), "in water");
        let mut c = ok;
        c.has_blindness = true;
        assert!(!is_critical_hit(&c), "blindness");
        let mut c = ok;
        c.is_riding = true;
        assert!(!is_critical_hit(&c), "riding");
        let mut c = ok;
        c.target_is_living = false;
        assert!(!is_critical_hit(&c), "non-living target");
        // Exact 1.8.9: sprinting does NOT gate the crit.
        let mut c = ok;
        c.sprinting = true;
        assert!(is_critical_hit(&c), "sprinting still crits in 1.8.9");
        // NaN fall distance fails the > 0 comparison.
        assert!(!is_critical_hit(&CritInput::airborne(f32::NAN)));
    }

    #[test]
    fn knockback_vectors_halved_away_and_capped() {
        // Victim still, attacker east (+X): pushed west, popped up 0.4.
        let v = knockback_velocity([0.0, 0.0, 0.0], [2.0, 64.0, 0.0], [0.0, 64.0, 0.0]);
        near(v[0], -0.4, 1e-12, "east attacker pushes -X");
        near(v[1], 0.4, 1e-12, "vertical pop");
        near(v[2], 0.0, 1e-12, "no z");
        // Attacker west: pushed east (+X).
        let v = knockback_velocity([0.0, 0.0, 0.0], [-2.0, 64.0, 0.0], [0.0, 64.0, 0.0]);
        near(v[0], 0.4, 1e-12, "west attacker pushes +X");
        // Diagonal: unit direction scaled by 0.4.
        let v = knockback_velocity([0.0, 0.0, 0.0], [1.0, 64.0, 1.0], [0.0, 64.0, 0.0]);
        near(v[0], -0.4 / 2.0f64.sqrt(), 1e-12, "diag x");
        near(v[2], -0.4 / 2.0f64.sqrt(), 1e-12, "diag z");
        // Existing motion halved on every axis before the push.
        let v = knockback_velocity([0.8, -0.6, -0.4], [2.0, 64.0, 0.0], [0.0, 64.0, 0.0]);
        near(v[0], 0.4 - 0.4, 1e-12, "halved vx then pushed");
        near(v[1], -0.3 + 0.4, 1e-12, "halved vy then popped (uncapped)");
        near(v[2], -0.2, 1e-12, "halved vz");
        // Vertical cap: already-rising victim stays at 0.4.
        let v = knockback_velocity([0.0, 0.5, 0.0], [2.0, 64.0, 0.0], [0.0, 64.0, 0.0]);
        near(v[1], 0.4, 1e-12, "vy capped at 0.4");
        // Coincident centres: deterministic fallback, magnitude 0.4 in -X.
        let v = knockback_velocity([0.0, 0.0, 0.0], [0.0, 64.0, 0.0], [0.0, 64.0, 0.0]);
        near(v[0], -0.4, 1e-12, "coincident fallback -X");
        near(v[2], 0.0, 1e-12, "coincident fallback z");
        // Height difference is ignored (horizontal delta only).
        let v = knockback_velocity([0.0, 0.0, 0.0], [2.0, 70.0, 0.0], [0.0, 64.0, 0.0]);
        near(v[0], -0.4, 1e-12, "y ignored");
    }

    #[test]
    fn sprint_knockback_vectors_by_yaw_and_level() {
        // Level 0: no vector at all.
        assert_eq!(sprint_knockback_velocity(0.0, 0), [0.0; 3]);
        assert_eq!(sprint_knockback_velocity(1.0, -2), [0.0; 3]);
        // Yaw 0 faces +Z (south): pushed south, small pop.
        let v = sprint_knockback_velocity(0.0, 1);
        near(v[0], 0.0, 1e-12, "south x");
        near(v[1], 0.1, 1e-12, "south pop");
        near(v[2], 0.5, 1e-12, "south z");
        // Yaw +90deg faces -X (west): pushed west.
        let v = sprint_knockback_velocity(core::f32::consts::FRAC_PI_2, 1);
        near(v[0], -0.5, 1e-6, "west x");
        near(v[2], 0.0, 1e-6, "west z");
        // Yaw 180 faces -Z (north).
        let v = sprint_knockback_velocity(core::f32::consts::PI, 1);
        near(v[0], 0.0, 1e-6, "north x");
        near(v[2], -0.5, 1e-6, "north z");
        // Enchant level scales linearly.
        let v = sprint_knockback_velocity(0.0, 3);
        near(v[2], 1.5, 1e-12, "level 3 z");
        near(v[1], 0.1, 1e-12, "level 3 pop unchanged");
        // Level composition and attacker drag.
        assert_eq!(sprint_knockback_level(false, 0), 0);
        assert_eq!(sprint_knockback_level(true, 0), 1);
        assert_eq!(sprint_knockback_level(false, 2), 2);
        assert_eq!(sprint_knockback_level(true, 2), 3);
        assert_eq!(sprint_knockback_level(true, -1), 1);
        let after = attacker_velocity_after_sprint_hit([1.0, 0.3, -2.0], true);
        near(after[0], 0.6, 1e-12, "drag x");
        near(after[1], 0.3, 1e-12, "drag leaves vy");
        near(after[2], -1.2, 1e-12, "drag z");
        assert_eq!(
            attacker_velocity_after_sprint_hit([1.0, 0.3, -2.0], false),
            [1.0, 0.3, -2.0]
        );
    }

    #[test]
    fn hurt_window_thresholds() {
        // At/below half the window remaining: full damage, any amount.
        assert_eq!(hurt_window(0, 1.0, 5.0), HurtWindow::Full);
        assert_eq!(hurt_window(10, 1.0, 5.0), HurtWindow::Full);
        assert_eq!(hurt_window(10, 0.0, 5.0), HurtWindow::Full);
        // Above half: weaker/equal blocked, stronger excess-only.
        assert_eq!(hurt_window(11, 5.0, 5.0), HurtWindow::Blocked);
        assert_eq!(hurt_window(20, 4.0, 5.0), HurtWindow::Blocked);
        assert_eq!(hurt_window(20, 9.0, 5.0), HurtWindow::ExcessOnly(4.0));
        assert_eq!(hurt_window(15, 5.5, 5.0), HurtWindow::ExcessOnly(0.5));
    }

    #[test]
    fn reach_constants_by_mode() {
        assert_eq!(ENTITY_REACH_SURVIVAL, 3.0);
        assert_eq!(ENTITY_REACH_CREATIVE, 6.0);
        assert_eq!(ENTITY_COLLISION_BORDER, 0.1);
        assert_eq!(entity_reach(GameMode::Survival), 3.0);
        assert_eq!(entity_reach(GameMode::Adventure), 3.0);
        assert_eq!(entity_reach(GameMode::Creative), 6.0);
        assert_eq!(entity_reach(GameMode::Spectator), 3.0);
        assert_eq!(MAX_HURT_RESISTANT_TIME, 20);
    }
}
