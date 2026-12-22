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
//! surrounding block layout at interaction time. Its helpers live in
//! this module anyway so the whole container-block data set is in one
//! place: [`bookshelf_power`] scans the shelf ring, [`enchant_offer_levels`]
//! rolls the three row levels, and [`select_enchantments`] rebuilds the
//! 1.8.9 weighted enchantment list. The anvil (145)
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

// ---------------------------------------------------------------------
// Enchanting table helpers
//
// Block 116 has no tile entity. The container holds two transient slots
// (item + lapis), and the three offers are a pure function of the
// bookshelf ring, the item's enchantability and a per-player seed. This
// mirrors `ContainerEnchantment` (slots 15,47 / 35,47) and
// `EnchantmentHelper` from 1.8.9: the offer levels use
// `calcItemStackEnchantability`, and applying a row rebuilds
// `buildEnchantmentList` and merges every entry into the item.
// ---------------------------------------------------------------------

/// Enchantability of an item (0 = not enchantable). 1.8.9 values:
/// wood tools 15, stone 5, iron 14, diamond 10, gold 22; armour
/// leather 15, chain 12, iron 9, diamond 10, gold 25; bow / fishing
/// rod / book 1. Hoes and shears have no override in 1.8.9, so 0.
pub fn item_enchantability(item_id: u16) -> i32 {
    match item_id {
        268..=271 => 15,             // wood sword/shovel/pickaxe/axe
        272..=275 => 5,              // stone
        267 | 256 | 257 | 258 => 14, // iron
        276..=279 => 10,             // diamond
        283..=286 => 22,             // gold
        298..=301 => 15,             // leather armour
        302..=305 => 12,             // chain armour
        306..=309 => 9,              // iron armour
        310..=313 => 10,             // diamond armour
        314..=317 => 25,             // gold armour
        261 | 346 | 340 => 1,        // bow, fishing rod, book
        _ => 0,
    }
}

/// Bookshelf power of the enchanting table at `(x, y, z)`: the
/// vanilla count of bookshelves in the 5x5x2 shell around it (each
/// shelf needs air in front of it at the table's level and one above),
/// clamped to 15. `block_id_at` returns the block id at world
/// coordinates (0 = air, 47 = bookshelf).
pub fn bookshelf_power<F>(mut block_id_at: F, x: i32, y: i32, z: i32) -> i32
where
    F: FnMut(i32, i32, i32) -> u16,
{
    const BOOKSHELF: u16 = 47;
    let mut shelves = 0;
    for j in -1..=1i32 {
        for k in -1..=1i32 {
            if j == 0 && k == 0 {
                continue;
            }
            // The table-to-shelf line must be clear at both heights.
            if block_id_at(x + k, y, z + j) != 0 || block_id_at(x + k, y + 1, z + j) != 0 {
                continue;
            }
            if block_id_at(x + k * 2, y, z + j * 2) == BOOKSHELF {
                shelves += 1;
            }
            if block_id_at(x + k * 2, y + 1, z + j * 2) == BOOKSHELF {
                shelves += 1;
            }
            if k != 0 && j != 0 {
                for (dx, dz) in [(k * 2, j), (k, j * 2)] {
                    if block_id_at(x + dx, y, z + dz) == BOOKSHELF {
                        shelves += 1;
                    }
                    if block_id_at(x + dx, y + 1, z + dz) == BOOKSHELF {
                        shelves += 1;
                    }
                }
            }
        }
    }
    shelves.min(15)
}

/// The three offer levels for one table open, exactly
/// `EnchantmentHelper.calcItemStackEnchantability` per row (the
/// caller seeds `rand` with the player's XP seed first). Rows whose
/// level falls below `row + 1` are zeroed, as the container does.
pub fn enchant_offer_levels(rand: &mut JavaRandom, shelves: i32, item_id: u16) -> [i32; 3] {
    if item_enchantability(item_id) <= 0 {
        return [0; 3];
    }
    let power = shelves.clamp(0, 15);
    let j = rand.next_int_bound(8) + 1 + (power >> 1) + rand.next_int_bound(power + 1);
    let mut levels = [(j / 3).max(1), j * 2 / 3 + 1, j.max(power * 2)];
    for (row, level) in levels.iter_mut().enumerate() {
        if *level < row as i32 + 1 {
            *level = 0;
        }
    }
    levels
}

const C_SWORD: u16 = 1 << 0;
const C_AXE: u16 = 1 << 1;
const C_PICKAXE: u16 = 1 << 2;
const C_SHOVEL: u16 = 1 << 3;
const C_HOE: u16 = 1 << 4;
const C_BOW: u16 = 1 << 5;
const C_FISHING: u16 = 1 << 6;
const C_HELMET: u16 = 1 << 7;
const C_CHEST: u16 = 1 << 8;
const C_LEGS: u16 = 1 << 9;
const C_BOOTS: u16 = 1 << 10;
const C_SHEARS: u16 = 1 << 11;
const C_ARMOR: u16 = C_HELMET | C_CHEST | C_LEGS | C_BOOTS;
/// `EnumEnchantmentType.DIGGER` covers `ItemTool` only: axe, pickaxe,
/// shovel (hoes and shears are not `ItemTool` in 1.8.9).
const C_DIGGER: u16 = C_AXE | C_PICKAXE | C_SHOVEL;

/// One 1.8.9 enchantment as the table's selection sees it.
struct TableEnchant {
    id: i16,
    /// Vanilla rarity weight (10 common .. 1 very rare).
    weight: u8,
    max_level: i16,
    /// Item classes this enchantment applies to.
    applies: u16,
    /// `min_enchantability(level) = base + (level - 1) * step`.
    base: i32,
    step: i32,
    /// `max_enchantability(level) = min + window`.
    window: i32,
    /// Enchantment ids this one cannot coexist with.
    conflicts: &'static [i16],
    /// `EnumEnchantmentType.BREAKABLE`: any item with durability.
    durability_only: bool,
}

const TABLE_ENCHANTS: &[TableEnchant] = &[
    // Armour.
    TableEnchant {
        id: 0,
        weight: 10,
        max_level: 4,
        applies: C_ARMOR,
        base: 1,
        step: 11,
        window: 20,
        conflicts: &[1, 3, 4],
        durability_only: false,
    },
    TableEnchant {
        id: 1,
        weight: 5,
        max_level: 4,
        applies: C_ARMOR,
        base: 10,
        step: 8,
        window: 12,
        conflicts: &[0, 3, 4],
        durability_only: false,
    },
    TableEnchant {
        id: 2,
        weight: 5,
        max_level: 4,
        applies: C_BOOTS,
        base: 5,
        step: 6,
        window: 10,
        conflicts: &[],
        durability_only: false,
    },
    TableEnchant {
        id: 3,
        weight: 2,
        max_level: 4,
        applies: C_ARMOR,
        base: 5,
        step: 8,
        window: 12,
        conflicts: &[0, 1, 4],
        durability_only: false,
    },
    TableEnchant {
        id: 4,
        weight: 5,
        max_level: 4,
        applies: C_ARMOR,
        base: 3,
        step: 6,
        window: 15,
        conflicts: &[0, 1, 3],
        durability_only: false,
    },
    TableEnchant {
        id: 5,
        weight: 2,
        max_level: 3,
        applies: C_HELMET,
        base: 10,
        step: 10,
        window: 30,
        conflicts: &[],
        durability_only: false,
    },
    TableEnchant {
        id: 6,
        weight: 2,
        max_level: 1,
        applies: C_HELMET,
        base: 1,
        step: 0,
        window: 40,
        conflicts: &[],
        durability_only: false,
    },
    TableEnchant {
        id: 7,
        weight: 1,
        max_level: 3,
        applies: C_CHEST,
        base: 10,
        step: 20,
        window: 50,
        conflicts: &[],
        durability_only: false,
    },
    TableEnchant {
        id: 8,
        weight: 2,
        max_level: 3,
        applies: C_BOOTS,
        base: 10,
        step: 10,
        window: 15,
        conflicts: &[],
        durability_only: false,
    },
    // Weapons.
    TableEnchant {
        id: 16,
        weight: 10,
        max_level: 5,
        applies: C_SWORD,
        base: 1,
        step: 11,
        window: 20,
        conflicts: &[17, 18],
        durability_only: false,
    },
    TableEnchant {
        id: 17,
        weight: 5,
        max_level: 5,
        applies: C_SWORD,
        base: 5,
        step: 8,
        window: 20,
        conflicts: &[16, 18],
        durability_only: false,
    },
    TableEnchant {
        id: 18,
        weight: 5,
        max_level: 5,
        applies: C_SWORD,
        base: 5,
        step: 8,
        window: 20,
        conflicts: &[16, 17],
        durability_only: false,
    },
    TableEnchant {
        id: 19,
        weight: 5,
        max_level: 2,
        applies: C_SWORD,
        base: 5,
        step: 20,
        window: 50,
        conflicts: &[],
        durability_only: false,
    },
    TableEnchant {
        id: 20,
        weight: 2,
        max_level: 2,
        applies: C_SWORD,
        base: 10,
        step: 20,
        window: 50,
        conflicts: &[],
        durability_only: false,
    },
    TableEnchant {
        id: 21,
        weight: 2,
        max_level: 3,
        applies: C_SWORD,
        base: 15,
        step: 9,
        window: 50,
        conflicts: &[],
        durability_only: false,
    },
    // Tools.
    TableEnchant {
        id: 32,
        weight: 10,
        max_level: 5,
        applies: C_DIGGER,
        base: 1,
        step: 10,
        window: 50,
        conflicts: &[],
        durability_only: false,
    },
    TableEnchant {
        id: 33,
        weight: 1,
        max_level: 1,
        applies: C_DIGGER,
        base: 15,
        step: 0,
        window: 50,
        conflicts: &[35],
        durability_only: false,
    },
    TableEnchant {
        id: 34,
        weight: 5,
        max_level: 3,
        applies: 0,
        base: 5,
        step: 8,
        window: 50,
        conflicts: &[],
        durability_only: true,
    },
    TableEnchant {
        id: 35,
        weight: 2,
        max_level: 3,
        applies: C_DIGGER,
        base: 15,
        step: 9,
        window: 50,
        conflicts: &[33],
        durability_only: false,
    },
    // Bow.
    TableEnchant {
        id: 48,
        weight: 10,
        max_level: 5,
        applies: C_BOW,
        base: 1,
        step: 10,
        window: 15,
        conflicts: &[],
        durability_only: false,
    },
    TableEnchant {
        id: 49,
        weight: 2,
        max_level: 2,
        applies: C_BOW,
        base: 12,
        step: 20,
        window: 25,
        conflicts: &[],
        durability_only: false,
    },
    TableEnchant {
        id: 50,
        weight: 2,
        max_level: 1,
        applies: C_BOW,
        base: 20,
        step: 0,
        window: 30,
        conflicts: &[],
        durability_only: false,
    },
    TableEnchant {
        id: 51,
        weight: 1,
        max_level: 1,
        applies: C_BOW,
        base: 20,
        step: 0,
        window: 30,
        conflicts: &[],
        durability_only: false,
    },
    // Fishing rod.
    TableEnchant {
        id: 61,
        weight: 2,
        max_level: 3,
        applies: C_FISHING,
        base: 15,
        step: 9,
        window: 50,
        conflicts: &[],
        durability_only: false,
    },
    TableEnchant {
        id: 62,
        weight: 2,
        max_level: 3,
        applies: C_FISHING,
        base: 15,
        step: 9,
        window: 50,
        conflicts: &[],
        durability_only: false,
    },
];

/// Coarse item classification used for enchantment applicability
/// (`EnumEnchantmentType.canEnchantItem`).
fn table_item_class(item_id: u16) -> u16 {
    match item_id {
        267 | 268 | 272 | 276 | 283 => C_SWORD,
        258 | 271 | 275 | 279 | 286 => C_AXE,
        257 | 270 | 274 | 278 | 285 => C_PICKAXE,
        256 | 269 | 273 | 277 | 284 => C_SHOVEL,
        290..=294 => C_HOE,
        261 => C_BOW,
        346 => C_FISHING,
        298 | 302 | 306 | 310 | 314 => C_HELMET,
        299 | 303 | 307 | 311 | 315 => C_CHEST,
        300 | 304 | 308 | 312 | 316 => C_LEGS,
        301 | 305 | 309 | 313 | 317 => C_BOOTS,
        359 => C_SHEARS,
        _ => 0,
    }
}

fn table_enchant_applies(def: &TableEnchant, item_id: u16) -> bool {
    // A plain book accepts every enchantment (`mapEnchantmentData`).
    if item_id == 340 {
        return true;
    }
    if def.durability_only {
        return crate::anvil::max_damage(item_id).is_some();
    }
    let class = table_item_class(item_id);
    class != 0 && def.applies & class != 0
}

fn table_enchant_conflicts(id: i16, other: i16) -> bool {
    if id == other {
        return true;
    }
    TABLE_ENCHANTS.iter().any(|def| {
        (def.id == id && def.conflicts.contains(&other))
            || (def.id == other && def.conflicts.contains(&id))
    })
}

/// Candidate `(id, level, weight)` list for a table power, in
/// ascending enchantment id (the original's `HashMap` iteration is
/// bucket-ordered; ascending id is the documented approximation).
/// One entry per enchantment: the highest level whose enchantability
/// window contains `power`, exactly as the original map overwrite.
fn table_enchant_candidates(power: i32, item_id: u16) -> Vec<(i16, i16, u8)> {
    use std::collections::BTreeMap;
    let mut map: BTreeMap<i16, (i16, u8)> = BTreeMap::new();
    for def in TABLE_ENCHANTS {
        if !table_enchant_applies(def, item_id) {
            continue;
        }
        for level in 1..=def.max_level {
            let min = def.base + (i32::from(level) - 1) * def.step;
            if power >= min && power <= min + def.window {
                map.insert(def.id, (level, def.weight));
            }
        }
    }
    map.into_iter()
        .map(|(id, (level, weight))| (id, level, weight))
        .collect()
}

fn weighted_enchant_pick(
    rand: &mut JavaRandom,
    candidates: &[(i16, i16, u8)],
) -> Option<(i16, i16)> {
    let total: i32 = candidates.iter().map(|c| i32::from(c.2)).sum();
    if total <= 0 {
        return None;
    }
    let mut roll = rand.next_int_bound(total);
    for &(id, level, weight) in candidates {
        let weight = i32::from(weight);
        if roll < weight {
            return Some((id, level));
        }
        roll -= weight;
    }
    None
}

/// Rebuild `EnchantmentHelper.buildEnchantmentList` for `item_id` at a
/// table power: rarity-weighted picks with the 50% escalation loop and
/// mutual-exclusion filtering. Empty for non-enchantable items.
pub fn select_enchantments(rand: &mut JavaRandom, item_id: u16, level: i32) -> Vec<(i16, i16)> {
    let enchantability = item_enchantability(item_id);
    if enchantability <= 0 {
        return Vec::new();
    }
    let half = enchantability / 2;
    let spread = 1 + rand.next_int_bound((half >> 1) + 1) + rand.next_int_bound((half >> 1) + 1);
    let j = spread + level;
    let f = (rand.next_float() + rand.next_float() - 1.0) * 0.15;
    let k = ((j as f32) * (1.0 + f) + 0.5) as i32;
    let k = k.max(1);
    let mut candidates = table_enchant_candidates(k, item_id);
    let mut chosen: Vec<(i16, i16)> = Vec::new();
    let Some(first) = weighted_enchant_pick(rand, &candidates) else {
        return chosen;
    };
    chosen.push(first);
    let mut l = k;
    while rand.next_int_bound(50) <= l {
        candidates.retain(|&(id, _, _)| {
            chosen
                .iter()
                .all(|&(picked, _)| !table_enchant_conflicts(id, picked))
        });
        let Some(next) = weighted_enchant_pick(rand, &candidates) else {
            break;
        };
        chosen.push(next);
        l >>= 1;
    }
    chosen
}

// ---------------------------------------------------------------------
// Potion helpers (brewing stand)
//
// 1.8.9 encodes a potion entirely in the item damage value and brews by
// bit-flag strings (`PotionHelper.applyIngredient`). This port keeps the
// same damage encoding instead of NBT: bits 0..=4 select the effect,
// bit 5 is level II, bit 6 is extended duration, bit 14 is splash.
// ---------------------------------------------------------------------

fn brew_bit_ops(mut damage: i32, bit: i32, clear: bool, toggle: bool, require: bool) -> i32 {
    if require {
        if damage & (1 << bit) == 0 {
            return 0;
        }
    } else if clear {
        damage &= !(1 << bit);
    } else if toggle {
        damage ^= 1 << bit;
    } else {
        damage |= 1 << bit;
    }
    damage
}

/// Port of `PotionHelper.applyIngredient`: apply one ingredient flag
/// string to a potion damage value (masked to 15 bits at the end).
pub fn apply_potion_ingredient(damage: i32, effect: &str) -> i32 {
    let mut damage = damage;
    let mut digits = 0;
    let mut has_digits = false;
    let mut toggle = false;
    let mut clear = false;
    let mut require = false;
    let flush = |damage: &mut i32, digits: i32, clear: bool, toggle: bool, require: bool| {
        *damage = brew_bit_ops(*damage, digits, clear, toggle, require);
    };
    for c in effect.chars() {
        match c {
            '0'..='9' => {
                digits = digits * 10 + (c as i32 - '0' as i32);
                has_digits = true;
            }
            '!' | '-' | '+' | '&' => {
                if has_digits {
                    flush(&mut damage, digits, clear, toggle, require);
                    toggle = false;
                    clear = false;
                    require = false;
                    has_digits = false;
                    digits = 0;
                }
                match c {
                    '!' => toggle = true,
                    '-' => clear = true,
                    '&' => require = true,
                    _ => {}
                }
            }
            _ => {}
        }
    }
    if has_digits {
        flush(&mut damage, digits, clear, toggle, require);
    }
    damage & 32767
}

/// The `PotionHelper` effect string an item contributes as a brewing
/// ingredient, or `None` when it is not one. Item ids are 1.8.9.
pub fn potion_ingredient_effect(item_id: u16, damage: u16) -> Option<&'static str> {
    Some(match (item_id, damage) {
        (372, _) => "+4",              // nether wart -> Awkward
        (353, _) => "-0+1-2-3&4-4+13", // sugar
        (370, _) => "+0-1-2-3&4-4+13", // ghast tear
        (375, _) => "-0-1+2-3&4-4+13", // spider eye
        (376, _) => "-0+3-4+13",       // fermented spider eye
        (382, _) => "+0-1+2-3&4-4+13", // glistering melon
        (377, _) => "+0-1-2+3&4-4+13", // blaze powder
        (378, _) => "+0+1-2-3&4-4+13", // magma cream
        (331, _) => "-5+6-7",          // redstone
        (348, _) => "+5-6-7",          // glowstone dust
        (289, _) => "+14&13-13",       // gunpowder (splash)
        (396, _) => "-0+1+2-3+13&4-4", // golden carrot
        (349, 3) => "+0-1+2+3+13&4-4", // pufferfish
        (414, _) => "+0+1-2+3&4-4+13", // rabbit's foot
        _ => return None,
    })
}

/// Resulting damage when `ingredient` is brewed onto a potion with
/// `meta`, or `None` when the recipe does not change the potion.
pub fn potion_result_damage(meta: u16, ingredient_id: u16, ingredient_damage: u16) -> Option<u16> {
    let effect = potion_ingredient_effect(ingredient_id, ingredient_damage)?;
    let out = apply_potion_ingredient(i32::from(meta), effect);
    u16::try_from(out).ok().filter(|&out| out != meta)
}

/// Whether a potion damage value is a splash potion (bit 14).
pub fn potion_is_splash(meta: u16) -> bool {
    meta & 16384 != 0
}

/// One brewing-machine step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrewTick {
    /// Nothing brewing and no valid recipe.
    Idle,
    /// A recipe was found and the 400-tick timer started.
    Started,
    /// Timer counted down, still brewing.
    Progress,
    /// Timer hit zero: bottles transformed, ingredient and fuel used.
    Completed,
}

impl BrewingStandState {
    /// Whether a brew can run: a valid ingredient, modelled blaze
    /// powder fuel, and at least one bottle the ingredient changes.
    pub fn can_brew(&self) -> bool {
        let Some(ingredient) = self.slots.get(BREW_INGREDIENT_SLOT) else {
            return false;
        };
        if self.fuel_count() == 0 {
            return false;
        }
        if potion_ingredient_effect(ingredient.id, ingredient.damage).is_none() {
            return false;
        }
        (0..3).any(|i| match self.slots.get(i) {
            Some(bottle) if bottle.id == 373 => {
                potion_result_damage(bottle.damage, ingredient.id, ingredient.damage).is_some()
            }
            _ => false,
        })
    }

    /// One tick of the brewing machine (the original's
    /// `TileEntityBrewingStand.update` timer, plus the 5-slot fuel
    /// model this state already carries). The caller owns the 20 Hz
    /// pacing, exactly like the furnace loop.
    pub fn brew_tick(&mut self) -> BrewTick {
        if self.brew_time > 0 {
            self.brew_time -= 1;
            if self.brew_time == 0 {
                self.finish_brew();
                return BrewTick::Completed;
            }
            if !self.can_brew() {
                self.brew_time = 0;
                return BrewTick::Idle;
            }
            BrewTick::Progress
        } else if self.can_brew() {
            self.brew_time = BREW_TICKS;
            BrewTick::Started
        } else {
            BrewTick::Idle
        }
    }

    /// Transform every bottle slot, then consume one ingredient and
    /// one blaze powder (the fuel slot is this crate's model; the
    /// 1.8.9 stand has no fuel slot).
    fn finish_brew(&mut self) {
        let Some(ingredient) = self.slots.get(BREW_INGREDIENT_SLOT).cloned() else {
            return;
        };
        for i in 0..3 {
            if let Some(bottle) = self.slots.get_mut(i) {
                if bottle.id == 373 {
                    if let Some(out) =
                        potion_result_damage(bottle.damage, ingredient.id, ingredient.damage)
                    {
                        bottle.damage = out;
                    }
                }
            }
        }
        let ingredient_left = self
            .slots
            .get(BREW_INGREDIENT_SLOT)
            .map_or(0, |s| s.count.saturating_sub(1));
        if ingredient_left == 0 {
            self.slots.set(BREW_INGREDIENT_SLOT, None);
        } else if let Some(slot) = self.slots.get_mut(BREW_INGREDIENT_SLOT) {
            slot.count = ingredient_left;
        }
        let fuel_left = self
            .slots
            .get(BREW_FUEL_SLOT)
            .filter(|s| s.id == 377)
            .map_or(0, |s| s.count.saturating_sub(1));
        if fuel_left == 0 {
            self.slots.set(BREW_FUEL_SLOT, None);
        } else if let Some(slot) = self.slots.get_mut(BREW_FUEL_SLOT) {
            slot.count = fuel_left;
        }
    }
}

// ---------------------------------------------------------------------
// Beacon helpers
//
// Effects come in four rows unlocked by the pyramid level
// (`TileEntityBeacon.effectsList`): speed/haste, resistance/jump boost,
// strength, regeneration. The pyramid itself is counted by
// [`scan_beacon_levels`]; applying the effects to players is the
// caller's seam (no player potion-effect system exists in this crate).
// ---------------------------------------------------------------------

/// Effect buttons per row, in texture order.
pub const BEACON_EFFECT_ROWS: [&[i32]; 4] = [
    &[EFFECT_SPEED, EFFECT_HASTE],
    &[EFFECT_RESISTANCE, EFFECT_JUMP_BOOST],
    &[EFFECT_STRENGTH],
    &[EFFECT_REGENERATION],
];

/// Payment items the beacon accepts (1.8.9: emerald, diamond, gold
/// ingot, iron ingot).
pub fn beacon_accepts_payment(item_id: u16) -> bool {
    matches!(item_id, 264 | 265 | 266 | 388)
}

/// Row of an effect in [`BEACON_EFFECT_ROWS`].
pub fn beacon_effect_row(effect: i32) -> Option<usize> {
    BEACON_EFFECT_ROWS
        .iter()
        .position(|row| row.contains(&effect))
}

/// Whether `row`'s buttons are enabled at `levels` pyramid layers
/// (row 0 needs 1 level, row 3 needs 4).
pub fn beacon_row_unlocked(levels: u8, row: usize) -> bool {
    u8::try_from(row).is_ok_and(|row| levels > row)
}

/// Whether an effect can be selected at `levels` layers.
pub fn beacon_effect_available(levels: u8, effect: i32) -> bool {
    beacon_effect_row(effect).is_some_and(|row| beacon_row_unlocked(levels, row))
}

impl HopperState {
    /// Push at most one hopper stack into `dest` (merge first, then
    /// empty slots); returns whether any item moved. World callers
    /// tick the cooldown around this with [`Self::tick_cooldown`] /
    /// [`Self::arm_cooldown`].
    pub fn push_into<const N: usize>(&mut self, dest: &mut SlotGrid<N>, max_stack: u8) -> bool {
        for slot in self.slots.slots.iter_mut() {
            let Some(stack) = slot.take() else {
                continue;
            };
            let before = stack.count;
            let remainder = dest.insert(stack, max_stack);
            let leftover = remainder.as_ref().map_or(0, |r| r.count);
            *slot = remainder;
            if leftover < before {
                return true;
            }
        }
        false
    }

    /// Pull at most one source stack into the hopper; returns whether
    /// any item moved.
    pub fn pull_from<const N: usize>(&mut self, src: &mut SlotGrid<N>, max_stack: u8) -> bool {
        for slot in src.slots.iter_mut() {
            let Some(stack) = slot.take() else {
                continue;
            };
            let before = stack.count;
            let remainder = self.slots.insert(stack, max_stack);
            let leftover = remainder.as_ref().map_or(0, |r| r.count);
            *slot = remainder;
            if leftover < before {
                return true;
            }
        }
        false
    }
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
    fn beacon_scan_anchor_four_layers_and_hole() {
        // Full pyramid under beacon (0, 70, 0): layers of 3x3 at
        // y=69 up to 9x9 at y=66.
        let full = |x: i32, y: i32, z: i32| -> u8 {
            let layer = 70 - y;
            if (1..=4).contains(&layer) && x.abs() <= layer && z.abs() <= layer {
                42
            } else {
                0
            }
        };
        assert_eq!(scan_beacon_levels(full, 0, 70, 0), 4);
        // One hole in layer 3 caps the count at 2 even though layer 4
        // is complete: layers must be contiguous from the top.
        let hole = |x: i32, y: i32, z: i32| -> u8 {
            let layer = 70 - y;
            if !(1..=4).contains(&layer) || x.abs() > layer || z.abs() > layer {
                return 0;
            }
            if layer == 3 && x == 0 && z == 0 {
                0
            } else {
                42
            }
        };
        assert_eq!(scan_beacon_levels(hole, 0, 70, 0), 2);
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

    #[test]
    fn bookshelf_power_counts_ring_and_clamps() {
        // Full ring at both heights: 8 positions x (1 base pair + 2 extra
        // pairs for the diagonals) x 2 heights = 8 * 6 = 48 shelves ->
        // clamped to 15.
        let full = |x: i32, y: i32, z: i32| -> u16 {
            if x.abs().max(z.abs()) == 2 && (y == 64 || y == 65) {
                47
            } else {
                0
            }
        };
        assert_eq!(bookshelf_power(full, 0, 64, 0), 15);
        // One shelf directly behind (+x at radius 2) counts twice (both
        // heights) when the gap cells are air.
        let one = |x: i32, y: i32, z: i32| -> u16 {
            if (x, z) == (2, 0) && (y == 64 || y == 65) {
                47
            } else {
                0
            }
        };
        assert_eq!(bookshelf_power(one, 0, 64, 0), 2);
        // A blocked shelf line (non-air in the gap) counts nothing.
        let blocked = |x: i32, y: i32, z: i32| -> u16 {
            if (x, z) == (2, 0) && (y == 64 || y == 65) {
                47
            } else if (x, z) == (1, 0) {
                1 // stone in front of the shelf
            } else {
                0
            }
        };
        assert_eq!(bookshelf_power(blocked, 0, 64, 0), 0);
        assert_eq!(bookshelf_power(|_, _, _| 0, 0, 64, 0), 0);
    }

    #[test]
    fn enchant_offers_use_shelves_and_item_enchantability() {
        // Non-enchantable item: every row stays 0.
        let mut rand = JavaRandom::new(7);
        assert_eq!(enchant_offer_levels(&mut rand, 15, 1), [0; 3]);
        // Same seed, more shelves: the third row reaches the 30 cap.
        let mut low = JavaRandom::new(42);
        let low_levels = enchant_offer_levels(&mut low, 0, 276);
        let mut high = JavaRandom::new(42);
        let high_levels = enchant_offer_levels(&mut high, 15, 276);
        assert_eq!(high_levels[2], 30);
        assert!(
            low_levels[2] < high_levels[2],
            "{low_levels:?} vs {high_levels:?}"
        );
        // Rows below their index+1 are zeroed.
        for levels in [low_levels, high_levels] {
            for (row, level) in levels.iter().enumerate() {
                assert!(*level == 0 || *level > row as i32, "{levels:?}");
            }
        }
        // Enchantability table spot checks.
        assert_eq!(item_enchantability(276), 10); // diamond sword
        assert_eq!(item_enchantability(306), 9); // iron helmet
        assert_eq!(item_enchantability(261), 1); // bow
        assert_eq!(item_enchantability(292), 0); // iron hoe: no override in 1.8.9
    }

    #[test]
    fn enchant_selection_is_seeded_and_applicable() {
        // Diamond sword at power 30: always produces at least one
        // applicable entry, deterministic for a seed.
        let mut a = JavaRandom::new(1234);
        let first = select_enchantments(&mut a, 276, 30);
        assert!(!first.is_empty());
        let mut b = JavaRandom::new(1234);
        assert_eq!(first, select_enchantments(&mut b, 276, 30));
        // Different seeds give different lists over enough rolls, and
        // every picked id is a sword enchantment, never a duplicate.
        let mut saw_difference = false;
        for seed in 0..32 {
            let mut rand = JavaRandom::new(seed);
            let rolled = select_enchantments(&mut rand, 276, 30);
            if rolled != first {
                saw_difference = true;
            }
            let mut ids: Vec<i16> = rolled.iter().map(|&(id, _)| id).collect();
            ids.sort_unstable();
            ids.dedup();
            assert_eq!(ids.len(), rolled.len(), "duplicates in {rolled:?}");
            for (id, level) in rolled {
                let def = TABLE_ENCHANTS
                    .iter()
                    .find(|d| d.id == id)
                    .expect("known id");
                assert!(
                    level >= 1 && level <= def.max_level,
                    "id {id} level {level}"
                );
                assert!(table_enchant_applies(def, 276), "id {id} not for swords");
            }
        }
        assert!(saw_difference);
        // Books accept protection (armour-only) as well.
        let mut rand = JavaRandom::new(9);
        let book = select_enchantments(&mut rand, 340, 30);
        assert!(!book.is_empty());
    }

    #[test]
    fn potion_ingredient_strings_match_vanilla_recipes() {
        // Water + nether wart -> awkward (bit 4).
        assert_eq!(apply_potion_ingredient(0, "+4"), 16);
        // Awkward + sugar -> speed.
        assert_eq!(apply_potion_ingredient(16, "-0+1-2-3&4-4+13"), 8194);
        // Speed + redstone extends, + glowstone amplifies, + gunpowder
        // makes it splash, + fermented spider eye corrupts to slowness.
        assert_eq!(apply_potion_ingredient(8194, "-5+6-7"), 8258);
        assert_eq!(apply_potion_ingredient(8194, "+5-6-7"), 8226);
        assert_eq!(apply_potion_ingredient(8194, "+14&13-13"), 16386);
        assert_eq!(apply_potion_ingredient(8194, "-0+3-4+13"), 8202);
        assert!(potion_is_splash(16386));
        assert!(!potion_is_splash(8194));
        // Ingredient table spot checks.
        assert_eq!(potion_ingredient_effect(372, 0), Some("+4"));
        assert_eq!(potion_ingredient_effect(349, 3), Some("+0-1+2+3+13&4-4"));
        assert_eq!(potion_ingredient_effect(349, 0), None);
        assert_eq!(potion_ingredient_effect(1, 0), None);
        assert_eq!(potion_result_damage(0, 372, 0), Some(16));
        assert_eq!(potion_result_damage(16, 372, 0), None);
    }

    #[test]
    fn brewing_machine_runs_400_ticks_and_transforms() {
        let mut stand = BrewingStandState::new();
        stand.slots.set(0, Some(stack(373, 1, 0))); // water bottle
        stand.slots.set(3, Some(stack(372, 2, 0))); // nether wart
        stand.slots.set(BREW_FUEL_SLOT, Some(stack(377, 3, 0)));
        assert!(stand.can_brew());
        assert_eq!(stand.brew_tick(), BrewTick::Started);
        assert_eq!(stand.brew_time, BREW_TICKS);
        for _ in 0..BREW_TICKS - 1 {
            assert_eq!(stand.brew_tick(), BrewTick::Progress);
        }
        assert_eq!(stand.brew_time, 1);
        assert_eq!(stand.brew_tick(), BrewTick::Completed);
        assert_eq!(stand.brew_time, 0);
        // Water bottle became awkward; one wart and one blaze powder used.
        assert_eq!(stand.slots.get(0), Some(&stack(373, 1, 16)));
        assert_eq!(stand.slots.get(3), Some(&stack(372, 1, 0)));
        assert_eq!(stand.slots.get(BREW_FUEL_SLOT), Some(&stack(377, 2, 0)));
        // The remaining wart cannot brew the now-awkward bottle again.
        assert_eq!(stand.slots.get(3), Some(&stack(372, 1, 0)));
        assert!(!stand.can_brew(), "wart does not change awkward");
    }

    #[test]
    fn brewing_does_not_start_without_recipe_or_fuel() {
        // No fuel.
        let mut stand = BrewingStandState::new();
        stand.slots.set(0, Some(stack(373, 1, 0)));
        stand.slots.set(3, Some(stack(372, 1, 0)));
        assert!(!stand.can_brew());
        assert_eq!(stand.brew_tick(), BrewTick::Idle);
        assert_eq!(stand.brew_time, 0);
        // Fuel but no bottle the ingredient changes (wart on awkward).
        let mut stand = BrewingStandState::new();
        stand.slots.set(0, Some(stack(373, 1, 16)));
        stand.slots.set(3, Some(stack(372, 1, 0)));
        stand.slots.set(BREW_FUEL_SLOT, Some(stack(377, 1, 0)));
        assert!(!stand.can_brew());
        // Removing the ingredient mid-brew aborts the timer.
        let mut stand = BrewingStandState::new();
        stand.slots.set(0, Some(stack(373, 1, 0)));
        stand.slots.set(3, Some(stack(372, 1, 0)));
        stand.slots.set(BREW_FUEL_SLOT, Some(stack(377, 1, 0)));
        assert_eq!(stand.brew_tick(), BrewTick::Started);
        stand.slots.set(3, None);
        assert_eq!(stand.brew_tick(), BrewTick::Idle);
        assert_eq!(stand.brew_time, 0);
        assert_eq!(stand.slots.get(0), Some(&stack(373, 1, 0)), "unchanged");
    }

    #[test]
    fn beacon_effect_rows_gate_by_levels() {
        assert_eq!(BEACON_EFFECT_ROWS.len(), 4);
        assert_eq!(beacon_effect_row(EFFECT_SPEED), Some(0));
        assert_eq!(beacon_effect_row(EFFECT_REGENERATION), Some(3));
        assert_eq!(beacon_effect_row(2), None);
        // Level 1 unlocks only speed/haste; 3 adds strength; 4 the
        // secondary regeneration row.
        assert!(beacon_effect_available(1, EFFECT_SPEED));
        assert!(beacon_effect_available(1, EFFECT_HASTE));
        assert!(!beacon_effect_available(1, EFFECT_RESISTANCE));
        assert!(beacon_effect_available(3, EFFECT_STRENGTH));
        assert!(!beacon_effect_available(3, EFFECT_REGENERATION));
        assert!(beacon_effect_available(4, EFFECT_REGENERATION));
        assert!(!beacon_effect_available(0, EFFECT_SPEED));
        // Payment whitelist.
        for id in [264u16, 265, 266, 388] {
            assert!(beacon_accepts_payment(id), "{id}");
        }
        assert!(!beacon_accepts_payment(1));
        assert!(!beacon_accepts_payment(373));
    }

    #[test]
    fn hopper_push_and_pull_move_one_stack() {
        let mut hopper = HopperState::new();
        hopper.slots.set(0, Some(stack(260, 10, 0)));
        let mut dest: SlotGrid<3> = SlotGrid::new();
        dest.set(1, Some(stack(260, 60, 0)));
        assert!(hopper.push_into(&mut dest, 64));
        // Merged 4 into slot 1 and spilled 6 into the first empty slot.
        assert_eq!(dest.get(1), Some(&stack(260, 64, 0)));
        assert_eq!(dest.get(0), Some(&stack(260, 6, 0)));
        assert_eq!(hopper.slots.get(0), None);
        // Full destination: nothing moves, the hopper keeps its stack.
        hopper.slots.set(2, Some(stack(1, 1, 0)));
        let mut full: SlotGrid<1> = SlotGrid::new();
        full.set(0, Some(stack(1, 64, 0)));
        assert!(!hopper.push_into(&mut full, 64));
        assert_eq!(hopper.slots.get(2), Some(&stack(1, 1, 0)));
        // Pull from a source grid.
        let mut src: SlotGrid<2> = SlotGrid::new();
        src.set(0, Some(stack(263, 5, 0)));
        assert!(hopper.pull_from(&mut src, 64));
        assert_eq!(hopper.slots.get(0), Some(&stack(263, 5, 0)));
        assert_eq!(src.get(0), None);
    }
}
