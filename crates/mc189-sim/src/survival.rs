//! Survival mechanics for Minecraft 1.8.9: health/damage pipeline, hunger
//! (`FoodStats`), and experience points. Formulas follow the
//! combat/survival notes, with the bytecode correction on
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
//! * **Starve / Drown / InWall armor bypass (discrepancy):**
//!   The available notes do not assign armor-bypass flags to
//!   these three sources. Vanilla 1.8.9 `DamageSource` sets
//!   `damageBypassesArmor` on all three, so `bypasses_armor()` returns
//!   `true` for them here (which also makes them unblockable under the
//!   pipeline rule above). If the bypass reading was
//!   intended instead (flag `false`, armor ignored elsewhere), flipping
//!   these three arms of `bypasses_armor` is the single change needed.
//! * **Regeneration exhaustion:** one reading reported
//!   `+6.0` exhaustion per HP regenerated; the bytecode-level read
//!   of `FoodStats` says `+3.0`. **DISCREPANCY TO VERIFY** — this module
//!   implements the bytecode value (`3.0`).
//!
//! # Eating (1.8.9 `ItemFood` + `EntityPlayer` use timer)
//!
//! Food data lives here because the registry crate has no food fields yet
//! (`mc189-registry` `ItemDef` is only `{id, name, lang_key}` and its
//! `ITEMS` table is an empty stub — gap noted for a later work; do not
//! edit the registry from here). [`FOOD_TABLE`] / [`food_def_for`]
//! are the authoritative 1.8.9 `Item`/`ItemFood` constructor values
//! (`heal_amount`, `saturation_modifier`, `is_wolf_food`) with
//! per-effect rolls; saturation *points* gained on eating are
//! `heal * saturation_modifier * 2` (see [`FoodState::eat`]).
//!
//! Eating action: [`start_eat`] / [`start_eating`] begin a 32-tick use
//! (vanilla `ItemFood.onItemRightClick` sets the in-use timer to 32 via
//! `getMaxItemUseDuration` when `always_edible || food_level < 20`).
//! [`tick_eating`] advances it one tick per call and returns an
//! [`EatOutcome`]; on the 32nd tick it applies stats via
//! [`FoodState::eat`] (reused exactly), rolls on-eaten effects (one
//! `JavaRandom::next_float` per chance < 1.0 effect, in table order —
//! the same injected-RNG convention as [`apply_damage`]), decrements
//! the held stack by one (empty → slot cleared) and reports any
//! container item (bowl 281 for soups — NOT bucket 325). Switching the
//! held stack (different id/damage or empty) cancels with no
//! consumption; releasing use cancels via [`cancel_eating`].
//! **Damage does not cancel eating in 1.8.9** — `apply_damage` never
//! touches [`EatingState`], so an integrator may interleave damage and
//! eating ticks freely (pinned by test).
//!
//! Integrator (`play.rs`) touchpoints: track RMB hold;
//! on press edge call [`can_start_eat`] then [`start_eat`] (or the
//! damage-aware [`start_eating`] with the selected stack); each tick
//! while held call `tick_eating` with `&mut inventory.slots[selected]`;
//! on release / hotbar switch call [`cancel_eating`] (tick_eating also
//! auto-cancels if the held-stack identity changed under it); on
//! `EatOutcome::Completed(c)` insert `c.container_return` through
//! `crate::inventory::Inventory::insert_stack_into_inventory` (vanilla
//! `addItemStackToInventory`: merge into existing stacks first, then
//! empty slots) and apply `c.effects` to the player's potion effect
//! list (no effect system exists in this crate yet — effects are data
//! out, not state in). Creative mode: eating still runs the timer in
//! vanilla but consumption is the caller's concern
//! (`gamemode::GameMode::hunger_affects` is false there); gate with it.
//!
//! Cake (block 92 / item 354) is deliberately NOT in [`FOOD_TABLE`]: it
//! is a block interaction (`BlockCake.onBlockActivated`, +2 hunger /
//! 0.2 saturation modifier per slice, 7 slices, instant — no 32-tick
//! use timer). Beetroot (1.9) and dried kelp (1.14) do not exist in
//! 1.8.9 and are excluded. Rabbit ids are 413 (raw) / 414 (cooked) and
//! mutton ids are 423 (raw) / 424 (cooked) — per vanilla and this
//! repo's smelt map (`inventory::SMELT_MAP`); a brief listing
//! 411/412 and 424/425 for these is off by one/two and not followed.

use mc189_java_math::JavaRandom;

use crate::inventory::ItemStack;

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
    /// Drown / InWall: see the module-level discrepancy note.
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
/// floored at `0`. Fractional distances are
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
    /// rather than vanilla's single-step per call.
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

    /// One `FoodStats.onUpdate` tick (bytecode version; no RNG
    /// is involved). Returns an event only on the tick health changes.
    ///
    /// * Peaceful: food forced to 20; heal 1 HP every 20 ticks while
    ///   below max health.
    /// * Natural regen (`regen_enabled`, the `naturalRegeneration`
    ///   gamerule): at food >= 18 and health < max, heal 1 HP every
    ///   80 ticks at +3.0 exhaustion per heal. DISCREPANCY TO VERIFY:
    ///   One reading reported +6.0/HP; bytecode says +3.0 — +3.0 is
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
                // DISCREPANCY TO VERIFY (+6.0 vs +3.0): +3.0.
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
// Food data (1.8.9 ItemFood table) + eating action state machine
// ---------------------------------------------------------------------------

/// Vanilla 1.8.9 use duration for food, in ticks (`ItemFood` /
/// `Item.getMaxItemUseDuration` default use = 32 ticks = 1.6 s).
/// Confidence: **HIGH**.
pub const EAT_DURATION_TICKS: u32 = 32;

/// Potion-effect kinds a food can apply on being eaten. There is no
/// effect-duration system in this crate yet, so eating *reports* the
/// rolled effects ([`AppliedFoodEffect`]) and the integrator stores
/// them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FoodEffectKind {
    Hunger,
    Poison,
    Nausea,
    Regeneration,
    Absorption,
    Resistance,
    FireResistance,
}

/// One on-eaten effect definition: what is applied, with what
/// `chance` (0.0..=1.0; >= 1.0 always applies and consumes no RNG),
/// for `duration_ticks` at vanilla amplifier (0 = level I).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FoodEffectDef {
    pub kind: FoodEffectKind,
    pub chance: f32,
    pub duration_ticks: u32,
    pub amplifier: u8,
}

/// An effect that actually rolled on completion of eating.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AppliedFoodEffect {
    pub kind: FoodEffectKind,
    pub duration_ticks: u32,
    pub amplifier: u8,
}

/// One authoritative 1.8.9 food row (`ItemFood(heal, saturation_mod,
/// is_wolf_food)` registration + `setAlwaysEdible()` where present).
/// Ids are numeric `u16` item ids, matching `inventory::ItemStack::id`.
///
/// `damage: None` matches any stack damage; `Some(d)` matches only
/// that damage (fish variants 349/350, golden apple 322). Saturation
/// *points* gained are `heal * saturation_modifier * 2.0`
/// ([`FoodDef::saturation_gain`]) — the table is stored in vanilla
/// `(heal, saturation_modifier)` form, so the `(heal, saturation_abs)`
/// pairs are e.g. steak `(8, 12.8)` and apple `(4, 2.4)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FoodDef {
    pub id: u16,
    pub damage: Option<u16>,
    pub name: &'static str,
    /// Hunger/food levels restored (vanilla `heal_amount`).
    pub heal: i32,
    pub saturation_modifier: f32,
    pub wolf_food: bool,
    /// Vanilla `setAlwaysEdible()`: may be eaten at food level 20.
    pub always_eat: bool,
    /// Container item returned after eating (bowl 281 for soups).
    pub container: Option<u16>,
    pub effects: &'static [FoodEffectDef],
}

impl FoodDef {
    /// Saturation points restored by [`FoodState::eat`]:
    /// `heal * saturation_modifier * 2` (before the food-level cap).
    pub const fn saturation_gain(&self) -> f32 {
        self.heal as f32 * self.saturation_modifier * 2.0
    }

    /// Alias for [`FoodDef::saturation_gain`] in `(heal, sat_abs)`
    /// table-reading terms.
    pub const fn saturation_restored(&self) -> f32 {
        self.saturation_gain()
    }
}

const fn fx(
    kind: FoodEffectKind,
    chance: f32,
    duration_ticks: u32,
    amplifier: u8,
) -> FoodEffectDef {
    FoodEffectDef {
        kind,
        chance,
        duration_ticks,
        amplifier,
    }
}

// Raw-meat hunger rolls: 80% / 30 s (600 ticks). Confidence: MEDIUM
// (values from 1.8.9-era wiki/registrations; table is the single
// place to correct if a byte-level read disagrees).
const FX_RAW_MEAT_HUNGER: &[FoodEffectDef] = &[fx(FoodEffectKind::Hunger, 0.8, 600, 0)];
const FX_ROTTEN_FLESH: &[FoodEffectDef] = &[fx(FoodEffectKind::Hunger, 0.8, 600, 0)];
const FX_RAW_CHICKEN: &[FoodEffectDef] = &[fx(FoodEffectKind::Hunger, 0.3, 600, 0)];
const FX_POISON_60: &[FoodEffectDef] = &[fx(FoodEffectKind::Poison, 0.6, 100, 0)];
const FX_SPIDER_EYE: &[FoodEffectDef] = &[fx(FoodEffectKind::Poison, 1.0, 100, 0)];
const FX_PUFFERFISH: &[FoodEffectDef] = &[
    // Poison III (amplifier 2) 60 ticks; hunger/nausea 300 ticks.
    fx(FoodEffectKind::Poison, 1.0, 60, 2),
    fx(FoodEffectKind::Hunger, 1.0, 300, 0),
    fx(FoodEffectKind::Nausea, 1.0, 300, 0),
];
const FX_GOLDEN_APPLE: &[FoodEffectDef] = &[
    fx(FoodEffectKind::Regeneration, 1.0, 100, 1),
    fx(FoodEffectKind::Absorption, 1.0, 2400, 0),
];
const FX_ENCHANTED_GOLDEN_APPLE: &[FoodEffectDef] = &[
    fx(FoodEffectKind::Regeneration, 1.0, 600, 1),
    fx(FoodEffectKind::Resistance, 1.0, 6000, 0),
    fx(FoodEffectKind::FireResistance, 1.0, 6000, 0),
    fx(FoodEffectKind::Absorption, 1.0, 2400, 3),
];
const FX_NONE: &[FoodEffectDef] = &[];

/// Authoritative 1.8.9 food table. Confidence per row group:
/// **HIGH** for the classic rows (apple 260: 4/0.3; bread 297: 5/0.6;
/// mushroom stew 282: 6/0.6 + bowl; raw porkchop 319: 3/0.3 wolf,
/// cooked 320: 8/0.8; steak 364: 8/0.8; cookie 357: 2/0.1; melon
/// slice 360: 2/0.3; carrot 391: 3/0.6; potato 392: 1/0.6, baked 393:
/// 5/0.6; golden carrot 396: 6/1.2; pumpkin pie 400: 8/0.3; rotten
/// flesh 367: 4/0.8 wolf; golden apples 322 always-edible 4/1.2).
/// **MEDIUM** for fish damage variants (349/350), poisonous potato
/// 394 presence/values, raw-meat hunger rolls (0.8/600), cooked
/// mutton/rabbit rows, and rabbit stew's id 713 (heal 10/0.6 + bowl
/// is the confident part). **LOW** for pufferfish effect durations.
/// Saturation pairs `(heal, saturation_abs)` implied by the
/// `(heal, saturation_modifier)` rows below: apple (4,2.4), stew
/// (6,7.2), bread (5,6.0), raw pork/beef (3,1.8), cooked pork/steak
/// (8,12.8), raw chicken (2,1.2), cooked chicken (6,7.2), rotten
/// flesh (4,6.4), melon (2,1.2), carrot (3,3.6), potato (1,1.2),
/// baked potato (5,6.0), cookie (2,0.4), golden apple (4,9.6),
/// pumpkin pie (8,4.8), raw rabbit (3,1.8), cooked rabbit (5,6.0),
/// raw mutton (2,1.2), cooked mutton (6,9.6). Cake 354 is excluded
/// (see module docs); there is no beetroot/dried-kelp row in 1.8.9.
pub const FOOD_TABLE: &[FoodDef] = &[
    FoodDef {
        id: 260,
        damage: None,
        name: "apple",
        heal: 4,
        saturation_modifier: 0.3,
        wolf_food: false,
        always_eat: false,
        container: None,
        effects: FX_NONE,
    },
    FoodDef {
        id: 282,
        damage: None,
        name: "mushroom_stew",
        heal: 6,
        saturation_modifier: 0.6,
        wolf_food: false,
        always_eat: false,
        container: Some(281),
        effects: FX_NONE,
    },
    FoodDef {
        id: 297,
        damage: None,
        name: "bread",
        heal: 5,
        saturation_modifier: 0.6,
        wolf_food: false,
        always_eat: false,
        container: None,
        effects: FX_NONE,
    },
    FoodDef {
        id: 319,
        damage: None,
        name: "porkchop",
        heal: 3,
        saturation_modifier: 0.3,
        wolf_food: true,
        always_eat: false,
        container: None,
        effects: FX_RAW_MEAT_HUNGER,
    },
    FoodDef {
        id: 320,
        damage: None,
        name: "cooked_porkchop",
        heal: 8,
        saturation_modifier: 0.8,
        wolf_food: false,
        always_eat: false,
        container: None,
        effects: FX_NONE,
    },
    FoodDef {
        id: 322,
        damage: Some(0),
        name: "golden_apple",
        heal: 4,
        saturation_modifier: 1.2,
        wolf_food: false,
        always_eat: true,
        container: None,
        effects: FX_GOLDEN_APPLE,
    },
    FoodDef {
        id: 322,
        damage: Some(1),
        name: "golden_apple_enchanted",
        heal: 4,
        saturation_modifier: 1.2,
        wolf_food: false,
        always_eat: true,
        container: None,
        effects: FX_ENCHANTED_GOLDEN_APPLE,
    },
    FoodDef {
        id: 349,
        damage: Some(0),
        name: "fish_cod_raw",
        heal: 2,
        saturation_modifier: 0.3,
        wolf_food: true,
        always_eat: false,
        container: None,
        effects: FX_NONE,
    },
    FoodDef {
        id: 349,
        damage: Some(1),
        name: "fish_salmon_raw",
        heal: 2,
        saturation_modifier: 0.3,
        wolf_food: true,
        always_eat: false,
        container: None,
        effects: FX_NONE,
    },
    FoodDef {
        id: 349,
        damage: Some(2),
        name: "fish_clownfish_raw",
        heal: 2,
        saturation_modifier: 0.3,
        wolf_food: true,
        always_eat: false,
        container: None,
        effects: FX_NONE,
    },
    FoodDef {
        id: 349,
        damage: Some(3),
        name: "fish_pufferfish_raw",
        heal: 1,
        saturation_modifier: 0.1,
        wolf_food: true,
        always_eat: false,
        container: None,
        effects: FX_PUFFERFISH,
    },
    FoodDef {
        id: 350,
        damage: Some(0),
        name: "fish_cod_cooked",
        heal: 5,
        saturation_modifier: 0.6,
        wolf_food: false,
        always_eat: false,
        container: None,
        effects: FX_NONE,
    },
    FoodDef {
        id: 350,
        damage: Some(1),
        name: "fish_salmon_cooked",
        heal: 5,
        saturation_modifier: 0.6,
        wolf_food: false,
        always_eat: false,
        container: None,
        effects: FX_NONE,
    },
    FoodDef {
        id: 357,
        damage: None,
        name: "cookie",
        heal: 2,
        saturation_modifier: 0.1,
        wolf_food: false,
        always_eat: false,
        container: None,
        effects: FX_NONE,
    },
    FoodDef {
        id: 360,
        damage: None,
        name: "melon_slice",
        heal: 2,
        saturation_modifier: 0.3,
        wolf_food: false,
        always_eat: false,
        container: None,
        effects: FX_NONE,
    },
    FoodDef {
        id: 363,
        damage: None,
        name: "beef_raw",
        heal: 3,
        saturation_modifier: 0.3,
        wolf_food: true,
        always_eat: false,
        container: None,
        effects: FX_RAW_MEAT_HUNGER,
    },
    FoodDef {
        id: 364,
        damage: None,
        name: "steak_cooked_beef",
        heal: 8,
        saturation_modifier: 0.8,
        wolf_food: false,
        always_eat: false,
        container: None,
        effects: FX_NONE,
    },
    FoodDef {
        id: 365,
        damage: None,
        name: "chicken_raw",
        heal: 2,
        saturation_modifier: 0.3,
        wolf_food: true,
        always_eat: false,
        container: None,
        effects: FX_RAW_CHICKEN,
    },
    FoodDef {
        id: 366,
        damage: None,
        name: "chicken_cooked",
        heal: 6,
        saturation_modifier: 0.6,
        wolf_food: false,
        always_eat: false,
        container: None,
        effects: FX_NONE,
    },
    FoodDef {
        id: 367,
        damage: None,
        name: "rotten_flesh",
        heal: 4,
        saturation_modifier: 0.8,
        wolf_food: true,
        always_eat: false,
        container: None,
        effects: FX_ROTTEN_FLESH,
    },
    FoodDef {
        id: 375,
        damage: None,
        name: "spider_eye",
        heal: 2,
        saturation_modifier: 0.8,
        wolf_food: false,
        always_eat: false,
        container: None,
        effects: FX_SPIDER_EYE,
    },
    FoodDef {
        id: 391,
        damage: None,
        name: "carrot",
        heal: 3,
        saturation_modifier: 0.6,
        wolf_food: false,
        always_eat: false,
        container: None,
        effects: FX_NONE,
    },
    FoodDef {
        id: 392,
        damage: None,
        name: "potato",
        heal: 1,
        saturation_modifier: 0.6,
        wolf_food: false,
        always_eat: false,
        container: None,
        effects: FX_POISON_60,
    },
    FoodDef {
        id: 393,
        damage: None,
        name: "baked_potato",
        heal: 5,
        saturation_modifier: 0.6,
        wolf_food: false,
        always_eat: false,
        container: None,
        effects: FX_NONE,
    },
    FoodDef {
        id: 394,
        damage: None,
        name: "poisonous_potato",
        heal: 2,
        saturation_modifier: 0.3,
        wolf_food: false,
        always_eat: false,
        container: None,
        effects: FX_POISON_60,
    },
    FoodDef {
        id: 396,
        damage: None,
        name: "golden_carrot",
        heal: 6,
        saturation_modifier: 1.2,
        wolf_food: false,
        always_eat: false,
        container: None,
        effects: FX_NONE,
    },
    FoodDef {
        id: 400,
        damage: None,
        name: "pumpkin_pie",
        heal: 8,
        saturation_modifier: 0.3,
        wolf_food: false,
        always_eat: false,
        container: None,
        effects: FX_NONE,
    },
    FoodDef {
        id: 413,
        damage: None,
        name: "rabbit_raw",
        heal: 3,
        saturation_modifier: 0.3,
        wolf_food: true,
        always_eat: false,
        container: None,
        effects: FX_RAW_MEAT_HUNGER,
    },
    FoodDef {
        id: 414,
        damage: None,
        name: "rabbit_cooked",
        heal: 5,
        saturation_modifier: 0.6,
        wolf_food: false,
        always_eat: false,
        container: None,
        effects: FX_NONE,
    },
    FoodDef {
        id: 423,
        damage: None,
        name: "mutton_raw",
        heal: 2,
        saturation_modifier: 0.3,
        wolf_food: true,
        always_eat: false,
        container: None,
        effects: FX_RAW_MEAT_HUNGER,
    },
    FoodDef {
        id: 424,
        damage: None,
        name: "mutton_cooked",
        heal: 6,
        saturation_modifier: 0.8,
        wolf_food: false,
        always_eat: false,
        container: None,
        effects: FX_NONE,
    },
    FoodDef {
        id: 713,
        damage: None,
        name: "rabbit_stew",
        heal: 10,
        saturation_modifier: 0.6,
        wolf_food: false,
        always_eat: false,
        container: Some(281),
        effects: FX_NONE,
    },
];

/// Food row for `(id, damage)`: an exact-damage row wins over a
/// wildcard (`damage: None`) row. Unknown ids (and unknown damages
/// of damage-only items such as 322/349) return `None`.
pub fn food_def_for(id: u16, damage: u16) -> Option<&'static FoodDef> {
    FOOD_TABLE
        .iter()
        .find(|d| d.id == id && d.damage == Some(damage))
        .or_else(|| FOOD_TABLE.iter().find(|d| d.id == id && d.damage.is_none()))
}

/// Food row by id alone (damage 0 semantics — the common case).
pub fn food_def_for_id(id: u16) -> Option<&'static FoodDef> {
    food_def_for(id, 0)
}

/// Vanilla gate (`ItemFood.onItemRightClick`): eating may start iff
/// the food is always-edible or the food level is below 20.
pub fn can_eat(def: &FoodDef, food: &FoodState) -> bool {
    def.always_eat || food.food < 20
}

/// Entry point: may eating start for `item_id` (damage 0 row)?
/// True iff the item is a known food and (`always_eat` or hunger < 20).
/// For damage-variant items (349 fish, 322 enchanted golden apple)
/// use [`can_start_eat_with_damage`] or [`start_eating`] on the stack.
pub fn can_start_eat(food: &FoodState, item_id: u16) -> bool {
    can_start_eat_with_damage(food, item_id, 0)
}

/// Damage-aware form of [`can_start_eat`].
pub fn can_start_eat_with_damage(food: &FoodState, item_id: u16, damage: u16) -> bool {
    match food_def_for(item_id, damage) {
        Some(def) => can_eat(def, food),
        None => false,
    }
}

/// Why eating could not start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EatError {
    /// Held stack is empty (`None`, count 0, or id 0).
    EmptyHeldStack,
    /// Held item is not a food in [`FOOD_TABLE`].
    NotFood(u16),
    /// Food level is 20 and the food is not always-edible.
    TooFull,
}

/// In-progress eating action: which item is being eaten and for how
/// many ticks so far (`ticks` counts up to [`EAT_DURATION_TICKS`]).
/// `damage` records the stack damage the eat started with — needed
/// for the damage-variant foods (349 fish types, 322 enchanted golden
/// apple) and to detect a held-stack switch in [`tick_eating`]. The
/// integrator holds this in an `Option` and clears it on
/// completion/cancel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EatingState {
    pub item_id: u16,
    pub ticks: u32,
    pub damage: u16,
}

impl EatingState {
    pub fn new(item_id: u16, damage: u16) -> Self {
        Self {
            item_id,
            ticks: 0,
            damage,
        }
    }

    /// `ticks / 32`, clamped to 1.0 (use-progress for the eat
    /// animation).
    pub fn progress(&self) -> f32 {
        (self.ticks as f32 / EAT_DURATION_TICKS as f32).min(1.0)
    }

    pub fn remaining_ticks(&self) -> u32 {
        EAT_DURATION_TICKS.saturating_sub(self.ticks)
    }
}

/// Entry point: begin eating `item_id` (damage 0 row) if
/// [`can_start_eat`] allows it; `None` otherwise (not food, or too
/// full). Pure validation — no state changes; the integrator stores
/// the returned [`EatingState`] in an `Option`.
pub fn start_eat(food: &FoodState, item_id: u16) -> Option<EatingState> {
    start_eat_with_damage(food, item_id, 0)
}

/// Damage-aware form of [`start_eat`].
pub fn start_eat_with_damage(food: &FoodState, item_id: u16, damage: u16) -> Option<EatingState> {
    if can_start_eat_with_damage(food, item_id, damage) {
        Some(EatingState::new(item_id, damage))
    } else {
        None
    }
}

/// Begin eating the held stack (damage-aware, with a typed error).
/// Pure validation — no state changes; the integrator stores the
/// returned [`EatingState`].
pub fn start_eating(held: &Option<ItemStack>, food: &FoodState) -> Result<EatingState, EatError> {
    let Some(stack) = held.as_ref().filter(|s| !s.is_empty()) else {
        return Err(EatError::EmptyHeldStack);
    };
    let id = stack.id;
    let Some(def) = food_def_for(id, stack.damage) else {
        return Err(EatError::NotFood(id));
    };
    if !can_eat(def, food) {
        return Err(EatError::TooFull);
    }
    Ok(EatingState::new(id, stack.damage))
}

/// Cancel any in-progress eating (use released / slot switched by the
/// integrator's own bookkeeping). Returns true if eating was active.
/// The held stack and food stats are untouched: no consumption.
pub fn cancel_eating(state: &mut Option<EatingState>) -> bool {
    state.take().is_some()
}

/// Why an in-progress eat was aborted (stack untouched, no stats).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EatCancelReason {
    HeldStackChanged,
    HeldStackEmpty,
    StackNoLongerFood,
}

/// Result payload of a completed eat (31 ticks = nothing, tick 32 =
/// this). `heal`/`sat`/`container` are the completed-eat report:
/// `sat` is the saturation points gained before the food-level cap
/// in [`FoodState::eat`] (`heal * saturation_modifier * 2`), and
/// `container` is the container item id (bowl 281 for soups).
/// Applying `container_return` (insert into inventory) and `effects`
/// (potion list) is the integrator's job.
#[derive(Clone, Debug, PartialEq)]
pub struct EatCompletion {
    pub eaten_item: u16,
    pub eaten_damage: u16,
    /// Hunger restored by this food (before the level-20 cap).
    pub heal: i32,
    /// Saturation points gained (before the food-level cap).
    pub sat: f32,
    /// Container item id returned (e.g. bowl 281), if any.
    pub container: Option<u16>,
    /// `container` as a ready-to-insert stack of 1.
    pub container_return: Option<ItemStack>,
    pub effects: Vec<AppliedFoodEffect>,
    /// Count left in the held stack after consuming one (0 = slot
    /// cleared to `None`).
    pub remaining_count: u8,
}

/// One outcome per [`tick_eating`] call.
#[derive(Clone, Debug, PartialEq)]
pub enum EatOutcome {
    /// No eat in progress (`state` was `None`).
    NotEating,
    /// Still eating; stats/stack unchanged.
    InProgress,
    /// Aborted (see reason); `state` cleared, nothing consumed.
    Cancelled(EatCancelReason),
    /// 32nd tick reached: stats applied, one item consumed, effects
    /// rolled (chance effects consume exactly one `next_float` each,
    /// in table order; chance >= 1.0 consumes no RNG).
    Completed(EatCompletion),
}

/// Back-compatible alias for the per-tick outcome enum.
pub type EatingTick = EatOutcome;

/// Advance eating by one tick. `held` is the stack selected for
/// eating (integrator passes `&mut inventory.slots[selected]`).
/// If `held` no longer matches the started item the eat cancels —
/// this is how a hotbar switch mid-eat aborts. Damage taken between
/// ticks never cancels (1.8.9 has no damage interrupt for eating).
pub fn tick_eating(
    state: &mut Option<EatingState>,
    held: &mut Option<ItemStack>,
    food: &mut FoodState,
    rng: &mut JavaRandom,
) -> EatOutcome {
    let Some(mut current) = *state else {
        return EatOutcome::NotEating;
    };
    let Some(stack) = held.as_ref().filter(|s| !s.is_empty()) else {
        *state = None;
        return EatOutcome::Cancelled(EatCancelReason::HeldStackEmpty);
    };
    if stack.id != current.item_id || stack.damage != current.damage {
        *state = None;
        return EatOutcome::Cancelled(EatCancelReason::HeldStackChanged);
    }
    current.ticks += 1;
    if current.ticks < EAT_DURATION_TICKS {
        *state = Some(current);
        return EatOutcome::InProgress;
    }
    let Some(def) = food_def_for(current.item_id, current.damage) else {
        *state = None;
        return EatOutcome::Cancelled(EatCancelReason::StackNoLongerFood);
    };
    food.eat(def.heal, def.saturation_modifier);
    let mut effects = Vec::new();
    for effect in def.effects {
        if effect.chance >= 1.0 || rng.next_float() < effect.chance {
            effects.push(AppliedFoodEffect {
                kind: effect.kind,
                duration_ticks: effect.duration_ticks,
                amplifier: effect.amplifier,
            });
        }
    }
    let remaining_count = match held.as_mut() {
        Some(stack) if stack.count > 1 => {
            stack.count -= 1;
            stack.count
        }
        _ => {
            *held = None;
            0
        }
    };
    *state = None;
    EatOutcome::Completed(EatCompletion {
        eaten_item: current.item_id,
        eaten_damage: current.damage,
        heal: def.heal,
        sat: def.saturation_gain(),
        container: def.container,
        container_return: def.container.map(|c| ItemStack::new(c, 1, 0)),
        effects,
        remaining_count,
    })
}

/// One survival tick against the structured [`HealthState`]: thin
/// adapter over [`FoodState::on_update_tick`] (80-tick regen at
/// food >= 18 with +3.0 exhaustion — bytecode; 80-tick
/// starve at food 0 floored by difficulty; Peaceful refill/heal).
/// Health changes are already applied to `health.health`. Hurt
/// timers are NOT ticked here (the player tick owns them). Gate with
/// `gamemode::GameMode::hunger_affects` / `should_starve` upstream.
pub fn tick_survival(
    food: &mut FoodState,
    health: &mut HealthState,
    difficulty: Difficulty,
    natural_regen: bool,
) -> Option<FoodTickEvent> {
    food.on_update_tick(
        difficulty,
        &mut health.health,
        health.max_health,
        natural_regen,
    )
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

/// First level at which [`total_points_for_level`] saturates to
/// `u32::MAX` in its f32-to-u32 cast: for `L >= 32` the polynomial is
/// `(9L^2 - 325L + 4440)/2`, which crosses the `u32` ceiling
/// (`2^32 - 1`) near `L = sqrt(2*(2^32 - 1)/9) ~= 30893`; under the
/// f32 evaluation it first casts to `u32::MAX` at `L = 30913`
/// (30912 still yields 4,294,961,920). Bounding the search here
/// keeps results below the threshold bit-identical to the unbounded
/// loop and makes `level_for_points(u32::MAX)` terminate at the cap.
const MAX_XP_LEVEL: u32 = 30_913;

/// Inverse of [`total_points_for_level`]: the level reached with
/// `total` points and progress (`0.0..1.0`) toward the next level.
pub fn level_for_points(total: u32) -> (u32, f32) {
    let mut level = 0u32;
    while level < MAX_XP_LEVEL && total_points_for_level(level + 1) <= total {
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
        // Pinned choice per module docs (vanilla flags;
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
        // Bytecode value +3.0 (DISCREPANCY TO VERIFY vs +6.0 reported).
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
    fn xp_level_for_points_saturates_at_cap() {
        // Saturation boundary: level 30912 is still finite/unsaturated,
        // level 30913 is the first cast to u32::MAX.
        assert_eq!(total_points_for_level(30_912), 4_294_961_920);
        assert_eq!(total_points_for_level(30_913), u32::MAX);

        let (level, progress) = level_for_points(u32::MAX);
        assert_eq!(level, 30_913);
        assert!(progress >= 0.0, "progress {progress}");
        assert_eq!(progress, 0.0);

        // Just below saturation the unbounded search's result is
        // preserved bit-for-bit: level 30912 with 5374 points into it.
        let below = level_for_points(u32::MAX - 1);
        assert_eq!(below.0, 30_912);
        assert!(close(below.1, 5374.0 / 278_050.0));
        assert_eq!(level_for_points(4_294_961_920), (30_912, 0.0));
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

    // -- Food table + eating --------------------------------------------------

    fn held(id: u16, count: u8, damage: u16) -> Option<ItemStack> {
        Some(ItemStack::new(id, count, damage))
    }

    /// Drive a fresh eat to completion through `tick_eating`.
    fn eat_fully(
        held_stack: &mut Option<ItemStack>,
        food: &mut FoodState,
        rng: &mut JavaRandom,
    ) -> EatOutcome {
        let mut state = Some(start_eating(held_stack, food).expect("eat starts"));
        let mut last = EatOutcome::NotEating;
        for _ in 0..EAT_DURATION_TICKS {
            last = tick_eating(&mut state, held_stack, food, rng);
        }
        last
    }

    #[test]
    fn food_table_spot_values_and_lookup() {
        let d = |id: u16, dmg: u16| food_def_for(id, dmg).expect("food");
        let apple = d(260, 0);
        assert_eq!((apple.heal, apple.name), (4, "apple"));
        assert!(close(apple.saturation_gain(), 2.4)); // 4 * 0.3 * 2
        let bread = d(297, 0);
        assert_eq!(bread.heal, 5);
        assert!(close(bread.saturation_gain(), 6.0)); // 5 * 0.6 * 2
        let steak = d(364, 0);
        assert_eq!(steak.heal, 8);
        assert!(close(steak.saturation_gain(), 12.8)); // 8 * 0.8 * 2
        let stew = d(282, 0);
        assert_eq!(stew.heal, 6);
        assert_eq!(stew.container, Some(281)); // bowl 281 (bucket is 325)
        let flesh = d(367, 0);
        assert!(flesh.wolf_food && close(flesh.saturation_gain(), 6.4));
        assert_eq!(flesh.effects.len(), 1);
        assert_eq!(flesh.effects[0].kind, FoodEffectKind::Hunger);
        assert!(close(flesh.effects[0].chance, 0.8));
        assert_eq!(flesh.effects[0].duration_ticks, 600);
        assert!(d(322, 0).always_eat && d(322, 1).always_eat);
        assert_eq!(d(322, 0).effects[0].kind, FoodEffectKind::Regeneration);
        assert!(d(319, 0).wolf_food && d(363, 0).wolf_food);
        assert!(!d(320, 0).wolf_food && !d(364, 0).wolf_food);
        assert_eq!(d(391, 0).name, "carrot");
        assert_eq!(d(396, 0).heal, 6); // golden carrot
                                       // Exact-damage rows beat wildcards; unknown damage/id -> None.
        assert_eq!(d(349, 3).name, "fish_pufferfish_raw");
        assert_eq!(d(349, 3).heal, 1);
        assert!(food_def_for(322, 2).is_none());
        assert!(food_def_for(1, 0).is_none()); // stone: not food
        assert!(food_def_for_id(260).is_some());
    }

    #[test]
    fn eat_apple_at_hunger_10_hand_computed() {
        let mut food = FoodState::new(10, 0.0);
        let mut stack = held(260, 3, 0);
        let mut rng = JavaRandom::new(7);
        let mut state = Some(start_eating(&stack, &food).expect("starts"));
        // 31 ticks: no stats, no consumption.
        for _ in 0..31 {
            assert_eq!(
                tick_eating(&mut state, &mut stack, &mut food, &mut rng),
                EatOutcome::InProgress
            );
        }
        assert_eq!(food.food, 10);
        assert!(close(food.saturation, 0.0));
        assert_eq!(stack.as_ref().map(|s| s.count), Some(3));
        // 32nd tick completes: food 10+4=14, sat += 4*0.3*2 = 2.4.
        match tick_eating(&mut state, &mut stack, &mut food, &mut rng) {
            EatOutcome::Completed(out) => {
                assert_eq!(out.eaten_item, 260);
                assert_eq!(out.remaining_count, 2);
                assert_eq!(out.container_return, None);
                assert!(out.effects.is_empty());
            }
            other => panic!("expected Completed, got {other:?}"),
        }
        assert_eq!(food.food, 14);
        assert!(close(food.saturation, 2.4));
        assert_eq!(stack.as_ref().map(|s| s.count), Some(2));
        assert!(state.is_none());
    }

    #[test]
    fn full_hunger_refusal_unless_always_edible() {
        let full = FoodState::new(20, 0.0);
        let apples = held(260, 1, 0);
        assert_eq!(start_eating(&apples, &full), Err(EatError::TooFull));
        // Golden apple is always-edible: starts at 20, completes,
        // food clamps at 20 and sat = 4*1.2*2 = 9.6 (start sat 0).
        let mut food = FoodState::new(20, 0.0);
        let mut ga = held(322, 1, 0);
        let mut rng = JavaRandom::new(3);
        match eat_fully(&mut ga, &mut food, &mut rng) {
            EatOutcome::Completed(out) => {
                assert_eq!(out.effects.len(), 2);
                assert_eq!(out.effects[0].kind, FoodEffectKind::Regeneration);
                assert_eq!(out.effects[0].amplifier, 1);
                assert_eq!(out.effects[1].kind, FoodEffectKind::Absorption);
            }
            other => panic!("expected Completed, got {other:?}"),
        }
        assert_eq!(food.food, 20);
        assert!(close(food.saturation, 9.6));
        // 19 is below full: ordinary food starts again.
        let almost = FoodState::new(19, 0.0);
        assert!(start_eating(&apples, &almost).is_ok());
    }

    #[test]
    fn eat_last_item_removes_stack_and_stew_returns_bowl() {
        let mut food = FoodState::new(10, 0.0);
        let mut rng = JavaRandom::new(11);
        let mut stew = held(282, 1, 0);
        match eat_fully(&mut stew, &mut food, &mut rng) {
            EatOutcome::Completed(out) => {
                assert_eq!(out.remaining_count, 0);
                assert_eq!(out.container_return, held(281, 1, 0));
            }
            other => panic!("expected Completed, got {other:?}"),
        }
        assert_eq!(stew, None); // emptied slot cleared
        assert_eq!(food.food, 16); // 10 + 6
        assert!(close(food.saturation, 7.2)); // 6 * 0.6 * 2

        // Stack of 2: one remains, bowl still returned.
        let mut food2 = FoodState::new(0, 0.0);
        let mut stew2 = held(282, 2, 0);
        match eat_fully(&mut stew2, &mut food2, &mut rng) {
            EatOutcome::Completed(out) => {
                assert_eq!(out.remaining_count, 1);
                assert_eq!(out.container_return, held(281, 1, 0));
            }
            other => panic!("expected Completed, got {other:?}"),
        }
        assert_eq!(stew2.as_ref().map(|s| s.count), Some(1));
    }

    #[test]
    fn rotten_flesh_hunger_roll_seeded_and_rng_discipline() {
        // Sweep seeds: effect iff the single rolled float < 0.8, and
        // exactly one next_float is consumed by the roll.
        let mut saw_hit = false;
        let mut saw_miss = false;
        for seed in 0..200i64 {
            // Vary stream position too: the first next_float of
            // sequential small JavaRandom seeds clusters below 0.8
            // (the LCG's top bits barely move with the low seed bits).
            let skip = (seed % 23) as usize;
            let mut probe = JavaRandom::new(seed);
            for _ in 0..skip {
                probe.next_int();
            }
            let expected_hit = probe.next_float() < 0.8;
            let mut reference = JavaRandom::new(seed);
            for _ in 0..skip {
                reference.next_int();
            }
            let _ = reference.next_float();
            let expected_next = reference.next_int();

            let mut food = FoodState::new(10, 0.0);
            let mut stack = held(367, 1, 0);
            let mut rng = JavaRandom::new(seed);
            for _ in 0..skip {
                rng.next_int();
            }
            match eat_fully(&mut stack, &mut food, &mut rng) {
                EatOutcome::Completed(out) => {
                    assert_eq!(!out.effects.is_empty(), expected_hit, "seed {seed}");
                    if expected_hit {
                        saw_hit = true;
                        assert_eq!(out.effects[0].kind, FoodEffectKind::Hunger);
                        assert_eq!(out.effects[0].duration_ticks, 600);
                    } else {
                        saw_miss = true;
                    }
                }
                other => panic!("seed {seed}: expected Completed, got {other:?}"),
            }
            assert_eq!(rng.next_int(), expected_next, "seed {seed}");
            assert_eq!(food.food, 14);
            assert!(close(food.saturation, 6.4)); // 4 * 0.8 * 2
        }
        assert!(saw_hit && saw_miss, "sweep must cover both branches");
    }

    #[test]
    fn slot_switch_cancels_but_damage_does_not() {
        // Slot switch: held stack identity changes mid-eat.
        let mut food = FoodState::new(10, 0.0);
        let mut rng = JavaRandom::new(5);
        let mut stack = held(260, 2, 0);
        let mut state = Some(start_eating(&stack, &food).expect("starts"));
        for _ in 0..10 {
            assert_eq!(
                tick_eating(&mut state, &mut stack, &mut food, &mut rng),
                EatOutcome::InProgress
            );
        }
        stack = held(297, 2, 0); // switched to bread
        assert_eq!(
            tick_eating(&mut state, &mut stack, &mut food, &mut rng),
            EatOutcome::Cancelled(EatCancelReason::HeldStackChanged)
        );
        assert_eq!(food.food, 10);
        assert_eq!(stack.as_ref().map(|s| s.count), Some(2));

        // Damage mid-eat (1.8.9: no interrupt) still completes.
        let mut health = HealthState::new(20.0);
        let mut food2 = FoodState::new(10, 0.0);
        let mut stack2 = held(260, 1, 0);
        let mut state2 = Some(start_eating(&stack2, &food2).expect("starts"));
        for _ in 0..5 {
            let _ = tick_eating(&mut state2, &mut stack2, &mut food2, &mut rng);
        }
        let _ = apply_damage(
            &mut health,
            5.0,
            &DamageSource::Mob,
            &DamageContext::default(),
            &mut rng,
        );
        assert!(close(health.health, 15.0));
        for _ in 0..26 {
            let _ = tick_eating(&mut state2, &mut stack2, &mut food2, &mut rng);
        }
        assert!(state2.is_some()); // 31 ticks in, still eating
        assert!(matches!(
            tick_eating(&mut state2, &mut stack2, &mut food2, &mut rng),
            EatOutcome::Completed(_)
        ));
        assert_eq!(food2.food, 14);
    }

    #[test]
    fn cancel_eating_and_start_errors() {
        let mut food = FoodState::new(10, 0.0);
        let mut rng = JavaRandom::new(9);
        let mut stack = held(260, 1, 0);
        let mut state = Some(start_eating(&stack, &food).expect("starts"));
        for _ in 0..31 {
            let _ = tick_eating(&mut state, &mut stack, &mut food, &mut rng);
        }
        assert!(cancel_eating(&mut state));
        assert!(!cancel_eating(&mut state));
        // Release at tick 31: nothing consumed, later ticks inert.
        assert_eq!(
            tick_eating(&mut state, &mut stack, &mut food, &mut rng),
            EatOutcome::NotEating
        );
        assert_eq!(stack.as_ref().map(|s| s.count), Some(1));
        assert_eq!(food.food, 10);

        assert_eq!(start_eating(&None, &food), Err(EatError::EmptyHeldStack));
        assert_eq!(
            start_eating(&held(1, 1, 0), &food),
            Err(EatError::NotFood(1))
        );
        // Held stack emptied mid-eat cancels as empty.
        let mut state2 = Some(start_eating(&stack, &food).expect("starts"));
        let mut gone: Option<ItemStack> = None;
        assert_eq!(
            tick_eating(&mut state2, &mut gone, &mut food, &mut rng),
            EatOutcome::Cancelled(EatCancelReason::HeldStackEmpty)
        );
    }

    #[test]
    fn food_table_heal_saturation_pairs_cover_task_list() {
        // (id, damage, heal, saturation_abs) — saturation_abs =
        // heal * saturation_modifier * 2.
        let cases: [(u16, u16, i32, f32); 21] = [
            (260, 0, 4, 2.4),  // apple
            (282, 0, 6, 7.2),  // mushroom stew
            (297, 0, 5, 6.0),  // bread
            (319, 0, 3, 1.8),  // raw porkchop
            (320, 0, 8, 12.8), // cooked porkchop
            (363, 0, 3, 1.8),  // raw beef
            (364, 0, 8, 12.8), // steak
            (365, 0, 2, 1.2),  // raw chicken
            (366, 0, 6, 7.2),  // cooked chicken
            (367, 0, 4, 6.4),  // rotten flesh (mod 0.8)
            (360, 0, 2, 1.2),  // melon slice
            (391, 0, 3, 3.6),  // carrot
            (392, 0, 1, 1.2),  // potato (mod 0.6)
            (393, 0, 5, 6.0),  // baked potato
            (357, 0, 2, 0.4),  // cookie
            (322, 0, 4, 9.6),  // golden apple
            (400, 0, 8, 4.8),  // pumpkin pie
            (413, 0, 3, 1.8),  // raw rabbit (vanilla id; not 411)
            (414, 0, 5, 6.0),  // cooked rabbit (not 412)
            (423, 0, 2, 1.2),  // raw mutton (vanilla id; not 424)
            (424, 0, 6, 9.6),  // cooked mutton (not 425)
        ];
        for (id, dmg, heal, sat) in cases {
            let def = food_def_for(id, dmg).unwrap_or_else(|| panic!("id {id} must be food"));
            assert_eq!(def.heal, heal, "id {id}");
            assert!(close(def.saturation_gain(), sat), "id {id}");
            assert!(close(def.saturation_restored(), sat), "id {id}");
        }
        // Cake item 354 is a placed block, not held-eaten in 1.8.9.
        assert!(food_def_for_id(354).is_none());
        // Only golden apples are always-eat in the table.
        for def in FOOD_TABLE {
            assert_eq!(def.always_eat, def.id == 322, "{}", def.name);
        }
        // Raw chicken hunger chance is 30% (not the 80% raw-meat roll).
        let chicken = food_def_for_id(365).expect("raw chicken");
        assert_eq!(chicken.effects.len(), 1);
        assert!(close(chicken.effects[0].chance, 0.3));
        assert_eq!(chicken.effects[0].kind, FoodEffectKind::Hunger);
        // Golden apple effect hook: regen II + absorption I.
        let ga = food_def_for_id(322).expect("golden apple");
        assert_eq!(ga.effects[0].kind, FoodEffectKind::Regeneration);
        assert_eq!(ga.effects[0].amplifier, 1);
        assert_eq!(ga.effects[0].duration_ticks, 100);
        assert_eq!(ga.effects[1].kind, FoodEffectKind::Absorption);
        assert_eq!(ga.effects[1].duration_ticks, 2400);
    }

    #[test]
    fn spec_can_start_eat_and_start_eat_api() {
        let hungry = FoodState::new(10, 0.0);
        assert!(can_start_eat(&hungry, 260));
        assert!(!can_start_eat(&hungry, 1)); // stone is not food
        let full = FoodState::default(); // food 20
        assert!(!can_start_eat(&full, 260));
        assert_eq!(start_eat(&full, 260), None);
        // Always-eat golden apple starts at 20.
        assert!(can_start_eat(&full, 322));
        let state = start_eat(&full, 322).expect("golden apple always edible");
        assert_eq!(state.item_id, 322);
        assert_eq!(state.ticks, 0);
        assert_eq!(state.damage, 0);
        // Damage-aware start for the enchanted variant.
        assert!(can_start_eat_with_damage(&full, 322, 1));
        assert_eq!(
            start_eat_with_damage(&full, 322, 1)
                .expect("enchanted ga")
                .damage,
            1
        );
        // Ordinary start at hunger 10 records ticks=0/item_id.
        let s2 = start_eat(&hungry, 260).expect("apple at 10");
        assert_eq!((s2.item_id, s2.ticks, s2.damage), (260, 0, 0));
        assert!(close(s2.progress(), 0.0));
        assert_eq!(s2.remaining_ticks(), EAT_DURATION_TICKS);
    }

    #[test]
    fn eat_saturation_caps_at_food_level() {
        // Food 19 + apple (+4 -> 20 clamped): sat 18 + 2.4 clamped to 20.
        let mut food = FoodState::new(19, 18.0);
        let mut stack = held(260, 2, 0);
        let mut rng = JavaRandom::new(1);
        match eat_fully(&mut stack, &mut food, &mut rng) {
            EatOutcome::Completed(c) => {
                assert_eq!(c.heal, 4);
                assert!(close(c.sat, 2.4)); // gained before cap
                assert_eq!(c.container, None);
            }
            other => panic!("expected Completed, got {other:?}"),
        }
        assert_eq!(food.food, 20);
        assert!(close(food.saturation, 20.0));
        // Steak at food 18, sat 15: food clamps 20, sat 15+12.8 -> 20.
        let mut food2 = FoodState::new(18, 15.0);
        let mut steak = held(364, 1, 0);
        match eat_fully(&mut steak, &mut food2, &mut rng) {
            EatOutcome::Completed(c) => assert!(close(c.sat, 12.8)),
            other => panic!("expected Completed, got {other:?}"),
        }
        assert_eq!(food2.food, 20);
        assert!(close(food2.saturation, 20.0));
        assert_eq!(steak, None);
    }

    #[test]
    fn tick_survival_regen_starve_cadence_via_health_state() {
        // Regen: 1 HP per 80 ticks at food 20 (existing model).
        let mut food = FoodState::new(20, 5.0);
        let mut health = HealthState::new(20.0);
        health.health = 10.0;
        for _ in 0..79 {
            assert_eq!(
                tick_survival(&mut food, &mut health, Difficulty::Normal, true),
                None
            );
        }
        assert_eq!(
            tick_survival(&mut food, &mut health, Difficulty::Normal, true),
            Some(FoodTickEvent::Healed(1.0))
        );
        assert!(close(health.health, 11.0));

        // Starve: 1 HP per 80 ticks at food 0; Normal floors at 1 HP.
        let mut food = FoodState::new(0, 0.0);
        let mut health = HealthState::new(20.0);
        health.health = 10.0;
        for _ in 0..79 {
            assert_eq!(
                tick_survival(&mut food, &mut health, Difficulty::Normal, true),
                None
            );
        }
        assert_eq!(
            tick_survival(&mut food, &mut health, Difficulty::Normal, true),
            Some(FoodTickEvent::Starved(1.0))
        );
        assert!(close(health.health, 9.0));

        // Hard: starve can kill (floor 0).
        let mut food = FoodState::new(0, 0.0);
        let mut health = HealthState::new(20.0);
        health.health = 1.0;
        for _ in 0..80 {
            let _ = tick_survival(&mut food, &mut health, Difficulty::Hard, true);
        }
        assert!(health.is_dead());
    }
}
