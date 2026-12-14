//! Game-mode rules for Minecraft 1.8.9: the single source of truth the
//! game loop consults for creative / survival / adventure / spectator
//! behaviour differences. This module is pure predicates over
//! [`GameMode`] — no state, no I/O, no dependencies beyond `core`.
//!
//! Confidence notation: **HIGH** = well-established vanilla 1.8.9
//! behaviour (capability flags / `PlayerInteractionManager` paths);
//! **MEDIUM** = believed correct for 1.8.9 but fit-later constants or
//! behaviour not re-verified against a decompile in this session.
//!
//! # Predicate table (vanilla 1.8.9 semantics)
//!
//! | predicate | Survival | Creative | Adventure | Spectator | confidence |
//! |---|---|---|---|---|---|
//! | [`GameMode::allows_flight`] / [`GameMode::can_fly`] | F | T | F | F¹ | HIGH |
//! | [`GameMode::spectator_noclip`] / [`GameMode::is_intangible`] | F | F | F | T | HIGH |
//! | [`GameMode::damage_immune`] | F | T | F | T | HIGH |
//! | [`GameMode::hunger_affects`] | T | F | T | F | HIGH |
//! | [`GameMode::should_starve`] | T | F | T | F | HIGH |
//! | [`GameMode::insta_break`] | F | T | F | F | HIGH |
//! | [`GameMode::reach`] (blocks) | 4.5 | 5.0 | 4.5 | 4.5² | MEDIUM |
//! | [`GameMode::drops_blocks_on_break`] | T | F | T | F | HIGH³ |
//! | [`GameMode::can_break_blocks`] (default) | T | T | F⁴ | F | HIGH⁴ |
//! | [`GameMode::can_place_blocks`] (default) | T | T | F⁴ | F | MEDIUM⁴ |
//! | [`GameMode::respawns_with_inventory`] (`keepInventory=false`) | F | T⁵ | F | T⁵ | MEDIUM⁵ |
//!
//! ¹ Vanilla sets the *capability* flag `allowFlying` for spectator too,
//!    but spectator flight is collision-free noclip, not creative flight.
//!    This module deliberately separates the two:
//!    `can_fly`/`allows_flight` = creative flight (collision-respecting,
//!    toggleable), `spectator_noclip` = spectator flight (through blocks).
//!    Do not read `Spectator.can_fly() == false` as "spectator cannot move
//!    in air" — check [`GameMode::spectator_noclip`] instead.
//! ² Spectator reach is moot for block breaking (spectators cannot break
//!    blocks); 4.5 falls out of the 1.8 ternary `isCreativeMode ? 5.0 : 4.5`.
//! ³ Creative no-drop is HIGH. Spectator `false` is belt-and-braces: the
//!    break itself is unreachable in vanilla spectator.
//! ⁴ Adventure defaults deny break/place; held-item NBT
//!    (`CanDestroy`/`CanPlace` in 1.8.9) can re-allow specific blocks —
//!    model that with the `*_with_item_allowlist` helpers, not by changing
//!    the defaults. See each method's docs.
//! ⁵ Creative/spectator cannot die in vanilla, so the death path is
//!    unreachable; retaining inventory is the by-construction choice here
//!    (see [`GameMode::respawns_with_inventory`]).
//!
//! `reach()` is **block** reach only. Entity-interaction reach (3.0 in
//! 1.8.9) is a different value and out of scope for this module.
//!
//! # Integration points (TODO(integrator))
//!
//! Wiring is deliberately *not* done in this module. The integrator
//! should consult these predicates at exactly:
//!
//! 1. TODO(integrator) — **fly toggle / player tick fly branch**:
//!    `crates/mc189-game/src/play.rs` `PlayApp::step_player` (the
//!    `if self.fly { … move_entity … }` branch) and the `F`-key toggle
//!    (`self.fly = !self.fly`) that feeds it, plus
//!    `crates/mc189-sim/src/player.rs` `PlayerBody::tick` (steps 2/3/6:
//!    jump, acceleration, gravity — currently always grounded physics).
//!    Gate toggling on [`GameMode::allows_flight`]; when flying, skip
//!    gravity/jump velocity in whichever layer owns the fly branch.
//!    Survival/adventure must never toggle (`can_fly() == false`).
//! 2. TODO(integrator) — **spectator noclip**: the same `step_player`
//!    fly branch calls `move_entity` unconditionally today. When
//!    [`GameMode::spectator_noclip`] / [`GameMode::is_intangible`] is
//!    true, bypass the collision sweep entirely (direct displacement,
//!    camera inside blocks) instead of routing through `move_entity`.
//! 3. TODO(integrator) — **break/place raycast reach**: `play.rs`
//!    `update()` calls `raycast_voxel(…, REACH)` with a hard-coded
//!    `const REACH: f64 = 6.0`. Replace with `self.gamemode.reach()`
//!    (fit-later constant, MEDIUM — see [`GameMode::reach`]).
//! 4. TODO(integrator) — **break gating & drops**: the LMB/RMB branches
//!    in `play.rs` `update()` currently set blocks unconditionally and
//!    instantly. Gate break on [`GameMode::can_break_blocks`] (adventure:
//!    `can_break_blocks_with_item_allowlist(..)`), place on
//!    [`GameMode::can_place_blocks`] (+ allowlist helper), instant
//!    creative breaks on [`GameMode::insta_break`] (survival/adventure
//!    timed cracking is integrator-side progress state, absent today),
//!    and spawn block drops / inventory only when
//!    [`GameMode::drops_blocks_on_break`] is true.
//! 5. TODO(integrator) — **damage pipeline gating**: before
//!    `crates/mc189-sim/src/survival.rs` `apply_damage`, run the amount
//!    through [`GameMode::effective_damage`] and skip the call entirely
//!    when [`GameMode::damage_immune`] (avoids hurt-timer/RNG side
//!    effects on immune modes). Covers fall damage too once fall
//!    distance tracking exists (not yet in `PlayerBody`).
//! 6. TODO(integrator) — **survival tick gating**: skip
//!    `FoodState::on_update_tick` and `FoodState::add_exhaustion` when
//!    `!gamemode.hunger_affects()` (creative/spectator hunger frozen);
//!    the starvation branch additionally requires
//!    [`GameMode::should_starve`]. Difficulty floors inside
//!    `survival.rs` (Easy/Normal/Hard, Peaceful) stay as-is.
//! 7. TODO(integrator) — **death/respawn inventory**: gate inventory
//!    clearing / death drops on
//!    [`GameMode::respawns_with_inventory`] with the world's
//!    `keepInventory` gamerule. (The audit's "PlayerBody clone
//!    ungated" item belongs here: respawning/cloning a body must not
//!    silently retain or drop inventory.)
//! 8. TODO(integrator) — **server gamemode sync**: parse the gamemode
//!    from Join Game / game-type-change packets with
//!    [`GameMode::from_id`] and store it on the app state. Absent a
//!    server value, the single-player/local fallback is
//!    [`GameMode::Survival`] (the [`Default`]).

/// Block-interaction reach in creative mode, in blocks.
///
/// Confidence: **MEDIUM** — see [`GameMode::reach`]. Fit-later constant:
/// verify against a 1.8.9 decompile and retire the integrator's
/// hard-coded `REACH` in `play.rs`.
pub const BLOCK_REACH_CREATIVE: f64 = 5.0;

/// Block-interaction reach in survival mode, in blocks.
///
/// Confidence: **MEDIUM** — see [`GameMode::reach`].
pub const BLOCK_REACH_SURVIVAL: f64 = 4.5;

/// Block-interaction reach in adventure mode, in blocks. Adventure uses
/// the survival reach in vanilla (only creative differs).
///
/// Confidence: **MEDIUM** — see [`GameMode::reach`].
pub const BLOCK_REACH_ADVENTURE: f64 = BLOCK_REACH_SURVIVAL;

/// Minecraft 1.8.9 game mode (`WorldSettings.GameType`).
///
/// Wire ids (also the `id()` values): survival `0`, creative `1`,
/// adventure `2`, spectator `3`. Confidence: **HIGH**.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GameMode {
    /// Default mode: damage, hunger, timed breaking, drops on break/death.
    #[default]
    Survival,
    /// Flight, invulnerable, hunger frozen, insta-break, no drops.
    Creative,
    /// Damage + hunger like survival, but block break/place denied by
    /// default (per-item allowlist overrides exist).
    Adventure,
    /// Invulnerable, hunger frozen, noclip flight, no block interaction.
    Spectator,
}

impl GameMode {
    /// All four modes, in wire-id order. Handy for table-driven callers.
    pub const ALL: [GameMode; 4] = [
        GameMode::Survival,
        GameMode::Creative,
        GameMode::Adventure,
        GameMode::Spectator,
    ];

    /// Mode from a 1.8.9 gamemode id byte: `0` survival, `1` creative,
    /// `2` adventure, `3` spectator.
    ///
    /// **Unknown ids map to [`GameMode::Survival`]** (documented project
    /// choice): any value outside `0..=3` — including `-1`, `4`, `99`,
    /// `i8::MIN`/`i8::MAX` — becomes Survival. Note `-1` is a "not set /
    /// server default" sentinel in some 1.8.9 stacks; if the integrator
    /// wants server-default resolution, intercept `-1` *before* calling
    /// this rather than expecting a distinct mode back.
    ///
    /// Confidence: **HIGH** for `0..=3`; the unknown→Survival fallback is
    /// a deliberate, documented choice, not vanilla behaviour.
    pub const fn from_id(id: i8) -> Self {
        match id {
            1 => GameMode::Creative,
            2 => GameMode::Adventure,
            3 => GameMode::Spectator,
            _ => GameMode::Survival,
        }
    }

    /// The 1.8.9 gamemode id byte (`0..=3`, see [`GameMode::from_id`]).
    ///
    /// Confidence: **HIGH**.
    pub const fn id(self) -> i8 {
        match self {
            GameMode::Survival => 0,
            GameMode::Creative => 1,
            GameMode::Adventure => 2,
            GameMode::Spectator => 3,
        }
    }

    /// Whether the player may use **creative flight**: toggleable,
    /// collision-respecting flight (double-jump to start/stop flying,
    /// jump/sneak as up/down) with gravity off while flying.
    ///
    /// Creative only. Spectator is excluded on purpose even though
    /// vanilla sets `allowFlying` for spectators too — spectator air
    /// movement is noclip, modelled separately by
    /// [`GameMode::spectator_noclip`]. This predicate says "flight may
    /// be toggled on", not "the player is currently flying".
    ///
    /// Confidence: **HIGH** (creative `allowFlying` + toggle).
    pub const fn allows_flight(self) -> bool {
        matches!(self, GameMode::Creative)
    }

    /// The creative-flight *capability* flag (`capabilities.allowFlying`
    /// as routed by this module): true exactly when
    /// [`GameMode::allows_flight`]. Kept as a separate name for the
    /// integrator's ability-packet wiring; spectator returns `false`
    /// here by design — see [`GameMode::spectator_noclip`] (footnote ¹
    /// in the module docs).
    ///
    /// Confidence: **HIGH** for creative; spectator exclusion is the
    /// documented module-level separation, not a vanilla flag read.
    pub const fn can_fly(self) -> bool {
        matches!(self, GameMode::Creative)
    }

    /// Whether the player moves as a spectator: free air movement with
    /// **no collision** — passes through blocks, no gravity, no ground.
    ///
    /// Spectator only, and strictly distinct from creative flight
    /// ([`GameMode::allows_flight`]): creative flight still collides.
    ///
    /// Confidence: **HIGH** (spectator `noClip` + forced flying).
    pub const fn spectator_noclip(self) -> bool {
        matches!(self, GameMode::Spectator)
    }

    /// Whether the player's body is intangible for movement purposes:
    /// collision sweeps must be bypassed. Spectator only — exactly
    /// [`GameMode::spectator_noclip`], named for the collision call site.
    ///
    /// Confidence: **HIGH**.
    pub const fn is_intangible(self) -> bool {
        matches!(self, GameMode::Spectator)
    }

    /// Whether all damage is ignored (the vanilla `disableDamage`
    /// capability): creative and spectator are immune to every damage
    /// source at this layer; survival and adventure are not.
    ///
    /// Confidence: **HIGH**.
    pub const fn damage_immune(self) -> bool {
        matches!(self, GameMode::Creative | GameMode::Spectator)
    }

    /// Damage actually applied after the mode immunity gate:
    /// `0.0` when [`GameMode::damage_immune`], otherwise `raw_damage`
    /// passed through verbatim (no clamping — non-positive/NaN amounts
    /// are rejected downstream by `survival::apply_damage`).
    ///
    /// Confidence: **HIGH** for the immunity branch (spec-canonical:
    /// immune to *all* damage, void included, at this layer).
    pub const fn effective_damage(self, raw_damage: f64) -> f64 {
        if self.damage_immune() {
            0.0
        } else {
            raw_damage
        }
    }

    /// Whether hunger/food stats tick at all: exhaustion drains food,
    /// eating matters, natural regen and starvation are live. Creative
    /// and spectator hunger is frozen (food/saturation/exhaustion
    /// untouched).
    ///
    /// Confidence: **HIGH**.
    pub const fn hunger_affects(self) -> bool {
        matches!(self, GameMode::Survival | GameMode::Adventure)
    }

    /// Whether starvation can damage the player. True exactly when
    /// hunger is live and the mode is damageable (survival, adventure).
    ///
    /// Note this only gates whether the starvation tick runs; the
    /// per-difficulty health floors (Easy 10 HP / Normal 1 HP / Hard 0)
    /// live in `survival::FoodState::on_update_tick`, and Peaceful
    /// handling stays there too.
    ///
    /// Confidence: **HIGH**.
    pub const fn should_starve(self) -> bool {
        self.hunger_affects() && !self.damage_immune()
    }

    /// Whether breaking a block is instantaneous (one click, no crack
    /// progress). Creative only; survival/adventure break with timing.
    ///
    /// Confidence: **HIGH**.
    pub const fn insta_break(self) -> bool {
        matches!(self, GameMode::Creative)
    }

    /// Block-interaction reach in blocks.
    ///
    /// Creative `5.0`, survival/adventure `4.5`, spectator `4.5`
    /// (moot — spectators cannot break blocks; see module footnote ²).
    ///
    /// Confidence: **MEDIUM** (fit-later). Consistent with the 1.8.9
    /// `PlayerControllerMP::getBlockReachDistance` ternary
    /// `isCreativeMode ? 5.0 : 4.5` from MCP-era sources, but not
    /// re-verified against a decompile in this session — the task
    /// brief flags the alternative recollection that both modes were
    /// `5.0` in 1.8. The values live in the `BLOCK_REACH_*` constants
    /// so a correction is a one-line change; the integrator's current
    /// hard-coded `REACH = 6.0` in `play.rs` is non-vanilla either way
    /// and should be replaced by this method regardless.
    pub const fn reach(self) -> f64 {
        match self {
            GameMode::Creative => BLOCK_REACH_CREATIVE,
            GameMode::Survival => BLOCK_REACH_SURVIVAL,
            GameMode::Adventure => BLOCK_REACH_ADVENTURE,
            GameMode::Spectator => BLOCK_REACH_SURVIVAL,
        }
    }

    /// Whether breaking a block drops its loot into the world/inventory.
    ///
    /// Survival/adventure: yes (adventure only reaches a break via the
    /// item allowlist, and then drops normally for that block/tool —
    /// tool/tier drop rules are the breaker's concern, not the mode's).
    /// Creative: no — the block vanishes, no drop. Spectator: no (the
    /// break is unreachable in vanilla; belt-and-braces at this layer).
    ///
    /// Confidence: **HIGH** for creative/survival/adventure; spectator
    /// branch is unreachable-by-construction.
    pub const fn drops_blocks_on_break(self) -> bool {
        matches!(self, GameMode::Survival | GameMode::Adventure)
    }

    /// Whether the mode allows breaking blocks **by default** (no
    /// per-item exceptions): survival/creative yes; adventure no
    /// (denied unless the held item's 1.8.9 `CanDestroy` allowlist
    /// permits the block — see
    /// [`GameMode::can_break_blocks_with_item_allowlist`]); spectator
    /// never.
    ///
    /// Confidence: **HIGH** for survival/creative/spectator,
    /// **HIGH** for the adventure default-deny (allowlist override
    /// documented on the helper).
    pub const fn can_break_blocks(self) -> bool {
        matches!(self, GameMode::Survival | GameMode::Creative)
    }

    /// [`GameMode::can_break_blocks`] combined with a held-item
    /// allowlist decision (1.8.9 `CanDestroy` NBT on the held stack):
    /// survival/creative always break; adventure breaks only when
    /// `item_allows` is true; spectator never breaks, allowlist or not.
    ///
    /// Confidence: **MEDIUM** for the adventure combination (the
    /// allowlist mechanism is vanilla 1.8.9; exact stack-matching
    /// semantics are the caller's).
    pub const fn can_break_blocks_with_item_allowlist(self, item_allows: bool) -> bool {
        match self {
            GameMode::Survival | GameMode::Creative => true,
            GameMode::Adventure => item_allows,
            GameMode::Spectator => false,
        }
    }

    /// Whether the mode allows placing blocks **by default**:
    /// survival/creative yes; adventure no (held-item `CanPlace`
    /// allowlist may re-allow — see
    /// [`GameMode::can_place_blocks_with_item_allowlist`]); spectator
    /// never (no world interaction at all).
    ///
    /// Confidence: **MEDIUM** (adventure default-deny mirrors break;
    /// spectator no-interaction is HIGH).
    pub const fn can_place_blocks(self) -> bool {
        matches!(self, GameMode::Survival | GameMode::Creative)
    }

    /// [`GameMode::can_place_blocks`] combined with a held-item
    /// allowlist decision (1.8.9 `CanPlace` NBT on the held stack):
    /// survival/creative always place; adventure only when
    /// `item_allows`; spectator never.
    ///
    /// Confidence: **MEDIUM** (same basis as the break helper).
    pub const fn can_place_blocks_with_item_allowlist(self, item_allows: bool) -> bool {
        match self {
            GameMode::Survival | GameMode::Creative => true,
            GameMode::Adventure => item_allows,
            GameMode::Spectator => false,
        }
    }

    /// Whether the player respawns **keeping their inventory** (nothing
    /// drops on death), combining the mode with the `keepInventory`
    /// gamerule:
    ///
    /// * `keep_inventory_gamerule == true` → kept, every mode.
    /// * Creative/spectator → kept regardless: both are damage-immune
    ///   and cannot die in vanilla, so the death-drop path is
    ///   unreachable; retaining is the by-construction choice (if a
    ///   future integrator routes a creative death, e.g. `/kill`,
    ///   inventory retention avoids inventing a drop rule).
    /// * Survival/adventure without the gamerule → dropped.
    ///
    /// Confidence: **HIGH** for the gamerule override and the
    /// survival/adventure drop; **MEDIUM** for the creative/spectator
    /// branch (unreachable in vanilla — documented choice above).
    pub const fn respawns_with_inventory(self, keep_inventory_gamerule: bool) -> bool {
        keep_inventory_gamerule || matches!(self, GameMode::Creative | GameMode::Spectator)
    }

    /// Whether death drops the inventory into the world: the exact
    /// negation of [`GameMode::respawns_with_inventory`] for the same
    /// gamerule value. Provided for the death-drop call site.
    ///
    /// Confidence: same basis as `respawns_with_inventory`.
    pub const fn drops_inventory_on_death(self, keep_inventory_gamerule: bool) -> bool {
        !self.respawns_with_inventory(keep_inventory_gamerule)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use GameMode::{Adventure, Creative, Spectator, Survival};

    /// Expected predicate row for one mode. `reach` is checked against
    /// the `BLOCK_REACH_*` constants (fit-later, MEDIUM confidence).
    struct Row {
        mode: GameMode,
        id: i8,
        allows_flight: bool,
        can_fly: bool,
        spectator_noclip: bool,
        is_intangible: bool,
        damage_immune: bool,
        hunger_affects: bool,
        should_starve: bool,
        insta_break: bool,
        reach: f64,
        drops_blocks_on_break: bool,
        can_break_blocks: bool,
        can_place_blocks: bool,
        respawns_keep_false: bool,
        respawns_keep_true: bool,
    }

    const TABLE: [Row; 4] = [
        Row {
            mode: Survival,
            id: 0,
            allows_flight: false,
            can_fly: false,
            spectator_noclip: false,
            is_intangible: false,
            damage_immune: false,
            hunger_affects: true,
            should_starve: true,
            insta_break: false,
            reach: BLOCK_REACH_SURVIVAL, // 4.5
            drops_blocks_on_break: true,
            can_break_blocks: true,
            can_place_blocks: true,
            respawns_keep_false: false,
            respawns_keep_true: true,
        },
        Row {
            mode: Creative,
            id: 1,
            allows_flight: true,
            can_fly: true,
            spectator_noclip: false,
            is_intangible: false,
            damage_immune: true,
            hunger_affects: false,
            should_starve: false,
            insta_break: true,
            reach: BLOCK_REACH_CREATIVE, // 5.0
            drops_blocks_on_break: false,
            can_break_blocks: true,
            can_place_blocks: true,
            respawns_keep_false: true,
            respawns_keep_true: true,
        },
        Row {
            mode: Adventure,
            id: 2,
            allows_flight: false,
            can_fly: false,
            spectator_noclip: false,
            is_intangible: false,
            damage_immune: false,
            hunger_affects: true,
            should_starve: true,
            insta_break: false,
            reach: BLOCK_REACH_ADVENTURE, // 4.5
            drops_blocks_on_break: true,
            can_break_blocks: false,
            can_place_blocks: false,
            respawns_keep_false: false,
            respawns_keep_true: true,
        },
        Row {
            mode: Spectator,
            id: 3,
            allows_flight: false,
            can_fly: false,
            spectator_noclip: true,
            is_intangible: true,
            damage_immune: true,
            hunger_affects: false,
            should_starve: false,
            insta_break: false,
            reach: BLOCK_REACH_SURVIVAL, // 4.5 (moot: cannot break)
            drops_blocks_on_break: false,
            can_break_blocks: false,
            can_place_blocks: false,
            respawns_keep_false: true,
            respawns_keep_true: true,
        },
    ];

    #[test]
    fn table_driven_predicates_per_mode() {
        assert_eq!(GameMode::ALL.len(), 4);
        for row in &TABLE {
            let m = row.mode;
            assert_eq!(m.id(), row.id, "{m:?} id");
            assert_eq!(m.allows_flight(), row.allows_flight, "{m:?} allows_flight");
            assert_eq!(m.can_fly(), row.can_fly, "{m:?} can_fly");
            assert_eq!(
                m.spectator_noclip(),
                row.spectator_noclip,
                "{m:?} spectator_noclip"
            );
            assert_eq!(m.is_intangible(), row.is_intangible, "{m:?} is_intangible");
            assert_eq!(m.damage_immune(), row.damage_immune, "{m:?} damage_immune");
            assert_eq!(
                m.hunger_affects(),
                row.hunger_affects,
                "{m:?} hunger_affects"
            );
            assert_eq!(m.should_starve(), row.should_starve, "{m:?} should_starve");
            assert_eq!(m.insta_break(), row.insta_break, "{m:?} insta_break");
            assert_eq!(m.reach(), row.reach, "{m:?} reach");
            assert_eq!(
                m.drops_blocks_on_break(),
                row.drops_blocks_on_break,
                "{m:?} drops_blocks_on_break"
            );
            assert_eq!(
                m.can_break_blocks(),
                row.can_break_blocks,
                "{m:?} can_break_blocks"
            );
            assert_eq!(
                m.can_place_blocks(),
                row.can_place_blocks,
                "{m:?} can_place_blocks"
            );
            assert_eq!(
                m.respawns_with_inventory(false),
                row.respawns_keep_false,
                "{m:?} respawns_with_inventory(false)"
            );
            assert_eq!(
                m.respawns_with_inventory(true),
                row.respawns_keep_true,
                "{m:?} respawns_with_inventory(true)"
            );
            // drops_inventory_on_death is the exact negation.
            assert_eq!(
                m.drops_inventory_on_death(false),
                !row.respawns_keep_false,
                "{m:?} drops_inventory_on_death(false)"
            );
            assert_eq!(
                m.drops_inventory_on_death(true),
                !row.respawns_keep_true,
                "{m:?} drops_inventory_on_death(true)"
            );
            // Cross-predicate invariants.
            assert_eq!(
                m.can_fly(),
                m.allows_flight(),
                "{m:?} can_fly==allows_flight"
            );
            assert_eq!(
                m.is_intangible(),
                m.spectator_noclip(),
                "{m:?} is_intangible==spectator_noclip"
            );
            assert_eq!(
                m.should_starve(),
                m.hunger_affects() && !m.damage_immune(),
                "{m:?} should_starve definition"
            );
            // No mode both insta-breaks and drops; no mode flies
            // (creative) and noclips (spectator) at once.
            assert!(
                !(m.insta_break() && m.drops_blocks_on_break()),
                "{m:?} insta-break implies no drops"
            );
            assert!(
                !(m.allows_flight() && m.spectator_noclip()),
                "{m:?} creative flight and spectator noclip are exclusive"
            );
        }
        // ALL covers exactly the table rows, in id order.
        for (i, row) in TABLE.iter().enumerate() {
            assert_eq!(GameMode::ALL[i], row.mode, "ALL[{i}]");
            assert_eq!(GameMode::ALL[i].id(), i as i8, "ALL[{i}] id order");
        }
    }

    #[test]
    fn from_id_valid_ids_and_round_trip() {
        assert_eq!(GameMode::from_id(0), Survival);
        assert_eq!(GameMode::from_id(1), Creative);
        assert_eq!(GameMode::from_id(2), Adventure);
        assert_eq!(GameMode::from_id(3), Spectator);
        for mode in GameMode::ALL {
            assert_eq!(GameMode::from_id(mode.id()), mode, "{mode:?} round-trip");
        }
        assert_eq!(GameMode::default(), Survival);
    }

    #[test]
    fn from_id_unknown_ids_fall_back_to_survival() {
        // Documented fallback: everything outside 0..=3 (incl. the
        // -1 "not set" sentinel and extremes) is Survival.
        for id in [-1i8, 4, 99, -128, 127, -2, 5, 42] {
            assert_eq!(GameMode::from_id(id), Survival, "from_id({id})");
        }
    }

    #[test]
    fn spectator_noclip_distinct_from_creative_flight() {
        // Creative: flies, collides.
        assert!(Creative.allows_flight() && Creative.can_fly());
        assert!(!Creative.spectator_noclip() && !Creative.is_intangible());
        // Spectator: does NOT creative-fly, but noclips.
        assert!(!Spectator.allows_flight() && !Spectator.can_fly());
        assert!(Spectator.spectator_noclip() && Spectator.is_intangible());
        // Grounded modes: neither.
        for mode in [Survival, Adventure] {
            assert!(!mode.allows_flight() && !mode.can_fly(), "{mode:?}");
            assert!(
                !mode.spectator_noclip() && !mode.is_intangible(),
                "{mode:?}"
            );
        }
    }

    #[test]
    fn effective_damage_zeroes_only_immune_modes() {
        for mode in [Creative, Spectator] {
            assert_eq!(mode.effective_damage(10.0), 0.0, "{mode:?}");
            assert_eq!(mode.effective_damage(0.5), 0.0, "{mode:?}");
            assert_eq!(mode.effective_damage(0.0), 0.0, "{mode:?}");
            // Immune branch zeroes regardless of sign.
            assert_eq!(mode.effective_damage(-5.0), 0.0, "{mode:?}");
        }
        for mode in [Survival, Adventure] {
            assert_eq!(mode.effective_damage(10.0), 10.0, "{mode:?}");
            assert_eq!(mode.effective_damage(3.5), 3.5, "{mode:?}");
            assert_eq!(mode.effective_damage(0.0), 0.0, "{mode:?}");
            // Non-immune passes through verbatim (no clamping here;
            // survival::apply_damage rejects non-positive amounts).
            assert_eq!(mode.effective_damage(-5.0), -5.0, "{mode:?}");
        }
    }

    #[test]
    fn reach_constants_and_mode_values() {
        assert_eq!(BLOCK_REACH_CREATIVE, 5.0);
        assert_eq!(BLOCK_REACH_SURVIVAL, 4.5);
        assert_eq!(BLOCK_REACH_ADVENTURE, BLOCK_REACH_SURVIVAL);
        assert_eq!(Creative.reach(), 5.0);
        assert_eq!(Survival.reach(), 4.5);
        assert_eq!(Adventure.reach(), 4.5);
        assert_eq!(Spectator.reach(), 4.5);
        assert!(Creative.reach() > Survival.reach());
    }

    #[test]
    fn item_allowlist_helpers_combine_with_mode_default() {
        // Break: adventure follows the allowlist; others ignore it.
        assert!(Survival.can_break_blocks_with_item_allowlist(false));
        assert!(Survival.can_break_blocks_with_item_allowlist(true));
        assert!(Creative.can_break_blocks_with_item_allowlist(false));
        assert!(Creative.can_break_blocks_with_item_allowlist(true));
        assert!(!Adventure.can_break_blocks_with_item_allowlist(false));
        assert!(Adventure.can_break_blocks_with_item_allowlist(true));
        assert!(!Spectator.can_break_blocks_with_item_allowlist(false));
        assert!(!Spectator.can_break_blocks_with_item_allowlist(true));
        // Place: same shape.
        assert!(Survival.can_place_blocks_with_item_allowlist(false));
        assert!(Creative.can_place_blocks_with_item_allowlist(false));
        assert!(!Adventure.can_place_blocks_with_item_allowlist(false));
        assert!(Adventure.can_place_blocks_with_item_allowlist(true));
        assert!(!Spectator.can_place_blocks_with_item_allowlist(true));
        // With no allowlist, helpers reduce to the default predicates.
        for mode in GameMode::ALL {
            assert_eq!(
                mode.can_break_blocks_with_item_allowlist(false),
                mode.can_break_blocks(),
                "{mode:?} break default"
            );
            assert_eq!(
                mode.can_place_blocks_with_item_allowlist(false),
                mode.can_place_blocks(),
                "{mode:?} place default"
            );
        }
    }
}
