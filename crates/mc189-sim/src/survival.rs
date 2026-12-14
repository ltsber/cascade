//! Survival mechanics for Minecraft 1.8.9: health/damage pipeline, hunger
//! (`FoodStats`), and experience points. Formulas follow RESEARCH.md
//! "Agent 42 — combat/survival", with the Agent 45 bytecode correction on
//! natural-regeneration exhaustion.
//!
//! # Damage pipeline (documented order, pinned by tests)
//!
//! `apply_damage` processes one hit in exactly this order:
//!
//! 1. **Immunity gate** — if `hurt_resistant_time > 10` and the *raw incoming*
//!    `amount <= last_damage`, the hit is ignored (`None`, no state change,
//!    no RNG consumption). This mirrors vanilla: the gate compares the
//!    incoming amount against the previous hit's post-mitigation,
//!    pre-absorption amount (vanilla `f`), not against health actually lost.
//! 2. **Blocking** — `x0.5` when `ctx.blocking` and the source is blockable.
//!    "Unblockable" is defined here as `src.bypasses_armor()`, so Fall /
//!    Magic / Wither (and Starve / Drown / InWall / OutOfWorld) cannot be
//!    blocked.
//! 3. **Armor** — `x(1 - min(armor_points, 25) / 25)` when the source does
//!    not bypass armor. Points are clamped to `[0, 25]`; vanilla armor caps
//!    at 20 points (x0.2) in practice.
//! 4. **Resistance effect** — `x(1 - 0.2 * resistance_level)` when the
//!    source is not absolute. `resistance_level` is the effect level
//!    (1 = Resistance I, 5 = Resistance V => x0). The result is clamped
//!    at `>= 0`.
//! 5. **EPF** (enchantment protection factor) — skipped for absolute
//!    sources, when the mitigated amount is `<= 0`, or when the capped
//!    total is `0`. Otherwise a uniform roll in
//!    `[floor(total_capped / 2), total_capped]` (total capped at 20) is
//!    resolved and the amount is scaled by `1 - roll / 25`.
//!    Roll resolution: callers inject a deterministic roll by setting the
//!    nonzero `ctx.epf_roll` (clamped into the roll range; the RNG is
//!    *not* consumed on this test path). The default `epf_roll == 0`
//!    sentinel instead rolls via `rng.next_int_bound(range_size)`,
//!    consuming **exactly one** `next_int_bound` call. (Injecting a roll
//!    of exactly 0 is therefore only impossible/distinguishable when
//!    `total == 1`, whose range starts at 0; use the RNG path there.)
//! 6. **Absorption** — drains `state.absorption` first; the remainder is
//!    subtracted from health (clamped at 0).
//! 7. On a landed hit (`pre_absorption > 0`): `hurt_resistant_time = 20`
//!    and `last_damage = pre_absorption` (post-blocking/armor/resistance/
//!    EPF, *pre*-absorption — the value the immunity gate compares
//!    against). Returns `Some(health_actually_lost)`, i.e. the
//!    post-absorption amount. A hit fully mitigated to `0` returns
//!    `Some(0.0)` with no state change and no EPF roll.
//!
//! # Documented discrepancies
//!
//! * **Starve / Drown / InWall armor bypass (Agent42 §10.3 discrepancy):**
//!   RESEARCH.md's Agent 42 section does not assign armor-bypass flags to
//!   these three sources. Vanilla 1.8.9 `DamageSource` sets
//!   `damageBypassesArmor` on all three, so `bypasses_armor()` returns
//!   `true` for them here (which also makes them unblockable under the
//!   pipeline rule above). If Agent 42's "behavioral bypass" reading was
//!   intended instead (flag `false`, armor ignored elsewhere), flipping
//!   these three arms of `bypasses_armor` is the single change needed.
//! * **Regeneration exhaustion (Agent42 vs Agent45):** Agent 42 reported
//!   `+6.0` exhaustion per HP regenerated; Agent 45's bytecode-level read
//!   of `FoodStats` says `+3.0`. **DISCREPANCY TO VERIFY** — this module
//!   implements the Agent 45 value (`3.0`) as instructed.

use mc189_java_math::JavaRandom;

// ---------------------------------------------------------------------------
// Health / damage
// ---------------------------------------------------------------------------

/// Mutable health-pool state for one living entity.
#[derive(Clone, Debug, PartialEq)]
pub struct HealthState {
    pub health: f32,
    pub max_health: f32,
    pub absorption: f32,
    pub hurt_resistant_time: i32,
    pub last_damage: f32,
}

impl HealthState {
    /// Full health, no absorption, no recent damage.
    pub fn new(max_health: f32) -> Self {
        Self {
            health: max_health,
            max_health,
            absorption: 0.0,
            hurt_resistant_time: 0,
            last_damage: 0.0,
        }
    }

    pub fn is_dead(&self) -> bool {
        self.health <= 0.0
    }
}

/// Damage source kinds (1.8.9 `DamageSource` set used by this crate).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DamageSource {
    Generic,
    Player,
    Mob,
    Arrow,
    Thrown,
    Fireball,
    Explosion,
    Cactus,
    InFire,
    OnFire,
    Lava,
    Lightning,
    FallingBlock,
    Anvil,
    Thorns,
    Fall,
    Magic,
    Wither,
    Starve,
    Drown,
    InWall,
    OutOfWorld,
}

impl DamageSource {
    /// Armor reduction is skipped for this source.
    ///
    /// Fall / Magic / Wither bypass armor but still take Resistance and EPF
    /// (they are not absolute). OutOfWorld bypasses everything. Starve /
    /// Drown / InWall: see the module-level Agent42 §10.3 discrepancy note.
    pub fn bypasses_armor(self) -> bool {
        matches!(
            self,
            DamageSource::OutOfWorld
                | DamageSource::Fall
                | DamageSource::Magic
                | DamageSource::Wither
                | DamageSource::Starve
                | DamageSource::Drown
                | DamageSource::InWall
        )
    }

    /// Absolute damage: skips Resistance and EPF as well as armor and
    /// blocking. Only OutOfWorld in 1.8.9.
    pub fn is_absolute(self) -> bool {
        matches!(self, DamageSource::OutOfWorld)
    }

    /// Fire-flagged sources (Fire Protection applies). Vanilla does NOT
    /// flag the direct Fireball source as fire damage (it is a projectile);
    /// explosion splash from a fireball is reported as `Explosion`.
    pub fn is_fire(self) -> bool {
        matches!(
            self,
            DamageSource::InFire | DamageSource::OnFire | DamageSource::Lava
        )
    }

    /// Projectile sources (Projectile Protection applies).
    pub fn is_projectile(self) -> bool {
        matches!(
            self,
            DamageSource::Arrow | DamageSource::Thrown | DamageSource::Fireball
        )
    }

    /// Explosion sources (Blast Protection applies).
    pub fn is_explosion(self) -> bool {
        matches!(self, DamageSource::Explosion)
    }
}

/// Which protection enchantment an EPF contribution comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProtectionKind {
    Protection,
    FireProtection,
    BlastProtection,
    ProjectileProtection,
    FeatherFalling,
}

impl ProtectionKind {
    /// EPF granted per enchantment level (Prot 1, Fire/Blast/Proj 2,
    /// Feather Falling 3).
    pub fn epf_per_level(self) -> i32 {
        match self {
            ProtectionKind::Protection => 1,
            ProtectionKind::FireProtection => 2,
            ProtectionKind::BlastProtection => 2,
            ProtectionKind::ProjectileProtection => 2,
            ProtectionKind::FeatherFalling => 3,
        }
    }

    /// Whether this enchantment applies to `src` at all.
    ///
    /// Protection (all) applies to every armor-respecting source.
    /// Feather Falling applies only to Fall. The specific kinds apply
    /// only to their flagged source classes.
    pub fn applies_to(self, src: &DamageSource) -> bool {
        match self {
            ProtectionKind::Protection => !src.bypasses_armor(),
            ProtectionKind::FireProtection => src.is_fire(),
            ProtectionKind::BlastProtection => src.is_explosion(),
            ProtectionKind::ProjectileProtection => src.is_projectile(),
            ProtectionKind::FeatherFalling => matches!(src, DamageSource::Fall),
        }
    }
}

/// EPF contributed by one enchantment: `epf_per_level * level` when the
/// enchantment applies to `src`, else `0`. Callers sum these into
/// [`DamageContext::epf_total`].
pub fn epf_for_level(kind: ProtectionKind, level: u32, src: &DamageSource) -> i32 {
    if kind.applies_to(src) {
        kind.epf_per_level() * level as i32
    } else {
        0
    }
}

/// Base fall damage before EPF: `fall_distance - 3 - jump_boost_level`,
/// floored at `0` (RESEARCH.md Agent 42). Fractional distances are
/// preserved (no ceiling) in this 1.8.9 model.
pub fn fall_damage_amount(fall_distance: f32, jump_boost_level: u32) -> f32 {
    (fall_distance - 3.0 - jump_boost_level as f32).max(0.0)
}

/// Per-hit mitigation inputs. `Default` is the unmitigated,
/// RNG-rolled-EPF fast path (all zeros, `epf_roll == 0` sentinel).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DamageContext {
    /// Armor points (clamped to `[0, 25]` at use; vanilla max is 20).
    pub armor_points: i32,
    /// Pre-summed EPF from all armor pieces (see [`epf_for_level`]);
    /// capped at 20 at use.
    pub epf_total: i32,
    /// Resistance effect level: 1 = Resistance I ... 5 = Resistance V.
    pub resistance_level: u8,
    /// Target is actively blocking with a sword/shield-equivalent.
    pub blocking: bool,
    /// Caller-supplied EPF roll for deterministic tests. `0` (default)
    /// means "roll via the RNG in [`apply_damage`]"; a nonzero value is
    /// clamped into `[floor(capped_total / 2), capped_total]` and used
    /// directly without consuming the RNG.
    pub epf_roll: u32,
}

/// Apply one hit to `state`. See the module docs for the exact pipeline.
///
/// Returns `None` when the immunity gate ignores the hit, otherwise
/// `Some(health_lost)` — the post-absorption amount removed from health
/// (`Some(0.0)` for a hit fully mitigated to zero).
pub fn apply_damage(
    state: &mut HealthState,
    amount: f32,
    src: &DamageSource,
    ctx: &DamageContext,
    rng: &mut JavaRandom,
) -> Option<f32> {
    // NaN: partial_cmp is None, so != Greater retains the early return.
    if amount.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
        return None;
    }

    // 1. Immunity gate: raw incoming amount vs previous pre-absorption hit.
    //    Vanilla resets hurtResistantTime to 0 on bypass and damageEntity
    //    then sets it to 20; the net effect below is identical.
    if state.hurt_resistant_time > 10 && amount <= state.last_damage {
        return None;
    }

    let mut mitigated = amount;

    // 2. Blocking: unblockable == bypasses armor (Fall/Magic/etc.).
    if ctx.blocking && !src.bypasses_armor() {
        mitigated *= 0.5;
    }

    // 3. Armor.
    if !src.bypasses_armor() {
        let pts = ctx.armor_points.clamp(0, 25) as f32;
        mitigated *= 1.0 - pts / 25.0;
    }

    // 4. Resistance effect (not for absolute sources).
    if !src.is_absolute() {
        mitigated *= 1.0 - 0.2 * ctx.resistance_level as f32;
        if mitigated < 0.0 {
            mitigated = 0.0;
        }
    }

    // 5. EPF. Exactly one RNG roll on the (default) RNG path, and only
    //    when the capped total is positive.
    if !src.is_absolute() && mitigated > 0.0 {
        let capped = ctx.epf_total.clamp(0, 20);
        if capped > 0 {
            let min_roll = capped / 2;
            let roll = if ctx.epf_roll != 0 {
                (ctx.epf_roll as i32).clamp(min_roll, capped)
            } else {
                let range = capped - min_roll + 1;
                min_roll + rng.next_int_bound(range)
            };
            mitigated *= 1.0 - roll as f32 / 25.0;
        }
    }

    if mitigated <= 0.0 {
        return Some(0.0);
    }

    // 6. Absorption drain, then health.
    let pre_absorption = mitigated;
    let absorbed = state.absorption.min(pre_absorption).max(0.0);
    state.absorption -= absorbed;
    let health_lost = pre_absorption - absorbed;
    state.health = (state.health - health_lost).max(0.0);

    // 7. Record the landed (pre-absorption) hit for the immunity gate.
    state.hurt_resistant_time = 20;
    state.last_damage = pre_absorption;

    Some(health_lost)
}

// ---------------------------------------------------------------------------
// Hunger (FoodStats)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Difficulty {
    Peaceful,
    Easy,
    Normal,
    Hard,
}

/// Outcome of a food tick that changed health. Starve events carry the
/// amount actually removed from health (after the difficulty floor).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FoodTickEvent {
    Healed(f32),
    Starved(f32),
}

/// Player food state (`FoodStats`): food level 0..=20, saturation,
/// accumulated exhaustion, and the shared regen/starve tick timer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FoodState {
    pub food: i32,
    pub saturation: f32,
    pub exhaustion: f32,
    pub food_timer: i32,
}

impl Default for FoodState {
    /// Vanilla spawn values: food 20, saturation 5.0, no exhaustion.
    fn default() -> Self {
        Self {
            food: 20,
            saturation: 5.0,
            exhaustion: 0.0,
            food_timer: 0,
        }
    }
}

impl FoodState {
    pub fn new(food: i32, saturation: f32) -> Self {
        Self {
            food: food.clamp(0, 20),
            saturation: saturation.max(0.0),
            exhaustion: 0.0,
            food_timer: 0,
        }
    }

    /// Add exhaustion. Every full 4.0 drains 1 saturation if any remains,
    /// otherwise 1 food level; on Peaceful saturation still drains but
    /// food never decreases via exhaustion. Loops for large amounts
    /// (Agent 42 / task spec), rather than vanilla's single-step per call.
    pub fn add_exhaustion(&mut self, amount: f32, difficulty: Difficulty) {
        // NaN: partial_cmp is None, so != Greater retains the early return.
        if amount.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
            return;
        }
        self.exhaustion += amount;
        while self.exhaustion >= 4.0 {
            self.exhaustion -= 4.0;
            if self.saturation > 0.0 {
                self.saturation = (self.saturation - 1.0).max(0.0);
            } else if difficulty != Difficulty::Peaceful {
                self.food = (self.food - 1).max(0);
            }
        }
    }

    /// Eat: `food += hunger_val` (clamped to 20), then
    /// `saturation += hunger_val * sat_modifier * 2`, clamped to
    /// `[0, food]` — vanilla `FoodStats.addStats` order.
    pub fn eat(&mut self, hunger_val: i32, sat_modifier: f32) {
        self.food = (self.food + hunger_val).clamp(0, 20);
        let gained = hunger_val as f32 * sat_modifier * 2.0;
        self.saturation = (self.saturation + gained).clamp(0.0, self.food as f32);
    }

    /// Sprinting (start and continue) requires food strictly above 6.
    pub fn can_sprint(&self) -> bool {
        self.food > 6
    }

    /// One `FoodStats.onUpdate` tick (Agent 45 bytecode version; no RNG
    /// is involved). Returns an event only on the tick health changes.
    ///
    /// * Peaceful: food forced to 20; heal 1 HP every 20 ticks while
    ///   below max health.
    /// * Natural regen (`regen_enabled`, the `naturalRegeneration`
    ///   gamerule): at food >= 18 and health < max, heal 1 HP every
    ///   80 ticks at +3.0 exhaustion per heal. DISCREPANCY TO VERIFY:
    ///   Agent 42 reported +6.0/HP; Agent 45 bytecode says +3.0 — +3.0 is
    ///   implemented here.
    /// * Starvation: at food <= 0, every 80 ticks apply 1 HP of starve
    ///   damage, floored at Easy 10 / Normal 1 / Hard 0 HP. The timer
    ///   resets on trigger whether or not damage was applied.
    ///
    /// The timer resets whenever neither condition holds, so regen/starve
    /// progress does not survive leaving the food band.
    pub fn on_update_tick(
        &mut self,
        difficulty: Difficulty,
        health: &mut f32,
        max_health: f32,
        regen_enabled: bool,
    ) -> Option<FoodTickEvent> {
        if difficulty == Difficulty::Peaceful {
            self.food = 20;
            if *health < max_health {
                self.food_timer += 1;
                if self.food_timer >= 20 {
                    self.food_timer = 0;
                    let healed = (max_health - *health).min(1.0);
                    *health += healed;
                    return Some(FoodTickEvent::Healed(healed));
                }
            } else {
                self.food_timer = 0;
            }
            return None;
        }

        if regen_enabled && self.food >= 18 && *health < max_health {
            self.food_timer += 1;
            if self.food_timer >= 80 {
                self.food_timer = 0;
                let healed = (max_health - *health).min(1.0);
                *health += healed;
                // DISCREPANCY TO VERIFY (Agent42 +6.0 vs Agent45 +3.0): +3.0.
                self.add_exhaustion(3.0, difficulty);
                return Some(FoodTickEvent::Healed(healed));
            }
            return None;
        }

        if self.food <= 0 {
            self.food_timer += 1;
            if self.food_timer >= 80 {
                self.food_timer = 0;
                let floor = match difficulty {
                    Difficulty::Easy => 10.0,
                    Difficulty::Normal => 1.0,
                    Difficulty::Hard | Difficulty::Peaceful => 0.0,
                };
                if *health > floor {
                    let dmg = (*health - floor).min(1.0);
                    *health -= dmg;
                    return Some(FoodTickEvent::Starved(dmg));
                }
            }
            return None;
        }

        self.food_timer = 0;
        None
    }
}

// ---------------------------------------------------------------------------
// Experience
// ---------------------------------------------------------------------------

/// XP needed to go from `level` to `level + 1` (the XP-bar capacity):
/// `2L+7` for `L<16`, `5L-38` for `16<=L<31`, `9L-158` for `L>=31`.
pub fn xp_cost_next_level(level: u32) -> u32 {
    if level < 16 {
        2 * level + 7
    } else if level < 31 {
        5 * level - 38
    } else {
        9 * level - 158
    }
}

/// Total XP points required to reach `level`, cumulative sum of
/// [`xp_cost_next_level`]. Computed with the vanilla closed-form float
/// polynomials and truncated on cast; the `.5` intermediates are exact
/// in binary floating point (and the exact sums are integers).
pub fn total_points_for_level(level: u32) -> u32 {
    let l = level as f32;
    if level < 17 {
        (l * l + 6.0 * l) as u32
    } else if level < 32 {
        ((5.0 * l * l - 81.0 * l + 720.0) / 2.0) as u32
    } else {
        ((9.0 * l * l - 325.0 * l + 4440.0) / 2.0) as u32
    }
}

/// Inverse of [`total_points_for_level`]: the level reached with
/// `total` points and progress (`0.0..1.0`) toward the next level.
pub fn level_for_points(total: u32) -> (u32, f32) {
    let mut level = 0u32;
    while total_points_for_level(level + 1) <= total {
        level += 1;
    }
    let into_level = total - total_points_for_level(level);
    let cost = xp_cost_next_level(level);
    (level, into_level as f32 / cost as f32)
}

/// Greedy split of an XP amount into orb denominations
/// `{2477, 1237, 617, 307, 149, 73, 37, 17, 7, 3, 1}` (vanilla
/// `EntityXPOrb.getXPSplit`), largest first. The returned values sum
/// to `points`.
pub fn orb_split(points: u32) -> Vec<u32> {
    const DENOMINATIONS: [u32; 11] = [2477, 1237, 617, 307, 149, 73, 37, 17, 7, 3, 1];
    let mut orbs = Vec::new();
    let mut remaining = points;
    while remaining > 0 {
        let denom = DENOMINATIONS
            .iter()
            .copied()
            .find(|d| *d <= remaining)
            .expect("denomination 1 always fits");
        orbs.push(denom);
        remaining -= denom;
    }
    orbs
}

/// XP dropped on death: `min(100, 7 * level)`.
pub fn death_drop_points(level: u32) -> u32 {
    level.saturating_mul(7).min(100)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(health: f32, max_health: f32) -> HealthState {
        let mut s = HealthState::new(max_health);
        s.health = health;
        s
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    // -- Damage pipeline ----------------------------------------------------

    #[test]
    fn armor_20_points_reduces_to_20_percent() {
        let mut s = state(20.0, 20.0);
        let ctx = DamageContext {
            armor_points: 20,
            ..Default::default()
        };
        let landed = apply_damage(
            &mut s,
            10.0,
            &DamageSource::Generic,
            &ctx,
            &mut JavaRandom::new(0),
        );
        // f32: 10 * (1 - 20/25) is 1.9999999, not exactly 2.0.
        assert!(close(landed.expect("hit lands"), 2.0));
        assert!(close(s.health, 18.0));
        assert!(close(s.last_damage, 2.0));
        assert_eq!(s.hurt_resistant_time, 20);
    }

    #[test]
    fn immunity_gate_ignores_weaker_hit_and_bypasses_on_stronger() {
        let mut s = state(100.0, 100.0);
        let ctx = DamageContext::default();
        let mut rng = JavaRandom::new(0);
        assert_eq!(
            apply_damage(&mut s, 10.0, &DamageSource::Generic, &ctx, &mut rng),
            Some(10.0)
        );
        // Equal/weaker raw amount within the window: ignored entirely.
        assert_eq!(
            apply_damage(&mut s, 10.0, &DamageSource::Generic, &ctx, &mut rng),
            None
        );
        assert_eq!(
            apply_damage(&mut s, 5.0, &DamageSource::Generic, &ctx, &mut rng),
            None
        );
        assert!(close(s.health, 90.0));
        // Strictly greater raw amount bypasses the gate.
        assert_eq!(
            apply_damage(&mut s, 11.0, &DamageSource::Generic, &ctx, &mut rng),
            Some(11.0)
        );
        assert!(close(s.health, 79.0));
        assert!(close(s.last_damage, 11.0));
    }

    #[test]
    fn gate_open_after_window_expires() {
        let mut s = state(100.0, 100.0);
        let ctx = DamageContext::default();
        let mut rng = JavaRandom::new(0);
        assert_eq!(
            apply_damage(&mut s, 10.0, &DamageSource::Generic, &ctx, &mut rng),
            Some(10.0)
        );
        s.hurt_resistant_time = 10; // gate is `> 10`, so 10 is open
        assert_eq!(
            apply_damage(&mut s, 1.0, &DamageSource::Generic, &ctx, &mut rng),
            Some(1.0)
        );
    }

    #[test]
    fn absorption_drains_first_and_last_damage_is_pre_absorption() {
        let mut s = state(20.0, 20.0);
        s.absorption = 4.0;
        let ctx = DamageContext::default();
        let mut rng = JavaRandom::new(0);
        // Returned amount is post-absorption health loss...
        assert_eq!(
            apply_damage(&mut s, 10.0, &DamageSource::Generic, &ctx, &mut rng),
            Some(6.0)
        );
        assert!(close(s.health, 14.0));
        assert!(close(s.absorption, 0.0));
        // ...but the gate records the pre-absorption 10.0, so a follow-up
        // 7.0 (which exceeds the 6.0 actually lost) is still ignored.
        assert!(close(s.last_damage, 10.0));
        assert_eq!(
            apply_damage(&mut s, 7.0, &DamageSource::Generic, &ctx, &mut rng),
            None
        );
    }

    #[test]
    fn blocking_halves_unblockable_sources_not() {
        let ctx = DamageContext {
            blocking: true,
            ..Default::default()
        };
        let mut rng = JavaRandom::new(0);

        let mut s = state(20.0, 20.0);
        assert_eq!(
            apply_damage(&mut s, 10.0, &DamageSource::Player, &ctx, &mut rng),
            Some(5.0)
        );

        let mut s = state(20.0, 20.0);
        assert_eq!(
            apply_damage(&mut s, 10.0, &DamageSource::Fall, &ctx, &mut rng),
            Some(10.0)
        );

        let mut s = state(20.0, 20.0);
        assert_eq!(
            apply_damage(&mut s, 10.0, &DamageSource::Magic, &ctx, &mut rng),
            Some(10.0)
        );
    }

    #[test]
    fn resistance_applies_to_armor_bypassing_sources() {
        // Magic bypasses armor (20 pts would give x0.2) but Resistance I
        // still applies: x0.8.
        let mut s = state(20.0, 20.0);
        let ctx = DamageContext {
            armor_points: 20,
            resistance_level: 1,
            ..Default::default()
        };
        assert_eq!(
            apply_damage(
                &mut s,
                10.0,
                &DamageSource::Magic,
                &ctx,
                &mut JavaRandom::new(0)
            ),
            Some(8.0)
        );

        // Resistance V fully mitigates: Some(0.0), no state change.
        let mut s = state(20.0, 20.0);
        let ctx = DamageContext {
            resistance_level: 5,
            ..Default::default()
        };
        assert_eq!(
            apply_damage(
                &mut s,
                10.0,
                &DamageSource::Magic,
                &ctx,
                &mut JavaRandom::new(0)
            ),
            Some(0.0)
        );
        assert!(close(s.health, 20.0));
        assert_eq!(s.hurt_resistant_time, 0);
    }

    #[test]
    fn out_of_world_is_absolute_and_consumes_no_epf_roll() {
        let mut s = state(20.0, 20.0);
        let ctx = DamageContext {
            armor_points: 20,
            epf_total: 20,
            resistance_level: 5,
            blocking: true,
            epf_roll: 0,
        };
        let mut rng = JavaRandom::new(123);
        let mut reference = JavaRandom::new(123);
        assert_eq!(
            apply_damage(&mut s, 10.0, &DamageSource::OutOfWorld, &ctx, &mut rng),
            Some(10.0)
        );
        assert_eq!(rng.next_int(), reference.next_int());
        assert!(DamageSource::OutOfWorld.is_absolute());
        assert!(DamageSource::OutOfWorld.bypasses_armor());
    }

    #[test]
    fn starve_drown_inwall_bypass_armor_behavioral_flags() {
        // Pinned choice per module docs (vanilla flags; Agent42 §10.3
        // discrepancy): all three bypass armor.
        for src in [
            DamageSource::Starve,
            DamageSource::Drown,
            DamageSource::InWall,
        ] {
            assert!(src.bypasses_armor(), "{src:?}");
            assert!(!src.is_absolute(), "{src:?}");
            let mut s = state(20.0, 20.0);
            let ctx = DamageContext {
                armor_points: 20,
                ..Default::default()
            };
            assert_eq!(
                apply_damage(&mut s, 10.0, &src, &ctx, &mut JavaRandom::new(0)),
                Some(10.0)
            );
        }
    }

    #[test]
    fn epf_roll_bounds_seeded_and_exactly_one_roll_consumed() {
        // total 20 -> roll in [10, 20] via next_int_bound(11).
        // For several seeds: verify damage matches the manual roll and
        // that the stream advanced by exactly one next_int_bound(11).
        for seed in [0i64, 1, 42, 12345, -7] {
            let mut expected_rng = JavaRandom::new(seed);
            let roll = expected_rng.next_int_bound(11);
            let expected_next = expected_rng.next_int();

            let mut s = state(100.0, 100.0);
            let ctx = DamageContext {
                epf_total: 20,
                ..Default::default()
            };
            let mut rng = JavaRandom::new(seed);
            let landed = apply_damage(&mut s, 10.0, &DamageSource::Generic, &ctx, &mut rng)
                .expect("hit lands");
            let expected = 10.0 * (1.0 - (10 + roll) as f32 / 25.0);
            assert!(
                close(landed, expected),
                "seed {seed}: {landed} vs {expected}"
            );
            assert!((2.0 - 1e-4..=6.0 + 1e-4).contains(&landed));
            assert_eq!(rng.next_int(), expected_next, "seed {seed}");
        }

        // Bounds sweep over many seeds (fresh state each hit).
        for seed in 0..200i64 {
            let mut s = state(100.0, 100.0);
            let ctx = DamageContext {
                epf_total: 20,
                ..Default::default()
            };
            let landed = apply_damage(
                &mut s,
                10.0,
                &DamageSource::Generic,
                &ctx,
                &mut JavaRandom::new(seed),
            )
            .expect("hit lands");
            assert!((2.0 - 1e-4..=6.0 + 1e-4).contains(&landed), "seed {seed}");
        }
    }

    #[test]
    fn epf_injected_roll_clamped_and_rng_untouched() {
        // Injected 20 with total 20: x(1 - 20/25) = x0.2, no RNG consumed.
        let mut s = state(100.0, 100.0);
        let ctx = DamageContext {
            epf_total: 20,
            epf_roll: 20,
            ..Default::default()
        };
        let mut rng = JavaRandom::new(99);
        let mut reference = JavaRandom::new(99);
        let landed =
            apply_damage(&mut s, 10.0, &DamageSource::Generic, &ctx, &mut rng).expect("hit lands");
        assert!(close(landed, 2.0)); // f32: 1.9999999
        assert_eq!(rng.next_int(), reference.next_int());

        // Injected below the floor (10 for total 20) clamps up to 10: x0.6.
        let mut s = state(100.0, 100.0);
        let ctx = DamageContext {
            epf_total: 20,
            epf_roll: 1,
            ..Default::default()
        };
        assert_eq!(
            apply_damage(&mut s, 10.0, &DamageSource::Generic, &ctx, &mut rng),
            Some(6.0)
        );
    }

    #[test]
    fn epf_helper_table_and_applicability() {
        use DamageSource as D;
        use ProtectionKind as P;
        // Per-level table.
        assert_eq!(P::Protection.epf_per_level(), 1);
        assert_eq!(P::FireProtection.epf_per_level(), 2);
        assert_eq!(P::BlastProtection.epf_per_level(), 2);
        assert_eq!(P::ProjectileProtection.epf_per_level(), 2);
        assert_eq!(P::FeatherFalling.epf_per_level(), 3);
        // Protection applies to armor-respecting sources only.
        assert_eq!(epf_for_level(P::Protection, 3, &D::Player), 3);
        assert_eq!(epf_for_level(P::Protection, 3, &D::Explosion), 3);
        assert_eq!(epf_for_level(P::Protection, 3, &D::Fall), 0);
        assert_eq!(epf_for_level(P::Protection, 3, &D::Magic), 0);
        // Feather Falling: Fall only.
        assert_eq!(epf_for_level(P::FeatherFalling, 4, &D::Fall), 12);
        assert_eq!(epf_for_level(P::FeatherFalling, 4, &D::Player), 0);
        // Fire / Blast / Projectile kinds.
        assert_eq!(epf_for_level(P::FireProtection, 2, &D::Lava), 4);
        assert_eq!(epf_for_level(P::FireProtection, 2, &D::InFire), 4);
        assert_eq!(epf_for_level(P::FireProtection, 2, &D::OnFire), 4);
        assert_eq!(epf_for_level(P::FireProtection, 2, &D::Player), 0);
        assert_eq!(epf_for_level(P::BlastProtection, 2, &D::Explosion), 4);
        assert_eq!(epf_for_level(P::BlastProtection, 2, &D::Player), 0);
        assert_eq!(epf_for_level(P::ProjectileProtection, 3, &D::Arrow), 6);
        assert_eq!(epf_for_level(P::ProjectileProtection, 1, &D::Fireball), 2);
        assert_eq!(epf_for_level(P::ProjectileProtection, 1, &D::Generic), 0);
        // Fireball is a projectile, not fire-flagged (pinned above).
        assert!(D::Fireball.is_projectile() && !D::Fireball.is_fire());
        assert!(D::Explosion.is_explosion() && !D::Explosion.is_projectile());
    }

    #[test]
    fn fall_damage_base_before_epf_and_armor_bypass() {
        // 23 blocks with Jump Boost III: 23 - 3 - 3 = 17 base damage.
        assert!(close(fall_damage_amount(23.0, 3), 17.0));
        // A plain 20-block fall is also 17 (20 - 3).
        assert!(close(fall_damage_amount(20.0, 0), 17.0));
        assert!(close(fall_damage_amount(3.0, 0), 0.0));
        assert!(close(fall_damage_amount(1.0, 0), 0.0));

        // Base 17 before EPF, armor points ignored for Fall.
        let mut s = state(20.0, 20.0);
        let ctx = DamageContext {
            armor_points: 20,
            ..Default::default()
        };
        assert_eq!(
            apply_damage(
                &mut s,
                fall_damage_amount(23.0, 3),
                &DamageSource::Fall,
                &ctx,
                &mut JavaRandom::new(0)
            ),
            Some(17.0)
        );
        assert!(close(s.health, 3.0)); // lethal-ish from full 20 HP

        // Feather Falling IV = EPF 12; injected max roll 12: x(1-12/25).
        let epf = epf_for_level(ProtectionKind::FeatherFalling, 4, &DamageSource::Fall);
        assert_eq!(epf, 12);
        let mut s = state(20.0, 20.0);
        let ctx = DamageContext {
            armor_points: 20,
            epf_total: epf,
            epf_roll: 12,
            ..Default::default()
        };
        let landed = apply_damage(
            &mut s,
            fall_damage_amount(23.0, 3),
            &DamageSource::Fall,
            &ctx,
            &mut JavaRandom::new(0),
        )
        .expect("hit lands");
        assert!(close(landed, 17.0 * (1.0 - 12.0 / 25.0)));
    }

    // -- Hunger ---------------------------------------------------------------

    #[test]
    fn hunger_drains_saturation_before_food() {
        let mut f = FoodState::default(); // food 20, sat 5.0
        f.add_exhaustion(4.0, Difficulty::Normal);
        assert!(close(f.saturation, 4.0) && f.food == 20);
        // 16 more exhaustion = 4 drains: sat 4 -> 0, food untouched.
        f.add_exhaustion(16.0, Difficulty::Normal);
        assert!(close(f.saturation, 0.0) && f.food == 20);
        // Saturation exhausted: next 4.0 drains food.
        f.add_exhaustion(4.0, Difficulty::Normal);
        assert!(close(f.saturation, 0.0) && f.food == 19);
        f.add_exhaustion(8.0, Difficulty::Normal);
        assert_eq!(f.food, 17);
        assert!(close(f.exhaustion, 0.0));
    }

    #[test]
    fn hunger_loop_drains_multiple_steps_in_one_call() {
        let mut f = FoodState::new(20, 2.0);
        // 20.0 = 5 steps: sat 2 -> 0 (2 steps), then food 20 -> 17.
        f.add_exhaustion(20.0, Difficulty::Normal);
        assert!(close(f.saturation, 0.0));
        assert_eq!(f.food, 17);
    }

    #[test]
    fn peaceful_exhaustion_never_drains_food() {
        let mut f = FoodState::new(20, 0.0);
        f.add_exhaustion(40.0, Difficulty::Peaceful);
        assert_eq!(f.food, 20);
        assert!(close(f.saturation, 0.0));
    }

    #[test]
    fn eat_caps_food_and_saturation() {
        let mut f = FoodState::new(10, 0.0);
        f.eat(6, 0.6); // food 16, sat += 6 * 0.6 * 2 = 7.2
        assert_eq!(f.food, 16);
        assert!(close(f.saturation, 7.2));
        f.eat(20, 1.0); // food clamps 20, sat clamps to food level 20
        assert_eq!(f.food, 20);
        assert!(close(f.saturation, 20.0));
    }

    #[test]
    fn sprint_requires_food_above_6() {
        assert!(!FoodState::new(6, 0.0).can_sprint());
        assert!(FoodState::new(7, 0.0).can_sprint());
        assert!(FoodState::default().can_sprint());
    }

    #[test]
    fn natural_regen_heals_1_per_80_ticks_at_plus_3_exhaustion() {
        // Agent45 value +3.0 (DISCREPANCY TO VERIFY vs Agent42 +6.0).
        let mut f = FoodState::new(20, 5.0);
        let mut hp = 10.0f32;
        for _ in 0..79 {
            assert_eq!(
                f.on_update_tick(Difficulty::Normal, &mut hp, 20.0, true),
                None
            );
        }
        assert!(close(hp, 10.0));
        assert_eq!(
            f.on_update_tick(Difficulty::Normal, &mut hp, 20.0, true),
            Some(FoodTickEvent::Healed(1.0))
        );
        assert!(close(hp, 11.0));
        assert!(close(f.exhaustion, 3.0));
        assert_eq!(f.food_timer, 0);

        // Second heal: exhaustion 3 + 3 = 6 -> one loop drain (sat -1).
        for _ in 0..80 {
            let _ = f.on_update_tick(Difficulty::Normal, &mut hp, 20.0, true);
        }
        assert!(close(hp, 12.0));
        assert!(close(f.saturation, 4.0));
        assert!(close(f.exhaustion, 2.0));
    }

    #[test]
    fn regen_requires_food_18_and_gamerule() {
        let mut f = FoodState::new(17, 5.0);
        let mut hp = 10.0f32;
        for _ in 0..80 {
            assert_eq!(
                f.on_update_tick(Difficulty::Normal, &mut hp, 20.0, true),
                None
            );
        }
        assert!(close(hp, 10.0));

        let mut f = FoodState::new(20, 5.0);
        let mut hp = 10.0f32;
        for _ in 0..80 {
            assert_eq!(
                f.on_update_tick(Difficulty::Normal, &mut hp, 20.0, false),
                None
            );
        }
        assert!(close(hp, 10.0));
    }

    #[test]
    fn peaceful_heals_1_per_20_ticks_and_refills_food() {
        let mut f = FoodState::new(0, 0.0);
        let mut hp = 10.0f32;
        for _ in 0..19 {
            assert_eq!(
                f.on_update_tick(Difficulty::Peaceful, &mut hp, 20.0, true),
                None
            );
        }
        assert!(close(hp, 10.0));
        assert_eq!(f.food, 20); // forced on peaceful ticks
        assert_eq!(
            f.on_update_tick(Difficulty::Peaceful, &mut hp, 20.0, true),
            Some(FoodTickEvent::Healed(1.0))
        );
        assert!(close(hp, 11.0));
    }

    #[test]
    fn starvation_floors_by_difficulty() {
        // Normal: floor 1 HP, 1 damage per 80 ticks at food 0.
        let mut f = FoodState::new(0, 0.0);
        let mut hp = 10.0f32;
        for _ in 0..79 {
            assert_eq!(
                f.on_update_tick(Difficulty::Normal, &mut hp, 20.0, true),
                None
            );
        }
        assert_eq!(
            f.on_update_tick(Difficulty::Normal, &mut hp, 20.0, true),
            Some(FoodTickEvent::Starved(1.0))
        );
        assert!(close(hp, 9.0));

        // Normal at floor 1: no damage, timer still resets.
        let mut hp = 1.0f32;
        for _ in 0..80 {
            assert_eq!(
                f.on_update_tick(Difficulty::Normal, &mut hp, 20.0, true),
                None
            );
        }
        assert!(close(hp, 1.0));
        assert_eq!(f.food_timer, 0);

        // Easy: floor 10 HP.
        let mut f = FoodState::new(0, 0.0);
        let mut hp = 11.0f32;
        for _ in 0..80 {
            let _ = f.on_update_tick(Difficulty::Easy, &mut hp, 20.0, true);
        }
        assert!(close(hp, 10.0));
        for _ in 0..80 {
            let _ = f.on_update_tick(Difficulty::Easy, &mut hp, 20.0, true);
        }
        assert!(close(hp, 10.0));

        // Hard: floor 0 HP (starve can kill).
        let mut f = FoodState::new(0, 0.0);
        let mut hp = 1.0f32;
        for _ in 0..80 {
            let _ = f.on_update_tick(Difficulty::Hard, &mut hp, 20.0, true);
        }
        assert!(close(hp, 0.0));
    }

    // -- XP -------------------------------------------------------------------

    #[test]
    fn xp_cost_piecewise_boundaries() {
        assert_eq!(xp_cost_next_level(0), 7);
        assert_eq!(xp_cost_next_level(15), 37); // 2*15+7
        assert_eq!(xp_cost_next_level(16), 42); // 5*16-38
        assert_eq!(xp_cost_next_level(30), 112); // 5*30-38
        assert_eq!(xp_cost_next_level(31), 121); // 9*31-158
        assert_eq!(xp_cost_next_level(32), 130); // 9*32-158
    }

    #[test]
    fn xp_total_points_piecewise() {
        assert_eq!(total_points_for_level(0), 0);
        assert_eq!(total_points_for_level(1), 7);
        assert_eq!(total_points_for_level(15), 315);
        assert_eq!(total_points_for_level(16), 352);
        assert_eq!(total_points_for_level(17), 394); // 352 + 42
        assert_eq!(total_points_for_level(30), 1395);
        assert_eq!(total_points_for_level(31), 1507); // 1395 + 112
        assert_eq!(total_points_for_level(32), 1628); // 1507 + 121
                                                      // Consistency: total(L+1) - total(L) == cost(L) across regimes.
        for l in 0..64u32 {
            assert_eq!(
                total_points_for_level(l + 1) - total_points_for_level(l),
                xp_cost_next_level(l),
                "level {l}"
            );
        }
    }

    #[test]
    fn xp_level_for_points_inverse() {
        assert_eq!(level_for_points(0), (0, 0.0));
        assert_eq!(level_for_points(7), (1, 0.0));
        assert_eq!(level_for_points(352), (16, 0.0));
        // Halfway through level 16 -> 17 (cost 42): 21 points in.
        let (level, progress) = level_for_points(352 + 21);
        assert_eq!(level, 16);
        assert!(close(progress, 0.5));
        assert_eq!(level_for_points(1395), (30, 0.0));
        for l in [0u32, 1, 15, 16, 17, 30, 31, 50, 100] {
            assert_eq!(level_for_points(total_points_for_level(l)), (l, 0.0));
        }
    }

    #[test]
    fn orb_split_greedy_denominations() {
        assert_eq!(orb_split(100), vec![73, 17, 7, 3]);
        assert_eq!(orb_split(0), Vec::<u32>::new());
        assert_eq!(orb_split(2477), vec![2477]);
        assert_eq!(orb_split(2478), vec![2477, 1]);
        assert_eq!(orb_split(3), vec![3]);
        assert_eq!(orb_split(2), vec![1, 1]);
        for points in [1u32, 42, 100, 1000, 1395, 1628, 10_000, 1_000_000] {
            let orbs = orb_split(points);
            assert_eq!(orbs.iter().sum::<u32>(), points, "points {points}");
            assert!(
                orbs.windows(2).all(|w| w[0] >= w[1]),
                "descending for {points}"
            );
        }
    }

    #[test]
    fn death_drop_points_capped_at_100() {
        assert_eq!(death_drop_points(0), 0);
        assert_eq!(death_drop_points(10), 70);
        assert_eq!(death_drop_points(14), 98);
        assert_eq!(death_drop_points(15), 100); // 105 capped
        assert_eq!(death_drop_points(100), 100);
    }
}
