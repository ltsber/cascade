//! Typed block-entity (tile entity) states for the 1.8.9 container
//! blocks: chest, furnace, dispenser, dropper, hopper, brewing
//! stand, beacon and jukebox.
//!
//! This module is pure data plus small logic helpers: fixed-size
//! slot grids, the vanilla furnace state machine (reused from
//! [`crate::inventory::FurnaceState`], not duplicated here), a
//! hopper transfer-cooldown counter, a brewing timer, the beacon
//! pyramid scan over a block-id closure, and jukebox record
//! insert/eject. There is no rendering and no screen logic here.
//! Neighbor-dependent behavior (hopper pull/push between blocks,
//! dispenser projectile/item ejection into the world, potion
//! transformation, beacon effect application) needs world state
//! this module deliberately does not own; the fields such behavior
//! drives are carried here.
//!
//! Persistence bridge: [`TileEntityState::to_nbt_compound`] and
//! [`TileEntityState::from_nbt_compound`] convert between these
//! typed states and the 1.8.9 on-disk compound shape (`x`/`y`/`z`/
//! `id` plus type fields, items as a compound list with
//! `Slot`/`id`/`Count`/`Damage`). The world chunk store keeps the
//! compound verbatim; this conversion is the typed view of it.
//! Entities with no typed state here (for example `MobSpawner`)
//! stay verbatim-only: `from_nbt_compound` returns `None` for them.
//!
//! Furnace numbers (from [`crate::inventory::FUEL_BURN_TICKS`],
//! [`crate::inventory::burn_time`] and
//! [`crate::inventory::COOK_DURATION_TICKS`]): cooking takes 200
//! ticks (10 s); one coal/charcoal burns 1600 ticks, a coal block
//! 16000, a lava bucket 20000 (leaving an empty bucket), a blaze
//! rod 2400, planks/logs 300, wooden tools 200, wooden slabs 150,
//! sticks and saplings 100. Blaze powder (377) is not in that
//! table, so it currently burns for 0 ticks as furnace fuel.
//!
//! The enchanting table (116) has no typed state here: it stores
//! no items and no counters; its power is derived from the
//! surrounding block layout at interaction time. The anvil (145)
//! likewise has no tile entity — its damage stage lives in block
//! metadata bits 2–3 (`(meta >> 2) & 3`, see the registry drop
//! rule), with facing in the low two bits.
//!
//! Chest `Lock` NBT is not modeled: states here are always
//! unlocked, and a `Lock` key present on read is ignored. Ender
//! chests share [`ChestState`] storage shape; their contents are
//! per-player in the original game, which this state does not
//! express.

use crate::inventory::{FurnaceState, ItemStack};
use mc189_core::BlockPos;
use mc189_java_math::JavaRandom;
use mc189_nbt::Tag;

pub use crate::inventory::FurnaceState as FurnaceTileState;

/// Furnace cook duration in ticks (10 s at 20 ticks/s).
pub const FURNACE_COOK_TICKS: u32 = crate::inventory::COOK_DURATION_TICKS;
/// Brewing operation duration in ticks (20 s).
pub const BREW_TICKS: u16 = 400;
/// Ticks between hopper transfer attempts after a successful move.
pub const HOPPER_COOLDOWN_TICKS: i32 = 8;

pub const CHEST_SLOTS: usize = 27;
pub const DISPENSER_SLOTS: usize = 9;
pub const HOPPER_SLOTS: usize = 5;
/// Brewing stand slots: 0..=2 bottles, 3 ingredient, 4 fuel.
pub const BREWING_SLOTS: usize = 5;
pub const BREW_INGREDIENT_SLOT: usize = 3;
pub const BREW_FUEL_SLOT: usize = 4;

/// A fixed-size grid of item slots shared by the tile-entity
/// states. Slot indices are the inventory indices used in the
/// on-disk `Items` list.
#[derive(Debug, Clone, PartialEq)]
pub struct SlotGrid<const N: usize> {
    pub slots: [Option<ItemStack>; N],
}

impl<const N: usize> Default for SlotGrid<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> SlotGrid<N> {
    pub fn new() -> Self {
        Self {
            slots: std::array::from_fn(|_| None),
        }
    }

    pub fn get(&self, index: usize) -> Option<&ItemStack> {
        self.slots.get(index).and_then(|s| s.as_ref())
    }

    pub fn get_mut(&mut self, index: usize) -> Option<&mut ItemStack> {
        self.slots.get_mut(index).and_then(|s| s.as_mut())
    }

    /// Place `stack` at `index` (empty stacks normalize to `None`).
    /// Returns `false` when `index` is out of range.
    pub fn set(&mut self, index: usize, stack: Option<ItemStack>) -> bool {
        match self.slots.get_mut(index) {
            Some(slot) => {
                *slot = stack.filter(|s| !s.is_empty());
                true
            }
            None => false,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.slots.iter().all(|s| s.is_none())
    }

    pub fn nonempty_count(&self) -> usize {
        self.slots.iter().filter(|s| s.is_some()).count()
    }

    /// Insert `stack` merge-first, then into empty slots (the
    /// ordering of [`crate::inventory::Inventory`]'s insertion).
    /// Returns the remainder that did not fit, or `None` when all
    /// of it was inserted (or the input stack was empty).
    pub fn insert(&mut self, mut stack: ItemStack, max_stack: u8) -> Option<ItemStack> {
        if stack.is_empty() || max_stack == 0 {
            return if stack.is_empty() { None } else { Some(stack) };
        }
        // Pass 1: merge into existing mergeable stacks.
        for slot in self.slots.iter_mut() {
            if stack.count == 0 {
                break;
            }
            if slot
                .as_ref()
                .is_some_and(|existing| stack.can_merge_with(existing))
            {
                match stack.merge_into(slot, max_stack) {
                    None => stack.count = 0,
                    Some(rest) => stack = rest,
                }
            }
        }
        // Pass 2: fill empty slots.
        if stack.count > 0 {
            for slot in self.slots.iter_mut() {
                if stack.count == 0 {
                    break;
                }
                if slot.is_none() {
                    match stack.merge_into(slot, max_stack) {
                        None => stack.count = 0,
                        Some(rest) => stack = rest,
                    }
                }
            }
        }
        if stack.count == 0 {
            None
        } else {
            Some(stack)
        }
    }
}

/// Chest contents (27 slots). A double chest is two adjacent
/// chests with one state each; `trapped` marks block 146 versus
/// the plain chest (54) — the stored contents are shaped alike.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ChestState {
    pub slots: SlotGrid<CHEST_SLOTS>,
    pub trapped: bool,
}

impl ChestState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn trapped_chest() -> Self {
        Self {
            trapped: true,
            ..Self::default()
        }
    }

    pub fn get_slot(&self, index: usize) -> Option<&ItemStack> {
        self.slots.get(index)
    }

    pub fn set_slot(&mut self, index: usize, stack: Option<ItemStack>) -> bool {
        self.slots.set(index, stack)
    }

    pub fn insert(&mut self, stack: ItemStack, max_stack: u8) -> Option<ItemStack> {
        self.slots.insert(stack, max_stack)
    }
}

/// Build chest contents from rolled loot placements: `(slot,
/// stack)` pairs applied in order, later placements overwriting
/// earlier ones in the same slot (the application rule for the
/// structure-chest roll output). Out-of-range slots are ignored.
pub fn chest_te_from_loot(placements: &[(usize, ItemStack)]) -> ChestState {
    let mut state = ChestState::new();
    for (slot, stack) in placements {
        state.set_slot(*slot, Some(stack.clone()));
    }
    state
}

/// Dispenser (23) and dropper (158) contents: 9 slots plus the
/// powered flag the block-state logic maintains. The two blocks
/// differ in activation behavior, not in storage shape.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DispenserState {
    pub slots: SlotGrid<DISPENSER_SLOTS>,
    pub powered: bool,
}

impl DispenserState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Slot index chosen for a dispense/eject activation: a uniform
    /// pick among the nonempty slots (the original's
    /// count-then-walk selection), or `None` when empty.
    pub fn random_nonempty_slot(&self, rand: &mut JavaRandom) -> Option<usize> {
        let count = self.slots.nonempty_count();
        if count == 0 {
            return None;
        }
        let mut pick = rand.next_int_bound(count as i32) as usize;
        for (index, slot) in self.slots.slots.iter().enumerate() {
            if slot.is_some() {
                if pick == 0 {
                    return Some(index);
                }
                pick -= 1;
            }
        }
        None
    }
}

/// Hopper (154) contents: 5 slots plus the transfer cooldown
/// counter (in ticks, persisted as `TransferCooldown`). A
/// cooldown at or below zero means a transfer attempt is due.
#[derive(Debug, Clone, PartialEq)]
pub struct HopperState {
    pub slots: SlotGrid<HOPPER_SLOTS>,
    pub transfer_cooldown: i32,
}

impl Default for HopperState {
    fn default() -> Self {
        Self::new()
    }
}

impl HopperState {
    pub fn new() -> Self {
        Self {
            slots: SlotGrid::new(),
            transfer_cooldown: 0,
        }
    }

    pub fn transfer_due(&self) -> bool {
        self.transfer_cooldown <= 0
    }

    /// Restart the post-transfer cooldown after an attempted move.
    pub fn arm_cooldown(&mut self) {
        self.transfer_cooldown = HOPPER_COOLDOWN_TICKS;
    }

    /// Advance the cooldown one tick; returns whether a transfer
    /// attempt is due after this tick.
    pub fn tick_cooldown(&mut self) -> bool {
        if self.transfer_cooldown > 0 {
            self.transfer_cooldown -= 1;
        }
        self.transfer_due()
    }
}

/// Brewing stand (117) contents: bottle slots 0..=2, ingredient
/// slot 3, fuel slot 4 (its stack count is the remaining fuel),
/// plus the brew timer. `brew_time` counts down from
/// [`BREW_TICKS`]; zero means no operation is running.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BrewingStandState {
    pub slots: SlotGrid<BREWING_SLOTS>,
    pub brew_time: u16,
}

impl BrewingStandState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_brewing(&self) -> bool {
        self.brew_time > 0
    }

    /// 0.0 before a brew starts, rising to 1.0 as `brew_time`
    /// counts down to zero.
    pub fn brew_progress(&self) -> f32 {
        if self.brew_time == 0 {
            0.0
        } else {
            1.0 - self.brew_time as f32 / BREW_TICKS as f32
        }
    }

    /// Remaining fuel units: the blaze-powder count in the fuel
    /// slot (0 when the slot is empty or holds something else).
    pub fn fuel_count(&self) -> u8 {
        self.slots
            .get(BREW_FUEL_SLOT)
            .filter(|s| s.id == 377)
            .map_or(0, |s| s.count)
    }

    /// Advance the brew timer one tick.
    pub fn tick(&mut self) {
        self.brew_time = self.brew_time.saturating_sub(1);
    }
}

/// Effect ids a beacon can store (potion effect ids in 1.8.9).
/// Zero means no effect selected — there is no potion effect 0.
pub const EFFECT_SPEED: i32 = 1;
pub const EFFECT_STRENGTH: i32 = 5;
pub const EFFECT_JUMP_BOOST: i32 = 8;
pub const EFFECT_REGENERATION: i32 = 10;
pub const EFFECT_RESISTANCE: i32 = 11;
pub const EFFECT_HASTE: i32 = 3;

/// Beacon (138) state: completed pyramid layers (`levels`, 0..=4),
/// primary/secondary effect ids (0 = none), and the payment item
/// slot. The pyramid layers are derived from the block layout by
/// [`scan_beacon_levels`]; effect application is outside this
/// module.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BeaconState {
    pub levels: u8,
    pub primary_effect: i32,
    pub secondary_effect: i32,
    pub payment: Option<ItemStack>,
}

impl BeaconState {
    pub fn new() -> Self {
        Self::default()
    }
}

/// Whether a block id can serve as a beacon pyramid material:
/// iron block (42), gold block (41), diamond block (56) or
/// emerald block (133). Mixtures within a layer are allowed.
pub fn is_beacon_pyramid_block(block_id: u8) -> bool {
    matches!(block_id, 41 | 42 | 56 | 133)
}

/// Count complete beacon pyramid layers under the beacon at
/// `(x, y, z)`. Layer 1 is the 3×3 square one block below the
/// beacon, layer 2 the 5×5 square two below, and so on up to the
/// 9×9 layer four below. Layers must complete contiguously from
/// the top: the first incomplete layer ends the count.
/// `block_id_at` returns the block id at world coordinates.
pub fn scan_beacon_levels<F>(mut block_id_at: F, x: i32, y: i32, z: i32) -> u8
where
    F: FnMut(i32, i32, i32) -> u8,
{
    let mut levels = 0u8;
    for layer in 1..=4i32 {
        let half = layer;
        let ly = y - layer;
        let complete = (-half..=half).all(|dz| {
            (-half..=half).all(|dx| is_beacon_pyramid_block(block_id_at(x + dx, ly, z + dz)))
        });
        if !complete {
            break;
        }
        levels += 1;
    }
    levels
}

/// Whether an item id is a music disc (2256..=2267).
pub fn is_music_disc(item_id: u16) -> bool {
    (2256..=2267).contains(&item_id)
}

/// Jukebox (84) state: the inserted record, if any. Insertion
/// ejects any previous record; taking the record out empties the
/// slot.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct JukeboxState {
    pub record: Option<ItemStack>,
}

impl JukeboxState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Insert `stack` as the current record, returning the
    /// previously inserted record if there was one.
    pub fn insert(&mut self, stack: ItemStack) -> Option<ItemStack> {
        if stack.is_empty() {
            self.record.take()
        } else {
            self.record.replace(stack)
        }
    }

    /// Take the current record out, leaving the slot empty.
    pub fn eject(&mut self) -> Option<ItemStack> {
        self.record.take()
    }
}

/// The typed state of one block entity. Furnace carries the
/// shared [`FurnaceState`] machine from [`crate::inventory`]
/// directly — its slots are input/fuel/result and its `tick`
/// implements the vanilla burn/cook ordering.
#[derive(Debug, Clone, PartialEq)]
pub enum TileEntityState {
    /// Boxed: the 27-slot grid is by far the largest state payload.
    Chest(Box<ChestState>),
    Furnace(FurnaceState),
    Dispenser(DispenserState),
    Dropper(DispenserState),
    Hopper(HopperState),
    BrewingStand(BrewingStandState),
    Beacon(BeaconState),
    Jukebox(JukeboxState),
}

impl TileEntityState {
    /// The 1.8.9 registration name stored in the `id` key.
    pub fn vanilla_id(&self) -> &'static str {
        match self {
            TileEntityState::Chest(_) => "Chest",
            TileEntityState::Furnace(_) => "Furnace",
            TileEntityState::Dispenser(_) => "Trap",
            TileEntityState::Dropper(_) => "Dropper",
            TileEntityState::Hopper(_) => "Hopper",
            TileEntityState::BrewingStand(_) => "BrewingStand",
            TileEntityState::Beacon(_) => "Beacon",
            TileEntityState::Jukebox(_) => "RecordPlayer",
        }
    }

    /// The full on-disk compound for this state at `pos`:
    /// `x`/`y`/`z`/`id` followed by the type fields.
    pub fn to_nbt_compound(&self, pos: BlockPos) -> Tag {
        let mut entries = vec![
            ("x".into(), Tag::Int(pos.x)),
            ("y".into(), Tag::Int(pos.y)),
            ("z".into(), Tag::Int(pos.z)),
            ("id".into(), Tag::Str(self.vanilla_id().into())),
        ];
        entries.extend(match self {
            TileEntityState::Chest(s) => chest_fields(s),
            TileEntityState::Furnace(s) => furnace_fields(s),
            TileEntityState::Dispenser(s) | TileEntityState::Dropper(s) => {
                vec![("Items".into(), items_list(&s.slots.slots))]
            }
            TileEntityState::Hopper(s) => vec![
                ("Items".into(), items_list(&s.slots.slots)),
                ("TransferCooldown".into(), Tag::Int(s.transfer_cooldown)),
            ],
            TileEntityState::BrewingStand(s) => vec![
                ("Items".into(), items_list(&s.slots.slots)),
                ("BrewTime".into(), Tag::Short(s.brew_time as i16)),
            ],
            TileEntityState::Beacon(s) => beacon_fields(s),
            TileEntityState::Jukebox(s) => jukebox_fields(s),
        });
        Tag::Compound(entries)
    }

    /// Typed view of a stored compound. Returns the world position
    /// and state for the ids modeled here; `None` for compounds
    /// without addressing fields, with an unmodeled `id`, or with
    /// item entries whose numeric fields do not convert (a string
    /// item `id`, as written by post-1.12 saves, does not convert
    /// to a numeric sim stack; the stored compound itself is
    /// unaffected).
    pub fn from_nbt_compound(tag: &Tag) -> Option<(BlockPos, TileEntityState)> {
        let id = tag.get("id")?.as_str()?;
        let coord = |key: &str| -> Option<i32> {
            let v = tag.get(key)?.as_i64()?;
            i32::try_from(v).ok()
        };
        let pos = BlockPos::new(coord("x")?, coord("y")?, coord("z")?);
        let state = match id {
            "Chest" => TileEntityState::Chest(Box::new(chest_from(tag))),
            "Furnace" => TileEntityState::Furnace(furnace_from(tag)),
            "Trap" => TileEntityState::Dispenser(dispenser_from(tag)),
            "Dropper" => TileEntityState::Dropper(dispenser_from(tag)),
            "Hopper" => TileEntityState::Hopper(hopper_from(tag)),
            "BrewingStand" => TileEntityState::BrewingStand(brewing_from(tag)),
            "Beacon" => TileEntityState::Beacon(beacon_from(tag)),
            "RecordPlayer" => TileEntityState::Jukebox(jukebox_from(tag)),
            _ => return None,
        };
        Some((pos, state))
    }
}

// ---------------------------------------------------------------------
// NBT item helpers (1.8.9 ItemStack compound shape)

fn item_to_compound(stack: &ItemStack, slot: Option<u8>) -> Tag {
    let mut entries = Vec::with_capacity(5);
    if let Some(slot) = slot {
        entries.push(("Slot".into(), Tag::Byte(slot as i8)));
    }
    entries.push(("id".into(), Tag::Short(stack.id as i16)));
    entries.push(("Count".into(), Tag::Byte(stack.count as i8)));
    entries.push(("Damage".into(), Tag::Short(stack.damage as i16)));
    if let Some(nbt) = &stack.nbt {
        entries.push(("tag".into(), nbt.clone()));
    }
    Tag::Compound(entries)
}

fn item_from_compound(tag: &Tag) -> Option<ItemStack> {
    let id = u16::try_from(tag.get("id")?.as_i64()?).ok()?;
    let count_raw = tag.get("Count").and_then(|t| t.as_i64()).unwrap_or(1);
    let count = u8::try_from(count_raw).ok()?;
    let damage_raw = tag.get("Damage").and_then(|t| t.as_i64()).unwrap_or(0);
    let damage = u16::try_from(damage_raw).ok()?;
    if id == 0 || count == 0 {
        return None;
    }
    Some(ItemStack {
        id,
        count,
        damage,
        nbt: tag.get("tag").cloned(),
    })
}

fn items_list(slots: &[Option<ItemStack>]) -> Tag {
    Tag::List {
        elem_type: 10,
        items: slots
            .iter()
            .enumerate()
            .filter_map(|(i, s)| {
                s.as_ref()
                    .map(|stack| item_to_compound(stack, Some(i as u8)))
            })
            .collect(),
    }
}

/// Apply an `Items` list into `slots` in entry order; entries for
/// the same slot overwrite, entries that do not convert or target
/// an out-of-range slot are skipped.
fn items_from_list(tag: &Tag, slots: &mut [Option<ItemStack>]) {
    let Some(list) = tag.as_list() else {
        return;
    };
    for entry in list {
        let Some(slot) = entry
            .get("Slot")
            .and_then(|t| t.as_i64())
            .and_then(|v| u8::try_from(v).ok())
        else {
            continue;
        };
        let Some(stack) = item_from_compound(entry) else {
            continue;
        };
        if let Some(dst) = slots.get_mut(slot as usize) {
            *dst = Some(stack);
        }
    }
}

fn get_i32(tag: &Tag, key: &str) -> i32 {
    tag.get(key)
        .and_then(|t| t.as_i64())
        .and_then(|v| i32::try_from(v).ok())
        .unwrap_or(0)
}

fn get_u32(tag: &Tag, key: &str) -> u32 {
    tag.get(key)
        .and_then(|t| t.as_i64())
        .and_then(|v| u32::try_from(v).ok())
        .unwrap_or(0)
}

fn get_u16(tag: &Tag, key: &str) -> u16 {
    tag.get(key)
        .and_then(|t| t.as_i64())
        .and_then(|v| u16::try_from(v).ok())
        .unwrap_or(0)
}

// ---------------------------------------------------------------------
// Per-type field (de)serialization (compound minus x/y/z/id)

fn chest_fields(state: &ChestState) -> Vec<(String, Tag)> {
    vec![("Items".into(), items_list(&state.slots.slots))]
}

fn chest_from(tag: &Tag) -> ChestState {
    let mut state = ChestState::new();
    if let Some(items) = tag.get("Items") {
        items_from_list(items, &mut state.slots.slots);
    }
    state
}

fn furnace_fields(state: &FurnaceState) -> Vec<(String, Tag)> {
    let slots = [&state.input, &state.fuel, &state.result];
    let items = Tag::List {
        elem_type: 10,
        items: slots
            .iter()
            .enumerate()
            .filter_map(|(i, s)| {
                s.as_ref()
                    .map(|stack| item_to_compound(stack, Some(i as u8)))
            })
            .collect(),
    };
    vec![
        ("Items".into(), items),
        (
            "BurnTime".into(),
            Tag::Short(state.burn_time_left.min(i16::MAX as u32) as i16),
        ),
        (
            "CookTime".into(),
            Tag::Short(state.cook_time.min(i16::MAX as u32) as i16),
        ),
        (
            "CookTimeTotal".into(),
            Tag::Short(state.total_burn.min(i16::MAX as u32) as i16),
        ),
    ]
}

fn furnace_from(tag: &Tag) -> FurnaceState {
    let mut slots: [Option<ItemStack>; 3] = [None, None, None];
    if let Some(items) = tag.get("Items") {
        items_from_list(items, &mut slots);
    }
    let [input, fuel, result] = slots;
    FurnaceState {
        input,
        fuel,
        result,
        burn_time_left: get_u32(tag, "BurnTime"),
        cook_time: get_u32(tag, "CookTime"),
        total_burn: get_u32(tag, "CookTimeTotal"),
        pending_xp: 0.0,
    }
}

fn dispenser_from(tag: &Tag) -> DispenserState {
    let mut state = DispenserState::new();
    if let Some(items) = tag.get("Items") {
        items_from_list(items, &mut state.slots.slots);
    }
    state
}

fn hopper_from(tag: &Tag) -> HopperState {
    let mut state = HopperState::new();
    if let Some(items) = tag.get("Items") {
        items_from_list(items, &mut state.slots.slots);
    }
    state.transfer_cooldown = get_i32(tag, "TransferCooldown");
    state
}

fn brewing_from(tag: &Tag) -> BrewingStandState {
    let mut state = BrewingStandState::new();
    if let Some(items) = tag.get("Items") {
        items_from_list(items, &mut state.slots.slots);
    }
    state.brew_time = get_u16(tag, "BrewTime");
    state
}

fn beacon_fields(state: &BeaconState) -> Vec<(String, Tag)> {
    let payment_items = match &state.payment {
        Some(stack) => item_to_compound(stack, Some(0)),
        None => Tag::Compound(vec![]),
    };
    vec![
        (
            "Items".into(),
            Tag::List {
                elem_type: 10,
                items: vec![payment_items],
            },
        ),
        ("PrimaryPower".into(), Tag::Int(state.primary_effect)),
        ("SecondaryPower".into(), Tag::Int(state.secondary_effect)),
        ("Levels".into(), Tag::Int(i32::from(state.levels))),
    ]
}

fn beacon_from(tag: &Tag) -> BeaconState {
    let mut slots: [Option<ItemStack>; 1] = [None];
    if let Some(items) = tag.get("Items") {
        items_from_list(items, &mut slots);
    }
    BeaconState {
        levels: get_i32(tag, "Levels").clamp(0, 255) as u8,
        primary_effect: get_i32(tag, "PrimaryPower"),
        secondary_effect: get_i32(tag, "SecondaryPower"),
        payment: slots[0].take(),
    }
}

fn jukebox_fields(state: &JukeboxState) -> Vec<(String, Tag)> {
    match &state.record {
        Some(stack) => vec![("RecordItem".into(), item_to_compound(stack, None))],
        None => vec![("RecordItem".into(), Tag::Compound(vec![]))],
    }
}

fn jukebox_from(tag: &Tag) -> JukeboxState {
    let record = tag.get("RecordItem").and_then(item_from_compound);
    JukeboxState { record }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stack(id: u16, count: u8, damage: u16) -> ItemStack {
        ItemStack::new(id, count, damage)
    }

    #[test]
    fn chest_slot_ops_and_insert_merge() {
        let mut chest = ChestState::new();
        assert!(chest.set_slot(0, Some(stack(260, 3, 0))));
        assert_eq!(chest.get_slot(0), Some(&stack(260, 3, 0)));
        // Out-of-range slots reject writes and reads.
        assert!(!chest.set_slot(CHEST_SLOTS, Some(stack(260, 1, 0))));
        assert_eq!(chest.get_slot(CHEST_SLOTS), None);
        // Empty stacks normalize to a cleared slot.
        assert!(chest.set_slot(0, Some(stack(260, 0, 0))));
        assert_eq!(chest.get_slot(0), None);

        // Insert merges into the existing stack first (60 + 4 = 64),
        // then the remaining 6 fill the first empty slot (slot 0).
        chest.set_slot(5, Some(stack(260, 60, 0)));
        let rest = chest.insert(stack(260, 10, 0), 64);
        assert_eq!(rest, None);
        assert_eq!(chest.get_slot(5), Some(&stack(260, 64, 0)));
        assert_eq!(chest.get_slot(0), Some(&stack(260, 6, 0)));
        let total: u32 = (0..CHEST_SLOTS)
            .filter_map(|i| chest.get_slot(i))
            .map(|s| u32::from(s.count))
            .sum();
        assert_eq!(total, 70);
    }

    #[test]
    fn chest_loot_helper_overwrites_in_order() {
        let state = chest_te_from_loot(&[
            (3, stack(260, 2, 0)),
            (7, stack(320, 1, 0)),
            (3, stack(297, 5, 0)), // later roll overwrites slot 3
            (99, stack(1, 1, 0)),  // out of range: ignored
        ]);
        assert_eq!(state.get_slot(3), Some(&stack(297, 5, 0)));
        assert_eq!(state.get_slot(7), Some(&stack(320, 1, 0)));
        assert_eq!(state.slots.nonempty_count(), 2);
        assert!(!state.trapped);
        assert!(ChestState::trapped_chest().trapped);
    }

    #[test]
    fn furnace_tick_cooks_one_item_in_200_ticks() {
        // Iron ore (15) with one coal (263): burns 1600 ticks,
        // cooks in 200, smelts to iron ingot (265).
        let mut furnace = FurnaceState::new();
        furnace.input = Some(stack(15, 1, 0));
        furnace.fuel = Some(stack(263, 1, 0));
        for _ in 0..FURNACE_COOK_TICKS {
            furnace.tick();
        }
        assert_eq!(furnace.result, Some(stack(265, 1, 0)));
        assert_eq!(furnace.input, None);
        assert_eq!(furnace.fuel, None);
        assert!(furnace.burn_time_left > 0, "coal still burning");
        assert_eq!(furnace.cook_time, 0);
        assert!(furnace.pending_xp > 0.0);
    }

    #[test]
    fn furnace_tick_no_fuel_decay_and_blocked_output() {
        // No fuel: cook progress never advances.
        let mut furnace = FurnaceState::new();
        furnace.input = Some(stack(15, 4, 0));
        for _ in 0..10 {
            furnace.tick();
        }
        assert_eq!(furnace.cook_time, 0);
        assert_eq!(furnace.result, None);

        // Burning out decays cook progress by 2 per tick.
        furnace.burn_time_left = 1;
        furnace.cook_time = 10;
        furnace.tick();
        furnace.tick();
        assert_eq!(furnace.burn_time_left, 0);
        assert_eq!(furnace.cook_time, 6);

        // Output full (64 iron ingots): fuel is not consumed.
        let mut blocked = FurnaceState::new();
        blocked.input = Some(stack(15, 1, 0));
        blocked.fuel = Some(stack(263, 2, 0));
        blocked.result = Some(stack(265, 64, 0));
        for _ in 0..20 {
            blocked.tick();
        }
        assert_eq!(blocked.burn_time_left, 0);
        assert_eq!(blocked.fuel, Some(stack(263, 2, 0)));
        assert_eq!(blocked.cook_time, 0);
    }

    #[test]
    fn furnace_via_tile_entity_state_ticks() {
        let mut te = TileEntityState::Furnace(FurnaceState::new());
        if let TileEntityState::Furnace(f) = &mut te {
            f.input = Some(stack(12, 1, 0)); // sand -> glass (20)
            f.fuel = Some(stack(280, 1, 0)); // stick: 100 ticks, not enough
            for _ in 0..150 {
                f.tick();
            }
            // Stick burned out before 200 cook ticks: no glass yet,
            // and cook progress decayed back to zero.
            assert_eq!(f.result, None);
            assert_eq!(f.cook_time, 0);
            assert_eq!(f.burn_time_left, 0);
        } else {
            panic!("expected furnace variant");
        }
    }

    #[test]
    fn dispenser_random_slot_uniform_among_nonempty() {
        let mut state = DispenserState::new();
        let mut rand = JavaRandom::new(42);
        assert_eq!(state.random_nonempty_slot(&mut rand), None);
        state.slots.set(2, Some(stack(260, 1, 0)));
        state.slots.set(7, Some(stack(262, 1, 0)));
        let mut seen = [false; 2];
        for _ in 0..64 {
            match state.random_nonempty_slot(&mut rand) {
                Some(2) => seen[0] = true,
                Some(7) => seen[1] = true,
                other => panic!("unexpected slot {other:?}"),
            }
        }
        assert_eq!(seen, [true, true]);
    }

    #[test]
    fn hopper_cooldown_cycle() {
        let mut hopper = HopperState::new();
        assert!(hopper.transfer_due());
        hopper.arm_cooldown();
        assert_eq!(hopper.transfer_cooldown, HOPPER_COOLDOWN_TICKS);
        for i in 1..HOPPER_COOLDOWN_TICKS {
            assert!(!hopper.tick_cooldown(), "still cooling at {i}");
        }
        assert!(hopper.tick_cooldown(), "due after the full cooldown");
        // Due stays due: ticking never goes negative.
        assert!(hopper.tick_cooldown());
        assert_eq!(hopper.transfer_cooldown, 0);
    }

    #[test]
    fn brewing_timer_and_fuel_count() {
        let mut stand = BrewingStandState::new();
        assert_eq!(stand.brew_progress(), 0.0);
        assert_eq!(stand.fuel_count(), 0);
        stand.slots.set(BREW_FUEL_SLOT, Some(stack(377, 20, 0)));
        stand.slots.set(0, Some(stack(373, 1, 0)));
        assert_eq!(stand.fuel_count(), 20);
        stand.brew_time = BREW_TICKS;
        assert!(stand.is_brewing());
        assert_eq!(stand.brew_progress(), 0.0);
        for _ in 0..200 {
            stand.tick();
        }
        assert_eq!(stand.brew_time, 200);
        assert_eq!(stand.brew_progress(), 0.5);
        for _ in 0..250 {
            stand.tick();
        }
        assert_eq!(stand.brew_time, 0);
        assert!(!stand.is_brewing());
    }

    #[test]
    fn beacon_scan_counts_complete_layers_only() {
        // Pyramid under beacon (0, 70, 0): full 3x3 iron layer at
        // y=69, 5x5 layer at y=68 with one gold block replaced by
        // stone, so only level 1 completes.
        let block_at = |x: i32, y: i32, z: i32| -> u8 {
            match y {
                69 if (-1..=1).contains(&x) && (-1..=1).contains(&z) => 42,
                68 if (-2..=2).contains(&x) && (-2..=2).contains(&z) => {
                    if x == 2 && z == 2 {
                        1 // stone breaks layer 2
                    } else if (x + z) % 2 == 0 {
                        41 // gold: mixtures are allowed
                    } else {
                        42
                    }
                }
                _ => 0,
            }
        };
        assert_eq!(scan_beacon_levels(block_at, 0, 70, 0), 1);

        // No pyramid at all.
        assert_eq!(scan_beacon_levels(|_, _, _| 0, 0, 70, 0), 0);

        // Full two layers, third missing.
        let two_layers = |x: i32, y: i32, z: i32| -> u8 {
            let layer = 70 - y;
            if (1..=2).contains(&layer)
                && (-layer..=layer).contains(&x)
                && (-layer..=layer).contains(&z)
            {
                56 // diamond blocks
            } else {
                0
            }
        };
        assert_eq!(scan_beacon_levels(two_layers, 0, 70, 0), 2);
        assert!(is_beacon_pyramid_block(133));
        assert!(!is_beacon_pyramid_block(1));
    }

    #[test]
    fn jukebox_insert_ejects_previous() {
        let mut jukebox = JukeboxState::new();
        assert_eq!(jukebox.eject(), None);
        assert_eq!(jukebox.insert(stack(2256, 1, 0)), None);
        assert_eq!(jukebox.record, Some(stack(2256, 1, 0)));
        // Inserting a second disc returns the first.
        assert_eq!(jukebox.insert(stack(2267, 1, 0)), Some(stack(2256, 1, 0)));
        assert!(is_music_disc(2267));
        assert!(!is_music_disc(260));
        assert_eq!(jukebox.eject(), Some(stack(2267, 1, 0)));
        assert_eq!(jukebox.record, None);
    }

    #[test]
    fn nbt_roundtrip_chest_furnace_and_unknown_id() {
        let pos = BlockPos::new(10, 64, -30);
        let mut chest = ChestState::new();
        chest.set_slot(0, Some(stack(260, 3, 0)));
        chest.set_slot(
            26,
            Some(ItemStack::with_nbt(
                403,
                1,
                0,
                Some(Tag::Compound(vec![(
                    "display".into(),
                    Tag::Compound(vec![("Name".into(), Tag::Str("Named".into()))]),
                )])),
            )),
        );
        let te = TileEntityState::Chest(Box::new(chest.clone()));
        let compound = te.to_nbt_compound(pos);
        assert_eq!(compound.get("id").and_then(|t| t.as_str()), Some("Chest"));
        assert_eq!(
            TileEntityState::from_nbt_compound(&compound),
            Some((pos, te))
        );

        let mut furnace = FurnaceState::new();
        furnace.input = Some(stack(15, 2, 0));
        furnace.fuel = Some(stack(263, 1, 0));
        furnace.burn_time_left = 1234;
        furnace.cook_time = 77;
        furnace.total_burn = 1600;
        let te = TileEntityState::Furnace(furnace);
        let compound = te.to_nbt_compound(pos);
        assert_eq!(
            TileEntityState::from_nbt_compound(&compound),
            Some((pos, te))
        );

        // Unmodeled entity ids stay verbatim-only.
        let spawner = Tag::Compound(vec![
            ("x".into(), Tag::Int(pos.x)),
            ("y".into(), Tag::Int(pos.y)),
            ("z".into(), Tag::Int(pos.z)),
            ("id".into(), Tag::Str("MobSpawner".into())),
        ]);
        assert_eq!(TileEntityState::from_nbt_compound(&spawner), None);
    }

    #[test]
    fn nbt_roundtrip_hopper_beacon_jukebox_brewing() {
        let pos = BlockPos::new(-5, 40, 7);

        let mut hopper = HopperState::new();
        hopper.slots.set(4, Some(stack(265, 16, 0)));
        hopper.transfer_cooldown = 3;
        let te = TileEntityState::Hopper(hopper);
        assert_eq!(
            TileEntityState::from_nbt_compound(&te.to_nbt_compound(pos)),
            Some((pos, te))
        );

        let beacon = BeaconState {
            levels: 4,
            primary_effect: EFFECT_STRENGTH,
            secondary_effect: EFFECT_REGENERATION,
            payment: Some(stack(388, 1, 0)),
        };
        let te = TileEntityState::Beacon(beacon);
        assert_eq!(
            TileEntityState::from_nbt_compound(&te.to_nbt_compound(pos)),
            Some((pos, te))
        );

        let jukebox = JukeboxState {
            record: Some(stack(2256, 1, 0)),
        };
        let te = TileEntityState::Jukebox(jukebox);
        assert_eq!(te.vanilla_id(), "RecordPlayer");
        assert_eq!(
            TileEntityState::from_nbt_compound(&te.to_nbt_compound(pos)),
            Some((pos, te))
        );

        let mut stand = BrewingStandState::new();
        stand.slots.set(1, Some(stack(373, 1, 0)));
        stand.slots.set(BREW_FUEL_SLOT, Some(stack(377, 7, 0)));
        stand.brew_time = 123;
        let te = TileEntityState::BrewingStand(stand);
        assert_eq!(
            TileEntityState::from_nbt_compound(&te.to_nbt_compound(pos)),
            Some((pos, te))
        );
    }
}
