//! Vanilla 1.8.9 block breaking (`PlayerControllerMP` damage
//! accumulation, `ItemStack`/`ItemTool` destroy-speed and harvest
//! rules), plus the block-drop roller (fortune / silk / chance).
//!
//! # Registry status at time of writing (read first)
//!
//! `mc189-registry` currently exposes **no** hardness / harvest / drop
//! fields: `BlockDef` is `{id, name, lang_key, item_form, variants}` and
//! `block_properties.rs` is an empty stub owned by the B1/N5 agent. This
//! module therefore defines its own input contract — [`BreakingBlockInfo`]
//! `{hardness, tool, min_level, speed_tool, surface, drops, silk_drop}` —
//! and compiles standalone. **The integrator adapts** when B1's fields
//! land: mapping a registry row to `BreakingBlockInfo` is a field copy
//! (`hardness`, effective tool -> `speed_tool`, required harvest tool ->
//! `tool`, harvest level -> `min_level`, drop table -> `drops`), see the
//! worked stone/dirt/coal rows in the tests. This module must not grow a
//! registry dependency until that mapping exists.
//!
//! # Break-time formula (vanilla 1.8.9, task-pinned form)
//!
//! Vanilla `PlayerControllerMP.onPlayerDamageBlock` accumulates per tick:
//!
//! ```text
//! blockDamage += strVsBlock / (hardness * 30)   if the held tool can harvest
//! blockDamage += strVsBlock / (hardness * 100)   otherwise
//! break when blockDamage >= 1.0
//! ```
//!
//! Confidence: **HIGH** for the 30 / 100 divisors and the `>= 1.0`
//! completion (MCP-era `PlayerControllerMP` / `EntityPlayer` reads and
//! wiki mining-time tables agree). Hence
//! `ticks = ceil(hardness * divisor / strVsBlock)` (minimum 1 tick;
//! hardness `0` blocks break on the first tick). One deliberate,
//! task-pinned simplification versus a literal decompile read:
//! `strVsBlock` here is the tool speed itself (hand `1`, wood `2`, …) as
//! pinned by the spec's worked examples (wood pickaxe on stone =
//! `ceil(1.5*30/2) = 23` ticks), **not** the extra `+1.0` base that
//! `EntityPlayer.getBlockDestroySpeed` adds on top of
//! `ItemStack.getStrVsBlock` in a bytecode-literal reading — the spec
//! fixes the simpler table, and every pinned tick count in the tests
//! follows it. Efficiency-enchantment speed, Haste/Mining-Fatigue,
//! in-water and off-ground penalties (all part of vanilla
//! `getBlockDestroySpeed`) are **not modelled**: no input carries them.
//! The integrator can fold them into the hardness it passes, or a later
//! wave adds a modifiers input; do not silently reinterpret `speed`.
//!
//! # Tool tables
//!
//! Tool kinds: hand, pickaxe, axe, shovel, sword, shears (hoe excluded —
//! spec scope; [`HeldTool::from_item_id`] maps hoes to hand).
//!
//! Material tiers (`EnumToolMaterial`, confidence **HIGH**):
//!
//! | tier | harvest level | tool speed |
//! |---|---|---|\
//! | wood | 0 | 2 |\
//! | stone | 1 | 4 |\
//! | iron | 2 | 6 |\
//! | diamond | 3 | 8 |\
//! | gold | 0 | 12 |
//!
//! Gold is the famous trap: level `0` (cannot harvest iron ore or better)
//! but the fastest speed `12`. Hand speed is `1`.
//!
//! Destroy-speed rules (confidence **HIGH** unless noted):
//! - a tool whose kind equals the block's effective (`speed_tool`) kind
//!   gets its material speed, even at an insufficient harvest level
//!   (gold pickaxe vs iron ore: speed `12`, divisor `100`, no drop);
//! - any other tool (and the hand) gets speed `1`;
//! - sword vs cobweb: `15`, any tier (`ItemSword` override returns a
//!   flat `15.0` against `Blocks.web`) — **HIGH**;
//! - shears vs cobweb: `15`; vs leaves: `5`; vs cloth (wool/carpet):
//!   `5` (`ItemShears` override) — **HIGH** for web, **MEDIUM-HIGH** for
//!   leaves/cloth `5.0` (constant recalled from MCP-era `ItemShears`;
//!   single place to correct if a jar read disagrees).
//!
//! # Harvest rule
//!
//! `canHarvest` drives **both** the divisor (`30` vs `100`) and drop
//! eligibility in this model (task-pinned simplification of vanilla's
//! separate `canHarvestBlock` / `canDrop` paths): the held tool kind
//! must equal the block's requiredtool (`Hand` = hand/another tool all
//! harvest) and the tier level must be `>= min_level`. Cobweb is the one
//! special case: sword and shears both harvest it (see
//! [`BreakingBlockInfo::can_harvest`]).
//!
//! # Drops
//!
//! [`roll_drops`] gates on gamemode (`drops_blocks_on_break`: survival /
//! adventure only — creative completions drop nothing) and on
//! `canHarvest` (wrong-tool breaks still take their `100`-divisor ticks
//! but drop nothing; stone by hand = 150 ticks, no cobblestone).
//! Silk touch (when the held tool has it) overrides the whole table
//! with `silk_drop` when present, else drops nothing — populate
//! `silk_drop` for every silkable block (stone -> stone, grass -> grass,
//! glass -> glass, ores -> ore blocks). Fortune multiplies only specs
//! flagged `fortune_applies` (coal / diamond / emerald / lapis /
//! redstone ore drops in vanilla; **not** iron/gold ore, which drop
//! exactly 1) by the vanilla multiplier
//! `1 + max(nextInt(fortune+2) - 1, 0)` (fortune III => 1..=4, mean
//! 2.2) — **HIGH**. RNG consumption order per spec, pinned and tested:
//! chance roll (`next_float`, only when `chance < 1.0`; fail = skip,
//! no further rolls for that spec), then count-range roll
//! (`next_int_bound`, only when `count_max > count_min`), then the
//! fortune roll (only when it applies and fortune > 0). Progress ticks
//! consume no RNG; only the completion roll does.
//!
//! # Integration (`play.rs`, NOT this agent)
//!
//! 1. Build the held tool once per tick:
//!    `HeldTool::from_item_id(held.id)` then set `silk_touch` /
//!    `fortune_level` from whatever enchantment source exists (there is
//!    no enchantment system in this crate yet — fields are the seam).
//! 2. Resolve the raycast target's [`BreakingBlockInfo`] (integrator
//!    mapping from the registry once B1 lands; tests show the shape).
//!    Liquids/air are not break targets: the raycast must exclude them;
//!    [`tick_breaking`] additionally refuses liquid/air target ids
//!    defensively (`BreakRefusal::InvalidTarget`) — regression note:
//!    water/lava can never enter progress through this module.
//! 3. Each tick while attack is held, call
//!    [`tick_breaking`] with `&mut Option<BreakingState>`,
//!    [`BreakTickInput`] (`held_attack`, `pos`, `target`, `info`,
//!    `tool`, `gamemode`, `item_allows_break` from the held stack's
//!    `CanDestroy` list for adventure) and the shared `&mut JavaRandom`.
//!    On `Progress(p)` show crack stage [`crack_stage`]`(p)` (or
//!    `event.crack_stage()`). Tool switches mid-break keep progress and
//!    take the new tool's speed from the next tick (vanilla); target
//!    changes and attack release reset progress to a fresh state.
//! 4. On `Completed(c)`: verify the world still holds `c.target` at
//!    `c.pos`, set it to air, spawn `c.drops` as item entities (or
//!    insert via inventory), and apply `c.tool_damage` to the held
//!    tool's durability (no durability field exists on
//!    `inventory::ItemStack` yet — `damage` there is subtype meta;
//!    durability bookkeeping is the integrator's). Creative completions
//!    arrive with empty `drops`, `tool_damage == 0`, `instant == true`;
//!    dig start/stop packets are likewise the integrator's (creation /
//!    clearing of the `Option<BreakingState>` marks the edges).
//! 5. Gamemode gating is inside [`tick_breaking`] via
//!    `GameMode::can_break_blocks_with_item_allowlist` (spectator:
//!    always refused; adventure: only with `item_allows_break`) and
//!    `GameMode::insta_break` (creative: completion on the first tick,
//!    including hardness `-1` bedrock — creative breaking bedrock is
//!    vanilla; in survival/adventure hardness `< 0` never progresses).

use mc189_core::{BlockPos, BlockState};
use mc189_java_math::JavaRandom;

use crate::gamemode::GameMode;
use crate::inventory::ItemStack;

// ---------------------------------------------------------------------------
// Constants (vanilla 1.8.9)
// ---------------------------------------------------------------------------

/// Hardness multiplier per tick when the tool can harvest (**HIGH**).
pub const HARVESTABLE_DIVISOR: f32 = 30.0;
/// Hardness multiplier per tick when it cannot (**HIGH**).
pub const UNHARVESTABLE_DIVISOR: f32 = 100.0;
/// Destroy speed of the bare hand and of any non-effective tool (**HIGH**).
pub const BASE_DESTROY_SPEED: f32 = 1.0;
/// Sword vs cobweb destroy speed, any tier (**HIGH**: flat constant in
/// `ItemSword.getStrVsBlock`).
pub const SWORD_VS_WEB_SPEED: f32 = 15.0;
/// Shears vs cobweb destroy speed (**HIGH**).
pub const SHEARS_VS_WEB_SPEED: f32 = 15.0;
/// Shears vs leaves destroy speed (**MEDIUM-HIGH**: see module docs).
pub const SHEARS_VS_LEAVES_SPEED: f32 = 5.0;
/// Shears vs cloth (wool, carpet, …) destroy speed (**MEDIUM-HIGH**).
pub const SHEARS_VS_CLOTH_SPEED: f32 = 5.0;

/// Completion tolerance for the accumulated f32 `blockDamage`: repeated
/// addition of e.g. `1/150` can land a few ULPs below `1.0` exactly on
/// the breaking tick. `1e-6` is far below one tick of progress in every
/// pinned case (smallest per-tick increment in the tests is
/// `1/(50*100) = 2e-4` for obsidian by hand) and only absorbs float
/// accumulation error.
const COMPLETION_EPSILON: f32 = 1e-6;

/// Hardness `< 0` (bedrock) or NaN: unbreakable outside creative.
/// `partial_cmp` so NaN counts as unbreakable (same idiom as
/// `survival::apply_damage`).
fn is_unbreakable_hardness(hardness: f32) -> bool {
    !matches!(
        hardness.partial_cmp(&0.0),
        Some(std::cmp::Ordering::Greater | std::cmp::Ordering::Equal)
    )
}

// ---------------------------------------------------------------------------
// Tools
// ---------------------------------------------------------------------------

/// Tool category of the held stack (hand = empty / non-tool stack).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToolKind {
    Hand,
    Pickaxe,
    Axe,
    Shovel,
    Sword,
    Shears,
}

/// Tool material tier (`EnumToolMaterial` subset usable by hand tools).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToolTier {
    Wood,
    Stone,
    Iron,
    Diamond,
    Gold,
}

impl ToolTier {
    /// All five tiers.
    pub const ALL: [ToolTier; 5] = [
        ToolTier::Wood,
        ToolTier::Stone,
        ToolTier::Iron,
        ToolTier::Diamond,
        ToolTier::Gold,
    ];

    /// Harvest level: wood 0, stone 1, iron 2, diamond 3, **gold 0**
    /// (**HIGH**).
    pub const fn level(self) -> u8 {
        match self {
            ToolTier::Wood | ToolTier::Gold => 0,
            ToolTier::Stone => 1,
            ToolTier::Iron => 2,
            ToolTier::Diamond => 3,
        }
    }

    /// Destroy speed against an effective block: wood 2, stone 4,
    /// iron 6, diamond 8, gold 12 (**HIGH**).
    pub const fn speed(self) -> f32 {
        match self {
            ToolTier::Wood => 2.0,
            ToolTier::Stone => 4.0,
            ToolTier::Iron => 6.0,
            ToolTier::Diamond => 8.0,
            ToolTier::Gold => 12.0,
        }
    }
}

/// The tool in the player's hand, with the two breaking-relevant
/// enchantments carried as plain fields (no enchantment system exists in
/// this crate yet — the integrator fills these from NBT when it lands).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HeldTool {
    pub kind: ToolKind,
    /// Material tier. Ignored for [`ToolKind::Hand`] and
    /// [`ToolKind::Shears`] speed/level (shears have no material in
    /// vanilla); stored as [`ToolTier::Wood`] there.
    pub tier: ToolTier,
    pub silk_touch: bool,
    pub fortune_level: u8,
}

impl HeldTool {
    /// Empty hand (any non-tool stack).
    pub const fn hand() -> Self {
        Self {
            kind: ToolKind::Hand,
            tier: ToolTier::Wood,
            silk_touch: false,
            fortune_level: 0,
        }
    }

    pub const fn pickaxe(tier: ToolTier) -> Self {
        Self {
            kind: ToolKind::Pickaxe,
            tier,
            silk_touch: false,
            fortune_level: 0,
        }
    }

    pub const fn axe(tier: ToolTier) -> Self {
        Self {
            kind: ToolKind::Axe,
            tier,
            silk_touch: false,
            fortune_level: 0,
        }
    }

    pub const fn shovel(tier: ToolTier) -> Self {
        Self {
            kind: ToolKind::Shovel,
            tier,
            silk_touch: false,
            fortune_level: 0,
        }
    }

    pub const fn sword(tier: ToolTier) -> Self {
        Self {
            kind: ToolKind::Sword,
            tier,
            silk_touch: false,
            fortune_level: 0,
        }
    }

    /// Shears (item 359; no tier in vanilla — [`ToolTier::Wood`] is a
    /// level-0 placeholder, never consulted for speed).
    pub const fn shears() -> Self {
        Self {
            kind: ToolKind::Shears,
            tier: ToolTier::Wood,
            silk_touch: false,
            fortune_level: 0,
        }
    }

    /// Attach enchantment levels (builder).
    pub const fn with_enchants(mut self, silk_touch: bool, fortune_level: u8) -> Self {
        self.silk_touch = silk_touch;
        self.fortune_level = fortune_level;
        self
    }

    /// Harvest level of this tool: hand and shears are level 0; other
    /// kinds take their tier's level (gold tools are level 0!).
    pub const fn level(self) -> u8 {
        match self.kind {
            ToolKind::Hand | ToolKind::Shears => 0,
            _ => self.tier.level(),
        }
    }

    /// Durability damage taken when a block break completes with this
    /// tool: hand 0, sword 2, everything else 1 (**MEDIUM-HIGH**:
    /// `ItemSword.onBlockDestroyed` damages by 2, other tools and
    /// shears by 1 in MCP-era sources).
    pub const fn block_destroy_damage(self) -> u8 {
        match self.kind {
            ToolKind::Hand => 0,
            ToolKind::Sword => 2,
            _ => 1,
        }
    }

    /// Tool for a held item id (**HIGH** for the listed ids; vanilla
    /// numeric ids — iron tools are the `256..` block, wood `267..`,
    /// stone `272..`, diamond `276..`, gold `283..`, shears `359`).
    /// Unknown ids, hoes and every non-tool map to [`HeldTool::hand`].
    /// Enchantments are not part of the id: they default off/0 here.
    pub const fn from_item_id(item_id: u16) -> Self {
        match item_id {
            // iron
            256 => Self::shovel(ToolTier::Iron),
            257 => Self::pickaxe(ToolTier::Iron),
            258 => Self::axe(ToolTier::Iron),
            267 => Self::sword(ToolTier::Iron),
            // wood
            268 => Self::sword(ToolTier::Wood),
            269 => Self::shovel(ToolTier::Wood),
            270 => Self::pickaxe(ToolTier::Wood),
            271 => Self::axe(ToolTier::Wood),
            // stone
            272 => Self::sword(ToolTier::Stone),
            273 => Self::shovel(ToolTier::Stone),
            274 => Self::pickaxe(ToolTier::Stone),
            275 => Self::axe(ToolTier::Stone),
            // diamond
            276 => Self::sword(ToolTier::Diamond),
            277 => Self::shovel(ToolTier::Diamond),
            278 => Self::pickaxe(ToolTier::Diamond),
            279 => Self::axe(ToolTier::Diamond),
            // gold
            283 => Self::sword(ToolTier::Gold),
            284 => Self::shovel(ToolTier::Gold),
            285 => Self::pickaxe(ToolTier::Gold),
            286 => Self::axe(ToolTier::Gold),
            // shears
            359 => Self::shears(),
            _ => Self::hand(),
        }
    }
}

// ---------------------------------------------------------------------------
// Block input contract (integrator adapts registry rows to this shape)
// ---------------------------------------------------------------------------

/// Surface category that changes tool speeds beyond kind matching
/// (cobweb / leaves / cloth for sword & shears specials).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlockSurface {
    /// Ordinary block: only the effective-tool speed rule applies.
    Normal,
    /// Cobweb (block 30): sword and shears both run at speed 15 and
    /// harvest.
    Web,
    /// Leaves (blocks 18/161): shears run at speed 5.
    Leaves,
    /// Cloth material (wool 35, carpet 171): shears run at speed 5.
    Cloth,
}

/// How a drop's stack damage (subtype meta) is derived from the broken
/// block state. Vanilla's `damageDropped(state)` per block, made
/// explicit so the registry/integrator encodes it once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DropMetaRule {
    /// Fixed damage value (stone -> cobblestone 0, coal ore -> coal 0).
    Fixed(u16),
    /// The block state's full meta (wool meta 14 -> wool damage 14).
    BlockMeta,
    /// Meta masked (log axis bits: drop meta `meta & 3`).
    BlockMetaMasked(u8),
}

impl DropMetaRule {
    pub const fn resolve(self, target: BlockState) -> u16 {
        match self {
            DropMetaRule::Fixed(damage) => damage,
            DropMetaRule::BlockMeta => target.meta() as u16,
            DropMetaRule::BlockMetaMasked(mask) => (target.meta() & mask) as u16,
        }
    }
}

/// One drop-table row. This is the contract proposed for B1's registry
/// drop data; the integrator adopts or maps onto it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DropSpec {
    pub item_id: u16,
    pub meta_rule: DropMetaRule,
    /// Inclusive count range rolled per break (before fortune).
    pub count_min: u8,
    pub count_max: u8,
    /// Drop probability in `0.0..=1.0`; `>= 1.0` always drops and
    /// consumes no RNG. Values above 1.0 are treated as 1.0.
    pub chance: f32,
    /// Whether Fortune multiplies this drop (vanilla ore drops: coal,
    /// diamond, emerald, lapis, redstone — **not** iron/gold).
    pub fortune_applies: bool,
}

impl DropSpec {
    /// Single always-drop with fixed meta — the common case.
    pub const fn fixed(item_id: u16, damage: u16) -> Self {
        Self {
            item_id,
            meta_rule: DropMetaRule::Fixed(damage),
            count_min: 1,
            count_max: 1,
            chance: 1.0,
            fortune_applies: false,
        }
    }

    /// Single always-drop, meta taken from the block state.
    pub const fn from_block_meta(item_id: u16) -> Self {
        Self {
            item_id,
            meta_rule: DropMetaRule::BlockMeta,
            count_min: 1,
            count_max: 1,
            chance: 1.0,
            fortune_applies: false,
        }
    }

    pub const fn count_range(mut self, min: u8, max: u8) -> Self {
        self.count_min = min;
        self.count_max = max;
        self
    }

    pub const fn chance(mut self, chance: f32) -> Self {
        self.chance = chance;
        self
    }

    pub const fn fortune_applies(mut self, applies: bool) -> Self {
        self.fortune_applies = applies;
        self
    }
}

/// Everything [`tick_breaking`] / [`roll_drops`] need to know about the
/// target block. See the module docs for field semantics and the worked
/// rows in the tests.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BreakingBlockInfo<'a> {
    /// Vanilla hardness. `< 0` (e.g. bedrock `-1`) = unbreakable outside
    /// creative; `0` = breaks on the first tick; NaN is treated as
    /// unbreakable defensively.
    pub hardness: f32,
    /// **Required** tool to harvest (drives divisor + drop eligibility).
    /// [`ToolKind::Hand`] = hand and every tool harvest.
    pub tool: ToolKind,
    /// Minimum tier level to harvest (`0` wood/gold, `1` stone,
    /// `2` iron, `3` diamond).
    pub min_level: u8,
    /// Tool kind that receives its material destroy speed. Usually the
    /// same as `tool`, but differs where the hand can harvest yet a tool
    /// is still faster (dirt: `tool = Hand`, `speed_tool = Shovel`;
    /// log: `tool = Hand`, `speed_tool = Axe`).
    /// [`ToolKind::Hand`] = no tool gets a speed bonus.
    pub speed_tool: ToolKind,
    /// Cobweb/leaves/cloth surface specials (sword/shears speeds).
    pub surface: BlockSurface,
    /// Normal drop table, rolled in order on a harvested break.
    pub drops: &'a [DropSpec],
    /// Silk-touch override drop. With silk touch held: `Some` drops
    /// exactly this (chance and fortune ignored, count from
    /// `count_min`, min 1); `None` drops nothing. Populate for every
    /// silkable block.
    pub silk_drop: Option<&'a DropSpec>,
}

impl<'a> BreakingBlockInfo<'a> {
    /// Minimal form from the spec contract (`speed_tool = tool`, no
    /// surface special, no silk drop) — use the builders to refine.
    pub const fn new(hardness: f32, tool: ToolKind, min_level: u8, drops: &'a [DropSpec]) -> Self {
        Self {
            hardness,
            tool,
            min_level,
            speed_tool: tool,
            surface: BlockSurface::Normal,
            drops,
            silk_drop: None,
        }
    }

    pub const fn with_speed_tool(mut self, speed_tool: ToolKind) -> Self {
        self.speed_tool = speed_tool;
        self
    }

    pub const fn with_surface(mut self, surface: BlockSurface) -> Self {
        self.surface = surface;
        self
    }

    pub const fn with_silk_drop(mut self, silk_drop: &'a DropSpec) -> Self {
        self.silk_drop = Some(silk_drop);
        self
    }

    /// Whether `tool` can harvest this block: required-kind match
    /// (or `tool == Hand` on the block) and tier level `>= min_level`.
    /// Cobweb is also harvested by sword and shears at any tier.
    pub fn can_harvest(&self, tool: &HeldTool) -> bool {
        if self.surface == BlockSurface::Web
            && matches!(tool.kind, ToolKind::Sword | ToolKind::Shears)
        {
            return true;
        }
        (self.tool == ToolKind::Hand || self.tool == tool.kind) && tool.level() >= self.min_level
    }

    /// Vanilla `getStrVsBlock` under the task-pinned speed table:
    /// effective-kind tools get their tier speed; sword/shears get the
    /// cobweb/leaves/cloth specials; everything else (including sword
    /// and shears against ordinary blocks) is the hand baseline `1`.
    pub fn destroy_speed(&self, tool: &HeldTool) -> f32 {
        match (tool.kind, self.surface) {
            (ToolKind::Sword, BlockSurface::Web) => return SWORD_VS_WEB_SPEED,
            (ToolKind::Shears, BlockSurface::Web) => return SHEARS_VS_WEB_SPEED,
            (ToolKind::Shears, BlockSurface::Leaves) => return SHEARS_VS_LEAVES_SPEED,
            (ToolKind::Shears, BlockSurface::Cloth) => return SHEARS_VS_CLOTH_SPEED,
            _ => {}
        }
        match tool.kind {
            ToolKind::Hand | ToolKind::Sword | ToolKind::Shears => BASE_DESTROY_SPEED,
            kind if kind == self.speed_tool => tool.tier.speed(),
            _ => BASE_DESTROY_SPEED,
        }
    }

    /// Progress added per tick: `speed / (hardness * 30)` harvestable,
    /// `speed / (hardness * 100)` otherwise. Unbreakable (hardness
    /// `< 0` or NaN) => `0`; hardness `0` => `1` (breaks this tick).
    pub fn damage_per_tick(&self, tool: &HeldTool) -> f32 {
        if is_unbreakable_hardness(self.hardness) {
            return 0.0;
        }
        if self.hardness == 0.0 {
            return 1.0;
        }
        let divisor = if self.can_harvest(tool) {
            HARVESTABLE_DIVISOR
        } else {
            UNHARVESTABLE_DIVISOR
        };
        self.destroy_speed(tool) / (self.hardness * divisor)
    }

    /// Ticks to break from zero progress: `ceil(hardness * divisor /
    /// speed)`, minimum 1. `None` when unbreakable (hardness `< 0` /
    /// NaN) outside creative (creative is instant regardless — see
    /// [`tick_breaking`]).
    pub fn break_time_ticks(&self, tool: &HeldTool) -> Option<u32> {
        if is_unbreakable_hardness(self.hardness) {
            return None;
        }
        if self.hardness == 0.0 {
            return Some(1);
        }
        let divisor = if self.can_harvest(tool) {
            HARVESTABLE_DIVISOR
        } else {
            UNHARVESTABLE_DIVISOR
        };
        let ticks = (self.hardness * divisor / self.destroy_speed(tool)).ceil();
        // ticks >= 1 by construction (positive hardness/speed); the
        // saturating cast also guards absurd finites.
        Some(if ticks >= 4_294_967_295.0 {
            u32::MAX
        } else {
            (ticks as u32).max(1)
        })
    }
}

impl Default for BreakingBlockInfo<'static> {
    /// Hardness-0 hand-harvested block with no drops (the trivial row).
    fn default() -> Self {
        Self::new(0.0, ToolKind::Hand, 0, &[])
    }
}

// ---------------------------------------------------------------------------
// Crack overlay
// ---------------------------------------------------------------------------

/// Crack overlay stage for a break progress value:
/// `floor(progress * 10)` clamped to `0..=9` (vanilla destroy-progress
/// stages 0..9; progress `1.0` maps to 9 — completion replaces the
/// block, so a live progress of exactly 1 is never displayed).
/// Negative, NaN and infinite inputs clamp defensively (NaN/inf -> 9
/// for `+inf`, 0 for NaN/negative).
pub fn crack_stage(progress: f32) -> u8 {
    if progress.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
        return 0; // covers <= 0 and NaN
    }
    if progress >= 1.0 {
        return 9; // covers +inf
    }
    (progress * 10.0) as u8
}

// ---------------------------------------------------------------------------
// Drops
// ---------------------------------------------------------------------------

/// Vanilla fortune multiplier: `1 + max(nextInt(fortune+2) - 1, 0)`.
/// Fortune 0 => `1` and consumes no RNG. Fortune III rolls uniformly
/// over {1, 1, 2, 3, 4} (mean 2.2) (**HIGH**).
pub fn fortune_multiplier(fortune_level: u8, rng: &mut JavaRandom) -> u32 {
    if fortune_level == 0 {
        return 1;
    }
    let roll = rng.next_int_bound(fortune_level as i32 + 2) - 1;
    (roll.max(0) + 1) as u32
}

/// Roll the full drop output for breaking `target` with `tool` in
/// `gamemode`. Empty when the gamemode drops nothing (creative /
/// spectator), when the tool cannot harvest, or when silk touch finds
/// no `silk_drop`. See the module docs for the exact RNG order. Counts
/// are clamped to the `u8` stack field (fortune-max tables stay far
/// below); splitting >64 counts into entity stacks is the integrator's.
pub fn roll_drops(
    info: &BreakingBlockInfo,
    target: BlockState,
    tool: &HeldTool,
    gamemode: GameMode,
    rng: &mut JavaRandom,
) -> Vec<ItemStack> {
    if !gamemode.drops_blocks_on_break() || !info.can_harvest(tool) {
        return Vec::new();
    }
    if tool.silk_touch {
        return match info.silk_drop {
            Some(spec) => vec![ItemStack::new(
                spec.item_id,
                spec.count_min.max(1),
                spec.meta_rule.resolve(target),
            )],
            None => Vec::new(),
        };
    }
    let mut out = Vec::new();
    for spec in info.drops {
        if spec.chance < 1.0 && rng.next_float() >= spec.chance {
            continue;
        }
        let mut count = if spec.count_max > spec.count_min {
            let span = spec.count_max - spec.count_min + 1;
            spec.count_min as u32 + rng.next_int_bound(span as i32) as u32
        } else {
            spec.count_min as u32
        };
        if count == 0 {
            continue;
        }
        if spec.fortune_applies && tool.fortune_level > 0 {
            count *= fortune_multiplier(tool.fortune_level, rng);
        }
        out.push(ItemStack::new(
            spec.item_id,
            count.min(u8::MAX as u32) as u8,
            spec.meta_rule.resolve(target),
        ));
    }
    out
}

// ---------------------------------------------------------------------------
// Breaking state machine
// ---------------------------------------------------------------------------

/// In-progress break: which block is being mined and the accumulated
/// vanilla `blockDamage` progress (`0.0` fresh, `>= 1.0` completes and
/// the state is cleared by [`tick_breaking`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BreakingState {
    pub pos: BlockPos,
    pub target: BlockState,
    pub progress: f32,
}

impl BreakingState {
    pub const fn new(pos: BlockPos, target: BlockState) -> Self {
        Self {
            pos,
            target,
            progress: 0.0,
        }
    }

    /// Crack overlay stage for the current progress, `0..=9`.
    pub fn crack_stage(&self) -> u8 {
        crack_stage(self.progress)
    }

    pub const fn is_target(&self, pos: BlockPos, target: BlockState) -> bool {
        self.pos.x == pos.x
            && self.pos.y == pos.y
            && self.pos.z == pos.z
            && self.target.raw() == target.raw()
    }
}

/// Why [`tick_breaking`] refused to mine (state is cleared).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BreakRefusal {
    /// Gamemode forbids breaking: spectator always; adventure without
    /// the held item's `CanDestroy` allowlist.
    GameModeDisallows,
    /// Target is air or a liquid (block ids 8/9 water, 10/11 lava).
    /// The attack raycast must exclude liquids; this is the defensive
    /// regression guard so fluids can never enter progress.
    InvalidTarget,
}

/// Payload of a completed break (see module docs, integration step 4).
#[derive(Clone, Debug, PartialEq)]
pub struct BreakCompletion {
    pub pos: BlockPos,
    /// The block state that was broken (integrator verifies the world
    /// still holds it before setting air).
    pub target: BlockState,
    /// Rolled drops: empty for creative, unharvested breaks, and
    /// drop-less blocks.
    pub drops: Vec<ItemStack>,
    /// Whether the tool could harvest (drop-eligible) this block.
    pub can_harvest: bool,
    /// Durability damage for the held tool (0 creative / hand).
    pub tool_damage: u8,
    /// Creative instant completion (including unbreakable blocks).
    pub instant: bool,
}

/// Per-tick outcome of [`tick_breaking`].
#[derive(Clone, Debug, PartialEq)]
pub enum BreakEvent {
    /// Attack not held; any in-progress state was cleared.
    Idle,
    /// Still mining; payload is the progress fraction `0.0..1.0`.
    Progress(f32),
    /// Block broke this tick; state was cleared.
    Completed(BreakCompletion),
    /// Mining is not allowed / target invalid; state was cleared.
    Refused(BreakRefusal),
}

impl BreakEvent {
    /// Crack stage of a `Progress` event (`0..=9`), else `None`.
    pub fn crack_stage(&self) -> Option<u8> {
        match self {
            BreakEvent::Progress(progress) => Some(crack_stage(*progress)),
            _ => None,
        }
    }
}

/// One tick of breaking inputs. `info` must describe `target` (the
/// integrator resolves it from the registry row for that state).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BreakTickInput<'a> {
    /// Attack (LMB) currently held.
    pub held_attack: bool,
    pub pos: BlockPos,
    pub target: BlockState,
    pub info: &'a BreakingBlockInfo<'a>,
    pub tool: HeldTool,
    pub gamemode: GameMode,
    /// Adventure `CanDestroy` decision for the held stack (ignored by
    /// survival/creative, never sufficient for spectator).
    pub item_allows_break: bool,
}

/// Advance breaking by one tick. `state` is the caller's
/// `Option<BreakingState>` (created on first tick against a target,
/// cleared on completion / release / target change / refusal).
/// Progress ticks consume no RNG; the completion tick rolls drops via
/// [`roll_drops`] with the injected `rng`.
///
/// Order of checks (pinned by tests): attack released -> `Idle`;
/// gamemode gate -> `Refused(GameModeDisallows)`; air/liquid target ->
/// `Refused(InvalidTarget)`; creative -> instant `Completed`
/// (hardness ignored); unbreakable hardness outside creative ->
/// `Progress(0.0)` forever; otherwise accumulate
/// [`BreakingBlockInfo::damage_per_tick`] with the *current* tick's
/// tool and complete at `>= 1.0` (within [`COMPLETION_EPSILON`]).
pub fn tick_breaking(
    state: &mut Option<BreakingState>,
    input: &BreakTickInput,
    rng: &mut JavaRandom,
) -> BreakEvent {
    if !input.held_attack {
        *state = None;
        return BreakEvent::Idle;
    }
    if !input
        .gamemode
        .can_break_blocks_with_item_allowlist(input.item_allows_break)
    {
        *state = None;
        return BreakEvent::Refused(BreakRefusal::GameModeDisallows);
    }
    let target_id = input.target.id().get();
    if input.target.is_air() || matches!(target_id, 8..=11) {
        *state = None;
        return BreakEvent::Refused(BreakRefusal::InvalidTarget);
    }

    let info = input.info;
    let can_harvest = info.can_harvest(&input.tool);

    if input.gamemode.insta_break() {
        *state = None;
        return BreakEvent::Completed(BreakCompletion {
            pos: input.pos,
            target: input.target,
            drops: roll_drops(info, input.target, &input.tool, input.gamemode, rng),
            can_harvest,
            tool_damage: 0,
            instant: true,
        });
    }

    let fresh = !matches!(
        state.as_ref(),
        Some(current) if current.is_target(input.pos, input.target)
    );
    if fresh {
        *state = Some(BreakingState::new(input.pos, input.target));
    }

    if is_unbreakable_hardness(info.hardness) {
        // Unbreakable outside creative (bedrock & friends): vanilla
        // adds speed/(negative*100) <= 0, so damage never climbs.
        return BreakEvent::Progress(0.0);
    }

    let current = state.as_mut().expect("state just ensured");
    current.progress += info.damage_per_tick(&input.tool);
    if current.progress + COMPLETION_EPSILON >= 1.0 {
        *state = None;
        return BreakEvent::Completed(BreakCompletion {
            pos: input.pos,
            target: input.target,
            drops: roll_drops(info, input.target, &input.tool, input.gamemode, rng),
            can_harvest,
            tool_damage: input.tool.block_destroy_damage(),
            instant: false,
        });
    }
    BreakEvent::Progress(current.progress.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc189_core::BlockId;

    const POS: BlockPos = BlockPos::new(3, 64, -7);

    fn state(id: u8, meta: u8) -> BlockState {
        BlockState::new(BlockId::new(id), meta)
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-5
    }

    // -- worked registry-style rows (the integrator contract) ---------------

    const COBBLESTONE_DROP: &[DropSpec] = &[DropSpec::fixed(4, 0)];
    const STONE_SILK_DROP: DropSpec = DropSpec::fixed(1, 0);
    const DIRT_DROP: &[DropSpec] = &[DropSpec::fixed(3, 0)];
    const COAL_DROP: &[DropSpec] = &[DropSpec::fixed(263, 0).fortune_applies(true)];
    const IRON_DROP: &[DropSpec] = &[DropSpec::fixed(265, 0)]; // fortune does NOT apply
    const STRING_DROP: &[DropSpec] = &[DropSpec::fixed(287, 0)];
    const BEDROCK_DROP: &[DropSpec] = &[DropSpec::fixed(7, 0)];
    const TALLGRASS_DROP: &[DropSpec] = &[DropSpec::fixed(31, 1)];
    const NEVER_DROP: &[DropSpec] = &[DropSpec::fixed(3, 0).chance(0.0)];
    const HALF_DROP: &[DropSpec] = &[DropSpec::fixed(3, 0).chance(0.5)];
    const RANGED_DROP: &[DropSpec] = &[DropSpec::fixed(3, 0).count_range(2, 4)];
    const WOOL_DROP: &[DropSpec] = &[DropSpec::from_block_meta(35)];

    fn stone_info() -> BreakingBlockInfo<'static> {
        // stone: hardness 1.5, pickaxe-required, level 0, drops cobble.
        BreakingBlockInfo::new(1.5, ToolKind::Pickaxe, 0, COBBLESTONE_DROP)
    }

    fn dirt_info() -> BreakingBlockInfo<'static> {
        // dirt: hardness 0.5, hand-harvested, shovel is merely faster.
        BreakingBlockInfo::new(0.5, ToolKind::Hand, 0, DIRT_DROP).with_speed_tool(ToolKind::Shovel)
    }

    fn coal_ore_info() -> BreakingBlockInfo<'static> {
        // coal ore: hardness 3.0, pickaxe, drops coal (fortune applies).
        BreakingBlockInfo::new(3.0, ToolKind::Pickaxe, 0, COAL_DROP)
    }

    fn input<'a>(
        info: &'a BreakingBlockInfo<'a>,
        tool: HeldTool,
        target: BlockState,
    ) -> BreakTickInput<'a> {
        BreakTickInput {
            held_attack: true,
            pos: POS,
            target,
            info,
            tool,
            gamemode: GameMode::Survival,
            item_allows_break: false,
        }
    }

    /// Tick until completion; returns (ticks elapsed, event). Panics if
    /// `max` ticks pass without completing.
    fn run_to_completion(
        state: &mut Option<BreakingState>,
        tick: &BreakTickInput,
        rng: &mut JavaRandom,
        max: u32,
    ) -> (u32, BreakEvent) {
        for n in 1..=max {
            let event = tick_breaking(state, tick, rng);
            if matches!(event, BreakEvent::Completed(_)) {
                return (n, event);
            }
            assert!(
                matches!(event, BreakEvent::Progress(_)),
                "tick {n}: unexpected event {event:?}"
            );
        }
        panic!("did not complete within {max} ticks");
    }

    fn completed(event: BreakEvent) -> BreakCompletion {
        match event {
            BreakEvent::Completed(c) => c,
            other => panic!("expected Completed, got {other:?}"),
        }
    }

    // -- tier / speed tables --------------------------------------------------

    #[test]
    fn tier_levels_and_speeds_table() {
        // (tier, level, speed) — gold: level 0, speed 12. HIGH confidence.
        let rows = [
            (ToolTier::Wood, 0, 2.0),
            (ToolTier::Stone, 1, 4.0),
            (ToolTier::Iron, 2, 6.0),
            (ToolTier::Diamond, 3, 8.0),
            (ToolTier::Gold, 0, 12.0),
        ];
        assert_eq!(ToolTier::ALL.len(), 5);
        for (tier, level, speed) in rows {
            assert_eq!(tier.level(), level, "{tier:?} level");
            assert_eq!(tier.speed(), speed, "{tier:?} speed");
        }
    }

    #[test]
    fn destroy_speed_effective_tool_and_baseline() {
        let stone = stone_info();
        assert_eq!(stone.destroy_speed(&HeldTool::hand()), 1.0);
        assert_eq!(stone.destroy_speed(&HeldTool::pickaxe(ToolTier::Wood)), 2.0);
        assert_eq!(
            stone.destroy_speed(&HeldTool::pickaxe(ToolTier::Stone)),
            4.0
        );
        assert_eq!(stone.destroy_speed(&HeldTool::pickaxe(ToolTier::Iron)), 6.0);
        assert_eq!(
            stone.destroy_speed(&HeldTool::pickaxe(ToolTier::Diamond)),
            8.0
        );
        assert_eq!(
            stone.destroy_speed(&HeldTool::pickaxe(ToolTier::Gold)),
            12.0
        );
        // Wrong-kind tools and blades/shears on ordinary blocks: baseline.
        assert_eq!(stone.destroy_speed(&HeldTool::axe(ToolTier::Diamond)), 1.0);
        assert_eq!(
            stone.destroy_speed(&HeldTool::shovel(ToolTier::Diamond)),
            1.0
        );
        assert_eq!(
            stone.destroy_speed(&HeldTool::sword(ToolTier::Diamond)),
            1.0
        );
        assert_eq!(stone.destroy_speed(&HeldTool::shears()), 1.0);
        // Dirt: shovel speed bonus applies although hand harvests.
        let dirt = dirt_info();
        assert_eq!(dirt.destroy_speed(&HeldTool::hand()), 1.0);
        assert_eq!(dirt.destroy_speed(&HeldTool::shovel(ToolTier::Wood)), 2.0);
        assert_eq!(dirt.destroy_speed(&HeldTool::shovel(ToolTier::Iron)), 6.0);
        assert_eq!(dirt.destroy_speed(&HeldTool::pickaxe(ToolTier::Gold)), 1.0);
    }

    #[test]
    fn sword_and_shears_surface_specials() {
        // Cobweb: hardness 4.0, sword/shears harvest at speed 15.
        let web = BreakingBlockInfo::new(4.0, ToolKind::Sword, 0, STRING_DROP)
            .with_surface(BlockSurface::Web);
        for tool in [
            HeldTool::sword(ToolTier::Wood),
            HeldTool::sword(ToolTier::Gold),
            HeldTool::shears(),
        ] {
            assert_eq!(web.destroy_speed(&tool), 15.0, "{tool:?}");
            assert!(web.can_harvest(&tool), "{tool:?}");
            // ceil(4*30/15) = 8 ticks.
            assert_eq!(web.break_time_ticks(&tool), Some(8), "{tool:?}");
        }
        assert_eq!(web.destroy_speed(&HeldTool::hand()), 1.0);
        assert!(!web.can_harvest(&HeldTool::hand()));

        // Leaves: hardness 0.2, hand-harvested, shears speed 5.
        let leaves = BreakingBlockInfo::new(0.2, ToolKind::Hand, 0, &[])
            .with_speed_tool(ToolKind::Shears)
            .with_surface(BlockSurface::Leaves);
        assert_eq!(leaves.destroy_speed(&HeldTool::shears()), 5.0);
        assert_eq!(leaves.break_time_ticks(&HeldTool::shears()), Some(2)); // ceil(6/5)
        assert_eq!(leaves.break_time_ticks(&HeldTool::hand()), Some(6)); // 0.2*30/1

        // Wool (cloth): hardness 0.8, hand-harvested, shears speed 5.
        let wool = BreakingBlockInfo::new(0.8, ToolKind::Hand, 0, &[])
            .with_speed_tool(ToolKind::Shears)
            .with_surface(BlockSurface::Cloth);
        assert_eq!(wool.destroy_speed(&HeldTool::shears()), 5.0);
        assert_eq!(wool.break_time_ticks(&HeldTool::shears()), Some(5)); // ceil(24/5)
        assert_eq!(wool.break_time_ticks(&HeldTool::hand()), Some(24));
    }

    #[test]
    fn from_item_id_tool_mapping() {
        assert_eq!(
            HeldTool::from_item_id(270),
            HeldTool::pickaxe(ToolTier::Wood)
        );
        assert_eq!(
            HeldTool::from_item_id(274),
            HeldTool::pickaxe(ToolTier::Stone)
        );
        assert_eq!(
            HeldTool::from_item_id(257),
            HeldTool::pickaxe(ToolTier::Iron)
        );
        assert_eq!(
            HeldTool::from_item_id(278),
            HeldTool::pickaxe(ToolTier::Diamond)
        );
        assert_eq!(
            HeldTool::from_item_id(285),
            HeldTool::pickaxe(ToolTier::Gold)
        );
        assert_eq!(
            HeldTool::from_item_id(256),
            HeldTool::shovel(ToolTier::Iron)
        );
        assert_eq!(HeldTool::from_item_id(271), HeldTool::axe(ToolTier::Wood));
        assert_eq!(
            HeldTool::from_item_id(276),
            HeldTool::sword(ToolTier::Diamond)
        );
        assert_eq!(HeldTool::from_item_id(359), HeldTool::shears());
        // Non-tools and hoes (290 = wooden hoe) fall back to hand.
        assert_eq!(HeldTool::from_item_id(260), HeldTool::hand());
        assert_eq!(HeldTool::from_item_id(290), HeldTool::hand());
        assert_eq!(HeldTool::from_item_id(0), HeldTool::hand());
    }

    // -- pinned break times (formula + live tick loop) ------------------------

    #[test]
    fn hand_on_stone_150_ticks_no_drop() {
        // Hand cannot harvest stone (pickaxe required): divisor 100,
        // speed 1 => 1.5*100/1 = 150 ticks, and no drop.
        let info = stone_info();
        let tool = HeldTool::hand();
        assert!(!info.can_harvest(&tool));
        assert!(close(info.damage_per_tick(&tool), 1.0 / 150.0));
        assert_eq!(info.break_time_ticks(&tool), Some(150));

        let mut break_state = None;
        let mut rng = JavaRandom::new(42);
        let tick = input(&info, tool, state(1, 0));
        // 149 ticks: still in progress, progress just below 1.
        for _ in 0..149 {
            let event = tick_breaking(&mut break_state, &tick, &mut rng);
            assert!(matches!(event, BreakEvent::Progress(_)), "{event:?}");
        }
        let p = break_state.expect("still breaking").progress;
        assert!(p < 1.0 && close(p, 149.0 / 150.0), "progress {p}");
        // Tick 150 completes with no drops.
        let c = completed(tick_breaking(&mut break_state, &tick, &mut rng));
        assert!(c.drops.is_empty(), "unharvested stone drops nothing");
        assert!(!c.can_harvest);
        assert_eq!(c.tool_damage, 0);
        assert!(break_state.is_none(), "state cleared on completion");
    }

    #[test]
    fn wooden_pickaxe_on_stone_23_ticks_drops_cobble() {
        // canHarvest: ceil(1.5*30/2) = ceil(22.5) = 23 ticks, cobble drop.
        let info = stone_info();
        let tool = HeldTool::pickaxe(ToolTier::Wood);
        assert!(info.can_harvest(&tool));
        assert_eq!(info.break_time_ticks(&tool), Some(23));

        let mut break_state = None;
        let mut rng = JavaRandom::new(7);
        let (ticks, event) = run_to_completion(
            &mut break_state,
            &input(&info, tool, state(1, 0)),
            &mut rng,
            100,
        );
        assert_eq!(ticks, 23);
        let c = completed(event);
        assert_eq!(c.drops, vec![ItemStack::new(4, 1, 0)]);
        assert!(c.can_harvest);
        assert_eq!(c.tool_damage, 1);
        assert!(!c.instant);
        assert_eq!(c.pos, POS);
        assert_eq!(c.target, state(1, 0));
    }

    #[test]
    fn hand_on_dirt_15_ticks_drops_dirt() {
        // Dirt hardness 0.5, hand harvests: ceil(0.5*30/1) = 15 ticks.
        let info = dirt_info();
        let tool = HeldTool::hand();
        assert!(info.can_harvest(&tool));
        assert_eq!(info.break_time_ticks(&tool), Some(15));

        let mut break_state = None;
        let mut rng = JavaRandom::new(7);
        let (ticks, event) = run_to_completion(
            &mut break_state,
            &input(&info, tool, state(3, 0)),
            &mut rng,
            100,
        );
        assert_eq!(ticks, 15);
        assert_eq!(completed(event).drops, vec![ItemStack::new(3, 1, 0)]);
    }

    #[test]
    fn break_time_ticks_matches_tick_loop_table() {
        // (info, tool, target, expected ticks) — the closed form and the
        // accumulated-progress loop must agree exactly.
        let stone = stone_info();
        let dirt = dirt_info();
        let rows: [(BreakingBlockInfo<'static>, HeldTool, BlockState, u32); 5] = [
            (stone, HeldTool::hand(), state(1, 0), 150),
            (stone, HeldTool::pickaxe(ToolTier::Wood), state(1, 0), 23),
            // gold pickaxe on stone: ceil(45/12) = 4 (level 0 suffices).
            (stone, HeldTool::pickaxe(ToolTier::Gold), state(1, 0), 4),
            (dirt, HeldTool::hand(), state(3, 0), 15),
            // iron shovel on dirt: ceil(0.5*30/6) = ceil(2.5) = 3.
            (dirt, HeldTool::shovel(ToolTier::Iron), state(3, 0), 3),
        ];
        for (info, tool, target, expected) in rows {
            assert_eq!(
                info.break_time_ticks(&tool),
                Some(expected),
                "{tool:?} closed form"
            );
            let mut break_state = None;
            let mut rng = JavaRandom::new(1);
            let (ticks, _) =
                run_to_completion(&mut break_state, &input(&info, tool, target), &mut rng, 500);
            assert_eq!(ticks, expected, "{tool:?} tick loop");
        }
    }

    #[test]
    fn harvest_level_gates_divisor_and_drops() {
        // Iron ore: hardness 3.0, pickaxe min_level 2, drops iron ingot.
        let iron_ore = BreakingBlockInfo::new(3.0, ToolKind::Pickaxe, 2, IRON_DROP);
        // Stone pickaxe (level 1): too weak — divisor 100, speed 4 =>
        // 3*100/4 = 75 ticks, no drop.
        let stone_pick = HeldTool::pickaxe(ToolTier::Stone);
        assert!(!iron_ore.can_harvest(&stone_pick));
        assert_eq!(iron_ore.break_time_ticks(&stone_pick), Some(75));
        let mut rng = JavaRandom::new(3);
        assert!(roll_drops(
            &iron_ore,
            state(15, 0),
            &stone_pick,
            GameMode::Survival,
            &mut rng
        )
        .is_empty());
        // Gold pickaxe (level 0, speed 12): fast but still cannot harvest.
        let gold_pick = HeldTool::pickaxe(ToolTier::Gold);
        assert_eq!(iron_ore.destroy_speed(&gold_pick), 12.0);
        assert_eq!(iron_ore.break_time_ticks(&gold_pick), Some(25)); // 300/12
                                                                     // Iron pickaxe (level 2): harvests — 3*30/6 = 15 ticks, drops iron.
        let iron_pick = HeldTool::pickaxe(ToolTier::Iron);
        assert!(iron_ore.can_harvest(&iron_pick));
        assert_eq!(iron_ore.break_time_ticks(&iron_pick), Some(15));
        assert_eq!(
            roll_drops(
                &iron_ore,
                state(15, 0),
                &iron_pick,
                GameMode::Survival,
                &mut rng
            ),
            vec![ItemStack::new(265, 1, 0)]
        );

        // Obsidian: hardness 50, pickaxe min_level 3 (diamond).
        let obsidian = BreakingBlockInfo::new(50.0, ToolKind::Pickaxe, 3, &[]);
        let diamond_pick = HeldTool::pickaxe(ToolTier::Diamond);
        assert_eq!(obsidian.break_time_ticks(&diamond_pick), Some(188)); // ceil(1500/8)
                                                                         // Iron pickaxe: speed still applies (effective tool), divisor 100.
        assert_eq!(obsidian.break_time_ticks(&iron_pick), Some(834)); // ceil(5000/6)
    }

    #[test]
    fn bedrock_unbreakable_in_survival_instant_in_creative() {
        let bedrock = BreakingBlockInfo::new(-1.0, ToolKind::Pickaxe, 3, BEDROCK_DROP);
        let tool = HeldTool::pickaxe(ToolTier::Diamond);
        assert_eq!(bedrock.break_time_ticks(&tool), None);
        assert_eq!(bedrock.damage_per_tick(&tool), 0.0);

        let mut break_state = None;
        let mut rng = JavaRandom::new(5);
        let tick = input(&bedrock, tool, state(7, 0));
        for _ in 0..200 {
            assert_eq!(
                tick_breaking(&mut break_state, &tick, &mut rng),
                BreakEvent::Progress(0.0)
            );
        }
        assert_eq!(break_state.expect("still targeted").progress, 0.0);

        // Creative breaks bedrock instantly (vanilla), still no drops.
        let mut creative = input(&bedrock, tool, state(7, 0));
        creative.gamemode = GameMode::Creative;
        let c = completed(tick_breaking(&mut break_state, &creative, &mut rng));
        assert!(c.instant);
        assert!(c.drops.is_empty());
        assert!(break_state.is_none());
    }

    #[test]
    fn creative_instant_first_tick_no_drops_no_tool_damage() {
        let info = stone_info();
        let mut tick = input(&info, HeldTool::pickaxe(ToolTier::Wood), state(1, 0));
        tick.gamemode = GameMode::Creative;
        let mut break_state = None;
        let mut rng = JavaRandom::new(9);
        let c = completed(tick_breaking(&mut break_state, &tick, &mut rng));
        assert!(c.instant);
        assert!(
            c.drops.is_empty(),
            "creative drops_blocks_on_break is false"
        );
        assert_eq!(c.tool_damage, 0);
        assert!(break_state.is_none());
    }

    #[test]
    fn zero_hardness_breaks_first_tick() {
        // e.g. a tallgrass/torch-style hardness-0 block.
        let info = BreakingBlockInfo::new(0.0, ToolKind::Hand, 0, TALLGRASS_DROP);
        let tool = HeldTool::hand();
        assert_eq!(info.break_time_ticks(&tool), Some(1));
        assert_eq!(info.damage_per_tick(&tool), 1.0);
        let mut break_state = None;
        let mut rng = JavaRandom::new(0);
        let (ticks, event) = run_to_completion(
            &mut break_state,
            &input(&info, tool, state(31, 1)),
            &mut rng,
            10,
        );
        assert_eq!(ticks, 1);
        assert_eq!(completed(event).drops, vec![ItemStack::new(31, 1, 1)]);
    }

    // -- crack stages ---------------------------------------------------------

    #[test]
    fn crack_stage_boundaries() {
        assert_eq!(crack_stage(0.0), 0);
        assert_eq!(crack_stage(0.09), 0);
        assert_eq!(crack_stage(0.1), 1);
        assert_eq!(crack_stage(0.19), 1);
        assert_eq!(crack_stage(0.2), 2);
        assert_eq!(crack_stage(0.5), 5);
        assert_eq!(crack_stage(0.99), 9);
        assert_eq!(crack_stage(1.0), 9);
        assert_eq!(crack_stage(1.5), 9);
        assert_eq!(crack_stage(-0.3), 0);
        assert_eq!(crack_stage(f32::NAN), 0);
        assert_eq!(crack_stage(f32::INFINITY), 9);
        // Event helper mirrors the free function.
        assert_eq!(BreakEvent::Progress(0.99).crack_stage(), Some(9));
        assert_eq!(BreakEvent::Progress(0.0).crack_stage(), Some(0));
        assert_eq!(BreakEvent::Idle.crack_stage(), None);
        // State helper.
        let mut s = BreakingState::new(POS, state(1, 0));
        assert_eq!(s.crack_stage(), 0);
        s.progress = 0.35;
        assert_eq!(s.crack_stage(), 3);
    }

    #[test]
    fn progress_events_carry_fraction_and_stage() {
        // Wood pickaxe on stone: per-tick 2/45 ≈ 0.0444.
        let info = stone_info();
        let tool = HeldTool::pickaxe(ToolTier::Wood);
        let mut break_state = None;
        let mut rng = JavaRandom::new(2);
        let tick = input(&info, tool, state(1, 0));
        for expect_tick in 1..=3u32 {
            let event = tick_breaking(&mut break_state, &tick, &mut rng);
            let progress = match event {
                BreakEvent::Progress(p) => p,
                other => panic!("tick {expect_tick}: {other:?}"),
            };
            assert!(
                close(progress, expect_tick as f32 * 2.0 / 45.0),
                "{progress}"
            );
            assert_eq!(break_state.expect("mining").progress, progress);
        }
        // Progress ticks consume no RNG.
        let mut rng2 = JavaRandom::new(2);
        assert_eq!(rng.raw_seed(), rng2.raw_seed(), "no RNG on progress ticks");
        let _ = &mut rng2;
    }

    // -- state machine edges ----------------------------------------------------

    #[test]
    fn releasing_attack_resets_progress() {
        let info = stone_info();
        let tool = HeldTool::pickaxe(ToolTier::Wood);
        let mut break_state = None;
        let mut rng = JavaRandom::new(4);
        let held = input(&info, tool, state(1, 0));
        for _ in 0..5 {
            tick_breaking(&mut break_state, &held, &mut rng);
        }
        assert!(break_state.is_some());
        let released = BreakTickInput {
            held_attack: false,
            ..held
        };
        assert_eq!(
            tick_breaking(&mut break_state, &released, &mut rng),
            BreakEvent::Idle
        );
        assert!(break_state.is_none());
        // Re-pressing starts from zero again.
        let event = tick_breaking(&mut break_state, &held, &mut rng);
        assert_eq!(event.crack_stage(), Some(0));
        assert!(close(break_state.expect("mining").progress, 2.0 / 45.0));
    }

    #[test]
    fn target_change_restarts_progress() {
        let stone = stone_info();
        let dirt = dirt_info();
        let tool = HeldTool::pickaxe(ToolTier::Wood);
        let mut break_state = None;
        let mut rng = JavaRandom::new(4);
        let stone_tick = input(&stone, tool, state(1, 0));
        for _ in 0..10 {
            tick_breaking(&mut break_state, &stone_tick, &mut rng);
        }
        assert!(break_state.expect("mining stone").progress > 0.4);
        // Same position, different block state: fresh progress with the
        // new block's rate (dirt with a pickaxe: speed 1 — pickaxe is
        // not dirt's speed tool — harvestable, 1/(0.5*30) per tick).
        let dirt_tick = input(&dirt, tool, state(3, 0));
        let event = tick_breaking(&mut break_state, &dirt_tick, &mut rng);
        assert_eq!(event.crack_stage(), Some(0));
        assert!(close(
            break_state.expect("mining dirt").progress,
            1.0 / 15.0
        ));
        // Different position, same block: also a restart.
        let mut moved = input(&stone, tool, state(1, 0));
        moved.pos = BlockPos::new(4, 64, -7);
        tick_breaking(&mut break_state, &moved, &mut rng);
        assert!(close(
            break_state.expect("mining moved stone").progress,
            2.0 / 45.0
        ));
    }

    #[test]
    fn tool_switch_keeps_progress_takes_new_speed() {
        // Vanilla: damage accumulates; the current tool's speed applies
        // from the tick it is held (integrator passes the new tool).
        let info = stone_info();
        let mut break_state = None;
        let mut rng = JavaRandom::new(6);
        let wood = input(&info, HeldTool::pickaxe(ToolTier::Wood), state(1, 0));
        for _ in 0..10 {
            tick_breaking(&mut break_state, &wood, &mut rng);
        }
        // 10 ticks at 2/45 ≈ 0.444; switch to diamond pickaxe (8/45 per
        // tick): needs ceil((1-0.444)*45/8) = ceil(3.125) = 4 more ticks.
        assert!(close(
            break_state.expect("wood-mined").progress,
            20.0 / 45.0
        ));
        let diamond = input(&info, HeldTool::pickaxe(ToolTier::Diamond), state(1, 0));
        let (ticks, event) = run_to_completion(&mut break_state, &diamond, &mut rng, 20);
        assert_eq!(ticks, 4);
        assert_eq!(completed(event).drops, vec![ItemStack::new(4, 1, 0)]);
    }

    #[test]
    fn gamemode_gating_spectator_and_adventure() {
        let info = dirt_info();
        let tool = HeldTool::hand();
        let mut rng = JavaRandom::new(8);

        // Spectator: always refused, allowlist or not.
        let mut break_state = Some(BreakingState::new(POS, state(3, 0)));
        let mut tick = input(&info, tool, state(3, 0));
        tick.gamemode = GameMode::Spectator;
        tick.item_allows_break = true;
        assert_eq!(
            tick_breaking(&mut break_state, &tick, &mut rng),
            BreakEvent::Refused(BreakRefusal::GameModeDisallows)
        );
        assert!(break_state.is_none());

        // Adventure without CanDestroy: refused.
        tick.gamemode = GameMode::Adventure;
        tick.item_allows_break = false;
        assert_eq!(
            tick_breaking(&mut break_state, &tick, &mut rng),
            BreakEvent::Refused(BreakRefusal::GameModeDisallows)
        );
        // Adventure with CanDestroy for this block: mines normally
        // (timed, drops — not insta-break).
        tick.item_allows_break = true;
        let (ticks, event) = run_to_completion(&mut break_state, &tick, &mut rng, 100);
        assert_eq!(ticks, 15);
        let c = completed(event);
        assert!(!c.instant);
        assert_eq!(c.drops, vec![ItemStack::new(3, 1, 0)]);

        // Survival ignores the allowlist flag (always allowed).
        let mut survival = input(&info, tool, state(3, 0));
        survival.item_allows_break = false;
        assert!(matches!(
            tick_breaking(&mut break_state, &survival, &mut rng),
            BreakEvent::Progress(_)
        ));
    }

    #[test]
    fn liquid_and_air_targets_refused() {
        // Regression: water (8/9) and lava (10/11) are never break
        // targets — the raycast excludes them, and tick_breaking
        // refuses defensively even if handed one.
        let info = BreakingBlockInfo::new(0.5, ToolKind::Hand, 0, &[]);
        let tool = HeldTool::hand();
        let mut rng = JavaRandom::new(11);
        for (name, target) in [
            ("air", state(0, 0)),
            ("flowing_water", state(8, 0)),
            ("water", state(9, 0)),
            ("flowing_lava", state(10, 0)),
            ("lava", state(11, 0)),
        ] {
            let mut break_state = Some(BreakingState::new(POS, state(3, 0)));
            let tick = input(&info, tool, target);
            assert_eq!(
                tick_breaking(&mut break_state, &tick, &mut rng),
                BreakEvent::Refused(BreakRefusal::InvalidTarget),
                "{name} must be refused"
            );
            assert!(break_state.is_none(), "{name}: state cleared");
        }
        // Creative does not override the liquid guard.
        let mut tick = input(&info, tool, state(9, 0));
        tick.gamemode = GameMode::Creative;
        let mut break_state = None;
        assert_eq!(
            tick_breaking(&mut break_state, &tick, &mut rng),
            BreakEvent::Refused(BreakRefusal::InvalidTarget)
        );
    }

    // -- drops: silk, fortune, chance, meta ------------------------------------

    #[test]
    fn silk_touch_stone_drops_stone_not_cobble() {
        let mut info = stone_info();
        info.silk_drop = Some(&STONE_SILK_DROP);
        let silk_pick = HeldTool::pickaxe(ToolTier::Wood).with_enchants(true, 0);
        // Direct roll…
        let mut rng = JavaRandom::new(13);
        assert_eq!(
            roll_drops(&info, state(1, 0), &silk_pick, GameMode::Survival, &mut rng),
            vec![ItemStack::new(1, 1, 0)]
        );
        // …and through the full tick loop (23 ticks with a wood pickaxe).
        let mut break_state = None;
        let (ticks, event) = run_to_completion(
            &mut break_state,
            &input(&info, silk_pick, state(1, 0)),
            &mut rng,
            100,
        );
        assert_eq!(ticks, 23);
        assert_eq!(completed(event).drops, vec![ItemStack::new(1, 1, 0)]);
        // Silk with no silk_drop populated: drops nothing (documented).
        let bare = stone_info();
        assert!(
            roll_drops(&bare, state(1, 0), &silk_pick, GameMode::Survival, &mut rng).is_empty()
        );
        // Silk still needs canHarvest: hand + silk on stone drops nothing.
        let silk_hand = HeldTool::hand().with_enchants(true, 0);
        assert!(
            roll_drops(&info, state(1, 0), &silk_hand, GameMode::Survival, &mut rng).is_empty()
        );
    }

    #[test]
    fn fortune_multiplier_distribution_fortune3() {
        // Multiplier = 1 + max(nextInt(5)-1, 0): {1,1,2,3,4} uniform,
        // mean 2.2. Deterministic JavaRandom stream — bounds are loose
        // around the true mean so only a formula change can fail this.
        let mut rng = JavaRandom::new(99);
        let mut counts = [0u32; 5];
        let mut total = 0u64;
        let n = 10_000u64;
        for _ in 0..n {
            let m = fortune_multiplier(3, &mut rng);
            assert!((1..=4).contains(&m), "multiplier {m} out of 1..=4");
            counts[m as usize] += 1;
            total += m as u64;
        }
        for (m, &count) in counts.iter().enumerate().skip(1) {
            assert!(count > 0, "multiplier {m} never rolled");
        }
        let mean = total as f64 / n as f64;
        assert!(
            (2.0..=2.4).contains(&mean),
            "fortune III mean {mean}, expected ~2.2"
        );
        // Fortune 0: always 1, no RNG consumed.
        let seed_before = rng.raw_seed();
        assert_eq!(fortune_multiplier(0, &mut rng), 1);
        assert_eq!(rng.raw_seed(), seed_before);
        // Fortune I: {1,1,2} — multipliers only 1 or 2.
        for _ in 0..200 {
            assert!((1..=2).contains(&fortune_multiplier(1, &mut rng)));
        }
    }

    #[test]
    fn fortune_coal_ore_seeded_bounds_and_iron_unaffected() {
        // Coal ore with Fortune III iron pickaxe: count = 1 * fortune
        // multiplier, so every roll lands in 1..=4 with mean ~2.2.
        let coal = coal_ore_info();
        let tool = HeldTool::pickaxe(ToolTier::Iron).with_enchants(false, 3);
        let mut rng = JavaRandom::new(2024);
        let mut seen = [false; 5];
        let mut total = 0u64;
        let n = 4_000u64;
        for _ in 0..n {
            let drops = roll_drops(&coal, state(16, 0), &tool, GameMode::Survival, &mut rng);
            assert_eq!(drops.len(), 1);
            let count = drops[0].count as u32;
            assert!((1..=4).contains(&count), "coal count {count}");
            assert_eq!(drops[0].id, 263);
            seen[count as usize] = true;
            total += count as u64;
        }
        assert!(
            seen[1] && seen[2] && seen[3] && seen[4],
            "all multipliers seen"
        );
        let mean = total as f64 / n as f64;
        assert!((2.0..=2.4).contains(&mean), "coal fortune mean {mean}");

        // Iron ore in vanilla: fortune does NOT apply (flag off) — always 1.
        let iron_ore = BreakingBlockInfo::new(3.0, ToolKind::Pickaxe, 2, IRON_DROP);
        for _ in 0..200 {
            assert_eq!(
                roll_drops(&iron_ore, state(15, 0), &tool, GameMode::Survival, &mut rng),
                vec![ItemStack::new(265, 1, 0)]
            );
        }
        // Fortune 0 coal: exactly 1, and (chance/count trivial) no RNG spent.
        let plain = HeldTool::pickaxe(ToolTier::Iron);
        let seed_before = rng.raw_seed();
        assert_eq!(
            roll_drops(&coal, state(16, 0), &plain, GameMode::Survival, &mut rng),
            vec![ItemStack::new(263, 1, 0)]
        );
        assert_eq!(rng.raw_seed(), seed_before);
    }

    #[test]
    fn drop_chance_and_count_range_bounds() {
        // Chance 0: never. Chance 0.5 over 4000 seeded rolls: ~half.
        let never = BreakingBlockInfo::new(0.5, ToolKind::Hand, 0, NEVER_DROP);
        let half = BreakingBlockInfo::new(0.5, ToolKind::Hand, 0, HALF_DROP);
        let ranged = BreakingBlockInfo::new(0.5, ToolKind::Hand, 0, RANGED_DROP);
        let tool = HeldTool::hand();
        let mut rng = JavaRandom::new(777);
        for _ in 0..200 {
            assert!(
                roll_drops(&never, state(3, 0), &tool, GameMode::Survival, &mut rng).is_empty()
            );
        }
        let mut hits = 0u32;
        let n = 4_000u32;
        for _ in 0..n {
            if !roll_drops(&half, state(3, 0), &tool, GameMode::Survival, &mut rng).is_empty() {
                hits += 1;
            }
        }
        let frac = hits as f64 / n as f64;
        assert!((0.44..=0.56).contains(&frac), "chance 0.5 rolled {frac}");

        let mut seen = [false; 5];
        for _ in 0..2_000 {
            let drops = roll_drops(&ranged, state(3, 0), &tool, GameMode::Survival, &mut rng);
            assert_eq!(drops.len(), 1);
            let count = drops[0].count;
            assert!((2..=4).contains(&count), "count {count} out of 2..=4");
            seen[count as usize] = true;
        }
        assert!(seen[2] && seen[3] && seen[4], "count range extremes seen");
    }

    #[test]
    fn drop_meta_rules() {
        let tool = HeldTool::hand();
        let mut rng = JavaRandom::new(21);
        // Wool: damage from block meta (red wool meta 14).
        let wool = BreakingBlockInfo::new(0.8, ToolKind::Hand, 0, WOOL_DROP);
        assert_eq!(
            roll_drops(&wool, state(35, 14), &tool, GameMode::Survival, &mut rng),
            vec![ItemStack::new(35, 1, 14)]
        );
        // Masked meta (log axis bits): meta 1|(2<<2)=9 -> damage 1.
        let log = BreakingBlockInfo::new(
            2.0,
            ToolKind::Hand,
            0,
            &[DropSpec {
                item_id: 17,
                meta_rule: DropMetaRule::BlockMetaMasked(3),
                count_min: 1,
                count_max: 1,
                chance: 1.0,
                fortune_applies: false,
            }],
        );
        assert_eq!(
            roll_drops(&log, state(17, 9), &tool, GameMode::Survival, &mut rng),
            vec![ItemStack::new(17, 1, 1)]
        );
        // Fixed meta ignores the block meta (granite stone -> cobble 0).
        let stone = stone_info();
        let pick = HeldTool::pickaxe(ToolTier::Wood);
        assert_eq!(
            roll_drops(&stone, state(1, 1), &pick, GameMode::Survival, &mut rng),
            vec![ItemStack::new(4, 1, 0)]
        );
    }

    #[test]
    fn roll_drops_gamemode_and_sword_tool_damage() {
        let info = stone_info();
        let pick = HeldTool::pickaxe(ToolTier::Wood);
        let mut rng = JavaRandom::new(31);
        // Creative / spectator: no drops even when harvestable.
        assert!(roll_drops(&info, state(1, 0), &pick, GameMode::Creative, &mut rng).is_empty());
        assert!(roll_drops(&info, state(1, 0), &pick, GameMode::Spectator, &mut rng).is_empty());
        // Adventure (drop-eligible mode once the allowlist passed the
        // break gate) drops normally.
        assert_eq!(
            roll_drops(&info, state(1, 0), &pick, GameMode::Adventure, &mut rng),
            vec![ItemStack::new(4, 1, 0)]
        );
        // Tool wear on completion: sword 2, other tools 1, hand 0.
        assert_eq!(HeldTool::sword(ToolTier::Iron).block_destroy_damage(), 2);
        assert_eq!(HeldTool::axe(ToolTier::Iron).block_destroy_damage(), 1);
        assert_eq!(HeldTool::shears().block_destroy_damage(), 1);
        assert_eq!(HeldTool::hand().block_destroy_damage(), 0);
    }
}
