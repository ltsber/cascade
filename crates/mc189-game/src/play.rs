//! Playable-slice client: eframe/glow first-person app over the
//! mc189-render / mc189-world / mc189-worldgen / mc189-sim crates.
//!
//! The integrator declares `mod play;` in `main.rs` and calls
//! [`run`]. The voxel world (chunk store owner, sky-light fill,
//! raycast) lives in the sibling `voxel` module (`VoxelWorld`);
//! this file owns only the client shell and streaming pump.

// Break particles + crack overlay (`particles.rs` in this
// directory; declared here with an explicit path so the change
// touches only `particles.rs` + these play hooks — the integrator
// may move this declaration to `main.rs` as `mod particles;`).
#[path = "particles.rs"]
mod particles;

use crate::hand::HandState;
use crate::item_entity;
use crate::screens_ui::{
    AnvilPanel, BeaconPanel, BitmapText, CloudsMode, ContainerExtras, ContainerKind, ContainerSlot,
    ContainerUiEvent, Difficulty as SettingsDifficulty, EnchantingPanel, GameSettings,
    GraphicsMode as SettingsGraphics, GuiScaleSetting, KeyBind, ParticlesMode, ScreenBackground,
    ScreensUi, SmoothLighting, SoundVolumes, UiAction, UiScreen,
};
use crate::voxel::VoxelWorld;
use crate::worlds::{PlayerSnapshot, SaveSession};
use eframe::egui::{
    vec2, Align2, Area, Color32, Context, CursorGrab, CursorIcon, Frame, Id, Key, LayerId, Margin,
    Order, PointerButton, Vec2, ViewportBuilder, ViewportCommand,
};
use mc189_core::{BlockId, BlockPos, BlockState, ChunkPos, ItemId};
use mc189_java_math::JavaRandom;
use mc189_registry::VanillaRegistry;
use mc189_render::atlas::{
    build_entity_atlas, decode_png, AtlasBuilder, AtlasIndex, TooLargePolicy, BLOCK_GUTTER,
};
use mc189_render::block_models::BlockModelSet;
use mc189_render::model::build_part_mesh;
use mc189_render::model_cow_chicken::{chicken_model, chicken_pose, cow_model, cow_pose};
use mc189_render::model_horse_wolf_ocelot::{
    donkey_model, horse_coat_model, horse_pose, mule_model, ocelot_model, ocelot_pose,
    skeleton_horse_model, wolf_model, wolf_pose, zombie_horse_model,
};
use mc189_render::model_mooshroom::{mooshroom_model, mooshroom_pose};
use mc189_render::model_pig_sheep::{pig_model, pig_saddle_parts, pig_sheep_pose, sheep_model};
use mc189_render::model_rabbit_squid_bat::{
    bat_model, bat_pose, rabbit_model, rabbit_pose, squid_model, squid_pose,
};
use mc189_render::{
    lightmap_bucket, quantized_sky_brightness, sky_state, AtlasImage, BackendRenderer, Camera,
    Environment, GenerationToken, GraphicsMode as RenderGraphics, Lightmap16, Mesh, MeshContext,
    MeshJobKey, MeshWorkerPool, RenderLayer, RenderOpts, Renderer,
};
use mc189_sim::animal_goals::{species_scheduler, tamed_scheduler};
use mc189_sim::animal_sounds::sound_name;
use mc189_sim::animal_spawn::{SpawnDirector, SpawnWorld};
use mc189_sim::animals::{
    AnimalEvent, AnimalKind, AnimalRenderState, AnimalTickInput, AnimalWorld, InteractOutcome,
    PlayerHit, PlayerHitOutcome, WalkBounds,
};
use mc189_sim::anvil::AnvilState;
use mc189_sim::breaking::{BreakEvent, BreakTickInput, BreakingState, HeldTool};
use mc189_sim::combat;
use mc189_sim::gamemode::GameMode;
use mc189_sim::inventory::{ClickMode, ClickOutcome, InvRef, Inventory, ItemStack};
use mc189_sim::player::{BlockWorld, Input, PlayerBody};
use mc189_sim::survival::{
    DamageContext, DamageSource, Difficulty, EatCompletion, EatingState, FoodState, HealthState,
};
use mc189_world::WorldAccess;
use mc189_worldgen::terrain::TerrainGenerator;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const TITLE: &str = "Cascade (1.8.9 playable slice)";
/// Legacy default streaming radius (7x7 square), kept for the
/// `desired_chunks` shape tests; live radius comes from
/// [`effective_stream_radius`] (settings render distance, capped).
#[cfg(test)]
const LOAD_RADIUS: i32 = 3;
/// Documented live cap on the streaming radius (chunks): the
/// settings render distance is clamped to 2..=32, but on this
/// machine streaming is capped at radius 6 (13x13) for perf.
const MAX_STREAM_RADIUS: i32 = 6;
const TICK_SECS: f64 = 0.05;
/// Scripted-walk teleport targets (`CASCADE_STREAM_WALK=1`):
/// straight, straight, diagonal-ish, multi-chunk jump.
const STREAM_WALK_TARGETS: [ChunkPos; 4] = [
    ChunkPos::new(1, 0),
    ChunkPos::new(2, 0),
    ChunkPos::new(3, 3),
    ChunkPos::new(6, 3),
];
/// (display name, item id) template for the starting inventory:
/// the first nine blocks fill the hotbar (slots 0..=8, digits /
/// scroll), Bricks follows in main slot 9, then the three test
/// foods (bread 297, apple 260, cooked steak 364) and an egg
/// stack (344) in main slots 10..=13, reachable by moving them
/// to the hotbar in the E inventory screen. Blocks are ids
/// <= 255; foods use their numeric item ids. The egg stack's
/// purpose is crediting: dropped eggs (and any other egg drop)
/// merge into it up to the registry stack limit (16) through
/// [`credit_dropped_item`] before spilling to empty slots.
/// The live inventory is the sim [`Inventory`] initialised from
/// this list ([`default_inventory`]); pick-block / debug-give
/// replace the selected slot's stack there.
const HOTBAR_DEFAULTS: [(&str, u16); 14] = [
    ("Stone", 1),
    ("Cobblestone", 4),
    ("Oak Planks", 5),
    ("Dirt", 3),
    ("Grass Block", 2),
    ("Sand", 12),
    ("Oak Log", 17),
    ("Oak Leaves", 18),
    ("Glass", 20),
    ("Bricks", 45),
    ("Bread", 297),
    ("Apple", 260),
    ("Cooked Steak", 364),
    ("Egg", 344),
];

/// Test-stack counts parallel to [`HOTBAR_DEFAULTS`]: blocks stay 1
/// (placement never decrements block stacks in this slice, so
/// their counts are display-only); foods are finite test stacks —
/// bread 3, apple 1, steak 2 — and eating decrements them; the
/// egg stack starts at 1 and dropped eggs merge into it. A count
/// of 0 makes a slot empty (eat refused, HUD row blank).
const HOTBAR_INITIAL_COUNTS: [u32; HOTBAR_DEFAULTS.len()] =
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 3, 1, 2, 1];

/// `level.dat` `GameType` id -> sim gamemode (unknown -> Survival).
fn sim_gamemode_from_level(game_type: i32) -> GameMode {
    match game_type {
        1 => GameMode::Creative,
        2 => GameMode::Adventure,
        3 => GameMode::Spectator,
        _ => GameMode::Survival,
    }
}

/// Initial live inventory ([`HOTBAR_DEFAULTS`] with
/// [`HOTBAR_INITIAL_COUNTS`], meta/damage 0): entries 0..=8 are
/// the hotbar, entries 9.. are main-inventory slots (storage
/// index == window slot for the main section in `mc189-sim`).
/// This is the sole live item model: `PlayApp.inventory` is the
/// source of truth and the HUD hotbar is a view of slots 0..9.
fn default_inventory() -> Inventory {
    let mut inv = Inventory::new();
    for (i, &(_, id)) in HOTBAR_DEFAULTS.iter().enumerate() {
        let count = HOTBAR_INITIAL_COUNTS[i];
        if count > 0 {
            inv.slots[i] = Some(ItemStack::new(id, count.min(u32::from(u8::MAX)) as u8, 0));
        }
    }
    inv
}

/// Registry stack limit for `id` (the `max_stack_for` closure the
/// sim click/insert functions expect; unknown ids default to 64
/// in the registry).
fn max_stack_for_id(id: u16) -> u8 {
    VanillaRegistry::max_stack(ItemId::new(id))
}

/// Slot validator for sim clicks: armor slots accept only the
/// armor piece class they equip (feet..head); every other slot
/// accepts any stack.
fn inventory_slot_accepts(reference: InvRef, stack: &ItemStack) -> bool {
    match reference {
        InvRef::Armor(index) => mc189_sim::inventory::armor_index_for_stack(stack) == Some(index),
        InvRef::Crafting(_) | InvRef::Slot(_) => true,
    }
}

/// One sim inventory click (pickup / quick-move / swap / clone /
/// throw) with the registry stack limits and the armor validator
/// above. `window_slot` is a player-window slot (0 = crafting
/// result, rejected by the sim mapping; -999 = outside).
fn apply_inventory_click(
    inv: &mut Inventory,
    mode: ClickMode,
    button: u8,
    window_slot: i32,
    hotbar_key: u8,
) -> ClickOutcome {
    inv.click(
        mode,
        button,
        window_slot,
        hotbar_key,
        max_stack_for_id,
        inventory_slot_accepts,
    )
}

/// E-key toggle decision (pure): pressed while the inventory
/// screen is open closes it; pressed while captured in the world
/// opens it; anything else leaves the state alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InventoryToggle {
    Open,
    Close,
    None,
}

fn inventory_toggle_action(
    inventory_open: bool,
    inventory_pressed: bool,
    captured: bool,
    any_screen_open: bool,
) -> InventoryToggle {
    if inventory_open {
        if inventory_pressed {
            InventoryToggle::Close
        } else {
            InventoryToggle::None
        }
    } else if inventory_pressed && captured && !any_screen_open {
        InventoryToggle::Open
    } else {
        InventoryToggle::None
    }
}

/// Throw one item from the selected hotbar slot (Q/drop): the
/// sim Throw click on the selected window slot, returning the
/// thrown single-item stack when one left the inventory.
fn throw_selected_one(inv: &mut Inventory) -> Option<ItemStack> {
    let window_slot = 36 + inv.selected as i32;
    match apply_inventory_click(inv, ClickMode::Throw, 0, window_slot, 0) {
        ClickOutcome::Thrown(stack) => Some(stack),
        ClickOutcome::None => None,
    }
}

/// Stack in the selected hotbar slot, if any.
fn selected_stack(inv: &Inventory) -> Option<&ItemStack> {
    inv.selected_stack()
}

/// Credit `count` of (`item`, `damage`) into the live inventory:
/// merge into matching stacks first, then empty slots, capped at
/// the registry stack limit per stack (the sim insert). Returns
/// the number of individual items inserted (0..=count); any
/// remainder does not fit and is the caller's to log/drop.
fn credit_dropped_item(inv: &mut Inventory, item: u16, damage: u16, count: u32) -> u32 {
    let mut credited = 0u32;
    let mut remaining = count;
    while remaining > 0 {
        let chunk = remaining.min(u32::from(u8::MAX)) as u8;
        let stack = ItemStack::new(item, chunk, damage);
        match inv.insert_stack_into_inventory(stack, max_stack_for_id) {
            None => {
                credited += u32::from(chunk);
                remaining -= u32::from(chunk);
            }
            Some(rest) => {
                credited += u32::from(chunk - rest.count);
                // Remainder fits nowhere (full inventory): stop
                // rather than spin on a stack that cannot move.
                break;
            }
        }
    }
    credited
}

/// World spawn position for a broken block's drop entities: the
/// block's centre (the shared `DropStore` then settles them onto the
/// ground below).
fn drop_spawn_pos(pos: BlockPos) -> [f64; 3] {
    [
        f64::from(pos.x) + 0.5,
        f64::from(pos.y) + 0.5,
        f64::from(pos.z) + 0.5,
    ]
}

/// Close-time cursor rule (vanilla): a cursor stack carried when
/// the inventory screen closes goes into the inventory (merge,
/// then first empty slot). Returns the remainder that did not
/// fit (to be dropped in the world by the caller), if any.
fn stash_cursor_into_inventory(inv: &mut Inventory) -> Option<ItemStack> {
    let cursor = inv.cursor.take()?;
    if cursor.is_empty() {
        return None;
    }
    inv.insert_stack_into_inventory(cursor, max_stack_for_id)
}

/// Crafting result for the player's 2x2 grid via the shared
/// vanilla recipe matcher (`mc189_sim::crafting`); the workbench
/// 3x3 grid uses the same matcher.
fn inventory_crafting_result(inv: &Inventory) -> Option<ItemStack> {
    mc189_sim::crafting::crafting_result(&inv.crafting, 2, 2)
}

/// Take the 2x2 crafting result onto the cursor, consuming one
/// ingredient from every nonempty grid cell on success.
fn take_crafting_result(inv: &mut Inventory) -> bool {
    let mut grid: Vec<Option<ItemStack>> = inv.crafting.to_vec();
    let max_stack =
        mc189_sim::crafting::crafting_result(&grid, 2, 2).map_or(64, |r| max_stack_for_id(r.id));
    if mc189_sim::crafting::take_crafting_result(&mut grid, 2, 2, &mut inv.cursor, max_stack)
        .is_none()
    {
        return false;
    }
    for (dst, src) in inv.crafting.iter_mut().zip(&grid) {
        *dst = src.clone();
    }
    true
}

/// GUI block kinds reachable by right-click (vanilla activation).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GuiBlockKind {
    CraftingTable,
    Chest,
    TrappedChest,
    EnderChest,
    Furnace,
    /// Anvil (repair / rename / combine; `ContainerRepair` model in
    /// `mc189_sim::anvil`, screen `UiScreen::Anvil`).
    Anvil,
    /// Enchanting table (116): transient item + lapis slots, three
    /// offer rows.
    Enchanting,
    /// Brewing stand (117): typed `BrewingStandState` from the TE store.
    Brewing,
    /// Beacon (138): typed `BeaconState`, payment + effect rows.
    Beacon,
    /// Dispenser (23) and dropper (158): typed `DispenserState`.
    Dispenser,
    Dropper,
    /// Hopper (154): typed `HopperState`.
    Hopper,
}

/// Block -> GUI kind for use-press dispatch (`None` = no GUI).
fn gui_block_for(block_id: u16) -> Option<GuiBlockKind> {
    Some(match block_id {
        58 => GuiBlockKind::CraftingTable,
        54 => GuiBlockKind::Chest,
        146 => GuiBlockKind::TrappedChest,
        130 => GuiBlockKind::EnderChest,
        61 | 62 => GuiBlockKind::Furnace,
        145 => GuiBlockKind::Anvil,
        116 => GuiBlockKind::Enchanting,
        117 => GuiBlockKind::Brewing,
        138 => GuiBlockKind::Beacon,
        23 => GuiBlockKind::Dispenser,
        158 => GuiBlockKind::Dropper,
        154 => GuiBlockKind::Hopper,
        _ => return None,
    })
}

/// Right-click dispatch (pure): a GUI block opens its screen on a
/// plain use-press; sneaking bypasses activation so the press
/// falls through to block placement (vanilla rule). Animal
/// interact keeps precedence above this in the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UseDispatch {
    Open(GuiBlockKind),
    PassThrough,
}

fn use_dispatch(block_id: u16, sneaking: bool) -> UseDispatch {
    match gui_block_for(block_id) {
        Some(kind) if !sneaking => UseDispatch::Open(kind),
        _ => UseDispatch::PassThrough,
    }
}

/// Lit/unlit furnace block id for a burning flag (meta unchanged).
fn furnace_block_id(burning: bool) -> u16 {
    if burning {
        62
    } else {
        61
    }
}

/// Read the typed tile-entity state at `pos` from the chunk store.
fn load_te_state(
    store: &mc189_world::ChunkStore,
    pos: BlockPos,
) -> Option<mc189_sim::tile_entities::TileEntityState> {
    let chunk = store.chunk_if_loaded(pos.chunk_pos())?;
    let tag = chunk.tile_entity(pos)?;
    mc189_sim::tile_entities::TileEntityState::from_nbt_compound(tag).map(|(_, state)| state)
}

/// Write the typed tile-entity state at `pos` into the chunk store.
pub(crate) fn store_te_state(
    store: &mut mc189_world::ChunkStore,
    pos: BlockPos,
    state: &mc189_sim::tile_entities::TileEntityState,
) {
    if let Some(chunk) = store.chunk_mut(pos.chunk_pos()) {
        chunk.set_tile_entity(pos, state.to_nbt_compound(pos));
    }
}

/// Remove any tile entity at `pos` (block broken or replaced).
fn clear_te_state(store: &mut mc189_world::ChunkStore, pos: BlockPos) {
    if let Some(chunk) = store.chunk_mut(pos.chunk_pos()) {
        chunk.remove_tile_entity(pos);
    }
}

/// Insert `stack` into a plain slice of container slots
/// (merge-first, then first empty slot); returns the remainder.
fn insert_into_slice(
    slots: &mut [Option<ItemStack>],
    mut stack: ItemStack,
    max_stack: u8,
) -> Option<ItemStack> {
    for pass in 0..2 {
        for slot in slots.iter_mut() {
            if stack.count == 0 {
                break;
            }
            let fits = match &*slot {
                None => pass == 1,
                Some(existing) => stack.can_merge_with(existing),
            };
            if fits {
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

fn container_get(
    container: &[Option<ItemStack>],
    inv: &Inventory,
    slot: ContainerSlot,
) -> Option<ItemStack> {
    match slot {
        ContainerSlot::Container(i) => container.get(i).cloned().flatten(),
        ContainerSlot::PlayerMain(i) | ContainerSlot::PlayerHotbar(i) => {
            inv.slots.get(i).cloned().flatten()
        }
        ContainerSlot::Result | ContainerSlot::Outside => None,
    }
}

fn container_set(
    container: &mut [Option<ItemStack>],
    inv: &mut Inventory,
    slot: ContainerSlot,
    stack: Option<ItemStack>,
) {
    let stack = stack.filter(|s| !s.is_empty());
    match slot {
        ContainerSlot::Container(i) => {
            if let Some(s) = container.get_mut(i) {
                *s = stack;
            }
        }
        ContainerSlot::PlayerMain(i) | ContainerSlot::PlayerHotbar(i) => inv.set_slot(i, stack),
        ContainerSlot::Result | ContainerSlot::Outside => {}
    }
}

/// One pickup-place step between a slot and the cursor (left =
/// whole-stack merge/swap, right = one/half rules).
fn pickup_slot(
    slot: &mut Option<ItemStack>,
    cursor: &mut Option<ItemStack>,
    button: u8,
    max_stack: u8,
) {
    if button == 0 {
        match (slot.clone(), cursor.clone()) {
            (Some(_), None) => {
                *cursor = slot.take();
            }
            (None, Some(_)) => {
                *slot = cursor.take();
            }
            (Some(mut existing), Some(mut held)) => {
                if existing.can_merge_with(&held) {
                    match held.merge_into(slot, max_stack) {
                        None => *cursor = None,
                        Some(rest) => *cursor = Some(rest),
                    }
                } else {
                    std::mem::swap(&mut existing, &mut held);
                    *slot = if existing.is_empty() {
                        None
                    } else {
                        Some(existing)
                    };
                    *cursor = if held.is_empty() { None } else { Some(held) };
                }
            }
            (None, None) => {}
        }
    } else {
        // Right button: take half (rounded up) from the slot, else
        // place one item; incompatible stacks do nothing.
        match (slot.clone(), cursor.clone()) {
            (Some(mut existing), None) => {
                let take = existing.count.div_ceil(2);
                existing.count -= take;
                *cursor = Some(ItemStack {
                    count: take,
                    ..existing.clone()
                });
                *slot = if existing.is_empty() {
                    None
                } else {
                    Some(existing)
                };
            }
            (None, Some(mut held)) => {
                held.count -= 1;
                *slot = Some(ItemStack {
                    count: 1,
                    ..held.clone()
                });
                *cursor = if held.count == 0 { None } else { Some(held) };
            }
            (Some(_), Some(mut held)) => {
                let placed = held.clone();
                held.count -= 1;
                if let Some(existing) = slot.as_mut() {
                    if existing.can_merge_with(&placed) && existing.count < max_stack {
                        existing.count += 1;
                        *cursor = if held.count == 0 { None } else { Some(held) };
                    }
                }
            }
            (None, None) => {}
        }
    }
}

/// Apply one container-screen click across the container slice and
/// the player inventory (cursor lives on `inv`). Result-slot takes
/// are separate ([`ContainerUiEvent::TakeResult`]).
fn apply_container_click(
    container: &mut [Option<ItemStack>],
    inv: &mut Inventory,
    mode: ClickMode,
    button: u8,
    slot: ContainerSlot,
    hotbar_key: u8,
) -> ClickOutcome {
    if slot == ContainerSlot::Outside {
        // Click outside the panel drops the cursor stack.
        return match inv.cursor.take() {
            Some(stack) if !stack.is_empty() => ClickOutcome::Thrown(stack),
            _ => ClickOutcome::None,
        };
    }
    if slot == ContainerSlot::Result {
        return ClickOutcome::None;
    }
    match mode {
        ClickMode::Pickup => {
            let max_stack =
                container_get(container, inv, slot).map_or(64, |s| max_stack_for_id(s.id));
            // Resolve the addressed storage, click, write back.
            let mut held = container_get(container, inv, slot);
            // Reuse pickup_slot on a scratch copy bound to cursor.
            let mut scratch = held.clone();
            pickup_slot(
                &mut scratch,
                &mut inv.cursor,
                button,
                if held.is_some() { max_stack } else { 64 },
            );
            held = scratch;
            container_set(container, inv, slot, held);
            ClickOutcome::None
        }
        ClickMode::QuickMove => {
            let Some(stack) = container_get(container, inv, slot) else {
                return ClickOutcome::None;
            };
            let max_stack = max_stack_for_id(stack.id);
            let remainder = match slot {
                ContainerSlot::Container(_) => {
                    inv.insert_stack_into_inventory(stack, max_stack_for_id)
                }
                _ => insert_into_slice(container, stack, max_stack),
            };
            container_set(container, inv, slot, remainder);
            ClickOutcome::None
        }
        ClickMode::SwapHotbar => {
            let hotbar_slot = ContainerSlot::PlayerHotbar(usize::from(hotbar_key));
            if matches!(slot, ContainerSlot::PlayerHotbar(_)) && slot == hotbar_slot {
                return ClickOutcome::None;
            }
            let a = container_get(container, inv, slot);
            let b = container_get(container, inv, hotbar_slot);
            container_set(container, inv, slot, b);
            container_set(container, inv, hotbar_slot, a);
            ClickOutcome::None
        }
        ClickMode::Clone => {
            if inv.cursor.is_none() {
                if let Some(stack) = container_get(container, inv, slot) {
                    inv.cursor = Some(ItemStack::new(
                        stack.id,
                        max_stack_for_id(stack.id),
                        stack.damage,
                    ));
                }
            }
            ClickOutcome::None
        }
        ClickMode::Throw => {
            let mut stack = container_get(container, inv, slot);
            let thrown = match stack.as_mut() {
                Some(s) if button == 0 => {
                    s.count -= 1;
                    let one = ItemStack::new(s.id, 1, s.damage);
                    if s.count == 0 {
                        stack = None;
                    }
                    Some(one)
                }
                Some(_) => stack.take(),
                None => None,
            };
            container_set(container, inv, slot, stack);
            match thrown {
                Some(t) => ClickOutcome::Thrown(t),
                None => ClickOutcome::None,
            }
        }
        ClickMode::QuickCraft => ClickOutcome::None,
    }
}

/// Apply one container click but revert everything when a restricted
/// slot ends up holding something its slot does not accept (the
/// vanilla `Slot.isItemValid` / stack-limit refusal). Pickups that
/// empty a restricted slot always pass.
fn restricted_click(
    slots: &mut [Option<ItemStack>],
    inv: &mut Inventory,
    mode: ClickMode,
    button: u8,
    slot: ContainerSlot,
    hotbar_key: u8,
    valid: impl Fn(usize, &ItemStack) -> bool,
) -> ClickOutcome {
    let slots_before = slots.to_vec();
    let inv_before = inv.clone();
    let outcome = apply_container_click(slots, inv, mode, button, slot, hotbar_key);
    let accepted = slots.iter().enumerate().all(|(index, stack)| match stack {
        None => true,
        Some(stack) => valid(index, stack),
    });
    if !accepted {
        slots.clone_from_slice(&slots_before);
        *inv = inv_before;
        return ClickOutcome::None;
    }
    outcome
}

/// Enchanting-table slot rules (`ContainerEnchantment`): the item slot
/// holds at most one item; the lapis slot only lapis lazuli (351:4).
fn enchanting_slot_valid(index: usize, stack: &ItemStack) -> bool {
    match index {
        0 => stack.count <= 1,
        1 => stack.id == 351 && stack.damage == 4,
        _ => false,
    }
}

/// Brewing-stand slot rules (`ContainerBrewingStand` + the typed state's
/// fuel slot): bottles hold one potion or glass bottle, the ingredient
/// slot takes potion ingredients, the fuel slot blaze powder.
fn brewing_slot_valid(index: usize, stack: &ItemStack) -> bool {
    match index {
        0..=2 => (stack.id == 373 || stack.id == 374) && stack.count <= 1,
        mc189_sim::tile_entities::BREW_INGREDIENT_SLOT => {
            mc189_sim::tile_entities::potion_ingredient_effect(stack.id, stack.damage).is_some()
        }
        mc189_sim::tile_entities::BREW_FUEL_SLOT => stack.id == 377,
        _ => false,
    }
}

/// Beacon payment slot (`ContainerBeacon.BeaconSlot`): one emerald,
/// diamond, gold ingot or iron ingot.
fn beacon_slot_valid(_index: usize, stack: &ItemStack) -> bool {
    mc189_sim::tile_entities::beacon_accepts_payment(stack.id) && stack.count <= 1
}

/// Seeded per-row enchantment list (`ContainerEnchantment.func_178148_a`):
/// a plain book drops one random entry when several were rolled. The
/// returned random continues where the list build stopped (the preview
/// pick uses it).
fn roll_enchant_row(
    seed: i32,
    row: usize,
    item_id: u16,
    level: i32,
) -> (Vec<(i16, i16)>, JavaRandom) {
    let mut rand = JavaRandom::new(i64::from(seed.wrapping_add(row as i32)));
    let mut list = mc189_sim::tile_entities::select_enchantments(&mut rand, item_id, level);
    if item_id == 340 && list.len() > 1 {
        let index = rand.next_int_bound(list.len() as i32) as usize;
        list.remove(index);
    }
    (list, rand)
}

/// Live container state while a container screen is open. Typed
/// states are loaded from the chunk tile-entity store on open and
/// written back on every mutation and on close; ender contents are
/// the documented per-player simplification (a personal 27-slot
/// store on the player, shared by every ender chest).
enum OpenContainer {
    Crafting {
        pos: BlockPos,
        grid: Box<[Option<ItemStack>; 9]>,
    },
    Chest {
        pos: BlockPos,
        state: Box<mc189_sim::tile_entities::ChestState>,
    },
    Ender {
        state: Box<mc189_sim::tile_entities::ChestState>,
    },
    Furnace {
        pos: BlockPos,
        state: Box<mc189_sim::inventory::FurnaceState>,
    },
    /// Anvil inputs + name field (`ContainerRepair` has no tile entity:
    /// the contents live in this transient container).
    Anvil {
        pos: BlockPos,
        state: Box<AnvilState>,
    },
    /// Enchanting table: transient item + lapis slots (no tile entity),
    /// the three rolled offers and the seed they came from.
    Enchanting {
        pos: BlockPos,
        item: Option<ItemStack>,
        lapis: Option<ItemStack>,
        xp_seed: i32,
        offers: [i32; 3],
        enchant_ids: [i32; 3],
    },
    /// Brewing stand: typed state ticked while open.
    Brewing {
        pos: BlockPos,
        state: Box<mc189_sim::tile_entities::BrewingStandState>,
    },
    /// Beacon: typed state plus the screen's effect selection.
    Beacon {
        pos: BlockPos,
        state: Box<mc189_sim::tile_entities::BeaconState>,
        primary_sel: i32,
        secondary_sel: i32,
    },
    /// Dispenser (23) / dropper (158): identical storage shape.
    Dispenser {
        pos: BlockPos,
        state: Box<mc189_sim::tile_entities::DispenserState>,
        dropper: bool,
    },
    /// Hopper: typed state with its transfer cooldown.
    Hopper {
        pos: BlockPos,
        state: Box<mc189_sim::tile_entities::HopperState>,
    },
}

/// Creative-grid entries: every registry item except air, as a
/// full stack (registry stack limit, damage 0), in id order.
fn creative_entries() -> Vec<ItemStack> {
    mc189_registry::items::ITEMS
        .iter()
        .filter(|def| def.id.get() != 0)
        .map(|def| ItemStack::new(def.id.get(), def.max_stack, 0))
        .collect()
}

/// Give a creative entry stack: it goes on the cursor (a full
/// stack, replacing any current cursor content in this slice).
fn give_creative_stack(inv: &mut Inventory, stack: ItemStack) {
    inv.cursor = Some(stack);
}

/// First 9 hotbar storage slots as HUD stacks (`hud.rs` draws 9
/// slots). Empty slots read as `None`; counts pass through (the
/// HUD hides counts <= 1 itself).
fn hud_hotbar_rows(inv: &Inventory) -> [Option<(u16, u32)>; 9] {
    let mut rows = [None; 9];
    for (i, row) in rows.iter_mut().enumerate() {
        if let Some(stack) = inv.slots.get(i).and_then(|s| s.as_ref()) {
            if !stack.is_empty() {
                *row = Some((stack.id, u32::from(stack.count)));
            }
        }
    }
    rows
}

/// Display name for a block id+meta: a default-slot display name
/// when the id+meta match a default exactly (so grass keeps
/// "Grass Block", oak planks keep "Oak Planks", ...), otherwise
/// the registry short name title-cased word by word
/// (`"gold_ore"` -> "Gold Ore", `"barrier"` -> "Barrier"), and
/// `Block <id>` outside the 0..=197 registry table.
fn block_display_name(id: u16, meta: u8) -> String {
    if meta == 0 {
        if let Some(&(name, _)) = HOTBAR_DEFAULTS.iter().find(|&&(_, d)| d == id) {
            return name.to_string();
        }
    }
    let Some(raw) = u8::try_from(id)
        .ok()
        .and_then(|b| VanillaRegistry::block(BlockId::new(b)))
        .map(|def| def.name)
    else {
        return format!("Block {id}");
    };
    raw.split('_')
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Stack for a block id+meta (pick-block / debug-give): the
/// block meta rides in the stack damage (placement reads it back
/// as the block meta), count is the picked-block count below.
fn stack_for_block_id(id: u16, meta: u8) -> ItemStack {
    ItemStack::new(id, PICKED_BLOCK_COUNT as u8, u16::from(meta & 0xF))
}

/// Stack for a targeted world block state.
fn stack_for_block(state: BlockState) -> ItemStack {
    stack_for_block_id(u16::from(state.id().get()), state.meta())
}

/// Display name for an inventory stack: a default-slot display
/// name when id+damage match a default exactly, else the
/// registry short name title-cased (block table for ids <= 255,
/// item table above), `Block <id>` outside both tables.
fn stack_display_name(stack: &ItemStack) -> String {
    if stack.damage == 0 {
        if let Some(&(name, _)) = HOTBAR_DEFAULTS.iter().find(|&&(_, d)| d == stack.id) {
            return name.to_string();
        }
    }
    if stack.id <= 255 {
        return block_display_name(stack.id, (stack.damage & 0xF) as u8);
    }
    match VanillaRegistry::item(ItemId::new(stack.id)) {
        Some(def) => def
            .name
            .split('_')
            .map(|word| {
                let mut chars = word.chars();
                match chars.next() {
                    Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join(" "),
        None => format!("Item {}", stack.id),
    }
}

/// Stack count a picked/given block slot carries. Creative stacks
/// are infinite in vanilla and creative blocks show no count;
/// this slice represents that as count 1, which is also the
/// pre-existing default-block count: placement never decrements
/// block slots (any mode), and the HUD only draws a count for
/// values above 1 (`hud.rs`), so a picked block displays no
/// count — exactly like the default block slots, and unlike the
/// finite foods.
const PICKED_BLOCK_COUNT: u32 = 1;

/// Store `stack` at storage slot `selected`; `false` (no
/// change) when `selected` is outside the 36 storage slots.
fn set_inventory_slot_stack(inv: &mut Inventory, selected: usize, stack: ItemStack) -> bool {
    if selected < inv.slots.len() {
        inv.slots[selected] = Some(stack);
        true
    } else {
        false
    }
}

/// Vanilla pick-block is Creative-only: middle-click in
/// Survival/Adventure/Spectator does nothing (this slice gates on
/// the live `gamemode` field, including after a `G` toggle).
fn can_pick_block(mode: GameMode) -> bool {
    mode == GameMode::Creative
}

/// Apply a pick-block press: replace the selected slot with the
/// targeted block (id+meta) when `mode` is Creative and a
/// non-air block was targeted. Returns whether the slot changed;
/// on `false` nothing is mutated (survival refusal, no target,
/// air target, or an out-of-range `selected`).
fn apply_pick_block(
    inv: &mut Inventory,
    selected: usize,
    target: Option<BlockState>,
    mode: GameMode,
) -> bool {
    if !can_pick_block(mode) {
        return false;
    }
    let Some(state) = target else { return false };
    if state.id().get() == 0 {
        return false;
    }
    let stack = stack_for_block(state);
    set_inventory_slot_stack(inv, selected, stack)
}

/// Apply the `CASCADE_GIVE_BLOCK` debug give to `selected` (the
/// startup-selected slot 1 in [`PlayApp::new`]). Debug affordance:
/// unlike pick-block it is not gamemode-gated (like
/// `CASCADE_TEMPT_ITEM`), so unobtainable blocks (barrier 166,
/// portal 90, fire 51, ...) are testable in any mode. Returns
/// whether the slot changed; non-block ids (0 = air, > 255) and
/// out-of-range selections are refused without mutating.
fn apply_give_block(inv: &mut Inventory, selected: usize, id: u16, meta: u8) -> bool {
    if !(1..=255).contains(&id) || meta > 15 {
        return false;
    }
    let stack = stack_for_block_id(id, meta);
    set_inventory_slot_stack(inv, selected, stack)
}

/// `CASCADE_GIVE_BLOCK=<id>[:<meta>]` parse: trimmed decimal block
/// id 1..=255 with an optional decimal meta 0..=15 (default 0).
/// Absent, empty, garbage, signed, overflowing, air (0),
/// non-block (> 255), meta > 15, or extra `:<...>` input yields
/// `None` (no silent meta masking — `BlockState` would mask, so
/// the parse refuses instead).
fn parse_give_block(raw: Option<&str>) -> Option<(u16, u8)> {
    let raw = raw?.trim();
    if raw.is_empty() {
        return None;
    }
    let (id_part, meta) = match raw.split_once(':') {
        Some((id_part, meta_part)) => {
            let meta: u8 = meta_part.trim().parse().ok()?;
            if meta > 15 {
                return None;
            }
            (id_part, meta)
        }
        None => (raw, 0),
    };
    let id: u16 = id_part.trim().parse().ok()?;
    if !(1..=255).contains(&id) {
        return None;
    }
    Some((id, meta))
}

/// Spawn food state. Vanilla default is full (20 / sat 5.0);
/// `CASCADE_START_FOOD=<0..=20>` is a test affordance so the eat
/// cycle is reachable without a hunger-drain source (vanilla
/// refuses eating at 20, so a full spawn could never eat).
fn starting_food(raw: Option<&str>) -> FoodState {
    match raw.and_then(|v| v.trim().parse::<i32>().ok()) {
        Some(v) if (0..=20).contains(&v) => FoodState::new(v, 5.0_f32.min(v as f32)),
        _ => FoodState::default(),
    }
}

/// Default world tick at spawn (morning; the day plateau the
/// pre-existing fixed-day look was tuned at).
const DEFAULT_WORLD_TIME: u64 = 1000;

/// `CASCADE_TIME=<0..=24000>` parse: trimmed decimal world tick.
/// Absent, empty, garbage, signed, overflowing, or above 24000
/// yields `None` (24000 is accepted and wraps in the celestial
/// math like tick 0).
fn parse_cascade_time(raw: Option<&str>) -> Option<u64> {
    let raw = raw?.trim();
    if raw.is_empty() {
        return None;
    }
    let value: u64 = raw.parse().ok()?;
    if value <= mc189_render::DAY_TICKS {
        Some(value)
    } else {
        None
    }
}

/// Start world tick: a valid `CASCADE_TIME` override wins, else
/// the saved sidecar tick, else [`DEFAULT_WORLD_TIME`].
fn starting_world_time_with_saved(raw: Option<&str>, saved: Option<u64>) -> u64 {
    parse_cascade_time(raw)
        .or(saved)
        .unwrap_or(DEFAULT_WORLD_TIME)
}

/// Advance the world tick (unbounded on purpose: the moon phase
/// keys off whole days in the tick count, so wrapping at 24000
/// here would freeze the phase; `sky_state` wraps internally).
fn advance_world_time(world_time: u64, ticks: u64) -> u64 {
    world_time.wrapping_add(ticks)
}

/// Lightmap regeneration gate: regenerate when the quantized sky
/// brightness bucket changed (day-cycle cache) or the player's
/// brightness option changed since the last upload.
fn lightmap_regen_needed(last_bucket: u8, last_option: f32, bucket: u8, option: f32) -> bool {
    bucket != last_bucket || option.to_bits() != last_option.to_bits()
}

// ---------------------------------------------------------------------------
// Eye-in-fluid fog (vanilla 1.8.9 `EntityRenderer`)
// ---------------------------------------------------------------------------

/// Fluid whose material the camera eye is inside (vanilla
/// `ActiveRenderInfo.getBlockAtEntityViewpoint` result).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum EyeFluid {
    #[default]
    Air,
    Water,
    Lava,
}

impl EyeFluid {
    /// Material of a block id: water 8/9, lava 10/11, else air.
    fn from_block_id(id: u16) -> Self {
        match id {
            8 | 9 => Self::Water,
            10 | 11 => Self::Lava,
            _ => Self::Air,
        }
    }
}

/// Fog override while the eye is inside a fluid.
#[derive(Clone, Copy, Debug, PartialEq)]
struct FluidFog {
    color: [f32; 3],
    /// Linear-fog start in world units; negative encodes exponential
    /// fog with density `-start` for the glow shader (vanilla GL_EXP).
    start: f32,
    /// Far cutoff where the exponential is ~99% opaque (kept finite
    /// so linear-only backends still get a short range).
    end: f32,
}

/// Vanilla `ActiveRenderInfo.getBlockAtEntityViewpoint` material for
/// the eye: the eye block, unless the eye sits above the surface of a
/// liquid inside it (`BlockLiquid.getLiquidHeightPercent = (meta+1)/9`,
/// surface at `y + 1 - meta/9`; meta >= 8 reads as a source), where the
/// block above counts instead.
fn eye_fluid_at(eye_block: (u16, u8), eye_y_frac: f32, above_block: u16) -> EyeFluid {
    let fluid = EyeFluid::from_block_id(eye_block.0);
    if fluid == EyeFluid::Air {
        return EyeFluid::Air;
    }
    let meta = if eye_block.1 >= 8 { 0 } else { eye_block.1 };
    let surface = 1.0 - f32::from(meta) / 9.0;
    if eye_y_frac >= surface {
        EyeFluid::from_block_id(above_block)
    } else {
        fluid
    }
}

/// Fog override for the eye's fluid. Colour: vanilla
/// `EntityRenderer.updateFogColor` sets water `(0.02, 0.02, 0.2)` (plus a
/// respiration/water-breathing term this slice does not model) and lava
/// `(0.6, 0.1, 0.0)`. Range: `setupFog` switches to GL_EXP with density
/// 0.1 in water and 2.0 in lava. Confidence: HIGH for the colour and
/// density constants (read from the 1.8.9 client bytecode); the `end`
/// cutoff is this port's linear-backend choice (99% opacity).
fn eye_in_fluid(state: EyeFluid) -> Option<FluidFog> {
    match state {
        EyeFluid::Air => None,
        EyeFluid::Water => Some(FluidFog {
            color: [0.02, 0.02, 0.2],
            start: -0.1,
            end: 46.0,
        }),
        EyeFluid::Lava => Some(FluidFog {
            color: [0.6, 0.1, 0.0],
            start: -2.0,
            end: 2.3,
        }),
    }
}

/// Eye-in-fluid fog for `world` at `eye` (world coordinates).
fn fluid_fog_at(world: &VoxelWorld, eye: [f64; 3]) -> Option<FluidFog> {
    if !eye.iter().all(|v| v.is_finite()) {
        return None;
    }
    let x = eye[0].floor() as i32;
    let y = eye[1].floor() as i32;
    let z = eye[2].floor() as i32;
    let here = world.block(BlockPos::new(x, y, z));
    let above = world.block(BlockPos::new(x, y + 1, z));
    let frac = (eye[1] - eye[1].floor()) as f32;
    eye_in_fluid(eye_fluid_at(
        (u16::from(here.id().get()), here.meta()),
        frac,
        u16::from(above.id().get()),
    ))
}

// ---------------------------------------------------------------------------
// Settings persistence (`~/.config/cascade/settings.json`)
// ---------------------------------------------------------------------------
//
// `GameSettings` (screens_ui) has no serde derives and egui `Key`
// serde is feature-gated off, so this module persists through a
// local DTO: flat numbers/enum-raws/bools/strings via serde_json,
// keybinds as a string map (`key:W`, `mouse:0`, `shift`, `ctrl`,
// `unbound`; `Key` round-trips via its `Debug` name + `Key::from_name`).

/// Settings file path for a given `$HOME` value: `$HOME/.config/
/// cascade/settings.json`, or `./cascade-settings.json` when HOME
/// is unset/empty/unwritable-shaped (save falls back there too).
fn settings_path_from_home(home: Option<&str>) -> PathBuf {
    match home {
        Some(h) if !h.trim().is_empty() => PathBuf::from(h).join(".config/cascade/settings.json"),
        _ => PathBuf::from("cascade-settings.json"),
    }
}

pub(crate) fn default_settings_path() -> PathBuf {
    settings_path_from_home(std::env::var("HOME").ok().as_deref())
}

fn encode_bind(bind: KeyBind) -> String {
    match bind {
        KeyBind::Unbound => "unbound".to_string(),
        KeyBind::Shift => "shift".to_string(),
        KeyBind::Ctrl => "ctrl".to_string(),
        KeyBind::Mouse(n) => format!("mouse:{n}"),
        KeyBind::Key(k) => format!("key:{k:?}"),
    }
}

fn decode_bind(text: &str) -> Option<KeyBind> {
    let text = text.trim();
    match text {
        "unbound" => Some(KeyBind::Unbound),
        "shift" => Some(KeyBind::Shift),
        "ctrl" => Some(KeyBind::Ctrl),
        _ => {
            if let Some(n) = text.strip_prefix("mouse:") {
                n.parse::<u8>().ok().map(KeyBind::Mouse)
            } else if let Some(k) = text.strip_prefix("key:") {
                // `Debug` names digits `Num1`; `from_name` wants `1`.
                Key::from_name(k)
                    .or_else(|| k.strip_prefix("Num").and_then(Key::from_name))
                    .map(KeyBind::Key)
            } else {
                None
            }
        }
    }
}

fn chat_visibility_raw(v: crate::screens_ui::ChatVisibility) -> u8 {
    use crate::screens_ui::ChatVisibility as V;
    match v {
        V::Shown => 0,
        V::CommandsOnly => 1,
        V::Hidden => 2,
    }
}

/// Serde default for the `use_vsync` key: an absent key in a
/// partial/older file preserves the `GameSettings` default (on),
/// matching the pre-key behaviour where loading such a file always
/// ran with vsync on. An explicitly present key always wins.
fn default_use_vsync() -> bool {
    true
}

/// On-disk settings DTO (see module note above). All fields default
/// so partial/older files still load; conversion clamps via
/// `GameSettings::clamp`.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
struct SettingsFile {
    #[serde(default)]
    fov: f32,
    #[serde(default)]
    render_distance: i32,
    #[serde(default)]
    graphics: u8,
    #[serde(default)]
    smooth_lighting: u8,
    #[serde(default)]
    clouds: u8,
    #[serde(default)]
    particles: u8,
    #[serde(default)]
    mipmap_levels: u8,
    #[serde(default)]
    gui_scale: u8,
    #[serde(default)]
    view_bobbing: bool,
    #[serde(default)]
    invert_mouse_y: bool,
    #[serde(default)]
    mouse_sensitivity: f32,
    #[serde(default)]
    difficulty: u8,
    #[serde(default)]
    fullscreen: bool,
    #[serde(default = "default_use_vsync")]
    use_vsync: bool,
    #[serde(default)]
    max_framerate: i32,
    #[serde(default)]
    use_vbo: bool,
    #[serde(default)]
    advanced_opengl: bool,
    #[serde(default)]
    enable_fbo: bool,
    #[serde(default)]
    alternate_blocks: bool,
    #[serde(default)]
    entity_shadows: bool,
    #[serde(default)]
    brightness: f32,
    #[serde(default)]
    saturation: f32,
    #[serde(default)]
    anaglyph_3d: bool,
    #[serde(default)]
    touchscreen: bool,
    #[serde(default)]
    reduced_debug_info: bool,
    #[serde(default)]
    force_unicode_font: bool,
    #[serde(default)]
    language: String,
    #[serde(default)]
    snooper: bool,
    /// Nine sound volumes in `SOUND_CATEGORIES` index order.
    #[serde(default)]
    sounds: [f32; 9],
    #[serde(default)]
    chat_visibility: u8,
    #[serde(default)]
    chat_scale: f32,
    #[serde(default)]
    chat_width: f32,
    #[serde(default)]
    chat_opacity: f32,
    #[serde(default)]
    chat_height_focused: f32,
    #[serde(default)]
    chat_height_unfocused: f32,
    #[serde(default)]
    chat_colors: bool,
    #[serde(default)]
    chat_links: bool,
    #[serde(default)]
    chat_links_prompt: bool,
    #[serde(default)]
    keybinds: BTreeMap<String, String>,
    /// Persisted gamemode id (0..=3); absent/invalid loads as None.
    #[serde(default)]
    gamemode: Option<i8>,
    /// Persisted renderer backend (`"opengl"`/`"vulkan"`); absent or
    /// empty selects the default (opengl). Selection and validation
    /// live in `mc189_render::backend`.
    #[serde(default)]
    renderer: String,
}

fn settings_to_file(s: &GameSettings, gamemode: GameMode) -> SettingsFile {
    let mut keybinds = BTreeMap::new();
    let kb = &s.keybinds;
    let binds: [(&str, KeyBind); 18] = [
        ("attack", kb.attack),
        ("use", kb.use_item),
        ("pick", kb.pick_item),
        ("forward", kb.forward),
        ("back", kb.back),
        ("left", kb.left),
        ("right", kb.right),
        ("jump", kb.jump),
        ("sneak", kb.sneak),
        ("sprint", kb.sprint),
        ("drop", kb.drop),
        ("inventory", kb.inventory),
        ("chat", kb.chat),
        ("command", kb.command),
        ("player_list", kb.player_list),
        ("screenshot", kb.screenshot),
        ("toggle_perspective", kb.toggle_perspective),
        ("fullscreen", kb.fullscreen),
    ];
    for (name, bind) in binds {
        keybinds.insert(name.to_string(), encode_bind(bind));
    }
    for (i, bind) in kb.hotbar.iter().enumerate() {
        keybinds.insert(format!("hotbar{}", i + 1), encode_bind(*bind));
    }
    SettingsFile {
        fov: s.fov,
        render_distance: s.render_distance,
        graphics: s.graphics.raw(),
        smooth_lighting: s.smooth_lighting.raw(),
        clouds: s.clouds.raw(),
        particles: s.particles.raw(),
        mipmap_levels: s.mipmap_levels,
        gui_scale: s.gui_scale.raw(),
        view_bobbing: s.view_bobbing,
        invert_mouse_y: s.invert_mouse_y,
        mouse_sensitivity: s.mouse_sensitivity,
        difficulty: s.difficulty.raw(),
        fullscreen: s.fullscreen,
        use_vsync: s.use_vsync,
        max_framerate: s.max_framerate,
        use_vbo: s.use_vbo,
        advanced_opengl: s.advanced_opengl,
        enable_fbo: s.enable_fbo,
        alternate_blocks: s.alternate_blocks,
        entity_shadows: s.entity_shadows,
        brightness: s.brightness,
        saturation: s.saturation,
        anaglyph_3d: s.anaglyph_3d,
        touchscreen: s.touchscreen,
        reduced_debug_info: s.reduced_debug_info,
        force_unicode_font: s.force_unicode_font,
        language: s.language.clone(),
        snooper: s.snooper,
        sounds: std::array::from_fn(|i| s.sounds.get(i)),
        chat_visibility: chat_visibility_raw(s.chat.visibility),
        chat_scale: s.chat.scale,
        chat_width: s.chat.width,
        chat_opacity: s.chat.opacity,
        chat_height_focused: s.chat.height_focused,
        chat_height_unfocused: s.chat.height_unfocused,
        chat_colors: s.chat.colors,
        chat_links: s.chat.links,
        chat_links_prompt: s.chat.links_prompt,
        keybinds,
        gamemode: Some(gamemode.id()),
        renderer: s.renderer.clone(),
    }
}

#[allow(clippy::field_reassign_with_default)]
fn settings_from_file(f: &SettingsFile) -> (GameSettings, Option<GameMode>) {
    let mut s = GameSettings::default();
    // Only overwrite fields the file actually carries a sane value
    // for is unnecessary: defaults above mean a missing key yields
    // 0/false, which clamp() then fixes for ranged fields. The one
    // bool where false would change behaviour rather than match a
    // default is `use_vsync`, whose serde default is true (see
    // `default_use_vsync`), so an absent key preserves vsync on;
    // other bools defaulting false in an older partial file is
    // acceptable v1 behaviour (our own writes always emit every
    // field).
    s.fov = f.fov;
    s.render_distance = f.render_distance;
    s.graphics = SettingsGraphics::from_raw(f.graphics);
    s.smooth_lighting = SmoothLighting::from_raw(f.smooth_lighting);
    s.clouds = CloudsMode::from_raw(f.clouds);
    s.particles = ParticlesMode::from_raw(f.particles);
    s.mipmap_levels = f.mipmap_levels;
    s.gui_scale = GuiScaleSetting::from_raw(f.gui_scale);
    s.view_bobbing = f.view_bobbing;
    s.invert_mouse_y = f.invert_mouse_y;
    s.mouse_sensitivity = f.mouse_sensitivity;
    s.difficulty = SettingsDifficulty::from_raw(f.difficulty);
    s.fullscreen = f.fullscreen;
    s.use_vsync = f.use_vsync;
    s.max_framerate = f.max_framerate;
    s.use_vbo = f.use_vbo;
    s.advanced_opengl = f.advanced_opengl;
    s.enable_fbo = f.enable_fbo;
    s.alternate_blocks = f.alternate_blocks;
    s.entity_shadows = f.entity_shadows;
    s.brightness = f.brightness;
    s.saturation = f.saturation;
    s.anaglyph_3d = f.anaglyph_3d;
    s.touchscreen = f.touchscreen;
    s.reduced_debug_info = f.reduced_debug_info;
    s.force_unicode_font = f.force_unicode_font;
    if !f.language.trim().is_empty() {
        s.language = f.language.clone();
    }
    // Raw passthrough (empty = unset): startup selection via
    // `mc189_render::backend` handles validation/fallback + logging.
    s.renderer = f.renderer.clone();
    s.snooper = f.snooper;
    s.sounds = SoundVolumes {
        master: f.sounds[0],
        music: f.sounds[1],
        records: f.sounds[8],
        weather: f.sounds[7],
        blocks: f.sounds[2],
        hostile: f.sounds[3],
        friendly: f.sounds[4],
        players: f.sounds[5],
        ambient: f.sounds[6],
    };
    s.chat.visibility = match f.chat_visibility.min(2) {
        1 => crate::screens_ui::ChatVisibility::CommandsOnly,
        2 => crate::screens_ui::ChatVisibility::Hidden,
        _ => crate::screens_ui::ChatVisibility::Shown,
    };
    s.chat.scale = f.chat_scale;
    s.chat.width = f.chat_width;
    s.chat.opacity = f.chat_opacity;
    s.chat.height_focused = f.chat_height_focused;
    s.chat.height_unfocused = f.chat_height_unfocused;
    s.chat.colors = f.chat_colors;
    s.chat.links = f.chat_links;
    s.chat.links_prompt = f.chat_links_prompt;
    let bind = |name: &str| f.keybinds.get(name).and_then(|v| decode_bind(v));
    if let Some(b) = bind("attack") {
        s.keybinds.attack = b;
    }
    if let Some(b) = bind("use") {
        s.keybinds.use_item = b;
    }
    if let Some(b) = bind("pick") {
        s.keybinds.pick_item = b;
    }
    if let Some(b) = bind("forward") {
        s.keybinds.forward = b;
    }
    if let Some(b) = bind("back") {
        s.keybinds.back = b;
    }
    if let Some(b) = bind("left") {
        s.keybinds.left = b;
    }
    if let Some(b) = bind("right") {
        s.keybinds.right = b;
    }
    if let Some(b) = bind("jump") {
        s.keybinds.jump = b;
    }
    if let Some(b) = bind("sneak") {
        s.keybinds.sneak = b;
    }
    if let Some(b) = bind("sprint") {
        s.keybinds.sprint = b;
    }
    if let Some(b) = bind("drop") {
        s.keybinds.drop = b;
    }
    if let Some(b) = bind("inventory") {
        s.keybinds.inventory = b;
    }
    if let Some(b) = bind("chat") {
        s.keybinds.chat = b;
    }
    if let Some(b) = bind("command") {
        s.keybinds.command = b;
    }
    if let Some(b) = bind("player_list") {
        s.keybinds.player_list = b;
    }
    if let Some(b) = bind("screenshot") {
        s.keybinds.screenshot = b;
    }
    if let Some(b) = bind("toggle_perspective") {
        s.keybinds.toggle_perspective = b;
    }
    if let Some(b) = bind("fullscreen") {
        s.keybinds.fullscreen = b;
    }
    for i in 0..9 {
        if let Some(b) = bind(&format!("hotbar{}", i + 1)) {
            s.keybinds.hotbar[i] = b;
        }
    }
    s.clamp();
    let gamemode = f
        .gamemode
        .filter(|id| (0..=3).contains(id))
        .map(GameMode::from_id);
    (s, gamemode)
}

/// Load settings from `primary`, falling back to
/// `./cascade-settings.json` when the primary is missing/invalid
/// and the fallback differs. Returns defaults on any failure.
pub(crate) fn load_settings(primary: &Path) -> (GameSettings, Option<GameMode>) {
    let fallback = PathBuf::from("cascade-settings.json");
    let mut candidates = vec![primary.to_path_buf()];
    if fallback != primary {
        candidates.push(fallback);
    }
    for path in &candidates {
        if let Ok(text) = std::fs::read_to_string(path) {
            if let Ok(file) = serde_json::from_str::<SettingsFile>(&text) {
                eprintln!("cascade play: settings loaded from {}", path.display());
                return settings_from_file(&file);
            }
        }
    }
    (GameSettings::default(), None)
}

/// Save settings to `primary` (creating parent dirs); on failure
/// fall back to `./cascade-settings.json`. Returns true on success.
fn save_settings_file(primary: &Path, settings: &GameSettings, gamemode: GameMode) -> bool {
    write_settings_file(primary, &settings_to_file(settings, gamemode))
}

/// Save title-screen settings while preserving an absent persisted
/// gamemode (not forcing the play default to Survival).
pub(crate) fn save_title_settings(
    primary: &Path,
    settings: &GameSettings,
    gamemode: Option<GameMode>,
) -> bool {
    let mut file = settings_to_file(settings, gamemode.unwrap_or_default());
    file.gamemode = gamemode.map(|g| g.id());
    write_settings_file(primary, &file)
}

fn write_settings_file(primary: &Path, file: &SettingsFile) -> bool {
    let text = match serde_json::to_string_pretty(file) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("cascade play: settings serialize failed: {e}");
            return false;
        }
    };
    let write_to = |path: &Path| -> bool {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() && std::fs::create_dir_all(parent).is_err() {
                return false;
            }
        }
        std::fs::write(path, &text).is_ok()
    };
    if write_to(primary) {
        return true;
    }
    let fallback = PathBuf::from("cascade-settings.json");
    if fallback != primary && write_to(&fallback) {
        eprintln!(
            "cascade play: settings saved to fallback {} (primary {} unwritable)",
            fallback.display(),
            primary.display()
        );
        return true;
    }
    eprintln!(
        "cascade play: settings save failed (primary {})",
        primary.display()
    );
    false
}

/// Effective streaming radius (chunks) for a settings render
/// distance: clamped to the vanilla 2..=32 range, then capped at
/// [`MAX_STREAM_RADIUS`] for perf on this machine (documented cap).
fn effective_stream_radius(render_distance: i32) -> i32 {
    render_distance.clamp(2, 32).min(MAX_STREAM_RADIUS)
}

/// Vanilla 1.8.9 mouse-sensitivity multiplier from
/// `EntityRenderer.updateCameraAndRender`:
/// `f = v * 0.6F + 0.2F; f1 = f * f * f * 8.0F`.
/// Unlike an older ECC-style normalized curve, this is already 1.0 at
/// the default slider `v = 0.5` (f = 0.5 ⇒ 0.125 * 8 = 1.0), with
/// endpoints 0.064 (v = 0) and 4.096 (v = 1), matching vanilla exactly.
fn sensitivity_multiplier(v: f32) -> f32 {
    let f = v.clamp(0.0, 1.0) * 0.6_f32 + 0.2_f32;
    f * f * f * 8.0_f32
}

/// Pitch after applying a look delta. The sign flip matches
/// `GameSettings.invertMouse` (`i = -1` before `Entity.setAngles`);
/// the clamp is vanilla `MathHelper.clamp_float(rotationPitch,
/// -90.0F, 90.0F)` in radians (`±π/2`).
fn pitch_after(pitch: f32, dpitch: f32, invert: bool) -> f32 {
    let d = if invert { -dpitch } else { dpitch };
    (pitch + d).clamp(-std::f32::consts::FRAC_PI_2, std::f32::consts::FRAC_PI_2)
}

/// Map screens settings difficulty onto the sim survival difficulty.
fn sim_difficulty(d: SettingsDifficulty) -> Difficulty {
    match d {
        SettingsDifficulty::Peaceful => Difficulty::Peaceful,
        SettingsDifficulty::Easy => Difficulty::Easy,
        SettingsDifficulty::Normal => Difficulty::Normal,
        SettingsDifficulty::Hard => Difficulty::Hard,
    }
}

/// Render options for chunk meshing from live settings. The render
/// crate's smooth lighting is a bool, so Minimum and Maximum both
/// map to on (documented limitation; Off is off).
fn render_opts_for(s: &GameSettings) -> RenderOpts {
    RenderOpts {
        graphics: match s.graphics {
            SettingsGraphics::Fast => RenderGraphics::Fast,
            SettingsGraphics::Fancy => RenderGraphics::Fancy,
        },
        smooth_lighting: !matches!(s.smooth_lighting, SmoothLighting::Off),
        mipmap_levels: s.mipmap_levels,
    }
}

/// `G` dev-toggle cycle: Creative <-> Survival; Adventure/Spectator
/// (launch-arg modes) toggle back to Creative.
fn gamemode_after_toggle(m: GameMode) -> GameMode {
    match m {
        GameMode::Creative => GameMode::Survival,
        _ => GameMode::Creative,
    }
}

/// One frame of egui input, snapshotted once per update so keybind
/// resolution is a pure function of this struct (testable).
#[derive(Clone, Debug, Default, PartialEq)]
struct InputSnapshot {
    keys_down: HashSet<Key>,
    keys_pressed: HashSet<Key>,
    shift: bool,
    ctrl: bool,
    /// Pointer buttons 0=Primary, 1=Secondary, 2=Middle, 3=Extra1, 4=Extra2.
    buttons_down: [bool; 5],
    buttons_pressed: [bool; 5],
}

fn pointer_button_index(b: PointerButton) -> usize {
    match b {
        PointerButton::Primary => 0,
        PointerButton::Secondary => 1,
        PointerButton::Middle => 2,
        PointerButton::Extra1 => 3,
        PointerButton::Extra2 => 4,
    }
}

/// Is `bind` currently held? `Shift`/`Ctrl` read the modifiers,
/// `Mouse(n)` the n-th pointer button (mirrors screens_ui).
fn bind_down(bind: KeyBind, snap: &InputSnapshot) -> bool {
    match bind {
        KeyBind::Unbound => false,
        KeyBind::Key(k) => snap.keys_down.contains(&k),
        KeyBind::Shift => snap.shift,
        KeyBind::Ctrl => snap.ctrl,
        KeyBind::Mouse(n) => snap
            .buttons_down
            .get(usize::from(n))
            .copied()
            .unwrap_or(false),
    }
}

/// Edge-triggered "just pressed this frame" version of [`bind_down`]
/// (break/place clicks, hotbar selection).
fn bind_pressed(bind: KeyBind, snap: &InputSnapshot) -> bool {
    match bind {
        KeyBind::Unbound => false,
        KeyBind::Key(k) => snap.keys_pressed.contains(&k),
        KeyBind::Shift => false,
        KeyBind::Ctrl => false,
        KeyBind::Mouse(n) => snap
            .buttons_pressed
            .get(usize::from(n))
            .copied()
            .unwrap_or(false),
    }
}

/// Position fed to `HandState::observe_tick` for view bobbing:
/// when bobbing is off the anchor is fed back unchanged (zero
/// delta accumulates nothing) while the tick still advances the
/// swing countdown inside `observe_tick`; when on, the anchor
/// tracks the player. (hand.rs exposes no bob enable flag.)
fn bob_observe_pos(enabled: bool, pos: [f64; 3], anchor: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    if enabled {
        (pos, pos)
    } else {
        (anchor, anchor)
    }
}

/// One game tick of the eat action for the inventory's selected
/// hotbar slot (pure w.r.t. the app struct: `play.rs` owns the
/// state fields and calls this from its 20 Hz accumulator).
/// Starts eating when `use_held` (RMB held) and the selected
/// stack is a food that `survival::can_eat` allows; cancels when
/// `use_held` drops; ticks `survival::tick_eating` against the
/// live selected slot (a slot switch mid-eat therefore cancels
/// via the held-stack mismatch, and completion decrements the
/// slot — reaching 0 clears it). Returns the completion report
/// on the finishing (32nd) tick.
fn drive_eating_tick(
    eating: &mut Option<EatingState>,
    inv: &mut Inventory,
    food: &mut FoodState,
    rng: &mut JavaRandom,
    use_held: bool,
) -> Option<EatCompletion> {
    let selected = inv.selected;
    if eating.is_none() {
        if !use_held {
            return None;
        }
        let held = inv.slots.get(selected).cloned().flatten();
        match mc189_sim::survival::start_eating(&held, food) {
            Ok(state) => *eating = Some(state),
            Err(_) => return None,
        }
    } else if !use_held {
        mc189_sim::survival::cancel_eating(eating);
        return None;
    }
    // tick_eating mutates the held slot stack directly (consume
    // on completion; a slot switch cancels via id/damage mismatch).
    let outcome = mc189_sim::survival::tick_eating(eating, &mut inv.slots[selected], food, rng);
    match outcome {
        mc189_sim::survival::EatOutcome::Completed(done) => Some(done),
        _ => None,
    }
}

/// Is the slot at `selected` an edible food (drives the eat
/// action on RMB instead of block placement)? Out-of-range ⇒
/// not food. A picked/given block slot is never food (block ids
/// have no `food_def`), so picking over a food slot correctly
/// turns RMB back into placement.
fn selected_is_food(inv: &Inventory) -> bool {
    selected_stack(inv)
        .is_some_and(|stack| mc189_sim::survival::food_def_for(stack.id, stack.damage).is_some())
}

// ---------------------------------------------------------------------------
// Animals: env hooks, showcase spawn, surface scan.
// Integration owned here only; simulation stays in mc189-sim
// (`AnimalWorld`), part tables/poses in mc189-render (`model*`).
// ---------------------------------------------------------------------------

/// `CASCADE_*=1` flag parse: exact `"1"` only (existing inline pattern
/// for the stream flags, factored so the animal flags are testable).
fn env_is_one(raw: Option<String>) -> bool {
    raw.is_some_and(|v| v == "1")
}

/// `CASCADE_TEMPT_ITEM=<id>` parse: trimmed decimal u16; absent,
/// empty, garbage, negative or overflowing input yields `None`
/// (debug showcase affordance — the hotbar has no wheat).
fn parse_tempt_item(raw: Option<&str>) -> Option<u16> {
    raw.and_then(|v| v.trim().parse::<u16>().ok())
}

/// Held item fed to the animal tempt check each tick: the
/// `CASCADE_TEMPT_ITEM` override wins; otherwise the selected hotbar
/// item when it is a food with a non-empty stack (the sim still
/// applies the per-species tempt-food membership test).
fn tempt_item_for(override_item: Option<u16>, inv: &Inventory) -> Option<u16> {
    if let Some(id) = override_item {
        return Some(id);
    }
    if selected_is_food(inv) {
        selected_stack(inv).map(|stack| stack.id)
    } else {
        None
    }
}

/// Held item fed to [`AnimalWorld::interact`]: the
/// `CASCADE_TEMPT_ITEM` override wins; otherwise the selected slot's
/// id when its stack is non-empty — block slots report their block
/// id too (interact tables simply will not match, documented there),
/// unlike [`tempt_item_for`] which only reports foods. A depleted
/// slot reads as the empty hand (`None`), which is what drives the
/// wolf/ocelot sit toggle and the horse tame attempt.
fn held_item_for_interact(override_item: Option<u16>, inv: &Inventory) -> Option<u16> {
    if let Some(id) = override_item {
        return Some(id);
    }
    selected_stack(inv).map(|stack| stack.id)
}

/// Whether an [`InteractOutcome`] carries a `consume` flag (the
/// unit variants `Milked`/`SitToggled`/`Bucked`/`Disturbed`/`None`/
/// `NotApplicable` never do). `Stewed{consume}` (bowl) and
/// `MooshroomSheared{consume}` (shears, always false from the sim)
/// join the same rule.
fn outcome_consumes(outcome: InteractOutcome) -> bool {
    match outcome {
        InteractOutcome::FedLove { consume }
        | InteractOutcome::Healed { consume }
        | InteractOutcome::Grew { consume }
        | InteractOutcome::Sheared { consume }
        | InteractOutcome::Saddled { consume }
        | InteractOutcome::Armored { consume }
        | InteractOutcome::Collared { consume }
        | InteractOutcome::Stewed { consume }
        | InteractOutcome::MooshroomSheared { consume } => consume,
        InteractOutcome::TameRoll { consume, .. } => consume,
        InteractOutcome::None
        | InteractOutcome::SitToggled { .. }
        | InteractOutcome::Milked
        | InteractOutcome::Bucked
        | InteractOutcome::Disturbed
        | InteractOutcome::NotApplicable => false,
    }
}

/// Apply an interact outcome to the live inventory + give
/// counters, returning a log note (empty when there is nothing
/// to note).
///
/// - `consume`: decrement the selected stack iff there is no
///   `CASCADE_TEMPT_ITEM` override (debug items are not spent) and
///   the selected stack id matches the item passed to `interact`.
/// - `Milked`: one bucket (325) in the selected slot becomes a
///   milk bucket (335, registry id) inserted into the inventory;
///   the give is counted + logged. With an override (or no bucket
///   selected) nothing is spent/transformed, only counted.
/// - `Sheared` / `Stewed` / `MooshroomSheared`: the given stack
///   (wool 35, stew 282, 5x red mushroom 40) is inserted into the
///   inventory (merge then empty slots); any remainder that does
///   not fit is noted as dropped. Counters track totals given.
#[allow(clippy::too_many_arguments)]
fn apply_interact_outcome(
    outcome: InteractOutcome,
    held_item: Option<u16>,
    override_item: Option<u16>,
    inv: &mut Inventory,
    wool_dropped: &mut u32,
    milk_given: &mut u32,
    stew_given: &mut u32,
    red_mushroom_dropped: &mut u32,
) -> String {
    if outcome_consumes(outcome) && override_item.is_none() {
        if let Some(item) = held_item {
            let slot_matches = selected_stack(inv).is_some_and(|s| s.id == item);
            if slot_matches {
                let _ = inv.consume_selected();
            }
        }
    }
    // Insert a give stack; returns the uninserted remainder count.
    let give = |inv: &mut Inventory, id: u16, count: u8| -> u8 {
        match inv.insert_stack_into_inventory(ItemStack::new(id, count, 0), max_stack_for_id) {
            None => 0,
            Some(rest) => rest.count,
        }
    };
    match outcome {
        InteractOutcome::Milked => {
            *milk_given = milk_given.saturating_add(1);
            let transformed = override_item.is_none()
                && selected_stack(inv).is_some_and(|s| s.id == 325)
                && inv.consume_selected().is_some();
            let remainder = if transformed { give(inv, 335, 1) } else { 1 };
            if transformed && remainder == 0 {
                format!("gives=335(milk_bucket) milk_total={milk_given}")
            } else if transformed {
                format!("gives=335(milk_bucket) dropped milk_total={milk_given}")
            } else {
                format!("gives=335(milk_bucket) (no bucket transformed) milk_total={milk_given}")
            }
        }
        InteractOutcome::Sheared { .. } => {
            *wool_dropped = wool_dropped.saturating_add(1);
            let remainder = give(inv, 35, 1);
            if remainder == 0 {
                format!("gives=35(wool) wool_total={wool_dropped}")
            } else {
                format!("gives=35(wool) dropped wool_total={wool_dropped}")
            }
        }
        InteractOutcome::Stewed { .. } => {
            *stew_given = stew_given.saturating_add(1);
            let remainder = give(inv, 282, 1);
            if remainder == 0 {
                format!("gives=282(mushroom_stew) stew_total={stew_given}")
            } else {
                format!("gives=282(mushroom_stew) dropped stew_total={stew_given}")
            }
        }
        InteractOutcome::MooshroomSheared { .. } => {
            *red_mushroom_dropped = red_mushroom_dropped.saturating_add(5);
            let remainder = give(inv, 40, 5);
            if remainder == 0 {
                format!("gives=40(red_mushroom)x5 red_mushroom_total={red_mushroom_dropped}")
            } else {
                format!(
                    "gives=40(red_mushroom)x5 dropped remainder={remainder} red_mushroom_total={red_mushroom_dropped}"
                )
            }
        }
        _ => String::new(),
    }
}

/// `CASCADE_ANIMAL_VARIANT=<u8>` parse: trimmed decimal; absent,
/// empty, garbage or overflowing input yields 0.
fn parse_animal_variant(raw: Option<&str>) -> u8 {
    raw.and_then(|v| v.trim().parse::<u8>().ok()).unwrap_or(0)
}

/// `CASCADE_ANIMAL_MARKINGS=<u8>` parse: like
/// [`parse_animal_variant`], then clamped to the 0..=4 markings
/// table ("markings likewise clamped").
fn parse_animal_markings(raw: Option<&str>) -> u8 {
    parse_animal_variant(raw).min(4)
}

/// Continuous render scale from the snapshot: babies
/// interpolate `baby_scale..1.0` by `growth_progress` (0 = newborn,
/// 1 = adult), adults are exactly 1.0. Non-finite progress reads
/// as adult. Love hearts are vanilla particles — skipped (no
/// particle system in this slice; `love_ticks` is carried on the
/// snapshot but renders nothing here).
fn render_scale(state: &AnimalRenderState) -> f32 {
    if !state.is_baby {
        return 1.0;
    }
    let baby = state.kind.params().baby_scale;
    let grown = if state.growth_progress.is_finite() {
        state.growth_progress.clamp(0.0, 1.0)
    } else {
        1.0
    };
    baby + (1.0 - baby) * grown
}

/// Y (feet) of the first solid block in the column at (`x`, `z`),
/// scanning top-down (`BlockWorld::is_solid`, whose default is
/// non-air). Falls back to the player-spawn fallback height (72)
/// when the column has no solid cell (unloaded chunk / all air).
const ANIMAL_SURFACE_FALLBACK_Y: f64 = 72.0;

fn surface_y(world: &VoxelWorld, x: f64, z: f64) -> f64 {
    let bx = x.floor() as i32;
    let bz = z.floor() as i32;
    for y in (0..=255_i32).rev() {
        if BlockWorld::is_solid(world, bx, y, bz) {
            return y as f64 + 1.0;
        }
    }
    ANIMAL_SURFACE_FALLBACK_Y
}

/// Showcase spawn plan: adult pig/sheep/cow/chicken plus a
/// baby pig, at (±2.5 / ±5-block) offsets in the x/z plane. Staying
/// within ±5 of the spawn centre `[8.5, _, 8.5]` keeps every animal
/// inside the synchronously loaded centre chunk at startup.
const ANIMAL_SPAWNS: [(AnimalKind, [f64; 2], bool); 5] = [
    (AnimalKind::Pig, [2.5, 2.5], false),
    (AnimalKind::Sheep, [-2.5, 2.5], false),
    (AnimalKind::Cow, [2.5, 5.0], false),
    (AnimalKind::Chicken, [-2.5, 5.0], false),
    (AnimalKind::Pig, [0.0, 5.0], true),
];

/// Minecraft yaw degrees (0 = +z/south, 90 = -x/west) facing from
/// `from` toward `to` in the x/z plane.
fn yaw_deg_facing(from: [f64; 2], to: [f64; 2]) -> f32 {
    let dx = to[0] - from[0];
    let dz = to[1] - from[1];
    (-dx).atan2(dz).to_degrees() as f32
}

/// Spawn the [`ANIMAL_SPAWNS`] showcase into `animals` around
/// `centre` (the player spawn point): feet Y per animal from
/// [`surface_y`], species scheduler installed via `get_mut` (a
/// freshly spawned animal has an empty scheduler and would
/// otherwise idle in place), persistence required so the
/// showcase never despawns (step 7), yaw facing `centre`.
/// Returns the spawned ids in plan order.
fn spawn_showcase_animals(
    animals: &mut AnimalWorld,
    world: &VoxelWorld,
    centre: [f64; 3],
) -> Vec<u32> {
    let mut ids = Vec::with_capacity(ANIMAL_SPAWNS.len());
    for &(kind, offset, baby) in &ANIMAL_SPAWNS {
        let x = centre[0] + offset[0];
        let z = centre[2] + offset[1];
        let params = kind.params();
        let id = animals.spawn(params, [x, surface_y(world, x, z), z], baby);
        if let Some(state) = animals.get_mut(id) {
            state.scheduler = species_scheduler(state.params);
            state.entity.persistence_required = true;
            state.entity.yaw = yaw_deg_facing([x, z], [centre[0], centre[2]]);
        }
        ids.push(id);
    }
    ids
}

/// One showcase spawn: kind, x/z offset from
/// the spawn centre, baby flag, skin `variant` (rabbit skin /
/// horse coat / cat morph), horse-family `markings`, a `tamed`
/// debug flag (none in the default plan; the scheduler choice
/// below honours it), and a feet-Y lift over [`surface_y`]
/// (bat +6 so it starts in flight).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Animal2Spawn {
    kind: AnimalKind,
    offset: [f64; 2],
    baby: bool,
    variant: u8,
    markings: u8,
    tamed: bool,
    y_offset: f64,
}

/// Showcase plan: rabbit adult+baby, horse,
/// donkey, wild wolf, wild ocelot, squid, bat — at ±2.5/±5-block
/// offsets, all inside the synchronously loaded centre chunk from
/// `[8.5, _, 8.5]`. Variants: adult rabbit brown (7 = caerbannog
/// killer bunny under `CASCADE_KILLER_BUNNY=1`), baby rabbit white
/// (1, contrast showcase), horse coat/markings from the env params
/// (clamped here: coat 0..=6, markings 0..=4), donkey inherits the
/// markings env, everything else variant 0. Wolf/ocelot spawn
/// wild (tame arrives through the RMB interact path).
/// Offsets put the predators (wolf, ocelot) in the −z corners and
/// their prey (rabbits, bat) in the opposite +x corners: the
/// wolf's 16-block prey aggro exceeds any in-chunk separation, so
/// this only buys the rabbits a few seconds before the hunt
/// closes (live-verified: adjacent-corner spawns died in ~4 s).
fn animal2_spawn_plan(horse_variant: u8, markings: u8, killer_bunny: bool) -> [Animal2Spawn; 8] {
    let coat = horse_variant.min(6);
    let marks = markings.min(4);
    let rabbit = |offset: [f64; 2], baby: bool, variant: u8| Animal2Spawn {
        kind: AnimalKind::Rabbit,
        offset,
        baby,
        variant,
        markings: 0,
        tamed: false,
        y_offset: 0.0,
    };
    [
        rabbit([5.0, 5.0], false, if killer_bunny { 7 } else { 0 }),
        rabbit([5.0, 2.5], true, 1),
        Animal2Spawn {
            kind: AnimalKind::Horse,
            offset: [-5.0, 5.0],
            baby: false,
            variant: coat,
            markings: marks,
            tamed: false,
            y_offset: 0.0,
        },
        Animal2Spawn {
            kind: AnimalKind::Donkey,
            offset: [-2.5, 5.0],
            baby: false,
            variant: 0,
            markings: marks,
            tamed: false,
            y_offset: 0.0,
        },
        Animal2Spawn {
            kind: AnimalKind::Wolf,
            offset: [-5.0, -5.0],
            baby: false,
            variant: 0,
            markings: 0,
            tamed: false,
            y_offset: 0.0,
        },
        Animal2Spawn {
            kind: AnimalKind::Ocelot,
            offset: [-5.0, -2.5],
            baby: false,
            variant: 0,
            markings: 0,
            tamed: false,
            y_offset: 0.0,
        },
        // Squid at the surface column (dry-flop on land — the
        // headless pool fixture is the swim arbiter).
        Animal2Spawn {
            kind: AnimalKind::Squid,
            offset: [2.5, -5.0],
            baby: false,
            variant: 0,
            markings: 0,
            tamed: false,
            y_offset: 0.0,
        },
        // Bat +6 above the surface: starts in flight (open sky has
        // no ceiling to hang from — the ceiling fixture is the
        // headless hang arbiter).
        Animal2Spawn {
            kind: AnimalKind::Bat,
            offset: [5.0, -5.0],
            baby: false,
            variant: 0,
            markings: 0,
            tamed: false,
            y_offset: 6.0,
        },
    ]
}

/// Spawn the showcase into `animals` around `centre`:
/// [`animal2_spawn_plan`] entries via `spawn_with_variant`, species
/// scheduler installed (`tamed_scheduler` for any tame-flagged
/// entry — wolf/ocelot), `persistence_required` so the showcase
/// never despawns, yaw facing `centre`. The killer-bunny adult
/// rabbit additionally gets `entity.named` (the hostility
/// gate). Returns the spawned ids in plan order.
fn spawn_showcase_animals2(
    animals: &mut AnimalWorld,
    world: &VoxelWorld,
    centre: [f64; 3],
    horse_variant: u8,
    markings: u8,
    killer_bunny: bool,
) -> Vec<u32> {
    let plan = animal2_spawn_plan(horse_variant, markings, killer_bunny);
    let mut ids = Vec::with_capacity(plan.len());
    for entry in &plan {
        let x = centre[0] + entry.offset[0];
        let z = centre[2] + entry.offset[1];
        let y = surface_y(world, x, z) + entry.y_offset;
        let params = entry.kind.params();
        let id = animals.spawn_with_variant(
            params,
            [x, y, z],
            entry.baby,
            entry.variant,
            entry.markings,
        );
        if let Some(state) = animals.get_mut(id) {
            state.tamed = entry.tamed;
            state.scheduler = if entry.tamed {
                tamed_scheduler(state.params)
            } else {
                species_scheduler(state.params)
            };
            state.entity.persistence_required = true;
            state.entity.yaw = yaw_deg_facing([x, z], [centre[0], centre[2]]);
            if killer_bunny && entry.kind == AnimalKind::Rabbit && !entry.baby {
                state.entity.named = true;
            }
        }
        ids.push(id);
    }
    ids
}

/// SHOWCASE III plan: adult + baby mooshroom at
/// centre ±2.5 in x (and +2.5 in z, in front of the spawn view like
/// the earlier plans, so both sit inside the synchronously loaded
/// centre chunk from `[8.5, _, 8.5]`).
const ANIMAL3_SPAWNS: [(AnimalKind, [f64; 2], bool); 2] = [
    (AnimalKind::Mooshroom, [2.5, 2.5], false),
    (AnimalKind::Mooshroom, [-2.5, 2.5], true),
];

/// Spawn the showcase III into `animals` around `centre`:
/// [`ANIMAL3_SPAWNS`] via `spawn`, species scheduler installed,
/// `persistence_required` so the showcase never despawns, yaw
/// facing `centre`. Returns the spawned ids in plan order.
fn spawn_showcase_animals3(
    animals: &mut AnimalWorld,
    world: &VoxelWorld,
    centre: [f64; 3],
) -> Vec<u32> {
    let mut ids = Vec::with_capacity(ANIMAL3_SPAWNS.len());
    for &(kind, offset, baby) in &ANIMAL3_SPAWNS {
        let x = centre[0] + offset[0];
        let z = centre[2] + offset[1];
        let params = kind.params();
        let id = animals.spawn(params, [x, surface_y(world, x, z), z], baby);
        if let Some(state) = animals.get_mut(id) {
            state.scheduler = species_scheduler(state.params);
            state.entity.persistence_required = true;
            state.entity.yaw = yaw_deg_facing([x, z], [centre[0], centre[2]]);
        }
        ids.push(id);
    }
    ids
}

// ---------------------------------------------------------------------------
// Natural spawning: `SpawnWorld` adapter over
// `VoxelWorld`, loaded-desired chunk list, walk bounds. The director
// itself lives in mc189-sim (`animal_spawn`); play only probes.
// ---------------------------------------------------------------------------

/// [`SpawnWorld`] adapter over the chunk store: block
/// id from `store.block`, biome raw byte from `store.biome`, light
/// = max(sky, block) light at the cell, chunk loaded = the store's
/// `is_chunk_loaded`. Unloaded cells read air / biome 0 / light 0
/// through the store's total `WorldAccess` semantics.
struct SpawnWorldAdapter<'a>(&'a VoxelWorld);

impl SpawnWorld for SpawnWorldAdapter<'_> {
    fn spawn_block_id(&self, x: i32, y: i32, z: i32) -> u16 {
        u16::from(self.0.store.block(BlockPos::new(x, y, z)).id().get())
    }

    fn spawn_biome_raw(&self, x: i32, z: i32) -> u8 {
        self.0.store.biome(x, z).to_raw_u8()
    }

    fn spawn_light(&self, x: i32, y: i32, z: i32) -> u8 {
        let pos = BlockPos::new(x, y, z);
        self.0
            .store
            .sky_light(pos)
            .max(self.0.store.block_light(pos))
    }

    fn spawn_chunk_loaded(&self, cx: i32, cz: i32) -> bool {
        self.0.store.is_chunk_loaded(ChunkPos::new(cx, cz))
    }
}

/// Sorted-unique `(cx, cz)` list of the desired chunks around
/// `centre` at `radius` that are actually loaded (the
/// director's `loaded_chunks` argument and the walk-bounds source).
fn loaded_desired_chunk_list(world: &VoxelWorld, centre: ChunkPos, radius: i32) -> Vec<(i32, i32)> {
    let mut loaded: Vec<(i32, i32)> = desired_chunks(centre, radius)
        .into_iter()
        .filter(|p| world.is_loaded(*p))
        .map(|p| (p.x, p.z))
        .collect();
    loaded.sort_unstable();
    loaded.dedup();
    loaded
}

/// Walk rect covering `chunks`: x from the smallest
/// chunk's west edge (`cx*16`) to the largest chunk's east edge
/// (`cx*16+16`, the continuous edge past its last block column;
/// the probe treats rect edges as inclusive-inside). Empty ⇒
/// `None` (no bounds that tick).
fn walk_bounds_for_loaded_chunks(chunks: &[(i32, i32)]) -> Option<WalkBounds> {
    let mut iter = chunks.iter();
    let &(first_x, first_z) = iter.next()?;
    let (mut min_cx, mut max_cx, mut min_cz, mut max_cz) = (first_x, first_x, first_z, first_z);
    for &(cx, cz) in iter {
        min_cx = min_cx.min(cx);
        max_cx = max_cx.max(cx);
        min_cz = min_cz.min(cz);
        max_cz = max_cz.max(cz);
    }
    Some(WalkBounds {
        min_x: f64::from(min_cx) * 16.0,
        max_x: f64::from(max_cx) * 16.0 + 16.0,
        min_z: f64::from(min_cz) * 16.0,
        max_z: f64::from(max_cz) * 16.0 + 16.0,
    })
}

/// Drop tracked ids the world no longer holds:
/// silent despawns leave stale ids behind; `Died` already removes
/// its id, this prune catches everything else). Runs atop
/// `tick_animals` every tick.
fn prune_animal_ids(ids: &mut Vec<u32>, animals: &AnimalWorld) {
    ids.retain(|&id| animals.get(id).is_some());
}

// ---------------------------------------------------------------------------
// Pose-shot envs: one posed specimen for
// the screenshot arbiter harness (`tools/pose_shot.py`).
// ---------------------------------------------------------------------------

/// `CASCADE_POSE` value: the frozen pose a pose-shot
/// specimen is rendered in. Absent/garbage parses to `Idle`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PoseKind {
    Idle,
    Walk,
    Graze,
    Sit,
    Hang,
    Fly,
    Swim,
}

impl PoseKind {
    fn parse(raw: Option<&str>) -> Self {
        match raw.map(str::trim) {
            Some("walk") => Self::Walk,
            Some("graze") => Self::Graze,
            Some("sit") => Self::Sit,
            Some("hang") => Self::Hang,
            Some("fly") => Self::Fly,
            Some("swim") => Self::Swim,
            _ => Self::Idle,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Walk => "walk",
            Self::Graze => "graze",
            Self::Sit => "sit",
            Self::Hang => "hang",
            Self::Fly => "fly",
            Self::Swim => "swim",
        }
    }
}

/// One parsed `CASCADE_POSE_SHOT=<kind>:<adult|baby>` specimen
/// kind + its lowercase token, age, pose, yaw and the
/// exit budget, plus the spawned animal id and tick bookkeeping.
#[derive(Debug, Clone, Copy, PartialEq)]
struct PoseShot {
    kind: AnimalKind,
    kind_name: &'static str,
    baby: bool,
    pose: PoseKind,
    yaw_deg: f32,
    pitch_deg: f32,
    exit_ticks: u64,
    /// Forced player feet position (centre column surface; the eye
    /// sits 1.62 above it — see the forcing site in `update`).
    player_pos: [f64; 3],
    /// Specimen spawn anchor: the specimen is reset here (+ env
    /// yaw, zero velocity) after every animal tick so it stays
    /// posed in front of the forced camera for the harness shot
    /// (its scheduler still runs — goals/walk-phase/head motion
    /// during the tick are real, only the displacement is undone).
    spawn_pos: [f64; 3],
    id: u32,
    ticks: u64,
    exit_sent: bool,
}

/// The 15 lowercase pose-shot kind tokens (spawn-id
/// order of `AnimalKind::all()`, multiword kinds in snake_case —
/// the exact spelling `tools/pose_shot.py` sends).
const POSE_KIND_TOKENS: [(&str, AnimalKind); 15] = [
    ("bat", AnimalKind::Bat),
    ("pig", AnimalKind::Pig),
    ("sheep", AnimalKind::Sheep),
    ("cow", AnimalKind::Cow),
    ("chicken", AnimalKind::Chicken),
    ("squid", AnimalKind::Squid),
    ("wolf", AnimalKind::Wolf),
    ("mooshroom", AnimalKind::Mooshroom),
    ("ocelot", AnimalKind::Ocelot),
    ("horse", AnimalKind::Horse),
    ("donkey", AnimalKind::Donkey),
    ("mule", AnimalKind::Mule),
    ("skeleton_horse", AnimalKind::SkeletonHorse),
    ("zombie_horse", AnimalKind::ZombieHorse),
    ("rabbit", AnimalKind::Rabbit),
];

/// `CASCADE_POSE_SHOT=<kind>:<adult|baby>` parse:
/// exact lowercase token + age; anything else (unknown kind/age,
/// missing colon, uppercase, extras) yields `None` (pose-shot off,
/// logged by the caller).
fn parse_pose_shot_token(raw: &str) -> Option<(AnimalKind, &'static str, bool)> {
    let (kind_token, age) = raw.trim().split_once(':')?;
    let baby = match age {
        "adult" => false,
        "baby" => true,
        _ => return None,
    };
    POSE_KIND_TOKENS
        .iter()
        .find(|(name, _)| *name == kind_token)
        .map(|(name, kind)| (*kind, *name, baby))
}

/// `CASCADE_POSE_YAW_DEG=<f32>` parse: trimmed decimal;
/// absent, garbage or non-finite input yields 0.0 (facing south).
fn parse_pose_yaw_deg(raw: Option<&str>) -> f32 {
    raw.and_then(|v| v.trim().parse::<f32>().ok())
        .filter(|v| v.is_finite())
        .unwrap_or(0.0)
}

/// `CASCADE_POSE_PITCH_DEG=<f32>` parse: trimmed decimal in the
/// Minecraft pitch convention (+90 looks down, -90 looks straight
/// up); absent, garbage or non-finite input yields 0.0.
fn parse_pose_pitch_deg(raw: Option<&str>) -> f32 {
    raw.and_then(|v| v.trim().parse::<f32>().ok())
        .filter(|v| v.is_finite())
        .unwrap_or(0.0)
}

/// `CASCADE_POSE_SHOT_EXIT_TICKS=<u64>` parse: trimmed
/// decimal; absent/garbage yields the 40-tick default; 0 = never.
fn parse_pose_exit_ticks(raw: Option<&str>) -> u64 {
    raw.and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(40)
}

/// Canonical yaw token for the ready line: integral values print
/// without a decimal point (`90`, matching `pose_shot.py`'s
/// `format_yaw`), `-0` normalizes to `0`.
fn fmt_pose_yaw(yaw: f32) -> String {
    let yaw = if yaw == 0.0 { 0.0 } else { yaw };
    format!("{yaw}")
}

/// Pure render-snapshot pose override: walk ⇒
/// `walk_phase = 2.0`, graze ⇒ `head_pitch = 0.85`, sit ⇒
/// `sitting`, hang ⇒ `hanging`, fly ⇒ clears `hanging`, swim ⇒
/// `vel_y = 0.05`; idle is the identity. Applied only to the
/// pose-shot specimen's snapshot in the render loop.
fn pose_override(mut state: AnimalRenderState, pose: PoseKind) -> AnimalRenderState {
    match pose {
        PoseKind::Idle => {}
        PoseKind::Walk => state.walk_phase = 2.0,
        PoseKind::Graze => state.head_pitch = 0.85,
        PoseKind::Sit => state.sitting = true,
        PoseKind::Hang => state.hanging = true,
        PoseKind::Fly => state.hanging = false,
        PoseKind::Swim => state.vel_y = 0.05,
    }
    state
}

/// Ray vs feet-centre AABB pick over fabricated entries
/// `(id, feet_pos, width, height)` (geometry core):
/// nearest entry whose box (`pos ± width/2`, `pos.y..pos.y+height`),
/// expanded by `border` on every side (the vanilla 0.1 collision
/// border for combat picks; 0 for the RMB interact pick), the
/// unit-normalised ray from `eye` along `dir` enters within
/// `reach` blocks wins; ties keep the earlier entry. A ray
/// starting inside a box reports distance 0 for it. Non-finite or
/// zero direction, or non-positive reach, picks nothing. Returns
/// the id and the eye-to-box-entry distance (block-precedence input
/// for combat).
fn pick_animal_at_from_entries(
    entries: &[(u32, [f64; 3], f64, f64)],
    eye: [f64; 3],
    dir: [f64; 3],
    reach: f64,
    border: f64,
) -> Option<(u32, f64)> {
    if !reach.is_finite() || reach <= 0.0 {
        return None;
    }
    let border = if border.is_finite() && border > 0.0 {
        border
    } else {
        0.0
    };
    let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    if !len.is_finite() || len <= 0.0 {
        return None;
    }
    let d = [dir[0] / len, dir[1] / len, dir[2] / len];
    let mut best: Option<(u32, f64)> = None;
    for &(id, pos, width, height) in entries {
        if !(width.is_finite() && height.is_finite()) || width <= 0.0 || height <= 0.0 {
            continue;
        }
        let min = [
            pos[0] - width * 0.5 - border,
            pos[1] - border,
            pos[2] - width * 0.5 - border,
        ];
        let max = [
            pos[0] + width * 0.5 + border,
            pos[1] + height + border,
            pos[2] + width * 0.5 + border,
        ];
        // Slab test: [t_near, t_far] is the ray's overlap with the box.
        let (mut t_near, mut t_far) = (0.0_f64, f64::INFINITY);
        let mut misses = false;
        for axis in 0..3 {
            if d[axis].abs() < f64::EPSILON {
                if eye[axis] < min[axis] || eye[axis] > max[axis] {
                    misses = true;
                    break;
                }
            } else {
                let t1 = (min[axis] - eye[axis]) / d[axis];
                let t2 = (max[axis] - eye[axis]) / d[axis];
                let (lo, hi) = if t1 <= t2 { (t1, t2) } else { (t2, t1) };
                t_near = t_near.max(lo);
                t_far = t_far.min(hi);
                if t_near > t_far {
                    misses = true;
                    break;
                }
            }
        }
        if misses || t_far < 0.0 {
            continue;
        }
        let dist = if t_near > 0.0 { t_near } else { 0.0 };
        if dist > reach {
            continue;
        }
        let nearer = match best {
            None => true,
            Some((_, best_dist)) => dist < best_dist,
        };
        if nearer {
            best = Some((id, dist));
        }
    }
    best
}

/// Id-only pick (the RMB interact path; border 0, as before).
fn pick_animal_from_entries(
    entries: &[(u32, [f64; 3], f64, f64)],
    eye: [f64; 3],
    dir: [f64; 3],
    reach: f64,
) -> Option<u32> {
    pick_animal_at_from_entries(entries, eye, dir, reach, 0.0).map(|(id, _)| id)
}

/// Combat pick: like [`pick_animal`] but returns the entry distance
/// and expands boxes by `border` (vanilla 0.1). `reach` is the
/// gamemode entity reach from [`combat::entity_reach`] (3.0
/// survival, 6.0 creative), not block reach.
fn pick_animal_combat(
    animals: &AnimalWorld,
    ids: &[u32],
    eye: [f64; 3],
    dir: [f64; 3],
    reach: f64,
    border: f64,
) -> Option<(u32, f64)> {
    let entries: Vec<(u32, [f64; 3], f64, f64)> = ids
        .iter()
        .filter_map(|&id| {
            let state = animals.get(id)?;
            if state.entity.health <= 0.0 {
                return None;
            }
            Some((
                id,
                state.entity.pos,
                f64::from(state.effective_width()),
                f64::from(state.effective_height()),
            ))
        })
        .collect();
    pick_animal_at_from_entries(&entries, eye, dir, reach, border)
}

/// Vanilla mouseover precedence: the entity wins only when there is
/// no block hit, or the entity entry distance is strictly less than
/// the block hit distance.
fn combat_entity_wins(entity: Option<(u32, f64)>, block_dist: Option<f64>) -> Option<u32> {
    let (id, dist) = entity?;
    match block_dist {
        None => Some(id),
        Some(bd) => {
            if dist < bd {
                Some(id)
            } else {
                None
            }
        }
    }
}

/// Whether the block at the player's feet cell is a ladder (65) or
/// vine (106) — the 1.8.9 `isOnLadder` gate approximated at the feet
/// cell (vanilla probes the block at the entity position).
fn player_on_ladder(world: &VoxelWorld, pos: [f64; 3]) -> bool {
    let cell = BlockPos::new(
        pos[0].floor() as i32,
        pos[1].floor() as i32,
        pos[2].floor() as i32,
    );
    matches!(world.block(cell).id().get(), 65 | 106)
}

/// One-tick fall-distance update for the crit predicate: landing
/// resets to 0, falling accumulates `-vel_y` (blocks fallen this
/// tick), rising/level flight keeps the previous value.
fn fall_distance_after(prev: f32, on_ground: bool, vel_y: f64) -> f32 {
    if on_ground {
        0.0
    } else if vel_y.is_finite() && vel_y < 0.0 {
        prev + (-vel_y) as f32
    } else {
        prev
    }
}

/// Nearest animal intersected by the ray within `reach`:
/// entries are built from the tracked spawn-order `ids`
/// through [`AnimalWorld::get`], using each animal's
/// `effective_width/height` (the continuous baby scale) —
/// missing/dead ids are skipped. `ids` is maintained by the
/// showcase spawns plus `Born` appends / `Died` removals in
/// `tick_animals`, mirroring the world's spawn order.
fn pick_animal(
    animals: &AnimalWorld,
    ids: &[u32],
    eye: [f64; 3],
    dir: [f64; 3],
    reach: f64,
) -> Option<u32> {
    let entries: Vec<(u32, [f64; 3], f64, f64)> = ids
        .iter()
        .filter_map(|&id| {
            let state = animals.get(id)?;
            if state.entity.health <= 0.0 {
                return None;
            }
            Some((
                id,
                state.entity.pos,
                f64::from(state.effective_width()),
                f64::from(state.effective_height()),
            ))
        })
        .collect();
    pick_animal_from_entries(&entries, eye, dir, reach)
}

/// Per-kind count suffix for the `cascade-animals:` probe line
/// (additive): `Kind=n` for nonzero counts over the
/// tracked `ids`, in [`AnimalKind::all`] order; `none` when empty.
fn animal_kind_count_suffix(animals: &AnimalWorld, ids: &[u32]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for kind in AnimalKind::all() {
        let n = ids
            .iter()
            .filter(|&&id| animals.get(id).is_some_and(|s| s.kind() == kind))
            .count();
        if n > 0 {
            parts.push(format!("{kind:?}={n}"));
        }
    }
    if parts.is_empty() {
        "none".to_string()
    } else {
        parts.join(",")
    }
}

/// Build the single entity atlas (pitch 128 — the
/// 42-sprite allowlist needs the larger cell) from the resolved
/// prepared-assets root ([`load_atlas`] result). `None` on any
/// build error (logged once by the caller context): animals are
/// then simply not built/drawn, the world still boots.
fn load_entity_atlas(dir: &std::path::Path) -> Option<(AtlasImage, AtlasIndex)> {
    match build_entity_atlas(dir, 128) {
        Ok((mut image, mut index)) => {
            // Crit sprites ride the entity atlas (no particle atlas
            // exists here): copy CRIT/CRIT_MAGIC out of
            // `particle/particles.png` into free space before the
            // one-time upload in `PlayApp::new`.
            let injected = particles::inject_crit_sprites(dir, &mut image, &mut index);
            eprintln!(
                "cascade-combat: crit sprite injection {}",
                if injected {
                    "ok"
                } else {
                    "skipped (no particles.png or atlas space)"
                }
            );
            Some((image, index))
        }
        Err(e) => {
            eprintln!(
                "cascade play: entity atlas build from {} failed ({e})",
                dir.display()
            );
            None
        }
    }
}

/// One environment sky texture (`sun.png` / `moon_phases.png`)
/// from the resolved prepared root, tried at the standard
/// prepared-tree layouts (mirrors the steve-skin lookup). `None`
/// when absent or undecodable (logged once by this helper).
fn load_sky_texture(dir: &Path, file: &str) -> Option<AtlasImage> {
    for rel in [
        format!("assets/minecraft/textures/environment/{file}"),
        format!("minecraft/textures/environment/{file}"),
        format!("textures/environment/{file}"),
    ] {
        let path = dir.join(&rel);
        if let Ok(bytes) = std::fs::read(&path) {
            return match decode_png(&bytes) {
                Ok(png) => Some(AtlasImage {
                    width: png.width,
                    height: png.height,
                    pixels: png.pixels,
                }),
                Err(e) => {
                    eprintln!(
                        "cascade play: sky texture {} decode failed ({e})",
                        path.display()
                    );
                    None
                }
            };
        }
    }
    None
}

/// Sun + moon-phase-sheet textures from the resolved prepared
/// root. A missing texture comes back as a zero-size (invalid)
/// image, which the renderer's per-texture keep-previous rule
/// turns into "keep the procedural fallback disc".
fn load_sky_textures(dir: Option<&Path>) -> (AtlasImage, AtlasImage) {
    let empty = || AtlasImage {
        width: 0,
        height: 0,
        pixels: Vec::new(),
    };
    let Some(dir) = dir else {
        return (empty(), empty());
    };
    let sun = load_sky_texture(dir, "sun.png").unwrap_or_else(empty);
    let moon = load_sky_texture(dir, "moon_phases.png").unwrap_or_else(empty);
    (sun, moon)
}

/// Load the real block-model set from the resolved prepared
/// root (the [`load_atlas`] result), next to the atlas load in
/// `PlayApp::new`. Soft-skip exactly like the atlas/entity-atlas
/// paths: no asset tree or a failed load logs once and yields
/// `None` (placeholder block meshes, game still runs) — never
/// panics on a missing/corrupt model tree. Per-file failures
/// inside a loaded set are counted from its `errors` field.
fn load_block_models(prepared_root: Option<&Path>) -> Option<BlockModelSet> {
    let Some(root) = prepared_root else {
        eprintln!("cascade play: no asset tree for block models; using placeholder block meshes");
        return None;
    };
    match BlockModelSet::load_from_prepared(root) {
        Ok(set) => {
            eprintln!(
                "cascade play: block models from {} (blockstates={} models={} errors={})",
                root.display(),
                set.blockstate_count(),
                set.model_count(),
                set.errors.len()
            );
            Some(set)
        }
        Err(e) => {
            eprintln!(
                "cascade play: block model load from {} failed ({e}); using placeholder block meshes",
                root.display()
            );
            None
        }
    }
}

/// One animal's render mesh from its snapshot: species part table
/// (canonical model files) + pose helper (walk-phase leg swing,
/// head yaw/pitch — graze arrives folded into `head_pitch` from
/// the sim Graze goal, so `graze_pitch` arguments stay 0 and
/// cannot double-apply; chicken wing flap only while `falling`,
/// peck from the deterministic tick cycle). Baby scale is the
/// continuous [`render_scale`] (`growth_progress`), hurt red tint
/// while `hurt_ticks > 0`, entity yaw passed to the builder for
/// world rotation. Texture dims are per-kind
/// `SpeciesParams.tex_w/tex_h` (horse family 128x128, bat 64x64,
/// the rest 64x32). State arms: pig saddle
/// overlay when saddled; horse coat/markings/armor layers (saddle
/// is state-only — no saddle texture exists); wolf
/// tame/angry texture swap + collar overlay + sit pose via
/// `wolf_pose` with the snapshot's `health_frac`;
/// it was a hardcoded 1.0 before the field existed); ocelot
/// wild/tamed morph by `variant`; bat hang inversion
/// (`body_pitch = π`, from `state.hanging`) and squid tentacle
/// swing + `vel_y` tilt via their pose helpers. Mooshroom
/// arm: the cow-clone table at the mooshroom texture
/// (`model_mooshroom`, painted-only caps). Limitation:
/// The wolf `collar_color` is not tinted — `build_part_mesh`
/// has no per-part tint hook, so the collar overlay always samples
/// its texture as-is. Love hearts are particles — skipped.
fn build_animal_mesh(state: &AnimalRenderState, atlas: &AtlasImage, index: &AtlasIndex) -> Mesh {
    let scale = render_scale(state);
    // "Following" for the tail-wag helpers: a tamed, standing
    // wolf/ocelot (the FollowOwner scheduler row). Distance to the
    // owner is not on the render snapshot.
    let following = state.tamed && !state.sitting;
    let (parts, pose) = match state.kind {
        AnimalKind::Pig => {
            let mut parts = pig_model();
            if state.saddled {
                parts.extend(pig_saddle_parts());
            }
            (
                parts,
                pig_sheep_pose(
                    state.walk_phase,
                    state.head_yaw,
                    state.head_pitch,
                    0.0,
                    scale,
                ),
            )
        }
        AnimalKind::Sheep => (
            sheep_model(state.sheared),
            pig_sheep_pose(
                state.walk_phase,
                state.head_yaw,
                state.head_pitch,
                0.0,
                scale,
            ),
        ),
        AnimalKind::Cow => (
            cow_model(),
            cow_pose(state.walk_phase, state.head_yaw, state.head_pitch, scale),
        ),
        AnimalKind::Mooshroom => (
            mooshroom_model(),
            mooshroom_pose(state.walk_phase, state.head_yaw, state.head_pitch, scale),
        ),
        AnimalKind::Chicken => (
            chicken_model(),
            chicken_pose(
                state.walk_phase,
                state.head_yaw,
                state.head_pitch,
                state.falling,
                state.tick,
                scale,
            ),
        ),
        AnimalKind::Rabbit => (
            rabbit_model(state.variant),
            rabbit_pose(
                state.walk_phase,
                state.vel_y as f32,
                state.head_yaw,
                state.head_pitch,
                state.tick,
                scale,
            ),
        ),
        AnimalKind::Squid => (
            squid_model(),
            squid_pose(state.tick, state.vel_y as f32, scale),
        ),
        AnimalKind::Bat => (bat_model(), bat_pose(state.tick, state.hanging, scale)),
        AnimalKind::Horse => (
            horse_coat_model(state.variant, state.markings, state.saddled, state.armor),
            horse_pose(
                state.walk_phase,
                state.head_yaw,
                state.head_pitch,
                0.0,
                state.tick,
                scale,
            ),
        ),
        AnimalKind::Donkey => (
            donkey_model(state.markings, state.saddled, state.armor),
            horse_pose(
                state.walk_phase,
                state.head_yaw,
                state.head_pitch,
                0.0,
                state.tick,
                scale,
            ),
        ),
        AnimalKind::Mule => (
            mule_model(state.markings, state.saddled, state.armor),
            horse_pose(
                state.walk_phase,
                state.head_yaw,
                state.head_pitch,
                0.0,
                state.tick,
                scale,
            ),
        ),
        AnimalKind::SkeletonHorse => (
            skeleton_horse_model(state.markings, state.saddled, state.armor),
            horse_pose(
                state.walk_phase,
                state.head_yaw,
                state.head_pitch,
                0.0,
                state.tick,
                scale,
            ),
        ),
        AnimalKind::ZombieHorse => (
            zombie_horse_model(state.markings, state.saddled, state.armor),
            horse_pose(
                state.walk_phase,
                state.head_yaw,
                state.head_pitch,
                0.0,
                state.tick,
                scale,
            ),
        ),
        AnimalKind::Wolf => (
            wolf_model(state.tamed, state.angry, state.sitting, state.health_frac),
            wolf_pose(
                state.walk_phase,
                state.head_yaw,
                state.head_pitch,
                state.tick,
                following,
                state.sitting,
                state.health_frac,
                scale,
            ),
        ),
        AnimalKind::Ocelot => (
            ocelot_model(state.tamed, state.variant),
            ocelot_pose(
                state.walk_phase,
                state.head_yaw,
                state.head_pitch,
                state.tick,
                following,
                scale,
            ),
        ),
    };
    let params = state.kind.params();
    let (tex_w, tex_h) = (params.tex_w, params.tex_h);
    build_part_mesh(
        &parts,
        &pose,
        &|name| index.get(name),
        atlas.width,
        atlas.height,
        tex_w,
        tex_h,
        state.pos,
        state.yaw_deg,
        state.hurt_ticks > 0,
    )
}

fn block_intersects_player(player: &PlayerBody, pos: BlockPos) -> bool {
    let (min, max) = player.bounding_box();
    let bmin = [pos.x as f64, pos.y as f64, pos.z as f64];
    (0..3).all(|i| bmin[i] < max[i] && min[i] < bmin[i] + 1.0)
}

/// Placement target predicate (KD#33): air or any fluid cell (water
/// 8/9, lava 10/11) is replaceable, so placing against a fluid cell
/// replaces it (vanilla replaceable behaviour for the raycast that
/// passes through fluids).
fn placement_cell_ok(state: BlockState) -> bool {
    state.is_air() || (8..=11).contains(&state.id().get())
}

// ---------------------------------------------------------------------------
// Atlas loading (real assets, with procedural fallback)
// ---------------------------------------------------------------------------

/// Solid-colour 16x16 tiles on a 256x256 canvas, named to match
/// `mc189_render::mesher::texture_name_for`. A few tiles get cheap
/// patterns (grass side band, log/plank striping, glass border,
/// leaf holes, missingno checker).
fn procedural_atlas() -> (AtlasImage, AtlasIndex) {
    const TILES: &[(&str, [u8; 4])] = &[
        ("blocks/stone", [125, 125, 125, 255]),
        ("blocks/dirt", [134, 96, 67, 255]),
        ("blocks/grass_top", [140, 190, 110, 255]),
        ("blocks/grass_side", [134, 96, 67, 255]),
        ("blocks/grass_side_overlay", [190, 230, 170, 255]),
        ("blocks/cobblestone", [120, 120, 120, 255]),
        ("blocks/planks_oak", [168, 136, 82, 255]),
        ("blocks/planks_spruce", [110, 88, 55, 255]),
        ("blocks/planks_birch", [200, 180, 130, 255]),
        ("blocks/planks_jungle", [155, 110, 70, 255]),
        ("blocks/sand", [219, 207, 163, 255]),
        ("blocks/gravel", [130, 126, 124, 255]),
        ("blocks/bedrock", [85, 85, 85, 255]),
        ("blocks/log_oak", [104, 82, 50, 255]),
        ("blocks/log_oak_top", [177, 144, 90, 255]),
        ("blocks/log_spruce", [85, 66, 42, 255]),
        ("blocks/log_spruce_top", [110, 88, 55, 255]),
        ("blocks/log_birch", [210, 200, 180, 255]),
        ("blocks/log_birch_top", [177, 160, 120, 255]),
        ("blocks/log_jungle", [110, 85, 45, 255]),
        ("blocks/log_jungle_top", [155, 120, 70, 255]),
        ("blocks/leaves_oak", [60, 140, 40, 255]),
        ("blocks/leaves_spruce", [45, 110, 50, 255]),
        ("blocks/leaves_birch", [80, 150, 70, 255]),
        ("blocks/leaves_jungle", [70, 140, 55, 255]),
        ("blocks/glass", [200, 230, 255, 255]),
        ("blocks/stonebrick", [110, 110, 110, 255]),
        ("blocks/brick", [150, 80, 70, 255]),
        ("blocks/water_still", [52, 95, 220, 190]),
        ("blocks/water_flow", [60, 105, 225, 190]),
        ("blocks/lava_still", [230, 110, 30, 255]),
        ("blocks/lava_flow", [235, 120, 35, 255]),
        ("blocks/sandstone", [220, 208, 165, 255]),
        ("blocks/mossy_cobblestone", [100, 115, 95, 255]),
        ("blocks/netherrack", [110, 65, 60, 255]),
        ("blocks/end_stone", [220, 230, 180, 255]),
        ("blocks/hardened_clay", [160, 120, 95, 255]),
        ("blocks/mycelium_side", [120, 95, 120, 255]),
        ("missingno", [255, 0, 255, 255]),
    ];
    let mut pixels = vec![0u8; 256 * 256 * 4];
    let mut rects: BTreeMap<String, [u16; 4]> = BTreeMap::new();
    for (i, (name, base)) in TILES.iter().enumerate() {
        let ox = ((i % 16) * 16) as u32;
        let oy = ((i / 16) * 16) as u32;
        rects.insert(name.to_string(), [ox as u16, oy as u16, 16, 16]);
        for ty in 0..16u32 {
            for tx in 0..16u32 {
                let border = tx == 0 || ty == 0 || tx == 15 || ty == 15;
                let mut px = *base;
                if *name == "blocks/grass_side" && ty < 4 {
                    px = [95, 159, 53, 255];
                } else if *name == "blocks/grass_side_overlay" {
                    px = if ty < 4 {
                        [190, 230, 170, 255]
                    } else {
                        [0, 0, 0, 0]
                    };
                } else if *name == "blocks/glass" && !border {
                    px = [190, 220, 245, 16]; // cutout-discarded interior
                } else if name.starts_with("blocks/leaves_") && (tx * 7 + ty * 13) % 7 < 2 {
                    px = [0, 0, 0, 0];
                } else if (name.starts_with("blocks/log_")
                    && !name.ends_with("_top")
                    && tx % 4 == 0)
                    || (name.starts_with("blocks/planks_") && ty % 4 == 0)
                {
                    for channel in px.iter_mut().take(3) {
                        *channel /= 2;
                    }
                } else if *name == "missingno" {
                    px = if ((tx / 8) + (ty / 8)) % 2 == 0 {
                        [255, 0, 255, 255]
                    } else {
                        [0, 0, 0, 255]
                    };
                }
                if px[3] > 0 && *name != "missingno" {
                    let v = ((tx * 31 + ty * 17 + i as u32 * 13) % 17) as i32 - 8;
                    for channel in px.iter_mut().take(3) {
                        *channel = (*channel as i32 + v).clamp(0, 255) as u8;
                    }
                }
                let at = (((oy + ty) * 256 + (ox + tx)) * 4) as usize;
                pixels[at..at + 4].copy_from_slice(&px);
            }
        }
    }
    // Alias matching the intuitive name; mesher uses "blocks/stonebrick".
    if let Some(r) = rects.get("blocks/stonebrick").copied() {
        rects.insert("blocks/stone_brick".to_string(), r);
    }
    (
        AtlasImage {
            width: 256,
            height: 256,
            pixels,
        },
        AtlasIndex {
            rects,
            width: 256,
            height: 256,
            skipped: Vec::new(),
        },
    )
}

/// Append the Steve right-arm faces to a freshly built atlas
/// (hand module), before the `set_atlas` upload in `PlayApp::new`.
/// `dir` is the resolved assets root from the candidate loop in
/// [`load_atlas`]; the skin is tried at the standard prepared-tree
/// layouts, then synthetic arm texels (`hand` fallback) when absent.
fn extend_atlas_with_steve(
    pair: (AtlasImage, AtlasIndex),
    dir: Option<&std::path::Path>,
) -> (AtlasImage, AtlasIndex) {
    let (image, index) = &pair;
    if let Some(dir) = dir {
        for rel in [
            "assets/minecraft/textures/entity/steve.png",
            "minecraft/textures/entity/steve.png",
            "textures/entity/steve.png",
        ] {
            if let Ok(bytes) = std::fs::read(dir.join(rel)) {
                eprintln!(
                    "cascade play: first-person arm from {}",
                    dir.join(rel).display()
                );
                return crate::hand::extend_atlas_with_arm(image, index, &bytes);
            }
        }
    }
    crate::hand::extend_atlas_with_arm(image, index, &[])
}

fn load_atlas() -> (AtlasImage, AtlasIndex, Option<PathBuf>) {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(dir) = std::env::var("CASCADE_ASSETS") {
        if !dir.is_empty() {
            candidates.push(PathBuf::from(dir));
        }
    }
    candidates.extend(
        [
            "local-assets/vanilla-1.8.9",
            "../local-assets/vanilla-1.8.9",
            "crates/../local-assets/vanilla-1.8.9",
        ]
        .into_iter()
        .map(PathBuf::from),
    );
    for dir in candidates.iter().filter(|p| p.exists()) {
        // FirstFrame (not Skip): vanilla animated strips (water_still
        // 16x512, water_flow 32x1024, lava, sea lantern, ...) exceed the
        // 16px tile, and Skip omitted them entirely, so every fluid
        // meshed to the missingno checkerboard. FirstFrame keeps the
        // top-left 16x16 = first animation frame as a usable still.
        // 4px edge-extruded gutter per tile (
        // block atlas gutter 4 + mipped always; the procedural
        // fallback below stays gutterless — residual). Rect
        // semantics are unchanged (native dims; positions shift).
        let builder = AtlasBuilder::new(16, 4)
            .with_too_large_policy(TooLargePolicy::FirstFrame)
            .with_gutter(BLOCK_GUTTER);
        match builder.build(dir) {
            Ok(pair) => {
                eprintln!("cascade play: atlas built from {}", dir.display());
                let (image, index) = extend_atlas_with_steve(pair, Some(dir));
                // The resolved prepared root (first candidate that
                // built) — the HUD sheet loader resolves under it.
                return (image, index, Some(dir.clone()));
            }
            Err(e) => eprintln!(
                "cascade play: atlas build from {} failed ({e}); trying next",
                dir.display()
            ),
        }
    }
    eprintln!("cascade play: no usable asset tree; using procedural tiles");
    let (image, index) = extend_atlas_with_steve(procedural_atlas(), None);
    (image, index, None)
}

// ---------------------------------------------------------------------------
// Chunk streaming: generate + prepare (sky-light fill lives in
// `VoxelWorld::load_chunk`, voxel module — dedupe)
// ---------------------------------------------------------------------------

/// The `(2*radius+1)^2` square of chunk positions around `center`
/// (live radius from [`effective_stream_radius`]).
fn desired_chunks(center: ChunkPos, radius: i32) -> Vec<ChunkPos> {
    let mut desired = Vec::new();
    for dz in -radius..=radius {
        for dx in -radius..=radius {
            desired.push(ChunkPos::new(center.x + dx, center.z + dz));
        }
    }
    desired
}

/// The 8 neighbouring chunk positions around `pos` (no self), in
/// dz/dx scan order.
fn neighbours8(pos: ChunkPos) -> [ChunkPos; 8] {
    let mut neighbours = [ChunkPos::new(0, 0); 8];
    let mut i = 0;
    for dz in -1..=1 {
        for dx in -1..=1 {
            if dx == 0 && dz == 0 {
                continue;
            }
            neighbours[i] = ChunkPos::new(pos.x + dx, pos.z + dz);
            i += 1;
        }
    }
    neighbours
}

/// Nearest-first sort key: squared distance to `center` (widened to
/// i64 so teleport-scale deltas cannot overflow i32), ties by (dz, dx).
fn nearest_key(pos: ChunkPos, center: ChunkPos) -> (i64, i64, i64) {
    let dx = i64::from(pos.x) - i64::from(center.x);
    let dz = i64::from(pos.z) - i64::from(center.z);
    (dx * dx + dz * dz, dz, dx)
}

fn sort_nearest(queue: &mut [ChunkPos], center: ChunkPos) {
    queue.sort_by_key(|p| nearest_key(*p, center));
}

/// Push `pos` unless already present. Returns whether it was added.
fn push_unique(queue: &mut Vec<ChunkPos>, pos: ChunkPos) -> bool {
    if queue.contains(&pos) {
        return false;
    }
    queue.push(pos);
    true
}

/// Push `pos` unless already present, inserting at the position that
/// keeps `queue` nearest-first around `center`.
fn push_unique_sorted(queue: &mut Vec<ChunkPos>, pos: ChunkPos, center: ChunkPos) -> bool {
    if queue.contains(&pos) {
        return false;
    }
    let key = nearest_key(pos, center);
    let idx = queue
        .iter()
        .position(|p| nearest_key(*p, center) > key)
        .unwrap_or(queue.len());
    queue.insert(idx, pos);
    true
}

/// True when any streaming queue holds work.
fn queues_pending(gen: &[ChunkPos], prep: &[ChunkPos], reprep: &[ChunkPos]) -> bool {
    !gen.is_empty() || !prep.is_empty() || !reprep.is_empty()
}

/// Stream-eviction hysteresis margin (chunks,
/// frozen decision): a loaded chunk is evicted only when its
/// Chebyshev distance from the stream centre exceeds
/// `radius + EVICT_MARGIN`, so small oscillations across the
/// desired-square border do not thrash generate/evict cycles.
const EVICT_MARGIN: i32 = 2;

/// Loaded chunks to evict for `centre` at stream `radius`:
/// every loaded chunk whose Chebyshev distance from
/// `centre` is `> radius + EVICT_MARGIN`, sorted `(x, z)` ascending
/// and deduped. Pure (i64-widened comparisons; input order does not
/// matter).
///
/// EDIT LOSS: eviction drops the chunk from the store
/// entirely — block edits, fluid writes and light repairs inside
/// evicted chunks are discarded, and a later revisit regenerates
/// pristine terrain (edit persistence is future work). The margin
/// above mitigates thrash but cannot prevent loss on a genuine
/// departure; this is the documented trade.
fn eviction_candidates(loaded: &[ChunkPos], centre: ChunkPos, radius: i32) -> Vec<ChunkPos> {
    let limit = i64::from(radius) + i64::from(EVICT_MARGIN);
    let mut candidates: Vec<ChunkPos> = loaded
        .iter()
        .copied()
        .filter(|p| {
            let dx = (i64::from(p.x) - i64::from(centre.x)).abs();
            let dz = (i64::from(p.z) - i64::from(centre.z)).abs();
            dx.max(dz) > limit
        })
        .collect();
    candidates.sort_unstable();
    candidates.dedup();
    candidates
}

/// Water translucent draw order: `prepared`
/// sorted back-to-front by XZ distance² from `camera` to each
/// chunk centre (`cx*16+8`, `cz*16+8`), descending; ties broken by
/// `(x, z)` ascending. Pure; allows f64 dist² comparisons only
/// for ordering (no state is derived from them). An empty input
/// yields an empty order; a camera inside a chunk's centre puts
/// that chunk last (distance 0).
fn translucent_order(prepared: &[ChunkPos], camera: [f64; 3]) -> Vec<ChunkPos> {
    let centre_dist2 = |p: ChunkPos| -> f64 {
        let cx = f64::from(p.x) * 16.0 + 8.0;
        let cz = f64::from(p.z) * 16.0 + 8.0;
        let dx = cx - camera[0];
        let dz = cz - camera[2];
        dx * dx + dz * dz
    };
    let mut ordered: Vec<ChunkPos> = prepared.to_vec();
    ordered.sort_by(|a, b| {
        centre_dist2(*b)
            .partial_cmp(&centre_dist2(*a))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.x.cmp(&b.x))
            .then_with(|| a.z.cmp(&b.z))
    });
    ordered
}

/// One fluid-hook step over `world` (factored
/// out of `PlayApp::step_fluids` so the adapter read/write path is
/// unit-testable without a GL context): snapshot `fluid_cells()`,
/// run [`mc189_sim::fluids::tick_fluids`] with the store-block
/// closure as access (unloaded neighbours read air through the
/// store, per the sim's caller contract), then apply the writes
/// grouped by chunk via `VoxelWorld::set_block`. Writes targeting
/// unloaded chunks are dropped. Returns `(applied_writes,
/// first_pos_per_affected_chunk)` in chunk-sorted order; the
/// caller runs one `reprepare_block` per returned position.
fn fluid_step(world: &mut VoxelWorld, tick: u64) -> (usize, Vec<BlockPos>) {
    // Period gate before touching the cache: on off-period ticks the
    // sim would return no writes anyway, so skip the cell copy (and
    // any dirty rebuild) entirely. Water acts every 5 ticks, lava
    // every 30 (a multiple of 5), matching the sim's own fast exit.
    if tick % mc189_sim::fluids::WATER_TICK_PERIOD != 0 {
        return (0, Vec::new());
    }
    let cells = world.fluid_cells().to_vec();
    if cells.is_empty() {
        return (0, Vec::new());
    }
    let writes = mc189_sim::fluids::tick_fluids(
        &|x, y, z| world.block(BlockPos::new(x, y, z)),
        &cells,
        tick,
    );
    let mut by_chunk: BTreeMap<ChunkPos, Vec<(BlockPos, BlockState)>> = BTreeMap::new();
    for write in writes {
        let pos = BlockPos::new(write.pos.0, write.pos.1, write.pos.2);
        let cp = pos.chunk_pos();
        if world.is_loaded(cp) {
            by_chunk.entry(cp).or_default().push((pos, write.state));
        }
    }
    let mut applied = 0usize;
    let mut affected: Vec<BlockPos> = Vec::new();
    for (_cp, chunk_writes) in by_chunk {
        let mut first: Option<BlockPos> = None;
        for (pos, state) in chunk_writes {
            if world.set_block(pos, state).is_ok() {
                applied += 1;
                if first.is_none() {
                    first = Some(pos);
                }
            }
        }
        if let Some(pos) = first {
            affected.push(pos);
        }
    }
    (applied, affected)
}

/// Place the fluid-demo basin (`CASCADE_FLOW_DEMO=1`;
/// chunk (0,0) only): stone floor at `y = gy-1` over x 11..=14,
/// z 6..=10; stone pillar at (14, gy..=gy+2, 8); still-water source
/// (9,0) on the pillar top at (14, gy+3, 8). `gy` is
/// `surface_y(world, 12.5, 8.5)` truncated to a block row. Returns a
/// floor position for the caller's single `reprepare_block`.
fn place_flow_demo(world: &mut VoxelWorld, gy: i32) -> BlockPos {
    const STONE: BlockState = BlockState::new(BlockId(1), 0);
    const WATER_SOURCE: BlockState = BlockState::new(BlockId(9), 0);
    for x in 11..=14 {
        for z in 6..=10 {
            let _ = world.set_block(BlockPos::new(x, gy - 1, z), STONE);
        }
    }
    for y in gy..=gy + 2 {
        let _ = world.set_block(BlockPos::new(14, y, 8), STONE);
    }
    let _ = world.set_block(BlockPos::new(14, gy + 3, 8), WATER_SOURCE);
    BlockPos::new(14, gy - 1, 8)
}

/// Player fell below the world (void guard):
/// `y < VOID_FALL_Y` respawns; `-32 <= y < 0` takes 4 HP of absolute
/// void damage per tick (immune modes skip the damage but never
/// the respawn); `y >= 0` is normal play.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VoidAction {
    None,
    Damage,
    Respawn,
}

/// Respawn threshold (blocks): below this feet-Y the void guard
/// respawns instead of damaging (`VOID_FALL_Y`).
const VOID_FALL_Y: f64 = -32.0;

/// Pure void-guard decision (`voidfall_action(f64, bool)`;
/// the bool is `GameMode::damage_immune` — Creative/Spectator):
/// `y < -32` ⇒ Respawn (always, immune or not); `-32 <= y < 0` ⇒
/// Damage unless immune; otherwise None. NaN `y` ⇒ None (both
/// comparisons false). The boundary is strict: `y == -32` still
/// damages, matching the animal sweep's `y < -32` kill line.
fn voidfall_action(y: f64, damage_immune: bool) -> VoidAction {
    if y < VOID_FALL_Y {
        VoidAction::Respawn
    } else if y < 0.0 && !damage_immune {
        VoidAction::Damage
    } else {
        VoidAction::None
    }
}

/// Retain pending reprepares across a streaming-centre change,
/// re-sorted nearest-first around the new centre (fix,
/// superseding the earlier approach; adds the `is_loaded` prune).
///
/// The previous approach cleared this queue when
/// Chebyshev(old, new) > 1 on the
/// theory that a later generation scan would re-enqueue anything
/// that matters. That scan only queues *unmeshed* chunks
/// (`pending_prepare`), so a cleared entry for an already-meshed
/// chunk whose border changed (a neighbour was generated after it
/// was meshed) was lost permanently: on revisit the chunk still
/// has a mesh, so nothing re-enqueues it, and it stays
/// stale-meshed forever while `vertices_desired` can still look
/// settled.
///
/// Retaining is bounded, not a leak: entries are added only by
/// the generate path for loaded, already-meshed neighbours, via
/// `push_unique_sorted` (deduped), and removed when pumped (or by
/// `prepare_chunk_now` on an edit/prepare of the same chunk). So
/// `pending_reprepare` is always a subset of the loaded-meshed
/// set — far-off entries merely sit past nearer work (re-sorted
/// here) until the priority pump reaches them. It bounds
/// the loaded set itself: [`eviction_candidates`] evicts chunks
/// beyond `radius + EVICT_MARGIN` on every centre/radius rebuild,
/// and the `is_loaded` prune here drops any entry whose chunk was
/// evicted (or otherwise unloaded) since it was queued, keeping
/// the invariant `pending_reprepare ⊆ loaded` after every prune.
/// Settle detection is unaffected in kind: retained entries keep
/// `queues_pending` true until they drain, and the pump drains
/// reprepares whenever prepare/generate are empty, so the
/// settled line still emits exactly when all queues empty —
/// just later, with the formerly-dropped reprepares now actually
/// executed (hence a higher `jobs_total`).
fn retain_pending_reprepare(
    pending_reprepare: &mut Vec<ChunkPos>,
    pc: ChunkPos,
    is_loaded: &dyn Fn(ChunkPos) -> bool,
) {
    pending_reprepare.retain(|p| is_loaded(*p));
    sort_nearest(pending_reprepare, pc);
}

/// Parse `CASCADE_STREAM_JOBS`: None / empty /
/// non-numeric -> 1 (default budgeted mode), `"0"` -> 0 (legacy
/// unlimited synchronous drain), `1..=8` as-is, larger -> 8.
/// Non-zero values now select the time-budgeted pump
/// ([`STREAM_PUMP_BUDGET`]); only the `0` sentinel changes
/// behaviour (unlimited synchronous drain).
fn parse_stream_jobs(value: Option<String>) -> usize {
    match value {
        None => 1,
        Some(v) => match v.parse::<usize>() {
            Ok(0) => 0,
            Ok(n) => n.min(8),
            Err(_) => 1,
        },
    }
}

/// Per-frame streaming pump time budget (non-legacy mode): the
/// pump always runs at least one queued job, then stops once this
/// much of the frame has been spent streaming.
const STREAM_PUMP_BUDGET: Duration = Duration::from_millis(8);

/// Whether the pump must stop before starting another job:
/// never in legacy-unlimited mode, never before the first job
/// (so a single expensive generation still progresses), and once
/// at least one job has run and the time budget is spent.
fn stream_pump_should_stop(
    unlimited: bool,
    jobs_done: u64,
    elapsed: Duration,
    budget: Duration,
) -> bool {
    !unlimited && jobs_done > 0 && elapsed >= budget
}

/// `CASCADE_ASYNC_MESH` gate: exact `"0"` (trimmed) disables the
/// worker pool (synchronous meshing on the caller thread);
/// anything else, including unset, enables it.
fn parse_async_mesh_env(raw: Option<&str>) -> bool {
    raw.map(str::trim) != Some("0")
}

/// `CASCADE_MESH_WORKERS` parse: a positive integer clamped to
/// the pool cap of 4; absent / non-numeric / zero -> 0 (the pool
/// picks its default count).
fn parse_mesh_workers_env(raw: Option<&str>) -> usize {
    match raw.and_then(|v| v.trim().parse::<usize>().ok()) {
        Some(n) if n > 0 => n.min(4),
        _ => 0,
    }
}

/// Take the in-flight entry for `pos` iff it still carries
/// `token`: a result whose generation was superseded by an edit
/// (resubmit bumps the stored token) or dropped by an eviction
/// (entry removed) is rejected and the newer entry, if any, is
/// left untouched.
fn take_async_mesh_result(
    in_flight: &mut BTreeMap<MeshJobKey, GenerationToken>,
    token: GenerationToken,
) -> bool {
    match in_flight.get(&token.key) {
        Some(current) if *current == token => {
            in_flight.remove(&token.key);
            true
        }
        _ => false,
    }
}

/// Which mesh queue a chunk whose async result can never land
/// (pool generation moved on, or its job was lost inside the pool)
/// must be requeued on: a loaded chunk with a drawable mesh needs a
/// reprepare (the old mesh stays up meanwhile), a loaded unmeshed
/// chunk needs a first prepare, and an unloaded chunk needs
/// nothing (it re-queues when regenerated).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MeshRequeue {
    Prepare,
    Reprepare,
}

fn mesh_requeue_target(loaded: bool, has_mesh: bool) -> Option<MeshRequeue> {
    if !loaded {
        None
    } else if has_mesh {
        Some(MeshRequeue::Reprepare)
    } else {
        Some(MeshRequeue::Prepare)
    }
}

/// `CASCADE_VSYNC` env override parse: `"0"` -> `Some(false)`,
/// `"1"` -> `Some(true)`, anything else/absent -> `None` (the
/// persisted setting decides; see [`native_vsync_enabled`]).
fn parse_vsync_env(raw: Option<&str>) -> Option<bool> {
    match raw.map(str::trim) {
        Some("0") => Some(false),
        Some("1") => Some(true),
        _ => None,
    }
}

/// Map the persisted `use_vsync` setting + env override to the
/// eframe 0.29 `NativeOptions::vsync` bool (the only swap control
/// that API exposes: `true` -> glutin `SwapInterval::Wait(1)`,
/// `false` -> `DontWait`; there is no finer interval). Precedence:
/// env override wins; otherwise the persisted setting decides
/// exactly (on -> wait for refresh, off -> never wait). Window
/// options are fixed at creation, so toggling the setting in-game
/// takes effect at the next launch.
///
/// `max_framerate` plays no part in the swap decision: with vsync
/// on, the swap waits for refresh whatever the cap (a finite cap
/// below refresh cannot be expressed as a swap interval), and with
/// vsync off a finite cap is enforced by the software pacer
/// ([`software_frame_interval`]) in the play loop instead.
fn native_vsync_enabled(use_vsync_setting: bool, env_override: Option<bool>) -> bool {
    env_override.unwrap_or(use_vsync_setting)
}

/// GPU handle for the single-window root app: whichever integration
/// eframe created the window with.
#[derive(Clone)]
pub(crate) enum RootGraphics {
    /// OpenGL via glow (`eframe::Renderer::Glow`).
    Glow(Arc<eframe::glow::Context>),
    /// wgpu/Vulkan via egui-wgpu (`eframe::Renderer::Wgpu`); the render
    /// state carries the shared device/queue/target format.
    Wgpu(eframe::egui_wgpu::RenderState),
}

impl RootGraphics {
    /// Build this frame's backend renderer from the root window's GPU
    /// handle (glow context or shared wgpu render state).
    pub(crate) fn create_renderer(&self) -> Result<BackendRenderer, mc189_render::RenderError> {
        match self {
            RootGraphics::Glow(gl) => mc189_render::backend::create_glow_backend(Some(gl.clone())),
            RootGraphics::Wgpu(state) => {
                mc189_render::backend::create_shared_backend(Some(state), None)
            }
        }
    }
}

/// Which eframe renderer backs the root window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RootRenderer {
    Glow,
    Wgpu,
}

/// Choose the root window's eframe renderer. Vulkan runs on eframe's
/// wgpu integration; OpenGL - and Vulkan when no usable adapter was
/// found before the window exists - runs on glow. Pure so the
/// fallback is testable without a display.
pub(crate) fn root_renderer_choice(
    kind: mc189_render::RendererKind,
    vulkan_adapter_available: bool,
) -> RootRenderer {
    if kind == mc189_render::RendererKind::Vulkan && vulkan_adapter_available {
        RootRenderer::Wgpu
    } else {
        RootRenderer::Glow
    }
}

/// Software frame interval for the play loop, when pacing applies:
/// the swap does not wait (vsync effectively off for this window)
/// and the requested cap is finite and positive. Returns `None`
/// (no pacing) when vsync waits — refresh is then the cap — or when
/// the cap is unlimited (`>= MAX_FRAMERATE`, the settings sentinel
/// for "Unlimited") or non-positive. Pace by sleeping until the
/// interval deadline (see [`frame_pacing_sleep`]), never by
/// busy-spinning. `launch_vsync` is the effective swap mode fixed
/// at window creation; the cap itself is read live from settings
/// each frame, so slider changes apply immediately.
fn software_frame_interval(launch_vsync: bool, max_framerate: i32) -> Option<Duration> {
    if launch_vsync {
        return None;
    }
    if max_framerate <= 0 || max_framerate >= crate::screens_ui::MAX_FRAMERATE {
        return None;
    }
    Some(Duration::from_secs(1) / max_framerate as u32)
}

/// Remaining sleep before the next frame deadline: the interval
/// minus time already spent in this frame, or zero when no pacing
/// applies or the deadline has already passed (an over-budget
/// frame never sleeps and never tries to catch up).
fn frame_pacing_sleep(elapsed: Duration, interval: Option<Duration>) -> Duration {
    match interval {
        Some(interval) if elapsed < interval => interval - elapsed,
        _ => Duration::ZERO,
    }
}

/// Scripted-walk teleport height: target chunk's
/// `height_at`; >0 -> h+2.0, ==0 (ungenerated) -> 74.0 (the spawn
/// fallback height plus the same +2.0).
fn walk_target_y(height: u16) -> f64 {
    if height == 0 {
        74.0
    } else {
        f64::from(height) + 2.0
    }
}

fn walk_teleport_pos(target: ChunkPos, height: u16) -> [f64; 3] {
    [
        f64::from(target.x) * 16.0 + 8.5,
        walk_target_y(height),
        f64::from(target.z) * 16.0 + 8.5,
    ]
}

/// Walk-script target for a monotonic frame number (frames
/// 180/420/660/900 -> (1,0)/(2,0)/(3,3)/(6,3)).
fn walk_target_for_frame(frame_count: u64) -> Option<ChunkPos> {
    match frame_count {
        180 => Some(STREAM_WALK_TARGETS[0]),
        420 => Some(STREAM_WALK_TARGETS[1]),
        660 => Some(STREAM_WALK_TARGETS[2]),
        900 => Some(STREAM_WALK_TARGETS[3]),
        _ => None,
    }
}

/// One dark-backed HUD text box at an anchored position, drawn
/// with the vanilla bitmap font (`bitmap`, the HUD icons cache's
/// font, so debug/status lines use the same glyphs as every other
/// surface). `size` is the wanted glyph height in points; the
/// bitmap unit is `size / 8` points per GUI pixel. Multi-line text
/// (`\n`) stacks at the vanilla 10 GUI px line pitch. The
/// `monospace` flag is retained for call-site compatibility and
/// has no effect: the bitmap font is proportional.
#[allow(clippy::too_many_arguments)]
fn hud_box(
    ctx: &Context,
    bitmap: &mut BitmapText,
    id: &str,
    anchor: Align2,
    offset: Vec2,
    text: &str,
    size: f32,
    alpha: u8,
    margin: f32,
    monospace: bool,
) {
    let _ = monospace;
    let unit = (size / 8.0).max(0.01);
    let lines: Vec<&str> = text.split('\n').collect();
    let text_w = lines
        .iter()
        .map(|line| bitmap.width(line) * unit)
        .fold(0.0f32, f32::max);
    let text_h = lines.len() as f32 * 10.0 * unit;
    Area::new(Id::new(id))
        .anchor(anchor, offset)
        .interactable(false)
        .order(Order::Foreground)
        .show(ctx, |ui| {
            Frame::none()
                .fill(Color32::from_black_alpha(alpha))
                .inner_margin(Margin::same(margin))
                .show(ui, |ui| {
                    let (_id, rect) = ui.allocate_space(vec2(text_w, text_h));
                    let painter = ui.painter();
                    for (i, line) in lines.iter().enumerate() {
                        bitmap.draw_left_top(
                            ctx,
                            painter,
                            rect.min.x,
                            rect.min.y + i as f32 * 10.0 * unit,
                            unit,
                            line,
                            (255, 255, 255),
                            true,
                        );
                    }
                });
        });
}

// ---------------------------------------------------------------------------
// Cursor capture
// ---------------------------------------------------------------------------

/// True when winit will use its Wayland backend (non-empty
/// `WAYLAND_DISPLAY` or `WAYLAND_SOCKET` set - either env var makes
/// winit 0.30 pick Wayland, see its linux backend selection). On native
/// X11 winit's `CursorGrabMode::Locked` is unimplemented and always
/// errors `NotSupported`; there is no true relative-motion lock, so
/// capture falls back to `Confined` plus per-frame recentring to the
/// window centre.
fn wayland_backend() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
        || std::env::var_os("WAYLAND_SOCKET").is_some_and(|v| !v.is_empty())
}

/// Assert mouse capture with viewport commands. Neither grab mode hides
/// the cursor (winit: "hide it by yourself"), so also send
/// `CursorVisible(false)`; the per-frame hide that actually sticks is
/// `ctx.set_cursor_icon(CursorIcon::None)` at the end of `update` (see
/// there). Grab commands are only sent on capture/focus-regain, not per
/// frame: a repeated X11 `Locked` would just error-log every frame.
fn grab_cursor(ctx: &Context) {
    ctx.send_viewport_cmd(ViewportCommand::CursorGrab(CursorGrab::Locked));
    if !wayland_backend() {
        // X11 fallback: `Locked` above is a no-op there (`NotSupported`,
        // only `log::warn`ed by egui-winit); `Confined` does an
        // XGrabPointer confined to this window, so the pointer cannot
        // escape to other windows while captured.
        ctx.send_viewport_cmd(ViewportCommand::CursorGrab(CursorGrab::Confined));
    }
    ctx.send_viewport_cmd(ViewportCommand::CursorVisible(false));
}

/// Pointer motion (egui `pointer.motion()`, in raw device counts) to
/// yaw/pitch radians. Vanilla 1.8.9 `Entity.setAngles` adds
/// `angle * 0.15D` degrees per scaled raw count, i.e. a base of
/// 0.15° = 0.0026179939 rad per raw count on both backends. On X11,
/// winit selects `XI_RawMotion` on the root window for
/// `ALL_MASTER_DEVICES`, and this host's X server delivers
/// the slave-device RawMotion copy AND its master-device copy (same
/// raw valuators, same timestamp) to that selection, so egui sums each
/// physical motion twice: measured delivered motion was exactly
/// 2.000x the sent counts for both XTest-injected and evdev (uinput)
/// relative moves, warp on or off (raw-motion logs summarised
/// in the report). Halve on X11 so one raw count
/// turns 0.0026179939 rad net. Wayland has no such pair: unchanged.
fn look_delta(motion_x: f32, motion_y: f32, wayland: bool) -> (f32, f32) {
    const RAD_PER_RAW_COUNT_AT_DEFAULT_SENSITIVITY: f32 = 0.002_617_993_9;
    let scale = if wayland {
        RAD_PER_RAW_COUNT_AT_DEFAULT_SENSITIVITY
    } else {
        RAD_PER_RAW_COUNT_AT_DEFAULT_SENSITIVITY * 0.5
    };
    (motion_x * scale, motion_y * scale)
}

// ---------------------------------------------------------------------------
// App
// ---------------------------------------------------------------------------

struct PlayApp {
    /// Async meshing pool (`None` = synchronous caller-thread
    /// meshing). Declared first so it drops (joining its workers)
    /// before the renderer it never touches directly.
    mesh_pool: Option<MeshWorkerPool>,
    renderer: BackendRenderer,
    /// Voxel world / chunk-store owner (sibling `voxel` module).
    /// Store-level API needed by the mesher/probe paths is reached
    /// via `.store` (`&world.store`); gameplay routes via
    /// `VoxelWorld` (`load_chunk`/`is_loaded`/`block`/`set_block`).
    world: VoxelWorld,
    prepared: Vec<ChunkPos>,
    /// Budgeted streaming queues, all nearest-first
    /// around `stream_center` and deduped via `contains`: chunks
    /// desired but not yet generated / generated but not yet meshed /
    /// meshed neighbours whose border changed (lowest priority).
    pending_gen: Vec<ChunkPos>,
    pending_prepare: Vec<ChunkPos>,
    pending_reprepare: Vec<ChunkPos>,
    stream_center: ChunkPos,
    /// Effective streaming radius last rebuilt for (chunks, from
    /// settings render distance via [`effective_stream_radius`]).
    /// A radius change rebuilds the queues like a centre change.
    stream_radius: i32,
    /// Per-update streaming job budget (`CASCADE_STREAM_JOBS`);
    /// 0 = legacy unlimited drain in a single update. Non-zero
    /// selects the time-budgeted pump ([`STREAM_PUMP_BUDGET`]).
    stream_jobs: usize,
    /// Worker count requested for the mesh pool (0 = pool default;
    /// `CASCADE_MESH_WORKERS`), reused when the pool is recreated
    /// on a render-opts change.
    mesh_workers: usize,
    /// Submitted mesh jobs not yet applied, by chunk position: the
    /// acceptance check for a result is exact token equality
    /// against this map (see [`take_async_mesh_result`]).
    mesh_in_flight: BTreeMap<MeshJobKey, GenerationToken>,
    /// `CASCADE_STREAM_BUDGET=1` probe enable.
    stream_log: bool,
    /// `CASCADE_STREAM_WALK=1` scripted teleports enable.
    stream_walk: bool,
    /// Whether the queues were non-empty at the previous frame end
    /// (settled-transition detection; starts true: startup queues
    /// are non-empty by construction).
    stream_was_pending: bool,
    // Stream probe counters: per-window (reset every 120 frames)
    // plus cumulative totals since start and the monotonic
    // frame counter (`probe_frames` resets, so it cannot drive the
    // walk script or `at_frame=`).
    probe_max_ms: f64,
    probe_hitches: u32,
    probe_jobs: u64,
    probe_stream_ms: f64,
    probe_jobs_total: u64,
    probe_stream_ms_total: f64,
    frame_count: u64,
    generator: TerrainGenerator,
    player: PlayerBody,
    captured: bool,
    was_focused: bool,
    /// Cached [`wayland_backend`] (env is fixed for the process; avoids
    /// an env lookup on every captured frame).
    wayland: bool,
    fly: bool,
    f_down_prev: bool,
    /// Live client settings (screens_ui), mutated by the pause /
    /// options screens and read every frame (fov, render distance,
    /// gui scale, look, keybinds, ...). Persisted to `settings_path`.
    settings: GameSettings,
    /// Pause/options screen state (screens_ui unified draw).
    screens: ScreensUi,
    /// Set when Save and Quit to Title is picked: closes this
    /// window; `run` then re-opens the title window. Shared with
    /// the `run` loop that owns the window lifecycle.
    quit_to_title: Arc<Mutex<bool>>,
    /// Settings file loaded at startup / saved on change.
    settings_path: PathBuf,
    /// Last-saved settings snapshot (change-detect saves while a
    /// slider drags; also covers window-close without Done).
    last_saved_settings: GameSettings,
    /// Current gamemode (launch arg > persisted > Creative default;
    /// `G` toggles Creative <-> Survival at runtime).
    gamemode: GameMode,
    /// Edge-detect for the `G` gamemode dev toggle.
    g_down_prev: bool,
    /// Last world autosave instant (5-minute dirty autosave; the
    /// bound session lives in `world`).
    last_autosave: Instant,
    /// Player feet position at the last successful world save
    /// (movement beyond ~1 block counts as dirty for autosave).
    last_saved_player_pos: [f64; 3],
    /// Render opts last applied to prepared chunks; a change
    /// re-prepares every prepared chunk (graphics/smooth/mipmap).
    applied_render_opts: RenderOpts,
    /// Last egui zoom factor applied for the settings GUI scale
    /// (0 = never; re-applied only on change).
    last_gui_zoom: f32,
    /// Anchor position fed to the hand bob while view bobbing is
    /// off (see [`bob_observe_pos`]).
    hand_bob_anchor: [f64; 3],
    /// First-person hand animation (bob/swing/eat; `hand.eating`
    /// mirrors `eating.is_some()` while RMB is held).
    hand: HandState,
    /// Block-break particle bursts (`particles` module; updated
    /// per rendered frame, spawned on every completed break —
    /// creative insta-break and timed survival alike).
    particles: particles::ParticleSystem,
    /// Crit particles (`particles::CritParticleSystem`; entity-atlas
    /// sprites, tick-clock emitters, updated per frame like the
    /// break bursts but stepped at 20 Hz internally).
    crit_particles: particles::CritParticleSystem,
    /// Blocks fallen since leaving the ground (crit predicate input;
    /// accumulated per player tick, reset on landing).
    fall_distance: f32,
    /// Sprint was cancelled by a landed sprint hit this hold
    /// (vanilla `setSprinting(false)`); cleared when the sprint bind
    /// releases, so re-pressing sprint re-arms sprint knockback.
    sprint_cancelled: bool,
    /// Breaking state (`mc189-sim::breaking::BreakingState`):
    /// the block being mined and its accumulated damage. Driven at
    /// 20 Hz from the break site below; cleared by the tick on
    /// release/target change/completion/refusal.
    breaking_state: Option<BreakingState>,
    /// RNG for completion drop rolls: the break tick rolls the
    /// completed block's drops with this generator (chance, count
    /// and Fortune draws happen only on completion).
    breaking_rng: JavaRandom,
    /// Frame-dt accumulator pacing `tick_breaking` to the vanilla
    /// 20 Hz tick rate (reset on release/completion/refusal).
    breaking_tick_acc: f32,
    /// Crack-overlay progress mirrored from `Progress` events:
    /// the block being cracked and its damage 0..1. `None` when no
    /// timed break is in progress (or progress is still 0, e.g.
    /// unbreakable bedrock — no overlay then).
    breaking_progress: Option<(BlockPos, f32)>,
    /// HUD sprite/icon cache (hud module; lazy NEAREST loads,
    /// failures cached as coloured-rect fallbacks).
    hud_icons: crate::hud::HudIcons,
    /// F1 (hide HUD) / F3 (debug overlay) toggles; debug off by default.
    hud_visibility: crate::hud::HudVisibility,
    /// Local chat lines + input field (T opens; echo only, no network).
    chat: crate::hud::ChatState,
    /// Resolved prepared-assets root from [`load_atlas`] (the
    /// first candidate tree that built); the default tree path
    /// when the procedural fallback atlas is in use.
    assets_root: PathBuf,
    /// Live player inventory (source of truth; initialised from
    /// [`default_inventory`]). The hotbar is slots 0..9 and the
    /// selected index is `inventory.selected`; creative
    /// pick-block and the debug give replace the selected slot.
    inventory: Inventory,
    /// Open container state (crafting grid / chest / furnace /
    /// ender / anvil / enchanting / brewing / beacon / dispenser /
    /// hopper) while a container screen is up.
    open_container: Option<OpenContainer>,
    /// Personal ender-chest contents (27 slots): every ender chest
    /// shares this store (documented simplification of the
    /// per-player ender inventory).
    ender_chest: mc189_sim::tile_entities::ChestState,
    /// 20 Hz accumulator for furnace ticking (runs under container
    /// screens, frozen under pause/other screens).
    furnace_tick_acc: f32,
    /// Creative-grid entries for the E screen (registry stacks,
    /// built once at startup; empty outside Creative use).
    creative_entries: Vec<ItemStack>,
    /// Survival food stats (vanilla spawn 20/5.0, or the
    /// `CASCADE_START_FOOD` test override in [`starting_food`]).
    food: FoodState,
    /// Health pool, 20.0 max; `tick_survival` drives regen/starve.
    /// Wired the first damage source: the void guard
    /// (`apply_void_guard`) applies absolute `OutOfWorld` damage
    /// below y=0 (see `voidfall_action`).
    health: HealthState,
    /// In-progress eat action (RMB hold over 32 ticks), if any.
    eating: Option<EatingState>,
    /// Deterministic RNG for eat effect rolls (the hotbar test
    /// foods roll no chance effects; kept for API parity with
    /// `survival::tick_eating`).
    eat_rng: JavaRandom,
    /// Deterministic RNG for container-close overflow drops (X/Y/Z
    /// velocity draws in `DropStore::spawn_seeded_with_cap`).
    drop_rng: JavaRandom,
    /// Animals: one world seeded from the run seed
    /// (determinism source is `AnimalWorld::new(seed)`); empty
    /// unless the showcase env spawned animals into it.
    animals: AnimalWorld,
    /// Separate entity atlas (pitch 128); `None` when the prepared
    /// tree has no usable entity textures (animals not drawn).
    entity_atlas: Option<(AtlasImage, AtlasIndex)>,
    /// `CASCADE_SPAWN_ANIMALS=1` showcase enable.
    spawn_animals: bool,
    /// `CASCADE_SPAWN_ANIMALS2=1` showcase enable.
    spawn_animals2: bool,
    /// `CASCADE_SPAWN_ANIMALS3=1` showcase enable.
    spawn_animals3: bool,
    /// Natural-spawn director (`CASCADE_NATURAL_SPAWN=1`):
    /// `SpawnDirector::new(seed ^ 0x53504157)` when the env
    /// gate is on, `None` (director unused, zero draws) when off.
    spawn_director: Option<SpawnDirector>,
    /// Parsed pose-shot specimen (`CASCADE_POSE_SHOT`).
    pose_shot: Option<PoseShot>,
    /// Spawn-order animal ids (showcase spawns, then `Born`
    /// appends / `Died` removals in `tick_animals`): the id list
    /// `pick_animal` + the probe counts resolve through
    /// `AnimalWorld::get` (`AnimalRenderState` carries no id).
    animal_ids: Vec<u32>,
    /// Wool given by shearing but dropped (no slot/item-entity
    /// system yet); counted + logged.
    animal_wool_dropped: u32,
    /// Milk buckets given by milking (325 stays 325 in the slot —
    /// id-only stacks; the give is counted + logged).
    animal_milk_given: u32,
    /// Mushroom stews given by bowl-on-mooshroom (282 has no slot
    /// to land in; counted + logged).
    animal_stew_given: u32,
    /// Red mushrooms dropped by mooshroom shearing (40 ×5 per
    /// shear; no slot to land in, counted + logged).
    animal_red_mushroom_dropped: u32,
    /// `CASCADE_ANIMALS_LOG=1`: log animal events + 120-frame probe.
    animals_log: bool,
    /// `CASCADE_TEMPT_ITEM=<id>` held-item override for tempt.
    tempt_item: Option<u16>,
    /// Id of the first (adult pig) showcase animal, for the probe.
    animal_first_pig: Option<u32>,
    /// Frames since the last `cascade-animals:` probe line.
    animals_probe_frames: u32,
    /// Fluid hook: simulation tick counter fed to
    /// `tick_fluids` (its water/lava period gating keys off this),
    /// advanced once per 20 Hz tick (frozen under screens with the
    /// rest of the tick loop; runs in pose mode).
    fluid_tick: u64,
    /// Fluid-affected chunks awaiting mesh reprepare, drained at a
    /// bounded rate per tick so a wide flow cannot stall a frame
    /// with unbounded remeshes. Keyed by chunk for determinism.
    pending_fluid_reprepare: std::collections::BTreeMap<ChunkPos, BlockPos>,
    /// `CASCADE_FLOW_LOG=1`: log `cascade-flow: tick=N writes=K
    /// chunks=M` on ticks that apply fluid writes.
    flow_log: bool,
    /// `CASCADE_FLOW_DEMO=1`: place the demo basin in `new()`
    /// (see `place_flow_demo`).
    flow_demo: bool,
    /// World tick (time of day): starts at [`DEFAULT_WORLD_TIME`]
    /// or the `CASCADE_TIME` override, advances once per 20 Hz sim
    /// tick in the accumulator loop (frozen under screens with the
    /// rest of the sim). Drives sky/fog/lightmap via
    /// `mc189_render::sky_state`.
    world_time: u64,
    /// Quantized sky-brightness bucket of the lightmap currently
    /// uploaded (see `mc189_render::lightmap_bucket`); the lightmap
    /// regenerates only when the bucket (or the brightness option
    /// below) changes.
    lightmap_bucket: u8,
    /// Brightness option the uploaded lightmap was generated with.
    lightmap_brightness_option: f32,
    accumulator: f64,
    last_instant: Instant,
    /// Effective vsync for this window, fixed at creation alongside
    /// `NativeOptions::vsync` (see [`native_vsync_enabled`]).
    /// Software pacing applies only when this is false — the swap
    /// does not wait — and the live `max_framerate` cap is finite;
    /// see [`software_frame_interval`].
    launch_vsync: bool,
    fps: f32,
    /// Last frame's fog colour as the egui pass clear colour (the
    /// shared-pass backend paints no sky of its own, so the clear is
    /// the sky/fog background behind terrain).
    last_clear_color: [f32; 4],
    // Env-gated FPS probe (`CASCADE_FPS_LOG=1`): frames + summed raw
    // frame seconds since the last report. Inert when unset.
    fps_log: bool,
    probe_frames: u32,
    probe_secs: f64,
}

impl PlayApp {
    fn new_with_context(
        ctx: &eframe::egui::Context,
        graphics: RootGraphics,
        seed: i64,
        gamemode_arg: Option<GameMode>,
        save: Option<SaveSession>,
        launch_vsync: bool,
        quit_to_title: Arc<Mutex<bool>>,
    ) -> Result<Self, mc189_render::RenderError> {
        // Pre-frame wake kick: schedule a repaint
        // before any frame exists. `update` already calls
        // `request_repaint` every frame, but that cannot fire
        // until a first `RedrawRequested` arrives; bare launches
        // can sit frameless (asleep in
        // `poll_schedule_timeout`) until a click. Requesting here
        // goes through egui's repaint callback -> eframe's
        // event-loop proxy -> `request_redraw`, independent of
        // window expose/focus state. Deliberately no
        // `ViewportCommand::Focus` (processed only after the
        // first paint, races X11 visibility, steals focus; the
        // stall persists with the window already active) and no
        // cursor grab (capture still happens only on click).
        ctx.request_repaint();
        let mut renderer = graphics.create_renderer()?;
        let (atlas_image, atlas_index, assets_root) = load_atlas();
        renderer.set_atlas(&atlas_image);
        renderer.set_atlas_index(atlas_index);
        // Block models from the same resolved prepared root
        // (soft-skip to placeholder meshes when absent — see
        // `load_block_models`).
        renderer.set_block_models(load_block_models(assets_root.as_deref()));

        // Saved-world restore data, extracted before the session
        // moves into the voxel world: sidecar player (authoritative)
        // and level spawn/gamemode fallbacks.
        let saved_player = save.as_ref().and_then(|s| s.player_snapshot());
        let saved_spawn = save.as_ref().map(|s| s.spawn());
        let saved_level_gamemode = save.as_ref().map(|s| s.game_type());
        let generator = TerrainGenerator::new(seed, false);
        let mut world = VoxelWorld::new();
        if let Some(session) = save {
            world.bind_save(session);
        }
        // Progressive startup: synchronously generate +
        // light ONLY the centre chunk (spawn `height_at(8, 8)` needs
        // exactly it); the other 48 desired chunks stream in through
        // the per-frame budget. With `CASCADE_STREAM_JOBS=0` the
        // first update drains the queues synchronously (the old
        // freeze shifts into that frame; settled state identical).
        // `load_chunk` performs generate + sky-light fill (voxel
        // module; dedupe — former local light fill deleted), or
        // serves the bound save's region first when present.
        let center = match &saved_player {
            Some(s) => ChunkPos::new(
                (s.pos[0].floor() as i32) >> 4,
                (s.pos[2].floor() as i32) >> 4,
            ),
            None => match saved_spawn {
                Some((sx, _, sz)) => ChunkPos::new(sx >> 4, sz >> 4),
                None => ChunkPos::new(0, 0),
            },
        };
        world.load_chunk(&generator, center);
        // Persisted settings + gamemode (`~/.config/cascade/settings.json`,
        // fallback `./cascade-settings.json`): launch `--gamemode` wins,
        // then the persisted mode, then Creative (preserves the slice's
        // long-standing insta-break/fly feel).
        let settings_path = default_settings_path();
        let (settings, persisted_gamemode) = load_settings(&settings_path);
        renderer.set_mipmap_levels(settings.mipmap_levels);
        let saved_gamemode = saved_player
            .as_ref()
            .map(|s| sim_gamemode_from_level(s.game_type))
            .or_else(|| saved_level_gamemode.map(sim_gamemode_from_level));
        let gamemode = gamemode_arg
            .or(saved_gamemode)
            .or(persisted_gamemode)
            .unwrap_or(GameMode::Creative);
        let stream_radius = effective_stream_radius(settings.render_distance);
        // World tick: valid CASCADE_TIME override > saved sidecar tick
        // > level.dat DayTime > the tick-1000 morning default (see
        // `starting_world_time_with_saved`); the startup lightmap uses
        // the quantized bucket for that tick's sun brightness.
        let cascade_time_raw = std::env::var("CASCADE_TIME").ok();
        let cascade_override = parse_cascade_time(cascade_time_raw.as_deref());
        let saved_world_time = saved_player.as_ref().map(|s| s.world_time).or_else(|| {
            world
                .save_session()
                .map(|s| s.level().day_time.max(0) as u64)
        });
        let world_time =
            starting_world_time_with_saved(cascade_time_raw.as_deref(), saved_world_time);
        if let Some(raw) = &cascade_time_raw {
            if let Some(t) = cascade_override {
                eprintln!("cascade-daycycle: CASCADE_TIME={raw} start world_time={t}");
            } else {
                eprintln!(
                    "cascade-daycycle: ignoring invalid CASCADE_TIME={raw:?} (expected 0..=24000, default {DEFAULT_WORLD_TIME})"
                );
            }
        }
        if cascade_override.is_none() {
            if let Some(saved) = saved_world_time {
                eprintln!("cascade-daycycle: restored world_time={saved} from save sidecar");
            }
        }
        let start_lightmap_bucket = lightmap_bucket(sky_state(world_time).sun_brightness);
        let start_brightness_option = settings.brightness;
        renderer.set_lightmap(&Lightmap16::generate(
            quantized_sky_brightness(start_lightmap_bucket),
            settings.brightness,
        ));
        let mut pending_gen: Vec<ChunkPos> = Vec::new();
        for &p in &desired_chunks(center, stream_radius) {
            if p != center && !world.is_loaded(p) {
                push_unique(&mut pending_gen, p);
            }
        }
        sort_nearest(&mut pending_gen, center);

        // Feet spawn: sidecar position when restoring a save, else
        // level spawn (or the legacy [8.5, _, 8.5]) over its column
        // height in the synchronously loaded centre chunk.
        let spawn_pos: [f64; 3] = match &saved_player {
            Some(s) => s.pos,
            None => {
                let (sx, sz) = match saved_spawn {
                    Some((sx, _, sz)) => (sx as f64 + 0.5, sz as f64 + 0.5),
                    None => (8.5, 8.5),
                };
                let height = world.store.height_at(sx.floor() as i32, sz.floor() as i32);
                let sy = if height == 0 {
                    72.0
                } else {
                    height as f64 + 1.0
                };
                [sx, sy, sz]
            }
        };

        // Animals: env hooks, entity atlas beside
        // `load_atlas()` (same resolved prepared root), seeded world
        // (`seed` is the run/world seed also feeding terrain), and
        // the showcase spawn on the synchronously loaded centre
        // chunk columns. Env-off: empty `AnimalWorld` only.
        let spawn_animals = env_is_one(std::env::var("CASCADE_SPAWN_ANIMALS").ok());
        let spawn_animals2 = env_is_one(std::env::var("CASCADE_SPAWN_ANIMALS2").ok());
        let spawn_animals3 = env_is_one(std::env::var("CASCADE_SPAWN_ANIMALS3").ok());
        // Natural spawn gate: exact "1" only,
        // default OFF.
        let natural_spawn = env_is_one(std::env::var("CASCADE_NATURAL_SPAWN").ok());
        // Pose-shot parse, once: unknown kind or
        // age ⇒ pose-shot off + log line.
        let pose_shot_spec = match std::env::var("CASCADE_POSE_SHOT").ok() {
            Some(raw) => match parse_pose_shot_token(&raw) {
                Some(spec) => Some(spec),
                None => {
                    eprintln!(
                        "cascade-pose-shot: ignoring invalid CASCADE_POSE_SHOT={raw:?} (off)"
                    );
                    None
                }
            },
            None => None,
        };
        let pose_kind = PoseKind::parse(std::env::var("CASCADE_POSE").ok().as_deref());
        let pose_yaw = parse_pose_yaw_deg(std::env::var("CASCADE_POSE_YAW_DEG").ok().as_deref());
        let pose_pitch =
            parse_pose_pitch_deg(std::env::var("CASCADE_POSE_PITCH_DEG").ok().as_deref());
        let pose_exit_ticks = parse_pose_exit_ticks(
            std::env::var("CASCADE_POSE_SHOT_EXIT_TICKS")
                .ok()
                .as_deref(),
        );
        let killer_bunny = env_is_one(std::env::var("CASCADE_KILLER_BUNNY").ok());
        let animal_variant =
            parse_animal_variant(std::env::var("CASCADE_ANIMAL_VARIANT").ok().as_deref());
        let animal_markings =
            parse_animal_markings(std::env::var("CASCADE_ANIMAL_MARKINGS").ok().as_deref());
        let animals_log = env_is_one(std::env::var("CASCADE_ANIMALS_LOG").ok());
        // Fluid hook/demo gates: exact "1" only.
        let flow_log = env_is_one(std::env::var("CASCADE_FLOW_LOG").ok());
        let flow_demo = env_is_one(std::env::var("CASCADE_FLOW_DEMO").ok());
        let tempt_item = parse_tempt_item(std::env::var("CASCADE_TEMPT_ITEM").ok().as_deref());
        // Debug give (`CASCADE_GIVE_BLOCK=<id>[:<meta>]`): set the
        // startup-selected slot (slot 1, index 0) to the given block
        // so unobtainable blocks (barrier 166, portal 90, fire 51,
        // still liquids, ...) are testable. Invalid values are
        // logged and ignored; valid gives are not gamemode-gated.
        let mut inventory = default_inventory();
        if let Some(saved) = &saved_player {
            inventory = saved.inventory();
        }
        let give_raw = std::env::var("CASCADE_GIVE_BLOCK").ok();
        if let Some((give_id, give_meta)) = parse_give_block(give_raw.as_deref()) {
            if apply_give_block(&mut inventory, 0, give_id, give_meta) {
                let given = inventory.slots[0].as_ref().expect("give wrote slot 0");
                eprintln!(
                    "cascade-give: CASCADE_GIVE_BLOCK={give_id}:{give_meta} -> slot 1 name={} count={} (debug-give, not gamemode-gated)",
                    stack_display_name(given),
                    given.count
                );
            }
        } else if let Some(raw) = &give_raw {
            eprintln!(
                "cascade-give: ignoring invalid CASCADE_GIVE_BLOCK={raw:?} (expected <id>[:<meta>], block id 1..=255, meta 0..=15)"
            );
        }
        let entity_atlas = match assets_root.as_deref() {
            Some(dir) => load_entity_atlas(dir),
            None => {
                if spawn_animals
                    || spawn_animals2
                    || spawn_animals3
                    || natural_spawn
                    || pose_shot_spec.is_some()
                {
                    eprintln!("cascade play: no asset tree for entity atlas; animals not drawn");
                }
                None
            }
        };
        // Upload the entity atlas once at startup (atlas binding):
        // `RenderLayer::Entity` draws sample this texture
        // on TEXTURE0, every other layer the block atlas (glow
        // rebinds TEXTURE0 on every draw). `build_entity_atlas`
        // soft-skips missing files, so a `Some` here may legitimately
        // be a missingno-only atlas and is still set; only an `Err`
        // (already logged in `load_entity_atlas`) leaves `None`, in
        // which case no upload happens and animal meshes are skipped.
        if let Some((image, _index)) = &entity_atlas {
            renderer.set_entity_atlas(image);
        }
        // Sun/moon sky textures from the same resolved root; a
        // missing file stays an invalid image and the renderer
        // keeps its procedural fallback disc for that body.
        let (sky_sun, sky_moon) = load_sky_textures(assets_root.as_deref());
        if sky_sun.is_valid() || sky_moon.is_valid() {
            renderer.set_sky_textures(&sky_sun, &sky_moon);
            eprintln!(
                "cascade-daycycle: sky textures sun={}x{} moon={}x{}",
                sky_sun.width, sky_sun.height, sky_moon.width, sky_moon.height
            );
        }
        // Cloud layer texture (clouds.png); procedural white plane when absent.
        let sky_clouds = assets_root.as_deref().and_then(|p| load_sky_texture(p, "clouds.png"));
        renderer.set_cloud_texture(sky_clouds.as_ref());
        let mut animals = AnimalWorld::new(seed);
        let mut animal_first_pig: Option<u32> = None;
        // Spawn-order id list for `pick_animal` (see field docs);
        // both showcases may run together (ids append in call order).
        let mut animal_ids: Vec<u32> = Vec::new();
        if spawn_animals {
            let ids = spawn_showcase_animals(&mut animals, &world, spawn_pos);
            animal_first_pig = ids.first().copied();
            animal_ids.extend(ids.iter().copied());
            eprintln!(
                "cascade play: spawned {} showcase animals (ids {ids:?}, entity_atlas={})",
                animals.len(),
                entity_atlas.is_some()
            );
        }
        if spawn_animals2 {
            let ids = spawn_showcase_animals2(
                &mut animals,
                &world,
                spawn_pos,
                animal_variant,
                animal_markings,
                killer_bunny,
            );
            animal_ids.extend(ids.iter().copied());
            eprintln!(
                "cascade play: spawned {} showcase animals (ids {}, entity_atlas={}, variant={}, markings={}, killer_bunny={})",
                ids.len(),
                ids.iter()
                    .map(|i| i.to_string())
                    .collect::<Vec<_>>()
                    .join(","),
                entity_atlas.is_some(),
                // Log the clamped values the plan
                // actually spawns with, not the raw env numbers.
                animal_variant.min(6),
                animal_markings.min(4),
                killer_bunny,
            );
        }
        if spawn_animals3 {
            let ids = spawn_showcase_animals3(&mut animals, &world, spawn_pos);
            animal_ids.extend(ids.iter().copied());
            eprintln!(
                "cascade play: spawned {} showcase animals (ids {}, entity_atlas={})",
                ids.len(),
                ids.iter()
                    .map(|i| i.to_string())
                    .collect::<Vec<_>>()
                    .join(","),
                entity_atlas.is_some(),
            );
        }
        // Pose-shot specimen: [centre + (0, surface, 4.0)]
        // with the env yaw, species scheduler + persistence. The
        // ready line is the harness handshake (printed once,
        // here in `new()`).
        let mut pose_shot: Option<PoseShot> = None;
        if let Some((kind, kind_name, baby)) = pose_shot_spec {
            let x = 8.5;
            let z = 8.5 + 4.0;
            let params = kind.params();
            let spawn_pos = [x, surface_y(&world, x, z), z];
            let id = animals.spawn_with_variant(params, spawn_pos, baby, 0, 0);
            if let Some(state) = animals.get_mut(id) {
                state.scheduler = species_scheduler(state.params);
                state.entity.persistence_required = true;
                state.entity.yaw = pose_yaw;
            }
            animal_ids.push(id);
            eprintln!(
                "cascade-pose-shot: ready kind={kind_name} pose={} yaw={}",
                pose_kind.name(),
                fmt_pose_yaw(pose_yaw)
            );
            pose_shot = Some(PoseShot {
                kind,
                kind_name,
                baby,
                pose: pose_kind,
                yaw_deg: pose_yaw,
                pitch_deg: pose_pitch,
                exit_ticks: pose_exit_ticks,
                player_pos: [8.5, surface_y(&world, 8.5, 8.5), 8.5],
                spawn_pos,
                id,
                ticks: 0,
                exit_sent: false,
            });
        }
        // Async meshing pool, built from the renderer's atlas /
        // block models / current render opts. Skipped when
        // `CASCADE_ASYNC_MESH=0` or in legacy unlimited mode
        // (`CASCADE_STREAM_JOBS=0`): both keep the synchronous
        // caller-thread mesh path.
        let stream_jobs = parse_stream_jobs(std::env::var("CASCADE_STREAM_JOBS").ok());
        let mesh_workers =
            parse_mesh_workers_env(std::env::var("CASCADE_MESH_WORKERS").ok().as_deref());
        let mesh_pool = if stream_jobs != 0
            && parse_async_mesh_env(std::env::var("CASCADE_ASYNC_MESH").ok().as_deref())
        {
            Some(MeshWorkerPool::new(
                mesh_workers,
                MeshContext::new(
                    Arc::new(renderer.atlas_index().clone()),
                    renderer.block_models().map(|m| Arc::new(m.clone())),
                    render_opts_for(&settings),
                ),
            ))
        } else {
            None
        };
        if let Some(pool) = &mesh_pool {
            eprintln!(
                "cascade-mesh: async meshing enabled workers={}",
                pool.worker_count()
            );
        }
        let mut player_body = PlayerBody::new(spawn_pos);
        if let Some(saved) = &saved_player {
            player_body.yaw = saved.yaw;
            player_body.pitch = saved.pitch;
        }
        let mut app = Self {
            mesh_pool,
            renderer,
            world,
            prepared: Vec::new(),
            pending_gen,
            pending_prepare: vec![center],
            pending_reprepare: Vec::new(),
            stream_center: center,
            stream_radius,
            stream_jobs,
            mesh_workers,
            mesh_in_flight: BTreeMap::new(),
            stream_log: std::env::var("CASCADE_STREAM_BUDGET").is_ok_and(|v| v == "1"),
            stream_walk: std::env::var("CASCADE_STREAM_WALK").is_ok_and(|v| v == "1"),
            stream_was_pending: true,
            probe_max_ms: 0.0,
            probe_hitches: 0,
            probe_jobs: 0,
            probe_stream_ms: 0.0,
            probe_jobs_total: 0,
            probe_stream_ms_total: 0.0,
            frame_count: 0,
            generator,
            player: player_body,
            captured: false,
            was_focused: false,
            wayland: wayland_backend(),
            fly: false,
            f_down_prev: false,
            applied_render_opts: render_opts_for(&settings),
            last_saved_settings: settings.clone(),
            settings,
            screens: ScreensUi::new(),
            quit_to_title,
            settings_path,
            gamemode,
            g_down_prev: false,
            last_autosave: Instant::now(),
            last_saved_player_pos: spawn_pos,
            last_gui_zoom: 0.0,
            hand_bob_anchor: spawn_pos,
            hand: HandState::new(),
            particles: particles::ParticleSystem::new(seed ^ 0x000B_5B5B_5B5B),
            crit_particles: particles::CritParticleSystem::new(seed ^ 0xC517_C517_C517),
            fall_distance: 0.0,
            sprint_cancelled: false,
            breaking_state: None,
            breaking_rng: JavaRandom::new(seed ^ 0x000B_4B4B_4B4B),
            breaking_tick_acc: 0.0,
            breaking_progress: None,
            hud_icons: crate::hud::HudIcons::new(),
            hud_visibility: crate::hud::HudVisibility::new(),
            chat: crate::hud::ChatState::new(),
            assets_root: assets_root.unwrap_or_else(|| PathBuf::from("local-assets/vanilla-1.8.9")),
            inventory,
            open_container: None,
            ender_chest: mc189_sim::tile_entities::ChestState::new(),
            furnace_tick_acc: 0.0,
            creative_entries: creative_entries(),
            food: starting_food(std::env::var("CASCADE_START_FOOD").ok().as_deref()),
            health: HealthState::new(20.0),
            eating: None,
            eat_rng: JavaRandom::new(seed ^ 0x0005_DEEC_E66D),
            drop_rng: JavaRandom::new(seed ^ 0x000D_40F7_0001),
            animals,
            entity_atlas,
            spawn_animals,
            spawn_animals2,
            spawn_animals3,
            spawn_director: natural_spawn.then(|| SpawnDirector::new(seed ^ 0x5350_4157)),
            pose_shot,
            animal_ids,
            animal_wool_dropped: 0,
            animal_milk_given: 0,
            animal_stew_given: 0,
            animal_red_mushroom_dropped: 0,
            animals_log,
            tempt_item,
            animal_first_pig,
            animals_probe_frames: 0,
            fluid_tick: 0,
            pending_fluid_reprepare: std::collections::BTreeMap::new(),
            flow_log,
            flow_demo,
            world_time,
            lightmap_bucket: start_lightmap_bucket,
            lightmap_brightness_option: start_brightness_option,
            accumulator: 0.0,
            last_instant: Instant::now(),
            launch_vsync,
            fps: 0.0,
            last_clear_color: [0.0, 0.0, 0.0, 1.0],
            fps_log: std::env::var("CASCADE_FPS_LOG").is_ok_and(|v| v == "1"),
            probe_frames: 0,
            probe_secs: 0.0,
        };
        // Fluid demo: after the centre sync-load,
        // place the basin in chunk (0,0) and reprepare that chunk
        // once. Done post-construction because `reprepare_block`
        // needs the renderer's `PreparedMesh` path on `self`; the
        // centre chunk is still only in `pending_prepare`, so this
        // first mesh already contains the basin (the reprepare
        // dequeues it, exactly as a break/place edit would).
        if app.flow_demo {
            let gy = surface_y(&app.world, 12.5, 8.5) as i32;
            let floor_pos = place_flow_demo(&mut app.world, gy);
            app.reprepare_block(floor_pos);
            eprintln!("cascade-flow-demo: basin placed");
        }
        // Capture affordance: open the E inventory screen at
        // startup (exact "1" only) so window captures can frame it
        // without synthesized keystrokes.
        if env_is_one(std::env::var("CASCADE_OPEN_INVENTORY").ok()) {
            app.screens.background = ScreenBackground::DimGradient;
            app.screens.open(UiScreen::Inventory);
            eprintln!("cascade-inventory: open at startup (CASCADE_OPEN_INVENTORY=1)");
        }
        if let Ok(which) = std::env::var("CASCADE_OPEN_GUI") {
            app.setup_gui_demo(&which);
        }
        Ok(app)
    }

    fn prepare_chunk(&mut self, pos: ChunkPos) {
        let Some(chunk) = self.world.store.chunk_if_loaded(pos) else {
            return;
        };
        let t0 = std::time::Instant::now();
        let result =
            self.renderer
                .prepare_chunk(chunk, &self.world.store, render_opts_for(&self.settings));
        if std::env::var("CASCADE_TIMING").is_ok_and(|v| v == "1") {
            eprintln!(
                "cascade-timing: prepare {:?} {}ms result={:?}",
                pos,
                t0.elapsed().as_millis(),
                result.as_ref().map(|_| ()).map_err(|e| e.to_string())
            );
        }
        if let Err(e) = result {
            eprintln!("cascade play: prepare chunk {pos:?} failed: {e}");
        }
    }

    /// Mesh `pos`: the shared path for pump prepare jobs and for
    /// break/place edits. Removes `pos` from both pending mesh
    /// queues. With a live mesh pool this captures a snapshot on
    /// this thread and submits it (the upload lands in a later
    /// `poll_mesh_results`); otherwise it meshes synchronously
    /// now and pushes `pos` into `prepared` iff this was its
    /// first successful mesh (`prepared` = drawable now).
    fn prepare_chunk_now(&mut self, pos: ChunkPos, force_sync: bool) {
        if !force_sync
            && self
                .mesh_pool
                .as_ref()
                .is_some_and(|pool| !pool.is_shutdown())
        {
            self.submit_mesh_async(pos);
            return;
        }
        self.pending_prepare.retain(|p| *p != pos);
        self.pending_reprepare.retain(|p| *p != pos);
        let was_prepared = self.prepared.contains(&pos);
        self.prepare_chunk(pos);
        if !was_prepared && self.renderer.chunk_meshes(pos).is_some() {
            self.prepared.push(pos);
        }
    }

    /// Capture a whole-column snapshot of `pos` on this thread and
    /// queue it on the mesh pool, recording the job's token as the
    /// only acceptable result for `pos`.
    fn submit_mesh_async(&mut self, pos: ChunkPos) {
        self.pending_prepare.retain(|p| *p != pos);
        self.pending_reprepare.retain(|p| *p != pos);
        let Some(chunk) = self.world.store.chunk_if_loaded(pos) else {
            return;
        };
        let Some(pool) = &self.mesh_pool else {
            return;
        };
        let timing = std::env::var("CASCADE_TIMING").is_ok_and(|v| v == "1");
        let t0 = Instant::now();
        if self.renderer.section_render_enabled() {
            // Per-section jobs: each section meshes/uploads/culls
            // independently; empty sections complete as empty meshes.
            for section_y in 0..16u8 {
                let job = pool.submit_section(chunk, &self.world.store, section_y);
                let token = job.token();
                self.mesh_in_flight.insert(token.key, token);
            }
        } else {
            let job = pool.submit_column(chunk, &self.world.store);
            let token = job.token();
            self.mesh_in_flight.insert(token.key, token);
        }
        if timing {
            eprintln!(
                "cascade-timing: submit {:?} {}ms sections={}",
                pos,
                t0.elapsed().as_millis(),
                self.renderer.section_render_enabled()
            );
        }
    }

    /// Drop any in-flight mesh job for `pos`: bump the pool
    /// generation (queued/running work turns stale) and forget
    /// the stored token, so a late result can never be applied.
    fn invalidate_async_mesh(&mut self, pos: ChunkPos) {
        self.mesh_in_flight.retain(|key, _| key.pos != pos);
        if let Some(pool) = &self.mesh_pool {
            pool.invalidate_chunk(pos);
        }
    }

    /// Upload every mesh completed since the last poll whose
    /// token still matches the in-flight entry for its chunk and
    /// is still the pool's current generation; stale, evicted or
    /// edited-away results are dropped. Returns uploads applied.
    fn poll_mesh_results(&mut self) -> u64 {
        let results = match &self.mesh_pool {
            Some(pool) => pool.poll_results(),
            None => return 0,
        };
        let mut uploaded: u64 = 0;
        for (pos, token, meshed) in results {
            let is_column = token.key == MeshJobKey::column(pos);
            let section_y = if token.key.mesh_size == [16, 16, 16] {
                let sy = token.key.mesh_origin[1] / 16;
                if (0..16).contains(&sy) {
                    Some(sy as u8)
                } else {
                    None
                }
            } else {
                None
            };
            if !is_column && section_y.is_none() {
                continue;
            }
            if !take_async_mesh_result(&mut self.mesh_in_flight, token) {
                continue;
            }
            if self
                .mesh_pool
                .as_ref()
                .is_some_and(|pool| !pool.is_current(token))
            {
                // The in-flight entry was already taken above, so
                // dropping this result here would strand the chunk
                // (loaded, unmeshed, queued nowhere) until a centre
                // change rebuilds the queues. Requeue it instead:
                // today this spot is defensive only (the pool's
                // poll already filters stale tokens and every
                // invalidation removes the in-flight entry), but a
                // token that ever reaches it must converge.
                match mesh_requeue_target(
                    self.world.is_loaded(pos),
                    self.renderer.chunk_meshes(pos).is_some(),
                ) {
                    Some(MeshRequeue::Reprepare) => {
                        push_unique_sorted(&mut self.pending_reprepare, pos, self.stream_center)
                    }
                    Some(MeshRequeue::Prepare) => {
                        push_unique_sorted(&mut self.pending_prepare, pos, self.stream_center)
                    }
                    None => false,
                };
                continue;
            }
            if !self.world.is_loaded(pos) {
                continue;
            }
            let was_prepared = self.prepared.contains(&pos);
            match section_y {
                Some(sy) => {
                    self.renderer.upload_meshed_section(pos, sy, meshed);
                }
                None => {
                    self.renderer.upload_meshed_chunk(pos, meshed);
                }
            }
            if !was_prepared && self.renderer.chunk_meshes(pos).is_some() {
                self.prepared.push(pos);
            }
            uploaded += 1;
        }
        // A job dropped inside the pool (e.g. a panicking mesh)
        // delivers no result but leaves its in-flight entry
        // behind; once the pool is fully idle such entries can
        // never land, so requeue their chunks instead of stranding
        // them unmeshed.
        if !self.mesh_in_flight.is_empty()
            && self
                .mesh_pool
                .as_ref()
                .is_some_and(|pool| pool.pending_count() == 0)
        {
            let mut lost: Vec<ChunkPos> = self.mesh_in_flight.keys().map(|k| k.pos).collect();
            lost.dedup();
            self.mesh_in_flight.clear();
            eprintln!(
                "cascade-mesh: requeue {} lost in-flight chunk(s) {:?}",
                lost.len(),
                lost
            );
            for pos in lost {
                match mesh_requeue_target(
                    self.world.is_loaded(pos),
                    self.renderer.chunk_meshes(pos).is_some(),
                ) {
                    Some(MeshRequeue::Reprepare) => {
                        push_unique_sorted(&mut self.pending_reprepare, pos, self.stream_center)
                    }
                    Some(MeshRequeue::Prepare) => {
                        push_unique_sorted(&mut self.pending_prepare, pos, self.stream_center)
                    }
                    None => false,
                };
            }
        }
        uploaded
    }

    /// Streaming work outstanding this frame: any pending queue,
    /// any submitted-but-unapplied mesh job, or any job still
    /// queued/running inside the pool.
    fn stream_pending(&self) -> bool {
        queues_pending(
            &self.pending_gen,
            &self.pending_prepare,
            &self.pending_reprepare,
        ) || !self.mesh_in_flight.is_empty()
            || self
                .mesh_pool
                .as_ref()
                .is_some_and(|pool| pool.pending_count() > 0)
    }

    /// Rebuild the streaming queues for a new player chunk. Only
    /// runs when `pc` changed;
    /// pumping itself runs every frame.
    fn rebuild_stream_queues(&mut self, pc: ChunkPos) {
        // Radius-aware (settings-wire): rebuild on centre change OR
        // when the effective radius changed (render-distance slider).
        let radius = effective_stream_radius(self.settings.render_distance);
        if pc == self.stream_center && radius == self.stream_radius {
            return;
        }
        self.stream_radius = radius;
        let desired = desired_chunks(pc, radius);
        // Eviction (order (2), after
        // radius/desired, before the queue rebuild): unload every
        // loaded chunk beyond `radius + EVICT_MARGIN` (Chebyshev),
        // delete its GPU mesh, and prune it from `prepared` and
        // every pending queue. `pending_gen`/`pending_prepare`
        // entries for evicted chunks are not desired at the new
        // centre so the retains below would drop them anyway; they
        // are pruned here too so no queue ever references an
        // unloaded chunk after this call. EDIT LOSS: edits in
        // evicted chunks are discarded (see `eviction_candidates`).
        // Animals in evicted chunks are NOT despawned here (there
        // is no such step): they stay in `AnimalWorld`, their
        // walk bounds recompute next `tick_animals` from the
        // loaded-desired set, and the void sweep kills any that
        // fall out of the world (`prune_animal_ids` then cleans
        // the id). `stream_center` (set below) + this prune keep
        // the invariant `pending_reprepare ⊆ loaded`.
        let loaded = self.world.store.loaded_positions();
        let evict = eviction_candidates(&loaded, pc, radius);
        if !evict.is_empty() {
            // Flush dirty chunks being evicted so edits survive
            // (region write only; full save covers level/sidecar).
            let dirty_evict: Vec<ChunkPos> = evict
                .iter()
                .copied()
                .filter(|p| self.world.dirty_chunks().contains(p))
                .collect();
            if !dirty_evict.is_empty() && self.world.save_session().is_some() {
                match self.world.save_chunks_only(&dirty_evict) {
                    Ok(written) => {
                        eprintln!(
                            "cascade-save: flushed {written} evicted dirty chunk(s) {:?}",
                            dirty_evict
                        );
                    }
                    Err(e) => {
                        eprintln!("cascade-save: eviction flush failed: {e}");
                    }
                }
            }
            for &pos in &evict {
                self.invalidate_async_mesh(pos);
                self.world.unload_chunk(pos);
                self.renderer.remove_chunk(pos);
            }
            self.prepared.retain(|p| !evict.contains(p));
            self.pending_reprepare.retain(|p| !evict.contains(p));
            self.pending_gen.retain(|p| !evict.contains(p));
            self.pending_prepare.retain(|p| !evict.contains(p));
            eprintln!(
                "cascade-evict: n={} centre=({},{}) radius={} loaded_now={} prepared_now={}",
                evict.len(),
                pc.x,
                pc.z,
                radius,
                self.world.store.len(),
                self.prepared.len(),
            );
        }
        // Generation queue: drop no-longer-desired, add missing, sort.
        self.pending_gen.retain(|p| desired.contains(p));
        for &p in &desired {
            if !self.world.is_loaded(p) {
                push_unique(&mut self.pending_gen, p);
            }
        }
        // Retain pending reprepares across the
        // jump — clearing them strands already-meshed chunks whose
        // borders changed (see `retain_pending_reprepare`).
        // The `is_loaded` predicate prunes entries for chunks
        // evicted above (defence in depth atop the retain-out).
        retain_pending_reprepare(&mut self.pending_reprepare, pc, &|p| {
            self.world.is_loaded(p)
        });
        self.stream_center = pc;
        // Also drop unmeshed chunks
        // that fell out of the desired square; they re-queue on
        // revisit via the loaded-unmeshed scan below.
        self.pending_prepare.retain(|p| desired.contains(p));
        for &p in &desired {
            if self.world.is_loaded(p)
                && self.renderer.chunk_meshes(p).is_none()
                && !self.pending_prepare.contains(&p)
                && !self.mesh_in_flight.keys().any(|k| k.pos == p)
            {
                push_unique(&mut self.pending_prepare, p);
            }
        }
        sort_nearest(&mut self.pending_gen, pc);
        sort_nearest(&mut self.pending_prepare, pc);
    }

    /// Run streaming work within the per-frame time budget:
    /// first upload any completed async meshes, then priority
    /// prepare > generate > reprepare, nearest-first, always at
    /// least one job and stopping once [`STREAM_PUMP_BUDGET`] is
    /// spent (`stream_pump_should_stop`). `stream_jobs == 0`
    /// drains all queues in the calling update (legacy
    /// synchronous behaviour; the pool is not created in that
    /// mode). Returns queue jobs executed (uploads are the
    /// completion of jobs counted when they were submitted).
    /// There is deliberately no neighbours-loaded gate: a chunk
    /// meshed before a neighbour exists is re-enqueued for
    /// reprepare when that neighbour is generated, so the settled
    /// mesh converges to the synchronous result. A neighbour with
    /// an async mesh still in flight counts the same way: its
    /// snapshot predates this generation, so it needs the
    /// reprepare too.
    fn pump_streaming(&mut self, pc: ChunkPos) -> u64 {
        self.rebuild_stream_queues(pc);
        let pump_start = Instant::now();
        self.poll_mesh_results();
        // A rebuild can make the queues non-empty and this same call
        // can drain them again (legacy unlimited budget): record the
        // pending sighting now so the end-of-frame settled check
        // observes the whole non-empty -> empty transition instead
        // of only frame-boundary samples.
        if self.stream_pending() {
            self.stream_was_pending = true;
        }
        let unlimited = self.stream_jobs == 0;
        let mut jobs_done: u64 = 0;
        loop {
            if stream_pump_should_stop(
                unlimited,
                jobs_done,
                pump_start.elapsed(),
                STREAM_PUMP_BUDGET,
            ) {
                break;
            }
            if let Some(&pos) = self.pending_prepare.first() {
                self.pending_prepare.remove(0);
                self.prepare_chunk_now(pos, false);
            } else if let Some(&pos) = self.pending_gen.first() {
                self.pending_gen.remove(0);
                // Generate + sky-light fill + insert in one call
                // (voxel module; dedupe). Generation stays on this
                // thread; the time budget above bounds how many
                // generations land in one frame.
                self.world.load_chunk(&self.generator, pos);
                let center = self.stream_center;
                push_unique_sorted(&mut self.pending_prepare, pos, center);
                for n in neighbours8(pos) {
                    if self.world.is_loaded(n)
                        && (self.renderer.chunk_meshes(n).is_some()
                            || self.mesh_in_flight.keys().any(|k| k.pos == n))
                        && !self.pending_prepare.contains(&n)
                    {
                        push_unique_sorted(&mut self.pending_reprepare, n, center);
                    }
                }
            } else if let Some(&pos) = self.pending_reprepare.first() {
                self.pending_reprepare.remove(0);
                if self.world.is_loaded(pos) {
                    self.prepare_chunk_now(pos, false);
                }
            } else {
                break;
            }
            jobs_done += 1;
        }
        jobs_done
    }

    /// Vertex sum over the current desired square only (the
    /// settled-probe metric; unlike `cascade-fps` `vertices~`, which
    /// sums every prepared chunk ever meshed).
    fn desired_vertices(&self) -> usize {
        desired_chunks(self.stream_center, self.stream_radius)
            .iter()
            .filter_map(|&pos| self.renderer.chunk_meshes(pos))
            .map(|m| {
                m.solid.vertices.len()
                    + m.cutout_mipped.vertices.len()
                    + m.cutout.vertices.len()
                    + m.translucent.vertices.len()
            })
            .sum()
    }

    /// Re-prepare the chunk holding `pos` plus adjacent chunks when
    /// the block sits on a chunk border.
    ///
    /// Sky light is recomputed from the edited blocks BEFORE any
    /// meshing (the mesher samples stored light): the edited chunk
    /// first, then any border neighbours, so a neighbour re-seeds its
    /// border columns from the edited chunk's fresh values. The block
    /// itself was already set by the caller (`set_block` at the
    /// break/place sites), so this is recompute-after-set.
    fn reprepare_block(&mut self, pos: BlockPos) {
        let cp = pos.chunk_pos();
        self.world.recompute_sky_light(cp);
        let mut targets = vec![cp];
        for (on_border, n) in [
            ((pos.x & 15) == 0, ChunkPos::new(cp.x - 1, cp.z)),
            ((pos.x & 15) == 15, ChunkPos::new(cp.x + 1, cp.z)),
            ((pos.z & 15) == 0, ChunkPos::new(cp.x, cp.z - 1)),
            ((pos.z & 15) == 15, ChunkPos::new(cp.x, cp.z + 1)),
        ] {
            if on_border {
                targets.push(n);
            }
        }
        // Border neighbours next (no-op for unloaded chunks), still
        // before meshing, so their stored light matches the edit.
        for t in &targets[1..] {
            self.world.recompute_sky_light(*t);
        }
        for (i, t) in targets.into_iter().enumerate() {
            if self.world.is_loaded(t) {
                // Unbudgeted: an in-flight mesh for `t` was captured
                // before this edit, so invalidate its token first,
                // then mesh fresh. The edited chunk itself remeshes
                // synchronously (immediate visual feedback; the
                // async queue can lag seconds behind streaming);
                // border neighbours go through the pool. Also
                // dequeues `t`.
                self.invalidate_async_mesh(t);
                self.prepare_chunk_now(t, i == 0);
            }
        }
    }

    /// Persist settings (+gamemode) now; refreshes the change-detect
    /// snapshot so the per-frame save does not rewrite the file.
    fn save_settings_now(&mut self) {
        if save_settings_file(&self.settings_path, &self.settings, self.gamemode) {
            self.last_saved_settings = self.settings.clone();
        }
    }

    /// Persist the bound world save now (all loaded chunks, the
    /// player sidecar, and `level.dat`). No-op without a session
    /// (legacy `--play`). Failures are logged, never fatal.
    fn save_world_now(&mut self) {
        if self.world.save_session().is_none() {
            return;
        }
        let snap = PlayerSnapshot::from_player(
            &self.player,
            &self.inventory,
            i32::from(self.gamemode.id()),
            self.health.health,
            self.world_time,
        );
        match self.world.save_to_session(&snap) {
            Ok(written) => {
                self.last_saved_player_pos = self.player.pos;
                self.last_autosave = Instant::now();
                eprintln!(
                    "cascade-save: saved {written} chunks + player sidecar to {}",
                    self.world
                        .save_session()
                        .map(|s| s.dir().display().to_string())
                        .unwrap_or_default()
                );
            }
            Err(e) => eprintln!("cascade-save: save failed: {e}"),
        }
    }

    /// Five-minute autosave when dirty (edited chunks, or the
    /// player has moved >1 block since the last save).
    fn maybe_autosave_world(&mut self) {
        if self.world.save_session().is_none() {
            return;
        }
        let moved_since_save = (0..3)
            .map(|i| {
                let d = self.player.pos[i] - self.last_saved_player_pos[i];
                d * d
            })
            .sum::<f64>()
            > 1.0;
        let dirty = self.world.is_dirty() || moved_since_save;
        if crate::worlds::autosave_due(
            self.last_autosave,
            Instant::now(),
            dirty,
            crate::worlds::AUTOSAVE_INTERVAL,
        ) {
            self.save_world_now();
        }
    }

    /// Switch gamemode, applying immediate movement side effects:
    /// leaving Creative/Spectator clears the fly flag (so a stale
    /// fly wish cannot leak into survival gravity), and velocity is
    /// zeroed on every switch (vanilla ability resync feel).
    fn set_gamemode(&mut self, mode: GameMode) {
        if mode == self.gamemode {
            return;
        }
        self.gamemode = mode;
        if !mode.allows_flight() {
            self.fly = false;
        }
        self.player.vel = [0.0, 0.0, 0.0];
        eprintln!("cascade play: gamemode -> {mode:?} (G toggles Creative<->Survival)");
        self.save_settings_now();
    }

    /// Re-prepare every prepared chunk when the live graphics /
    /// smooth-lighting / mipmap opts changed since last frame.
    fn apply_render_opts_change(&mut self) {
        let opts = render_opts_for(&self.settings);
        if opts == self.applied_render_opts {
            return;
        }
        self.applied_render_opts = opts;
        let prepared = self.prepared.clone();
        eprintln!(
            "cascade play: render opts changed -> {opts:?}; re-preparing {} chunks",
            prepared.len()
        );
        if let Some(old_pool) = self.mesh_pool.take() {
            // Pool context is fixed at construction: close the old
            // pool (in-flight results are dropped), build a new one
            // with the new opts, resubmit every prepared chunk, and
            // requeue any unmeshed chunk whose in-flight job died
            // with the old pool. Queued prepares/reprepares keep
            // their place and submit against the new pool.
            let mut lost: Vec<ChunkPos> = self.mesh_in_flight.keys().map(|k| k.pos).collect();
            lost.dedup();
            self.mesh_in_flight.clear();
            old_pool.shutdown();
            self.mesh_pool = Some(MeshWorkerPool::new(
                self.mesh_workers,
                MeshContext::new(
                    Arc::new(self.renderer.atlas_index().clone()),
                    self.renderer.block_models().map(|m| Arc::new(m.clone())),
                    opts,
                ),
            ));
            // Requeue the prepared set for budgeted resubmission
            // (the old meshes stay drawable until replaced), rather
            // than capturing every snapshot in this one frame.
            for &pos in &prepared {
                if !self.pending_prepare.contains(&pos) {
                    push_unique_sorted(&mut self.pending_reprepare, pos, self.stream_center);
                }
            }
            for pos in lost {
                if prepared.contains(&pos) {
                    continue;
                }
                if self.world.is_loaded(pos)
                    && self.renderer.chunk_meshes(pos).is_none()
                    && !self.pending_prepare.contains(&pos)
                {
                    push_unique_sorted(&mut self.pending_prepare, pos, self.stream_center);
                }
            }
            return;
        }
        for pos in prepared {
            self.prepare_chunk_now(pos, false);
        }
    }

    fn step_player(&mut self, forward: f32, strafe: f32, jump: bool, sneak: bool, sprint: bool) {
        if self.gamemode.spectator_noclip() {
            // Spectator noclip (gamemode.rs integrator note 2): same
            // fly wish math, but displacement is applied directly —
            // no collision sweep, no gravity.
            let look = self.player.look_dir();
            let (sin_yaw, cos_yaw) = f64::from(self.player.yaw).sin_cos();
            let left = [cos_yaw, 0.0, sin_yaw];
            let f = f64::from(forward);
            let s = f64::from(strafe);
            let mut wish = [
                look[0] * f + left[0] * s,
                look[1] * f,
                look[2] * f + left[2] * s,
            ];
            if jump {
                wish[1] += 1.0;
            }
            if sneak {
                wish[1] -= 1.0;
            }
            let len = (wish[0] * wish[0] + wish[1] * wish[1] + wish[2] * wish[2]).sqrt();
            let speed = if sprint { 1.1 } else { 0.55 };
            let scale = if len > 1e-6 { speed / len } else { 0.0 };
            self.player.vel = [wish[0] * scale, wish[1] * scale, wish[2] * scale];
            for axis in 0..3 {
                self.player.pos[axis] += self.player.vel[axis];
            }
            self.player.on_ground = false;
        } else if self.fly {
            // Vanilla creative flight: `EntityPlayerSP.onLivingUpdate`
            // vertical fly input is folded into `PlayerBody::tick_flying`
            // (tick_flying handles the fly-speed air accel, horizontal
            // inertia, collision, and `motionY = d3 * 0.6` override).
            let input = Input {
                forward,
                strafe,
                jump,
                sprint,
                sneak,
            };
            self.player.tick_flying(&input, &self.world);
            // EntityPlayerSP.onLivingUpdate tail:
            // `if (onGround && capabilities.isFlying && !spectator) isFlying = false`.
            if self.player.on_ground {
                self.fly = false;
            }
        } else {
            let input = Input {
                forward,
                strafe,
                jump,
                sprint,
                sneak,
            };
            self.player.tick(&input, &self.world);
        }
    }

    /// Void respawn: back to spawn column
    /// `[8.5, surface_y, 8.5]` with zero velocity and full health.
    /// `surface_y` falls back to 72 when the spawn chunk is not
    /// loaded (e.g. evicted); streaming then loads (0,0) around the
    /// teleported player on the next pump.
    fn respawn_at_spawn(&mut self) {
        let y = surface_y(&self.world, 8.5, 8.5);
        self.player.pos = [8.5, y, 8.5];
        self.player.vel = [0.0, 0.0, 0.0];
        self.health = HealthState::new(20.0);
        eprintln!("cascade-void: respawn pos=[8.5, {y}, 8.5] health=20");
    }

    /// Player void guard, run in the 20 Hz
    /// loop right after `step_player`. Decision table is the pure
    /// [`voidfall_action`]: Respawn below -32 (all modes); Damage
    /// (-32 <= y < 0, non-immune modes only) applies 4.0 absolute
    /// `OutOfWorld` damage with a default (unmitigated) context —
    /// absolute sources skip the EPF roll entirely, so `eat_rng`
    /// draws nothing (zero-draw pin, unit-tested). Death by
    /// void damage respawns the same tick. Creative/Spectator are
    /// `damage_immune`: they never take the Damage branch (no
    /// health change) but still Respawn at -32, so nobody falls
    /// forever (documented deviation from vanilla creative
    /// void-immunity).
    fn apply_void_guard(&mut self) {
        match voidfall_action(self.player.pos[1], self.gamemode.damage_immune()) {
            VoidAction::None => {}
            VoidAction::Damage => {
                mc189_sim::survival::apply_damage(
                    &mut self.health,
                    4.0,
                    &DamageSource::OutOfWorld,
                    &DamageContext::default(),
                    &mut self.eat_rng,
                );
                if self.health.health <= 0.0 {
                    self.respawn_at_spawn();
                } else {
                    eprintln!(
                        "cascade-void: damage y={:.1} health={:.1}",
                        self.player.pos[1], self.health.health
                    );
                }
            }
            VoidAction::Respawn => self.respawn_at_spawn(),
        }
    }

    /// Fluid hook: one `fluid_step` per 20 Hz tick
    /// (called after `tick_animals`; frozen under screens because
    /// the whole tick loop is gated, runs in pose mode), then one
    /// `reprepare_block` per affected chunk (batched: all writes in
    /// a chunk land before its single re-mesh; sky light recomputes
    /// inside `reprepare_block`). Logs under `CASCADE_FLOW_LOG=1`.
    fn step_fluids(&mut self) {
        let tick = self.fluid_tick;
        self.fluid_tick += 1;
        let (applied, affected) = fluid_step(&mut self.world, tick);
        if applied > 0 {
            if self.flow_log {
                eprintln!(
                    "cascade-flow: tick={tick} writes={applied} chunks={}",
                    affected.len()
                );
            }
            for pos in affected {
                self.pending_fluid_reprepare
                    .entry(pos.chunk_pos())
                    .or_insert(pos);
            }
        }
        // Bounded remesh drain: at most 4 chunks per tick, remainder
        // next ticks (sorted by chunk for determinism). Fluid writes
        // above are already applied; only the mesh lag is deferred.
        let due: Vec<ChunkPos> = self
            .pending_fluid_reprepare
            .keys()
            .take(4)
            .cloned()
            .collect();
        for cp in due {
            if let Some(pos) = self.pending_fluid_reprepare.remove(&cp) {
                self.reprepare_block(pos);
            }
        }
    }

    /// One animal sim tick: inside the existing
    /// 20 Hz accumulator, after player/hand ticks. `VoxelWorld`
    /// already impls `BlockWorld`. Pause freeze comes from the
    /// caller: the accumulator loop is gated on `!screens_active`
    /// (SETTINGS-WIRE pattern, verified at the call site), so no
    /// animal tick runs while a screen is open. Events: `Died`
    /// always logs one line (with the sound-event name,
    /// log-only — no audio); everything else logs only under
    /// `CASCADE_ANIMALS_LOG=1`. An empty world (env off) returns
    /// no events. `Born` babies already carry a species scheduler
    /// from the bridge breeding sweep (verified in
    /// `mc189-sim` `tick_with_input` — the sweep installs it), so
    /// they are *not* re-installed here; only the spawn-order id
    /// Complete pyramid layers under the beacon at `pos` (0..=4),
    /// scanned from the live world block ids.
    fn scan_beacon_at(&self, pos: BlockPos) -> u8 {
        mc189_sim::tile_entities::scan_beacon_levels(
            |x, y, z| self.world.block(BlockPos::new(x, y, z)).id().get(),
            pos.x,
            pos.y,
            pos.z,
        )
    }

    /// Open a container screen for the GUI block at `pos`: load
    /// typed state from the chunk tile-entity store (or the
    /// personal ender store) and switch the UI screen. The caller
    /// handles capture loss and eating cancellation.
    fn open_gui_container(&mut self, pos: BlockPos, kind: GuiBlockKind) {
        use mc189_sim::tile_entities::{ChestState, TileEntityState};
        let block_id = u16::from(self.world.block(pos).id().get());
        let (screen, open) = match kind {
            GuiBlockKind::CraftingTable => (
                UiScreen::CraftingTable,
                OpenContainer::Crafting {
                    pos,
                    grid: Box::new(std::array::from_fn(|_| None)),
                },
            ),
            GuiBlockKind::Chest | GuiBlockKind::TrappedChest => {
                let mut state = match load_te_state(&self.world.store, pos) {
                    Some(TileEntityState::Chest(s)) => *s,
                    _ => ChestState::new(),
                };
                state.trapped = kind == GuiBlockKind::TrappedChest;
                (
                    UiScreen::Chest,
                    OpenContainer::Chest {
                        pos,
                        state: Box::new(state),
                    },
                )
            }
            GuiBlockKind::EnderChest => (
                UiScreen::Chest,
                OpenContainer::Ender {
                    state: Box::new(self.ender_chest.clone()),
                },
            ),
            GuiBlockKind::Furnace => {
                let state = match load_te_state(&self.world.store, pos) {
                    Some(TileEntityState::Furnace(f)) => f,
                    _ => mc189_sim::inventory::FurnaceState::new(),
                };
                (
                    UiScreen::Furnace,
                    OpenContainer::Furnace {
                        pos,
                        state: Box::new(state),
                    },
                )
            }
            GuiBlockKind::Anvil => (
                UiScreen::Anvil,
                OpenContainer::Anvil {
                    pos,
                    state: Box::new(AnvilState::new()),
                },
            ),
            GuiBlockKind::Enchanting => {
                let xp_seed = self.drop_rng.next_int() & !15;
                (
                    UiScreen::Container,
                    OpenContainer::Enchanting {
                        pos,
                        item: None,
                        lapis: None,
                        xp_seed,
                        offers: [0; 3],
                        enchant_ids: [-1; 3],
                    },
                )
            }
            GuiBlockKind::Brewing => {
                let state = match load_te_state(&self.world.store, pos) {
                    Some(TileEntityState::BrewingStand(s)) => s,
                    _ => mc189_sim::tile_entities::BrewingStandState::new(),
                };
                (
                    UiScreen::Container,
                    OpenContainer::Brewing {
                        pos,
                        state: Box::new(state),
                    },
                )
            }
            GuiBlockKind::Beacon => {
                let mut state = match load_te_state(&self.world.store, pos) {
                    Some(TileEntityState::Beacon(b)) => b,
                    _ => mc189_sim::tile_entities::BeaconState::new(),
                };
                state.levels = self.scan_beacon_at(pos);
                (
                    UiScreen::Container,
                    OpenContainer::Beacon {
                        pos,
                        primary_sel: state.primary_effect,
                        secondary_sel: state.secondary_effect,
                        state: Box::new(state),
                    },
                )
            }
            GuiBlockKind::Dispenser | GuiBlockKind::Dropper => {
                let dropper = kind == GuiBlockKind::Dropper;
                let state = match load_te_state(&self.world.store, pos) {
                    Some(TileEntityState::Dispenser(s)) | Some(TileEntityState::Dropper(s)) => s,
                    _ => mc189_sim::tile_entities::DispenserState::new(),
                };
                (
                    UiScreen::Container,
                    OpenContainer::Dispenser {
                        pos,
                        state: Box::new(state),
                        dropper,
                    },
                )
            }
            GuiBlockKind::Hopper => {
                let state = match load_te_state(&self.world.store, pos) {
                    Some(TileEntityState::Hopper(h)) => h,
                    _ => mc189_sim::tile_entities::HopperState::new(),
                };
                (
                    UiScreen::Container,
                    OpenContainer::Hopper {
                        pos,
                        state: Box::new(state),
                    },
                )
            }
        };
        self.open_container = Some(open);
        self.screens.background = ScreenBackground::DimGradient;
        self.screens.open(screen);
        eprintln!("cascade-gui: open kind={kind:?} pos={pos:?} block={block_id}");
    }

    /// Drop a stack that did not fit in the inventory on close as
    /// a dropped-item entity at the player's feet (the shared
    /// `DropStore`, seeded velocities from `drop_rng`, merge cap
    /// from the item registry). Returns the entity id (0 if the
    /// stack was empty).
    fn spawn_overflow_drop(&mut self, stack: ItemStack) -> u32 {
        let max_stack = max_stack_for_id(stack.id);
        let pos = [
            self.player.pos[0],
            self.player.pos[1] + 0.2,
            self.player.pos[2],
        ];
        let id = self
            .animals
            .spawn_dropped_stack(pos, &stack, max_stack, &mut self.drop_rng);
        if id != 0 {
            eprintln!(
                "cascade-gui: dropped {}x{} as item entity id={}",
                stack.count, stack.id, id
            );
        }
        id
    }

    /// Throw one item stack as a world item entity (Q): spawned
    /// 1.5 blocks along the eye look direction, with the shared
    /// store's seeded velocity, so it arcs to the ground ahead of
    /// the player instead of vanishing. Returns the entity id.
    fn spawn_thrown_drop(&mut self, stack: &ItemStack) -> u32 {
        let dir = self.player.look_dir();
        let eye = self.player.eye_pos();
        let pos = [
            eye[0] + dir[0] * 1.5,
            eye[1] + dir[1] * 1.5,
            eye[2] + dir[2] * 1.5,
        ];
        self.animals
            .spawn_dropped_stack(pos, stack, max_stack_for_id(stack.id), &mut self.drop_rng)
    }

    /// Close the open container: write typed state back to the
    /// chunk store (validating the block still matches), return
    /// crafting-grid contents to the inventory (any remainder
    /// becomes a dropped-item entity at the player), sync the
    /// ender store, and stash any cursor stack (remainder also
    /// dropped at the player).
    fn close_open_container(&mut self) {
        use mc189_sim::tile_entities::TileEntityState;
        let Some(open) = self.open_container.take() else {
            return;
        };
        match &open {
            OpenContainer::Crafting { pos, grid } => {
                for stack in grid.iter().flatten() {
                    if let Some(rest) = self
                        .inventory
                        .insert_stack_into_inventory(stack.clone(), max_stack_for_id)
                    {
                        self.spawn_overflow_drop(rest);
                    }
                }
                eprintln!("cascade-gui: close crafting pos={pos:?}");
            }
            OpenContainer::Chest { pos, state } => {
                if matches!(self.world.block(*pos).id().get(), 54 | 146) {
                    self.world
                        .store_te_state(*pos, &TileEntityState::Chest(state.clone()));
                } else {
                    clear_te_state(&mut self.world.store, *pos);
                }
                eprintln!("cascade-gui: close chest pos={pos:?}");
            }
            OpenContainer::Ender { state } => {
                self.ender_chest = (**state).clone();
                eprintln!("cascade-gui: close ender chest (personal store synced)");
            }
            OpenContainer::Furnace { pos, state } => {
                if matches!(self.world.block(*pos).id().get(), 61 | 62) {
                    self.world
                        .store_te_state(*pos, &TileEntityState::Furnace((**state).clone()));
                } else {
                    clear_te_state(&mut self.world.store, *pos);
                }
                eprintln!("cascade-gui: close furnace pos={pos:?}");
            }
            OpenContainer::Anvil { pos, state } => {
                // Vanilla drops the inputs on close; this slice returns
                // them to the inventory (overflow dropped).
                for stack in [state.left.clone(), state.right.clone()]
                    .into_iter()
                    .flatten()
                {
                    if let Some(rest) = self
                        .inventory
                        .insert_stack_into_inventory(stack, max_stack_for_id)
                    {
                        self.spawn_overflow_drop(rest);
                    }
                }
                eprintln!("cascade-gui: close anvil pos={pos:?}");
            }
            OpenContainer::Enchanting {
                pos, item, lapis, ..
            } => {
                // No tile entity: the table's two slots go back to the
                // player on close (overflow dropped).
                for stack in [item.clone(), lapis.clone()].into_iter().flatten() {
                    if let Some(rest) = self
                        .inventory
                        .insert_stack_into_inventory(stack, max_stack_for_id)
                    {
                        self.spawn_overflow_drop(rest);
                    }
                }
                eprintln!("cascade-gui: close enchanting pos={pos:?}");
            }
            OpenContainer::Brewing { pos, state } => {
                if self.world.block(*pos).id().get() == 117 {
                    self.world
                        .store_te_state(*pos, &TileEntityState::BrewingStand((**state).clone()));
                } else {
                    clear_te_state(&mut self.world.store, *pos);
                }
                eprintln!("cascade-gui: close brewing pos={pos:?}");
            }
            OpenContainer::Beacon { pos, state, .. } => {
                // The payment goes back to the player on close
                // (ContainerBeacon.onContainerClosed); powers and the
                // scanned pyramid level stay in the tile entity.
                if self.world.block(*pos).id().get() == 138 {
                    let mut state = (**state).clone();
                    let payment = state.payment.take();
                    self.world
                        .store_te_state(*pos, &TileEntityState::Beacon(state));
                    if let Some(stack) = payment {
                        if let Some(rest) = self
                            .inventory
                            .insert_stack_into_inventory(stack, max_stack_for_id)
                        {
                            self.spawn_overflow_drop(rest);
                        }
                    }
                } else {
                    clear_te_state(&mut self.world.store, *pos);
                }
                eprintln!("cascade-gui: close beacon pos={pos:?}");
            }
            OpenContainer::Dispenser {
                pos,
                state,
                dropper,
            } => {
                let block = self.world.block(*pos).id().get();
                if block == if *dropper { 158 } else { 23 } {
                    let state = if *dropper {
                        TileEntityState::Dropper((**state).clone())
                    } else {
                        TileEntityState::Dispenser((**state).clone())
                    };
                    self.world.store_te_state(*pos, &state);
                } else {
                    clear_te_state(&mut self.world.store, *pos);
                }
            }
            OpenContainer::Hopper { pos, state } => {
                if self.world.block(*pos).id().get() == 154 {
                    self.world
                        .store_te_state(*pos, &TileEntityState::Hopper((**state).clone()));
                } else {
                    clear_te_state(&mut self.world.store, *pos);
                }
            }
        }
        if let Some(rest) = stash_cursor_into_inventory(&mut self.inventory) {
            self.spawn_overflow_drop(rest);
        }
    }

    /// Persist the open container's typed state after a mutation
    /// (chunk TE store, or the personal ender store).
    fn writeback_open_te(&mut self) {
        use mc189_sim::tile_entities::{ChestState, TileEntityState};
        enum Wb {
            Te(BlockPos, Box<TileEntityState>),
            Ender(Box<ChestState>),
            None,
        }
        let wb = match &self.open_container {
            Some(OpenContainer::Chest { pos, state }) => {
                Wb::Te(*pos, Box::new(TileEntityState::Chest(state.clone())))
            }
            Some(OpenContainer::Furnace { pos, state }) => {
                Wb::Te(*pos, Box::new(TileEntityState::Furnace((**state).clone())))
            }
            Some(OpenContainer::Brewing { pos, state }) => Wb::Te(
                *pos,
                Box::new(TileEntityState::BrewingStand((**state).clone())),
            ),
            Some(OpenContainer::Beacon { pos, state, .. }) => {
                Wb::Te(*pos, Box::new(TileEntityState::Beacon((**state).clone())))
            }
            Some(OpenContainer::Dispenser {
                pos,
                state,
                dropper,
            }) => Wb::Te(
                *pos,
                Box::new(if *dropper {
                    TileEntityState::Dropper((**state).clone())
                } else {
                    TileEntityState::Dispenser((**state).clone())
                }),
            ),
            Some(OpenContainer::Hopper { pos, state }) => {
                Wb::Te(*pos, Box::new(TileEntityState::Hopper((**state).clone())))
            }
            Some(OpenContainer::Ender { state }) => Wb::Ender(Box::new((**state).clone())),
            _ => Wb::None,
        };
        match wb {
            Wb::Te(pos, state) => self.world.store_te_state(pos, &state),
            Wb::Ender(state) => self.ender_chest = *state,
            Wb::None => {}
        }
    }

    /// Flip a furnace block 61<->62 to match its burning state.
    fn flip_furnace_block(&mut self, pos: BlockPos, burning: bool) {
        let cur = self.world.block(pos);
        let want = furnace_block_id(burning);
        if u16::from(cur.id().get()) != want {
            let _ = self
                .world
                .set_block(pos, BlockState::new(BlockId(want as u8), cur.meta()));
            self.reprepare_block(pos);
        }
    }

    /// Advance every furnace tile entity in loaded chunks by one
    /// tick: load, tick, persist when changed, flip 61/62 on burn
    /// transitions, log completed smelts. The open furnace (if
    /// any) ticks its live state and syncs the store. Cost is
    /// bounded by the stored furnace count.
    fn tick_furnaces(&mut self) {
        use mc189_sim::tile_entities::TileEntityState;
        let open_pos = match &self.open_container {
            Some(OpenContainer::Furnace { pos, .. }) => Some(*pos),
            _ => None,
        };
        let mut positions: Vec<BlockPos> = Vec::new();
        for cpos in self.world.store.loaded_positions() {
            let Some(chunk) = self.world.store.chunk_if_loaded(cpos) else {
                continue;
            };
            for (p, tag) in chunk.tile_entities() {
                if tag.get("id").and_then(|t| t.as_str()) == Some("Furnace") {
                    positions.push(p);
                }
            }
        }
        for pos in positions {
            if Some(pos) == open_pos {
                continue;
            }
            if !matches!(self.world.block(pos).id().get(), 61 | 62) {
                clear_te_state(&mut self.world.store, pos);
                continue;
            }
            let Some(TileEntityState::Furnace(mut state)) = load_te_state(&self.world.store, pos)
            else {
                continue;
            };
            let before = state.clone();
            let before_result = state.result.as_ref().map_or(0, |s| u32::from(s.count));
            state.tick();
            if state == before {
                continue;
            }
            let after_result = state.result.as_ref().map_or(0, |s| u32::from(s.count));
            let burning = state.is_burning();
            self.world
                .store_te_state(pos, &TileEntityState::Furnace(state.clone()));
            self.flip_furnace_block(pos, burning);
            if after_result > before_result {
                eprintln!(
                    "cascade-furnace: smelted at {pos:?} result={}x{}",
                    state.result.as_ref().map_or(0, |s| s.count),
                    state.result.as_ref().map_or(0, |s| s.id)
                );
            }
        }
        // Open furnace: tick the live state, then sync + flip only
        // when it changed (same skip as the closed-furnace branch;
        // close/open mutations write back through their own path).
        let open_tick = match &mut self.open_container {
            Some(OpenContainer::Furnace { pos, state }) => {
                let before = (**state).clone();
                let before_result = before.result.as_ref().map_or(0, |s| u32::from(s.count));
                state.tick();
                if **state == before {
                    None
                } else {
                    let after_result = state.result.as_ref().map_or(0, |s| u32::from(s.count));
                    Some((*pos, (**state).clone(), before_result, after_result))
                }
            }
            _ => None,
        };
        if let Some((pos, state, before_result, after_result)) = open_tick {
            self.world
                .store_te_state(pos, &TileEntityState::Furnace(state.clone()));
            self.flip_furnace_block(pos, state.is_burning());
            if after_result > before_result {
                eprintln!(
                    "cascade-furnace: smelted at {pos:?} result={}x{}",
                    state.result.as_ref().map_or(0, |s| s.count),
                    state.result.as_ref().map_or(0, |s| s.id)
                );
            }
        }
    }

    /// Advance every brewing stand tile entity in loaded chunks by one
    /// tick (the furnace loop's pattern): scan the TE store for
    /// `BrewingStand`, run the 400-tick brew machine, persist when
    /// changed, log completions. The open stand ticks its live state.
    fn tick_brewing_stands(&mut self) {
        use mc189_sim::tile_entities::{BrewTick, TileEntityState};
        let open_pos = match &self.open_container {
            Some(OpenContainer::Brewing { pos, .. }) => Some(*pos),
            _ => None,
        };
        let mut positions: Vec<BlockPos> = Vec::new();
        for cpos in self.world.store.loaded_positions() {
            let Some(chunk) = self.world.store.chunk_if_loaded(cpos) else {
                continue;
            };
            for (p, tag) in chunk.tile_entities() {
                if tag.get("id").and_then(|t| t.as_str()) == Some("BrewingStand") {
                    positions.push(p);
                }
            }
        }
        for pos in positions {
            if Some(pos) == open_pos {
                continue;
            }
            if self.world.block(pos).id().get() != 117 {
                clear_te_state(&mut self.world.store, pos);
                continue;
            }
            let Some(TileEntityState::BrewingStand(mut state)) =
                load_te_state(&self.world.store, pos)
            else {
                continue;
            };
            let before = state.clone();
            let step = state.brew_tick();
            if state == before {
                continue;
            }
            self.world
                .store_te_state(pos, &TileEntityState::BrewingStand(state));
            if step == BrewTick::Completed {
                eprintln!("cascade-brewing: brewed at {pos:?}");
            }
        }
        let open_step = match &mut self.open_container {
            Some(OpenContainer::Brewing { pos, state }) => {
                let before = (**state).clone();
                let step = state.brew_tick();
                if **state == before {
                    None
                } else {
                    Some((*pos, (**state).clone(), step))
                }
            }
            _ => None,
        };
        if let Some((pos, state, step)) = open_step {
            self.world
                .store_te_state(pos, &TileEntityState::BrewingStand(state));
            if step == BrewTick::Completed {
                eprintln!("cascade-brewing: brewed at {pos:?}");
            }
        }
    }

    /// Draw the open container screen and apply at most one click
    /// intent (container/cursor transfers, result takes). Returns
    /// the screen's action (Done on Escape-close).
    fn draw_open_container(&mut self, ctx: &Context, digit: Option<usize>) -> Option<UiAction> {
        let creative = self.gamemode == GameMode::Creative;
        let anvil_default_name = match &self.open_container {
            Some(OpenContainer::Anvil { state, .. }) => state
                .left
                .as_ref()
                .map(stack_display_name)
                .unwrap_or_default(),
            _ => String::new(),
        };
        if let Some(OpenContainer::Anvil { state, .. }) = self.open_container.as_mut() {
            state.recompute(&anvil_default_name, creative);
        }
        let (kind, title, slots, result, burn, cook, extras) = match &self.open_container {
            Some(OpenContainer::Crafting { grid, .. }) => (
                ContainerKind::CraftingTable,
                self.screens.lang().get("container.crafting").to_string(),
                grid.to_vec(),
                mc189_sim::crafting::crafting_result(&grid[..], 3, 3),
                0.0,
                0.0,
                ContainerExtras::default(),
            ),
            Some(OpenContainer::Chest { state, .. }) => {
                let title = if state.trapped {
                    "Trapped Chest".to_string()
                } else {
                    self.screens.lang().get("container.chest").to_string()
                };
                (
                    ContainerKind::Chest,
                    title,
                    state.slots.slots.to_vec(),
                    None,
                    0.0,
                    0.0,
                    ContainerExtras::default(),
                )
            }
            Some(OpenContainer::Ender { state }) => (
                ContainerKind::EnderChest,
                self.screens.lang().get("container.enderchest").to_string(),
                state.slots.slots.to_vec(),
                None,
                0.0,
                0.0,
                ContainerExtras::default(),
            ),
            Some(OpenContainer::Furnace { state, .. }) => (
                ContainerKind::Furnace,
                self.screens.lang().get("container.furnace").to_string(),
                vec![
                    state.input.clone(),
                    state.fuel.clone(),
                    state.result.clone(),
                ],
                state.result.clone(),
                state.burn_progress(),
                state.cook_progress(),
                ContainerExtras::default(),
            ),
            Some(OpenContainer::Anvil { state, .. }) => (
                ContainerKind::Anvil,
                self.screens
                    .lang()
                    .get_or("container.repair", "Repair & Name")
                    .to_string(),
                vec![state.left.clone(), state.right.clone()],
                state.output.clone(),
                0.0,
                0.0,
                ContainerExtras {
                    anvil: Some(AnvilPanel {
                        name: &state.name,
                        cursor: state.name_cursor,
                        focused: state.name_focused,
                        cost: state.cost,
                        has_output: state.output.is_some(),
                        can_take: state.can_take(creative, None),
                        creative,
                    }),
                    ..ContainerExtras::default()
                },
            ),
            Some(OpenContainer::Enchanting {
                item,
                lapis,
                offers,
                enchant_ids,
                ..
            }) => (
                ContainerKind::Enchanting,
                self.screens
                    .lang()
                    .get_or("container.enchant", "Enchant")
                    .to_string(),
                vec![item.clone(), lapis.clone()],
                None,
                0.0,
                0.0,
                ContainerExtras {
                    enchanting: Some(EnchantingPanel {
                        offers,
                        enchant_ids,
                        lapis: lapis.as_ref().map_or(0, |s| s.count),
                        // No player XP state in this slice: costs are
                        // displayed and logged, never deducted.
                        xp_levels: None,
                        creative,
                    }),
                    ..ContainerExtras::default()
                },
            ),
            Some(OpenContainer::Brewing { state, .. }) => (
                ContainerKind::BrewingStand,
                self.screens
                    .lang()
                    .get_or("container.brewing", "Brewing Stand")
                    .to_string(),
                state.slots.slots.to_vec(),
                None,
                0.0,
                state.brew_progress(),
                ContainerExtras {
                    brew_time: state.brew_time,
                    ..ContainerExtras::default()
                },
            ),
            Some(OpenContainer::Beacon {
                state,
                primary_sel,
                secondary_sel,
                ..
            }) => (
                ContainerKind::Beacon,
                self.screens
                    .lang()
                    .get_or("container.beacon", "Beacon")
                    .to_string(),
                vec![state.payment.clone()],
                None,
                0.0,
                0.0,
                ContainerExtras {
                    beacon: Some(BeaconPanel {
                        levels: state.levels,
                        primary: *primary_sel,
                        secondary: *secondary_sel,
                        has_payment: state.payment.is_some(),
                    }),
                    ..ContainerExtras::default()
                },
            ),
            Some(OpenContainer::Dispenser { state, dropper, .. }) => (
                ContainerKind::DispenserLike,
                if *dropper {
                    self.screens.lang().get_or("container.dropper", "Dropper")
                } else {
                    self.screens
                        .lang()
                        .get_or("container.dispenser", "Dispenser")
                }
                .to_string(),
                state.slots.slots.to_vec(),
                None,
                0.0,
                0.0,
                ContainerExtras::default(),
            ),
            Some(OpenContainer::Hopper { state, .. }) => (
                ContainerKind::HopperLike,
                self.screens
                    .lang()
                    .get_or("container.hopper", "Item Hopper")
                    .to_string(),
                state.slots.slots.to_vec(),
                None,
                0.0,
                0.0,
                ContainerExtras::default(),
            ),
            None => return None,
        };
        let (event, action) = self.screens.draw_with_container(
            ctx,
            &mut self.settings,
            &self.assets_root,
            kind,
            &title,
            &slots,
            result.as_ref(),
            &self.inventory,
            &mut self.hud_icons,
            digit.map(|d| d as u8),
            burn,
            cook,
            extras,
        );
        match event {
            Some(ContainerUiEvent::Click {
                mode,
                button,
                slot,
                hotbar_key,
            }) => {
                if mode == ClickMode::Clone && self.gamemode != GameMode::Creative {
                    eprintln!("cascade-gui: clone refused outside Creative");
                } else {
                    let outcome = match &mut self.open_container {
                        Some(OpenContainer::Crafting { grid, .. }) => apply_container_click(
                            &mut grid[..],
                            &mut self.inventory,
                            mode,
                            button,
                            slot,
                            hotbar_key,
                        ),
                        Some(OpenContainer::Chest { state, .. }) => apply_container_click(
                            &mut state.slots.slots,
                            &mut self.inventory,
                            mode,
                            button,
                            slot,
                            hotbar_key,
                        ),
                        Some(OpenContainer::Ender { state }) => apply_container_click(
                            &mut state.slots.slots,
                            &mut self.inventory,
                            mode,
                            button,
                            slot,
                            hotbar_key,
                        ),
                        Some(OpenContainer::Furnace { state, .. }) => {
                            let mut arr = [
                                state.input.clone(),
                                state.fuel.clone(),
                                state.result.clone(),
                            ];
                            let outcome = apply_container_click(
                                &mut arr,
                                &mut self.inventory,
                                mode,
                                button,
                                slot,
                                hotbar_key,
                            );
                            state.input = arr[0].clone();
                            state.fuel = arr[1].clone();
                            state.result = arr[2].clone();
                            outcome
                        }
                        Some(OpenContainer::Anvil { state, .. }) => {
                            let mut arr = [state.left.clone(), state.right.clone()];
                            let outcome = apply_container_click(
                                &mut arr,
                                &mut self.inventory,
                                mode,
                                button,
                                slot,
                                hotbar_key,
                            );
                            state.left = arr[0].clone();
                            state.right = arr[1].clone();
                            // Clicking anywhere but the field unfocuses it
                            // (GuiTextField.canLoseFocus).
                            state.set_focused(false);
                            let default_name = state
                                .left
                                .as_ref()
                                .map(stack_display_name)
                                .unwrap_or_default();
                            state.recompute(&default_name, creative);
                            outcome
                        }
                        Some(OpenContainer::Enchanting { item, lapis, .. }) => {
                            let mut arr = [item.clone(), lapis.clone()];
                            let outcome = restricted_click(
                                &mut arr,
                                &mut self.inventory,
                                mode,
                                button,
                                slot,
                                hotbar_key,
                                enchanting_slot_valid,
                            );
                            *item = arr[0].clone();
                            *lapis = arr[1].clone();
                            outcome
                        }
                        Some(OpenContainer::Brewing { state, .. }) => {
                            let mut arr = state.slots.slots.clone();
                            let outcome = restricted_click(
                                &mut arr,
                                &mut self.inventory,
                                mode,
                                button,
                                slot,
                                hotbar_key,
                                brewing_slot_valid,
                            );
                            state.slots.slots = arr;
                            outcome
                        }
                        Some(OpenContainer::Beacon { state, .. }) => {
                            let mut arr = [state.payment.clone()];
                            let outcome = restricted_click(
                                &mut arr,
                                &mut self.inventory,
                                mode,
                                button,
                                slot,
                                hotbar_key,
                                beacon_slot_valid,
                            );
                            state.payment = arr[0].clone();
                            outcome
                        }
                        Some(OpenContainer::Dispenser { state, .. }) => {
                            let mut arr = state.slots.slots.clone();
                            let outcome = apply_container_click(
                                &mut arr,
                                &mut self.inventory,
                                mode,
                                button,
                                slot,
                                hotbar_key,
                            );
                            state.slots.slots = arr;
                            outcome
                        }
                        Some(OpenContainer::Hopper { state, .. }) => {
                            // Same click semantics as the chest: items move
                            // between the block's slots and the inventory.
                            let mut arr = state.slots.slots.clone();
                            let outcome = apply_container_click(
                                &mut arr,
                                &mut self.inventory,
                                mode,
                                button,
                                slot,
                                hotbar_key,
                            );
                            state.slots.slots = arr;
                            outcome
                        }
                        None => ClickOutcome::None,
                    };
                    if let ClickOutcome::Thrown(thrown) = outcome {
                        eprintln!(
                            "cascade-drop: threw {}x{} (container click)",
                            thrown.count, thrown.id
                        );
                    }
                    self.writeback_open_te();
                    if matches!(self.open_container, Some(OpenContainer::Enchanting { .. })) {
                        self.refresh_enchant_offers();
                    }
                }
            }
            Some(ContainerUiEvent::NameEdits(edits)) => {
                if let Some(OpenContainer::Anvil { state, .. }) = self.open_container.as_mut() {
                    for edit in &edits {
                        state.apply_name_edit(edit);
                    }
                    state.recompute(&anvil_default_name, creative);
                }
            }
            Some(ContainerUiEvent::NameFocus(focused)) => {
                if let Some(OpenContainer::Anvil { state, .. }) = self.open_container.as_mut() {
                    state.set_focused(focused);
                }
            }
            Some(ContainerUiEvent::TakeResult)
                if matches!(self.open_container, Some(OpenContainer::Anvil { .. })) =>
            {
                self.take_anvil_result();
            }
            Some(ContainerUiEvent::TakeResult) => {
                match &mut self.open_container {
                    Some(OpenContainer::Crafting { grid, .. }) => {
                        let max_stack = mc189_sim::crafting::crafting_result(&grid[..], 3, 3)
                            .map_or(64, |r| max_stack_for_id(r.id));
                        if mc189_sim::crafting::take_crafting_result(
                            &mut grid[..],
                            3,
                            3,
                            &mut self.inventory.cursor,
                            max_stack,
                        )
                        .is_some()
                        {
                            eprintln!("cascade-crafting: took workbench result onto cursor");
                        }
                    }
                    Some(OpenContainer::Furnace { state, .. }) => {
                        if let Some(stack) = state.result.clone() {
                            let fits = match &self.inventory.cursor {
                                None => true,
                                Some(c) => {
                                    c.can_merge_with(&stack)
                                        && c.count.saturating_add(stack.count)
                                            <= max_stack_for_id(stack.id)
                                }
                            };
                            if fits {
                                let xp = state.pending_xp;
                                if let Some((taken, _)) = state.take_result() {
                                    match &mut self.inventory.cursor {
                                        None => self.inventory.cursor = Some(taken.clone()),
                                        Some(c) => c.count += taken.count,
                                    }
                                    eprintln!(
                                        "cascade-furnace: took {}x{} xp={xp:.2}",
                                        taken.count, taken.id
                                    );
                                }
                            }
                        }
                    }
                    _ => {}
                }
                self.writeback_open_te();
            }
            Some(ContainerUiEvent::Enchant(row)) => self.apply_enchant_row(usize::from(row)),
            Some(ContainerUiEvent::BeaconSelect { row, effect }) => {
                if let Some(OpenContainer::Beacon {
                    primary_sel,
                    secondary_sel,
                    ..
                }) = self.open_container.as_mut()
                {
                    if row < 3 {
                        *primary_sel = effect;
                    } else {
                        *secondary_sel = effect;
                    }
                }
            }
            Some(ContainerUiEvent::BeaconConfirm) => {
                if self.confirm_beacon() {
                    self.screens.done_target();
                    return Some(UiAction::Done);
                }
            }
            Some(ContainerUiEvent::BeaconCancel) => {
                self.screens.done_target();
                return Some(UiAction::Done);
            }
            None => {}
        }
        action
    }

    /// Recompute the enchanting offers from the item in slot 0, the
    /// bookshelf ring around the table and the stored seed
    /// (`ContainerEnchantment.onCraftMatrixChanged`).
    fn refresh_enchant_offers(&mut self) {
        let (pos, item_id) = match &self.open_container {
            Some(OpenContainer::Enchanting {
                pos,
                item: Some(stack),
                ..
            }) => (*pos, stack.id),
            _ => {
                if let Some(OpenContainer::Enchanting {
                    offers,
                    enchant_ids,
                    ..
                }) = self.open_container.as_mut()
                {
                    *offers = [0; 3];
                    *enchant_ids = [-1; 3];
                }
                return;
            }
        };
        let shelves = mc189_sim::tile_entities::bookshelf_power(
            |x, y, z| self.world.block(BlockPos::new(x, y, z)).id().get().into(),
            pos.x,
            pos.y,
            pos.z,
        );
        let Some(OpenContainer::Enchanting {
            xp_seed,
            offers,
            enchant_ids,
            ..
        }) = self.open_container.as_mut()
        else {
            return;
        };
        let seed = *xp_seed;
        let mut rand = JavaRandom::new(i64::from(seed));
        *offers = mc189_sim::tile_entities::enchant_offer_levels(&mut rand, shelves, item_id);
        for row in 0..3 {
            let level = offers[row];
            if level <= 0 {
                enchant_ids[row] = -1;
                continue;
            }
            let (list, mut row_rand) = roll_enchant_row(seed, row, item_id, level);
            enchant_ids[row] = if list.is_empty() {
                -1
            } else {
                let (id, lvl) = list[row_rand.next_int_bound(list.len() as i32) as usize];
                i32::from(id) | (i32::from(lvl) << 8)
            };
        }
    }

    /// Apply enchanting row `row` (`ContainerEnchantment.enchantItem`):
    /// rebuild the seeded list, merge it into the item, consume
    /// `row + 1` lapis and reroll the seed. Player XP is not modelled in
    /// this slice: the `row + 1` level deduction is logged, not applied
    /// (same seam as the anvil).
    fn apply_enchant_row(&mut self, row: usize) {
        let seed = {
            let Some(OpenContainer::Enchanting {
                item: Some(stack),
                lapis,
                offers,
                xp_seed,
                ..
            }) = self.open_container.as_mut()
            else {
                return;
            };
            if row >= 3 || offers[row] <= 0 {
                return;
            }
            let lapis_count = lapis
                .as_ref()
                .filter(|s| s.id == 351 && s.damage == 4)
                .map_or(0, |s| s.count);
            if lapis_count < row as u8 + 1 {
                return;
            }
            let (rolled, _) = roll_enchant_row(*xp_seed, row, stack.id, offers[row]);
            if rolled.is_empty() {
                return;
            }
            if stack.id == 340 {
                stack.id = 403; // book -> enchanted book
            }
            let mut ench = mc189_sim::anvil::enchantments(stack);
            for &(id, level) in &rolled {
                match ench.get(&id) {
                    Some(&old) if old >= level => {}
                    _ => {
                        ench.insert(id, level);
                    }
                }
            }
            mc189_sim::anvil::write_enchantments(stack, &ench);
            if let Some(slot) = lapis.as_mut() {
                slot.count -= row as u8 + 1;
                if slot.count == 0 {
                    *lapis = None;
                }
            }
            eprintln!(
                "cascade-enchant: row={row} offer={} rolled={rolled:?} xp_cost={} (no player XP state: not deducted)",
                offers[row],
                row + 1
            );
            self.drop_rng.next_int() & !15
        };
        if let Some(OpenContainer::Enchanting { xp_seed, .. }) = self.open_container.as_mut() {
            *xp_seed = seed;
        }
        self.refresh_enchant_offers();
    }

    /// Apply the beacon screen's selection (`GuiBeacon` confirm):
    /// consume one payment item, store the powers, log the effect
    /// application seam (no player potion-effect state exists here).
    fn confirm_beacon(&mut self) -> bool {
        let (pos, snapshot, levels, primary, secondary) = {
            let Some(OpenContainer::Beacon {
                pos,
                state,
                primary_sel,
                secondary_sel,
            }) = self.open_container.as_mut()
            else {
                return false;
            };
            if state.payment.is_none() || *primary_sel == 0 {
                return false;
            }
            state.primary_effect = *primary_sel;
            state.secondary_effect = *secondary_sel;
            state.payment = None;
            (
                *pos,
                (**state).clone(),
                state.levels,
                state.primary_effect,
                state.secondary_effect,
            )
        };
        self.world.store_te_state(
            pos,
            &mc189_sim::tile_entities::TileEntityState::Beacon(snapshot),
        );
        eprintln!(
            "cascade-beacon: applied primary={primary} secondary={secondary} levels={levels} at {pos:?} (player effect state not modeled)"
        );
        true
    }

    /// Take the anvil result onto the cursor: checks that it fits,
    /// consumes the inputs and rolls the 12% anvil wear. Player XP is not
    /// modelled in this slice (the HUD hardcodes level 0), so the level
    /// cost is reported in the log but not deducted.
    fn take_anvil_result(&mut self) {
        let creative = self.gamemode == GameMode::Creative;
        let pos = {
            let Some(OpenContainer::Anvil { pos, state }) = self.open_container.as_mut() else {
                return;
            };
            let Some(out) = state.output.as_ref() else {
                return;
            };
            let fits = match &self.inventory.cursor {
                None => true,
                Some(cursor) => {
                    cursor.can_merge_with(out)
                        && cursor.count.saturating_add(out.count) <= max_stack_for_id(out.id)
                }
            };
            if !fits {
                return;
            }
            let Some(take) = state.take(creative, None) else {
                return;
            };
            match &mut self.inventory.cursor {
                None => self.inventory.cursor = Some(take.result.clone()),
                Some(cursor) => cursor.count = cursor.count.saturating_add(take.result.count),
            }
            eprintln!(
                "cascade-anvil: took {}x{} damage={} xp_cost={} (no player XP state: not deducted)",
                take.result.count, take.result.id, take.result.damage, take.xp_cost
            );
            *pos
        };
        // Anvil wear: 12% in survival, damage lives in meta bits 2-3
        // (blocks.rs `AnvilDamage`); stage 3 breaks the block.
        if creative || self.world.block(pos).id().get() != 145 {
            return;
        }
        if self.drop_rng.next_float() >= 0.12 {
            return;
        }
        let meta = self.world.block(pos).meta();
        let damage = (meta >> 2) & 3;
        if damage >= 2 {
            let _ = self.world.set_block(pos, BlockState::AIR);
            self.reprepare_block(pos);
            eprintln!("cascade-anvil: anvil broke at {pos:?}");
        } else {
            let next_meta = (meta & 3) | ((damage + 1) << 2);
            let _ = self
                .world
                .set_block(pos, BlockState::new(BlockId(145), next_meta));
            self.reprepare_block(pos);
            eprintln!(
                "cascade-anvil: anvil damaged to stage {} at {pos:?}",
                damage + 1
            );
        }
    }

    /// `CASCADE_OPEN_GUI=<crafting|chest|trapped|ender|furnace|
    /// anvil|hopper|dispenser|dropper|enchanting|brewing|beacon>`
    /// capture affordance: place the block in front of spawn, seed
    /// demo contents (sticks grid, chest apples, iron ore + coal in the
    /// furnace, bottles + wart + blaze powder in the stand, a shelf ring
    /// around the table, pyramid layers under the beacon), open its
    /// screen.
    fn setup_gui_demo(&mut self, which: &str) {
        use mc189_sim::tile_entities::{
            BeaconState, BrewingStandState, ChestState, DispenserState, HopperState,
            TileEntityState,
        };
        let (block_id, kind) = match which {
            "crafting" => (58u16, GuiBlockKind::CraftingTable),
            "chest" => (54, GuiBlockKind::Chest),
            "trapped" => (146, GuiBlockKind::TrappedChest),
            "ender" => (130, GuiBlockKind::EnderChest),
            "furnace" => (61, GuiBlockKind::Furnace),
            "anvil" => (145, GuiBlockKind::Anvil),
            "hopper" => (154, GuiBlockKind::Hopper),
            "dispenser" => (23, GuiBlockKind::Dispenser),
            "dropper" => (158, GuiBlockKind::Dropper),
            "enchanting" => (116, GuiBlockKind::Enchanting),
            "brewing" => (117, GuiBlockKind::Brewing),
            "beacon" => (138, GuiBlockKind::Beacon),
            other => {
                eprintln!("cascade-gui-demo: unknown CASCADE_OPEN_GUI={other}");
                return;
            }
        };
        let px = self.player.pos[0].floor() as i32;
        let pz = self.player.pos[2].floor() as i32;
        let gy = surface_y(&self.world, self.player.pos[0], self.player.pos[2]) as i32;
        let pos = BlockPos::new(px, gy + 1, pz + 2);
        if self
            .world
            .set_block(pos, BlockState::new(BlockId(block_id as u8), 0))
            .is_ok()
        {
            self.reprepare_block(pos);
        }
        match kind {
            GuiBlockKind::Furnace => {
                let mut furnace = mc189_sim::inventory::FurnaceState::new();
                furnace.input = Some(ItemStack::new(15, 1, 0));
                furnace.fuel = Some(ItemStack::new(263, 1, 0));
                self.world
                    .store_te_state(pos, &TileEntityState::Furnace(furnace));
            }
            GuiBlockKind::Chest | GuiBlockKind::TrappedChest => {
                let mut state = ChestState::new();
                state.set_slot(0, Some(ItemStack::new(260, 3, 0)));
                self.world
                    .store_te_state(pos, &TileEntityState::Chest(Box::new(state)));
            }
            GuiBlockKind::EnderChest => {
                self.ender_chest
                    .set_slot(0, Some(ItemStack::new(297, 2, 0)));
            }
            GuiBlockKind::Brewing => {
                let mut stand = BrewingStandState::new();
                stand.slots.set(0, Some(ItemStack::new(373, 1, 0)));
                stand.slots.set(3, Some(ItemStack::new(372, 4, 0)));
                stand.slots.set(4, Some(ItemStack::new(377, 8, 0)));
                self.world
                    .store_te_state(pos, &TileEntityState::BrewingStand(stand));
            }
            GuiBlockKind::Beacon => {
                // Two pyramid layers under the beacon so more than the
                // first effect row unlocks, plus one payment item.
                for layer in 1..=2i32 {
                    for dx in -layer..=layer {
                        for dz in -layer..=layer {
                            let p = BlockPos::new(pos.x + dx, pos.y - layer, pos.z + dz);
                            let _ = self.world.set_block(p, BlockState::new(BlockId(42), 0));
                            self.reprepare_block(p);
                        }
                    }
                }
                let beacon = BeaconState {
                    payment: Some(ItemStack::new(388, 1, 0)),
                    ..BeaconState::new()
                };
                self.world
                    .store_te_state(pos, &TileEntityState::Beacon(beacon));
            }
            GuiBlockKind::Dispenser | GuiBlockKind::Dropper => {
                let mut state = DispenserState::new();
                state.slots.set(0, Some(ItemStack::new(262, 16, 0)));
                state.slots.set(4, Some(ItemStack::new(344, 4, 0)));
                let te = if kind == GuiBlockKind::Dropper {
                    TileEntityState::Dropper(state)
                } else {
                    TileEntityState::Dispenser(state)
                };
                self.world.store_te_state(pos, &te);
            }
            GuiBlockKind::Hopper => {
                let mut state = HopperState::new();
                state.slots.set(0, Some(ItemStack::new(265, 5, 0)));
                state.slots.set(4, Some(ItemStack::new(263, 3, 0)));
                self.world
                    .store_te_state(pos, &TileEntityState::Hopper(state));
            }
            GuiBlockKind::Enchanting => {
                // Bookshelf ring at radius 2 (both heights) so the table
                // rolls full-power offers.
                for dx in -2..=2i32 {
                    for dz in -2..=2i32 {
                        if dx.abs().max(dz.abs()) != 2 {
                            continue;
                        }
                        for dy in 0..2i32 {
                            let shelf = BlockPos::new(pos.x + dx, pos.y + dy, pos.z + dz);
                            if self.world.block(shelf).id().get() == 0 {
                                let _ =
                                    self.world.set_block(shelf, BlockState::new(BlockId(47), 0));
                                self.reprepare_block(shelf);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
        self.open_gui_container(pos, kind);
        if kind == GuiBlockKind::CraftingTable {
            if let Some(OpenContainer::Crafting { grid, .. }) = self.open_container.as_mut() {
                grid[0] = Some(ItemStack::new(5, 1, 0));
                grid[3] = Some(ItemStack::new(5, 1, 0));
            }
        }
        if kind == GuiBlockKind::Anvil {
            let creative = self.gamemode == GameMode::Creative;
            if let Some(OpenContainer::Anvil { state, .. }) = self.open_container.as_mut() {
                state.left = Some(ItemStack::new(276, 1, 900));
                state.right = Some(ItemStack::new(276, 1, 900));
                state.recompute("Diamond Sword", creative);
            }
        }
        if kind == GuiBlockKind::Enchanting {
            if let Some(OpenContainer::Enchanting { item, lapis, .. }) =
                self.open_container.as_mut()
            {
                *item = Some(ItemStack::new(276, 1, 0));
                *lapis = Some(ItemStack::new(351, 30, 4));
            }
            self.refresh_enchant_offers();
        }
        eprintln!("cascade-gui-demo: opened {which} at {pos:?}");
    }

    /// list is appended. `Tamed` on a wolf/ocelot re-installs the
    /// tamed scheduler table (the bridge's tame roll already
    /// installs it — this guarantees the swap on the event).
    /// Resolve one landed LMB melee hit on animal `target_id`
    /// (swing already triggered by the caller): crit predicate from
    /// the tracked fall/ground/water/ladder state, damage from the
    /// item table (`mc189_sim::combat`), applied through
    /// `AnimalWorld::apply_player_hit`. Blindness/riding/enchant
    /// inputs are 0: no potion, mount, or enchantment source exists
    /// in this slice, so the enchant-crit (magic) burst never fires
    /// from here yet. Returns true when a live animal was targeted.
    fn resolve_melee_hit(&mut self, target_id: u32, sprinting: bool) -> bool {
        let (victim_pos, victim_w, victim_h) = match self.animals.get(target_id) {
            Some(state) => (
                state.entity.pos,
                f64::from(state.effective_width()),
                f64::from(state.effective_height()),
            ),
            None => return false,
        };
        let held_id = selected_stack(&self.inventory).map_or(0, |s| s.id);
        let crit_input = combat::CritInput {
            fall_distance: self.fall_distance,
            on_ground: self.player.on_ground,
            on_ladder: player_on_ladder(&self.world, self.player.pos),
            in_water: self.player.in_water,
            has_blindness: false,
            is_riding: false,
            target_is_living: true,
            sprinting,
        };
        let crit = combat::is_critical_hit(&crit_input);
        let enchant_bonus = 0.0f32;
        let damage = combat::attack_damage_for_item(held_id, enchant_bonus, crit);
        let hit = PlayerHit {
            damage,
            attacker_pos: self.player.pos,
            attacker_yaw_rad: self.player.yaw,
            sprint_knockback_level: combat::sprint_knockback_level(sprinting, 0),
            crit,
        };
        let outcome = self.animals.apply_player_hit(target_id, &hit);
        let light_cell = BlockPos::new(
            victim_pos[0].floor() as i32,
            victim_pos[1].floor() as i32,
            victim_pos[2].floor() as i32,
        );
        let light = [
            self.world.store.block_light(light_cell),
            self.world.store.sky_light(light_cell),
        ];
        let base = combat::base_attack_damage(held_id);
        let victim_pos_f = [
            victim_pos[0] as f32,
            victim_pos[1] as f32,
            victim_pos[2] as f32,
        ];
        match outcome {
            PlayerHitOutcome::Applied {
                applied,
                sprint_knockback,
                died,
                ..
            } => {
                if sprint_knockback {
                    // Vanilla: attacker motion x/z *= 0.6 and sprint
                    // switches off until the bind re-presses.
                    self.sprint_cancelled = true;
                    self.player.vel =
                        combat::attacker_velocity_after_sprint_hit(self.player.vel, true);
                }
                let mut crit_particles = 0usize;
                if crit {
                    crit_particles += self.crit_particles.spawn_crit(
                        victim_pos_f,
                        victim_w as f32,
                        victim_h as f32,
                        light,
                        false,
                    );
                }
                if enchant_bonus > 0.0 {
                    crit_particles += self.crit_particles.spawn_crit(
                        victim_pos_f,
                        victim_w as f32,
                        victim_h as f32,
                        light,
                        true,
                    );
                }
                if died {
                    self.crit_particles.spawn_puff(
                        victim_pos_f,
                        victim_w as f32,
                        victim_h as f32,
                        light,
                    );
                }
                eprintln!(
                    "cascade-combat: hit id={target_id} held={held_id} base={base:.1} crit={crit} damage={applied:.1} sprint_kb={sprint_knockback} died={died} crit_particles={crit_particles} verdict=applied"
                );
                true
            }
            PlayerHitOutcome::Reduced { applied, died } => {
                if died {
                    self.crit_particles.spawn_puff(
                        victim_pos_f,
                        victim_w as f32,
                        victim_h as f32,
                        light,
                    );
                }
                eprintln!(
                    "cascade-combat: hit id={target_id} held={held_id} base={base:.1} crit={crit} damage={applied:.1} sprint_kb=false died={died} crit_particles=0 verdict=reduced-hurt-window"
                );
                true
            }
            PlayerHitOutcome::Blocked => {
                eprintln!(
                    "cascade-combat: hit id={target_id} held={held_id} base={base:.1} crit={crit} damage={damage:.1} sprint_kb=false died=false crit_particles=0 verdict=blocked-hurt-window"
                );
                true
            }
            PlayerHitOutcome::Missing => false,
        }
    }

    fn tick_animals(&mut self, sneaking: bool) {
        // Prune: silent despawns leave stale ids;
        // drop them before anything resolves through `animal_ids`.
        prune_animal_ids(&mut self.animal_ids, &self.animals);
        // Walk bounds every tick (independent of the
        // natural-spawn env): the rect of the loaded-desired chunk
        // set around the stream centre/radius (empty ⇒ `None`).
        let loaded_chunks =
            loaded_desired_chunk_list(&self.world, self.stream_center, self.stream_radius);
        let walk_bounds = walk_bounds_for_loaded_chunks(&loaded_chunks);
        // Natural spawning: director tick BEFORE
        // `tick_with_input`, per sim tick. Frozen while a screen
        // is open because the caller gates this whole method on
        // the `!screens_active` accumulator loop. Env-off ⇒ the
        // director is `None`, unused, zero draws.
        if let Some(director) = &mut self.spawn_director {
            let adapter = SpawnWorldAdapter(&self.world);
            let spawned =
                director.tick(&mut self.animals, &adapter, self.player.pos, &loaded_chunks);
            for id in spawned {
                if !self.animal_ids.contains(&id) {
                    self.animal_ids.push(id);
                }
                if self.animals_log {
                    if let Some(state) = self.animals.get(id) {
                        eprintln!(
                            "cascade-spawn: kind={:?} pos={:?} id={id}",
                            state.kind(),
                            state.entity.pos
                        );
                    }
                }
            }
        }
        // Pose-shot auto-exit bookkeeping: one count per
        // animal tick; the `Close` viewport command itself is sent
        // from `update` (which owns `ctx`) once the budget lapses.
        if let Some(shot) = &mut self.pose_shot {
            shot.ticks += 1;
        }
        let held = tempt_item_for(self.tempt_item, &self.inventory);
        let events = self.animals.tick_with_input(
            &self.world,
            AnimalTickInput {
                player_pos: self.player.pos,
                held_item: held,
                sneaking,
                walk_bounds,
            },
        );
        for ev in events {
            match ev {
                AnimalEvent::Born { id, .. } => {
                    if !self.animal_ids.contains(&id) {
                        self.animal_ids.push(id);
                    }
                }
                AnimalEvent::Died { id, .. } => {
                    self.animal_ids.retain(|&known| known != id);
                }
                AnimalEvent::Tamed { id } => {
                    if let Some(state) = self.animals.get_mut(id) {
                        if matches!(state.params.kind, AnimalKind::Wolf | AnimalKind::Ocelot) {
                            let params = state.params;
                            state.scheduler = tamed_scheduler(params);
                        }
                    }
                }
                _ => {}
            }
            let id = match ev {
                AnimalEvent::Hurt { id, .. }
                | AnimalEvent::Died { id, .. }
                | AnimalEvent::Ambient { id }
                | AnimalEvent::LayEgg { id, .. }
                | AnimalEvent::Shear { id }
                | AnimalEvent::Attack { id, .. }
                | AnimalEvent::Bucked { id }
                | AnimalEvent::Tamed { id }
                | AnimalEvent::Born { id, .. }
                | AnimalEvent::Milked { id }
                | AnimalEvent::GrownUp { id } => id,
            };
            match ev {
                AnimalEvent::Died { kind, .. } => {
                    eprintln!(
                        "cascade-animals: died id={id} kind={kind:?} sound={:?}",
                        sound_name(kind, &ev)
                    );
                }
                _ if self.animals_log => {
                    let kind = self.animals.get(id).map(|s| s.kind());
                    eprintln!(
                        "cascade-animals: event id={id} kind={kind:?} sound={:?} {ev:?}",
                        kind.and_then(|k| sound_name(k, &ev).map(|s| s.to_string()))
                            .unwrap_or_else(|| "<none>".to_string())
                    );
                }
                _ => {}
            }
        }
        // Hooks (sim side; play wiring here, after
        // `tick_with_input`): (a) drain sheep-graze block changes
        // and apply each via `set_block_and_relight`, then the
        // player-edit `reprepare_block` path (border-aware
        // re-mesh; light recompute is idempotent but rare here);
        // (b) collect dropped items at the player, crediting only what
        // the live inventory can actually take: zero credit leaves the
        // entity in the world, partial credit keeps the remainder
        // (see `DropStore::collect_with`).
        for change in self.animals.take_pending_block_changes() {
            let pos = BlockPos::new(change.pos.0, change.pos.1, change.pos.2);
            if self.world.set_block_and_relight(pos, change.state).is_ok() {
                self.reprepare_block(pos);
                if self.animals_log {
                    eprintln!(
                        "cascade-animals: block change pos={pos:?} state={:?}",
                        change.state
                    );
                }
            } else if self.animals_log {
                eprintln!(
                    "cascade-animals: block change pos={pos:?} rejected (unloaded/out of range)"
                );
            }
        }
        let player_pos = self.player.pos;
        let inventory = &mut self.inventory;
        let picked = self
            .animals
            .collect_dropped_items_with(player_pos, |dropped| {
                credit_dropped_item(
                    inventory,
                    dropped.item,
                    dropped.damage,
                    u32::from(dropped.count),
                )
            });
        for dropped in picked {
            let left = self
                .animals
                .dropped_items()
                .iter()
                .find(|e| e.id == dropped.id)
                .map_or(0, |e| e.count);
            if left == 0 {
                if self.animals_log {
                    eprintln!(
                        "cascade-animals: pickup id={} item={} damage={} count={} credited to inventory",
                        dropped.id, dropped.item, dropped.damage, dropped.count
                    );
                }
            } else {
                eprintln!(
                    "cascade-animals: pickup id={} item={} damage={} credited={} remaining={} (inventory full)",
                    dropped.id, dropped.item, dropped.damage, dropped.count, left
                );
            }
        }
        // Pose-shot stationary anchor: undo the
        // specimen's tick displacement (back to its spawn anchor,
        // env yaw, zero velocity) so the forced camera still sees
        // it at capture time even for fast/flying kinds. The
        // scheduler above ran normally for the tick.
        if let Some(shot) = self.pose_shot {
            if let Some(state) = self.animals.get_mut(shot.id) {
                state.entity.pos = shot.spawn_pos;
                state.entity.yaw = shot.yaw_deg;
                state.entity.vel = [0.0, 0.0, 0.0];
            }
        }
        // Animal void sweep: any animal below
        // VOID_FALL_Y takes lethal damage here (end of tick, after
        // the pose anchor reset above so the specimen is never
        // swept for its tick displacement). `hurt` queues the
        // events; death lands next tick and the existing
        // `Died`-prune at the top of this method (plus
        // `prune_animal_ids`) cleans the id — no removal here.
        let all_ids = self.animals.ids();
        for id in all_ids {
            if let Some(y) = self.animals.get(id).map(|s| s.entity.pos[1]) {
                if y < VOID_FALL_Y && self.animals.hurt(id, 9999.0, None) {
                    eprintln!("cascade-void: animal id={id} y={y:.1} hurt=9999");
                }
            }
        }
    }

    /// Build the per-animal meshes for the render states within
    /// the 64-block render-distance cull and submit them on the
    /// `Entity` layer, returning `(states, vertices)`. The cull is
    /// inside `render_states`, so animals beyond 64 blocks cost no
    /// mesh build. With 2+ meshes they go through one batched
    /// draw (same meshes, same order, one submission); a single
    /// mesh keeps the plain immediate draw. The glow backend
    /// selects TEXTURE0 per draw, so the block atlas is restored
    /// for any later block draw in the same frame. Skips all work
    /// when the entity atlas is absent or no animals exist.
    fn build_animal_meshes(&mut self, cam: [f64; 3]) -> (usize, usize) {
        if !(self.spawn_animals
            || self.spawn_animals2
            || self.spawn_animals3
            || self.spawn_director.is_some()
            || self.pose_shot.is_some())
        {
            return (0, 0);
        }
        let Some((atlas, index)) = &self.entity_atlas else {
            return (0, 0);
        };
        if self.animals.is_empty() {
            return (0, 0);
        }
        let states = self.animals.render_states(cam, 64.0);
        // Pose-shot specimen snapshot match: the specimen's
        // live feet position identifies its snapshot (render states
        // carry no id); only that state gets `pose_override`.
        let pose_specimen = self
            .pose_shot
            .as_ref()
            .and_then(|shot| self.animals.get(shot.id).map(|s| (s.entity.pos, shot.pose)));
        let mut verts = 0usize;
        let mut meshes: Vec<Mesh> = Vec::with_capacity(states.len());
        for state in &states {
            let is_specimen = pose_specimen.is_some_and(|(pos, _)| {
                (state.pos[0] - pos[0]).powi(2)
                    + (state.pos[1] - pos[1]).powi(2)
                    + (state.pos[2] - pos[2]).powi(2)
                    < 1e-6
            });
            let mesh = match (is_specimen, pose_specimen) {
                (true, Some((_, pose))) => {
                    build_animal_mesh(&pose_override(*state, pose), atlas, index)
                }
                _ => build_animal_mesh(state, atlas, index),
            };
            verts += mesh.vertices.len();
            meshes.push(mesh);
        }
        // Batch same-layer meshes into one submission when there
        // are at least two (a single mesh gains nothing from the
        // concatenation copy); order preserved either way.
        if meshes.len() >= 2 {
            let refs: Vec<&Mesh> = meshes.iter().collect();
            self.renderer.draw_meshes(&refs, RenderLayer::Entity);
        } else if let Some(mesh) = meshes.first() {
            self.renderer.draw_mesh(mesh, RenderLayer::Entity);
        }
        (states.len(), verts)
    }

    /// Build and draw this frame's dropped-item entity meshes: the
    /// nearest entities under the visibility cap, one mesh each (mini
    /// block cube or camera-facing item sprite), merged into a single
    /// batched `CutoutMipped` submission. The block atlas carries both
    /// the `blocks/` and `items/` sprites, so one layer covers every
    /// drop. Returns `(entities drawn, vertices)`.
    fn build_drop_meshes(&mut self, cam: [f64; 3]) -> (usize, usize) {
        let drops = self.animals.dropped_items();
        if drops.is_empty() {
            return (0, 0);
        }
        let visible = item_entity::select_visible(
            drops,
            cam,
            item_entity::DROP_RENDER_DISTANCE,
            item_entity::DROP_VISIBLE_CAP,
        );
        if visible.is_empty() {
            return (0, 0);
        }
        let basis = crate::hand::camera_basis(self.player.yaw, self.player.pitch);
        let atlas = self.renderer.atlas_index();
        let mut meshes: Vec<Mesh> = Vec::with_capacity(visible.len());
        let mut verts = 0usize;
        for &i in &visible {
            let entity = &drops[i];
            let cell = BlockPos::new(
                entity.pos[0].floor() as i32,
                entity.pos[1].floor() as i32,
                entity.pos[2].floor() as i32,
            );
            let light = [
                self.world.store.block_light(cell),
                self.world.store.sky_light(cell),
            ];
            let mesh = item_entity::build_drop_mesh(
                entity,
                item_entity::drop_age_ticks(entity.despawn_ticks_left),
                basis,
                light,
                atlas,
            );
            verts += mesh.vertices.len();
            meshes.push(mesh);
        }
        let refs: Vec<&Mesh> = meshes.iter().collect();
        self.renderer.draw_meshes(&refs, RenderLayer::CutoutMipped);
        (meshes.len(), verts)
    }

    /// Background colour for the egui pass clear: last frame's fog
    /// colour (opaque), so the shared-pass world sits on sky-coloured
    /// background instead of egui's default dark grey.
    fn clear_color(&self) -> [f32; 4] {
        self.last_clear_color
    }
}

impl eframe::App for PlayApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint();
        self.frame_count += 1;
        self.maybe_autosave_world();

        let now = Instant::now();
        let raw_secs = now.duration_since(self.last_instant).as_secs_f64();
        let dt = raw_secs.min(0.25) as f32;
        self.last_instant = now;
        if dt > 0.0 {
            self.fps += ((1.0 / dt) - self.fps) * 0.05;
        }
        // Hand eat-blend easing runs per rendered frame.
        self.hand.update_frame(dt);
        // Break particles age per rendered frame.
        self.particles.update(dt);
        self.crit_particles.update(dt);
        if self.stream_log {
            // Per-frame hitch accounting over raw frame intervals;
            // the interval ending now contains the
            // previous frame's pump work.
            let raw_ms = raw_secs * 1000.0;
            if raw_ms > self.probe_max_ms {
                self.probe_max_ms = raw_ms;
            }
            if raw_ms > 50.0 {
                self.probe_hitches += 1;
            }
        }
        if self.fps_log || self.stream_log {
            self.probe_frames += 1;
            self.probe_secs += raw_secs;
            if self.probe_frames >= 120 {
                // Vertices stored for the prepared meshes (state as of
                // the previous frame end) - what `draw_chunk` submits
                // per frame, with no culling in this client.
                let vertices: usize = self
                    .prepared
                    .iter()
                    .filter_map(|&pos| self.renderer.chunk_meshes(pos))
                    .map(|m| {
                        m.solid.vertices.len()
                            + m.cutout_mipped.vertices.len()
                            + m.cutout.vertices.len()
                            + m.translucent.vertices.len()
                    })
                    .sum();
                if self.fps_log {
                    eprintln!(
                        "cascade-fps: frames={} avg_ms={:.2} fps={:.1} loaded_chunks={} prepared_chunks={} vertices~{}",
                        self.probe_frames,
                        self.probe_secs * 1000.0 / f64::from(self.probe_frames),
                        f64::from(self.probe_frames) / self.probe_secs.max(f64::EPSILON),
                        self.world.store.len(),
                        self.prepared.len(),
                        vertices,
                    );
                }
                if self.stream_log {
                    eprintln!(
                        "cascade-stream: frames={} max_ms={:.1} hitches>50ms={} jobs={} stream_ms={:.1} pending_gen={} pending_prep={} pending_reprep={} loaded={} prepared={}",
                        self.probe_frames,
                        self.probe_max_ms,
                        self.probe_hitches,
                        self.probe_jobs,
                        self.probe_stream_ms,
                        self.pending_gen.len(),
                        self.pending_prepare.len(),
                        self.pending_reprepare.len(),
                        self.world.store.len(),
                        self.prepared.len(),
                    );
                }
                self.probe_frames = 0;
                self.probe_secs = 0.0;
                self.probe_max_ms = 0.0;
                self.probe_hitches = 0;
                self.probe_jobs = 0;
                self.probe_stream_ms = 0.0;
            }
        }

        let rect = ctx.screen_rect();
        let ppp = ctx.pixels_per_point();
        self.renderer.resize(
            (rect.width() * ppp).max(1.0) as u32,
            (rect.height() * ppp).max(1.0) as u32,
        );

        // GUI scale: apply the settings zoom (Auto resolved against
        // the physical framebuffer) only when it changed. Physical
        // size is zoom-invariant (points * pixels_per_point).
        {
            let phys_w = (rect.width() * ppp).max(1.0) as u32;
            let phys_h = (rect.height() * ppp).max(1.0) as u32;
            let zoom = self.settings.gui_scale.effective(phys_w, phys_h) as f32;
            if (zoom - self.last_gui_zoom).abs() > f32::EPSILON {
                self.last_gui_zoom = zoom;
                ctx.set_zoom_factor(zoom);
            }
        }

        let was_captured = self.captured;
        let motion = ctx.input(|i| i.pointer.motion());
        let scroll_y = ctx.input(|i| i.raw_scroll_delta.y);
        // Single snapshot for all keybind resolution (see InputSnapshot).
        let snap = ctx.input(|i| {
            let mut buttons_down = [false; 5];
            let mut buttons_pressed = [false; 5];
            for b in [
                PointerButton::Primary,
                PointerButton::Secondary,
                PointerButton::Middle,
                PointerButton::Extra1,
                PointerButton::Extra2,
            ] {
                let idx = pointer_button_index(b);
                buttons_down[idx] = i.pointer.button_down(b);
                buttons_pressed[idx] = i.pointer.button_pressed(b);
            }
            let keys_pressed = i
                .events
                .iter()
                .filter_map(|e| match e {
                    eframe::egui::Event::Key {
                        key,
                        pressed: true,
                        repeat: false,
                        ..
                    } => Some(*key),
                    _ => None,
                })
                .collect();
            InputSnapshot {
                keys_down: i.keys_down.clone(),
                keys_pressed,
                shift: i.modifiers.shift,
                ctrl: i.modifiers.ctrl,
                buttons_down,
                buttons_pressed,
            }
        });
        let primary = snap.buttons_pressed[0];
        // Break/place clicks ride the configured binds (defaults:
        // Mouse0 attack / Mouse1 use); the eat action is the use
        // bind *held* (not edge) over 32 ticks.
        let attack_pressed = bind_pressed(self.settings.keybinds.attack, &snap);
        let attack_down = bind_down(self.settings.keybinds.attack, &snap);
        let use_pressed = bind_pressed(self.settings.keybinds.use_item, &snap);
        let use_down = bind_down(self.settings.keybinds.use_item, &snap);
        // Pick-block: vanilla middle-click (the default `pick_item`
        // bind is Mouse(2); honouring the configured bind as well
        // keeps a rebound pick key working). Edge only; consumed
        // below while captured, Creative-gated in `apply_pick_block`.
        let middle_pressed = snap.buttons_pressed[pointer_button_index(PointerButton::Middle)];
        let pick_pressed = middle_pressed || bind_pressed(self.settings.keybinds.pick_item, &snap);
        let w_down = bind_down(self.settings.keybinds.forward, &snap);
        let s_down = bind_down(self.settings.keybinds.back, &snap);
        let a_down = bind_down(self.settings.keybinds.left, &snap);
        let d_down = bind_down(self.settings.keybinds.right, &snap);
        let jump = bind_down(self.settings.keybinds.jump, &snap);
        let sneak = bind_down(self.settings.keybinds.sneak, &snap);
        let sprint = bind_down(self.settings.keybinds.sprint, &snap);
        if !sprint {
            self.sprint_cancelled = false;
        }
        let escape = snap.keys_pressed.contains(&Key::Escape);
        let focused = ctx.input(|i| i.focused);
        let f_down = snap.keys_down.contains(&Key::F);
        let g_down = snap.keys_down.contains(&Key::G);
        let digit = (0..9).find(|&idx| bind_pressed(self.settings.keybinds.hotbar[idx], &snap));

        let focus_regained = focused && !self.was_focused;
        self.was_focused = focused;
        // F1 hides the whole HUD, F3 toggles the debug overlay (both
        // edge-triggered, ignored while a screen is open). The chat
        // keybind (default T) opens the local chat input; `/` opens
        // it prefilled, like vanilla.
        if !self.screens.is_open() {
            self.hud_visibility.apply_keys(
                snap.keys_pressed.contains(&Key::F1),
                snap.keys_pressed.contains(&Key::F3),
            );
            if !self.chat.is_open() && bind_pressed(self.settings.keybinds.chat, &snap) {
                self.chat.open_chat("");
            } else if !self.chat.is_open() && snap.keys_pressed.contains(&Key::Slash) {
                self.chat.open_chat("/");
            }
        }
        // Screens (pause/options/...): while open, gameplay input is
        // skipped below (`screens_active`) but the world still
        // renders and streams. Esc while captured opens Pause and
        // releases the grab (instead of a bare uncapture); the draw
        // at the end of this frame is skipped via `opened_this_frame`
        // because screens_ui would otherwise see this same Escape
        // edge and immediately close the pause it just opened.
        let mut screens_active = self.screens.is_open();
        let mut opened_this_frame = false;
        // While the chat input is open, gameplay input is suppressed
        // (typed letters must not move/act) and Escape closes the
        // input instead of opening the pause menu.
        if self.chat.is_open() {
            screens_active = true;
            if escape {
                self.chat.close_chat();
            }
        }
        if escape && self.captured && !screens_active {
            // Opening the pause cancels any in-progress eat.
            if mc189_sim::survival::cancel_eating(&mut self.eating) {
                self.hand.eating = false;
            }
            self.captured = false;
            ctx.send_viewport_cmd(ViewportCommand::CursorGrab(CursorGrab::None));
            ctx.send_viewport_cmd(ViewportCommand::CursorVisible(true));
            // In-game menus dim the live world (vanilla pause look),
            // rather than the no-world dirt-tile background.
            self.screens.background = ScreenBackground::DimGradient;
            self.screens.open(UiScreen::Pause);
            screens_active = true;
            opened_this_frame = true;
        } else if primary && !was_captured && !screens_active {
            self.captured = true;
            grab_cursor(ctx);
        } else if self.captured && focus_regained && !screens_active {
            // Focus regain (alt-tab back): the server may have dropped
            // the X11 grab while unfocused; re-assert capture.
            grab_cursor(ctx);
        }
        if self.captured && !screens_active && !self.wayland {
            // X11 has no true lock (see `wayland_backend`), so warp back
            // to the centre every captured frame. Safe: mouselook below
            // uses `pointer.motion()`, fed by `DeviceEvent::MouseMotion`
            // (XInput2 raw relative deltas), while a warp only yields
            // absolute `CursorMoved` - it cannot inject spurious look.
            ctx.send_viewport_cmd(ViewportCommand::CursorPosition(rect.center()));
        }
        // Pose-shot: input is ignored — the mouse-look
        // application below is skipped while a specimen is armed
        // (the forced pose is re-asserted before the tick loop).
        if was_captured && self.captured && !screens_active && self.pose_shot.is_none() {
            if let Some(m) = motion {
                // Vanilla sensitivity curve on top of the nominal
                // look_delta base (v=0.5 => multiplier 1.0); invert
                // flips pitch only.
                let mult = sensitivity_multiplier(self.settings.mouse_sensitivity);
                let (dyaw, dpitch) = look_delta(m.x * mult, m.y * mult, self.wayland);
                self.player.yaw += dyaw;
                self.player.pitch =
                    pitch_after(self.player.pitch, dpitch, self.settings.invert_mouse_y);
            }
        }

        // F toggles creative flight (Creative only; no-op in
        // Survival/Adventure/Spectator — spectator noclip is always
        // on in `step_player` and needs no toggle).
        if !screens_active && f_down && !self.f_down_prev && self.gamemode.allows_flight() {
            self.fly = !self.fly;
            self.player.vel = [0.0, 0.0, 0.0];
        }
        self.f_down_prev = f_down;

        // G dev-toggle: Creative <-> Survival (see `gamemode_after_toggle`).
        if !screens_active && g_down && !self.g_down_prev {
            let next = gamemode_after_toggle(self.gamemode);
            self.set_gamemode(next);
        }
        self.g_down_prev = g_down;

        // E inventory toggle (resolved keybind, edge-triggered):
        // opens over the live world while captured; while open,
        // E or Escape (screens draw) closes and stashes any
        // cursor stack into the inventory (vanilla close rule).
        let inv_pressed = bind_pressed(self.settings.keybinds.inventory, &snap);
        let drop_pressed = bind_pressed(self.settings.keybinds.drop, &snap);
        let inventory_open_now = self.screens.screen() == UiScreen::Inventory;
        let any_other_screen = self.screens.is_open() && !inventory_open_now;
        match inventory_toggle_action(
            inventory_open_now,
            inv_pressed,
            self.captured,
            // Chat input counts as an open screen here: typing `e`
            // into the chat must not open the inventory over it.
            any_other_screen || self.chat.is_open(),
        ) {
            InventoryToggle::Open => {
                if mc189_sim::survival::cancel_eating(&mut self.eating) {
                    self.hand.eating = false;
                }
                self.captured = false;
                ctx.send_viewport_cmd(ViewportCommand::CursorGrab(CursorGrab::None));
                ctx.send_viewport_cmd(ViewportCommand::CursorVisible(true));
                self.screens.background = ScreenBackground::DimGradient;
                self.screens.open(UiScreen::Inventory);
                screens_active = true;
                opened_this_frame = true;
            }
            InventoryToggle::Close => {
                if let Some(rest) = stash_cursor_into_inventory(&mut self.inventory) {
                    eprintln!(
                        "cascade-inventory: cursor stack {}x{} did not fit on close; dropped (no item entities in this slice)",
                        rest.id, rest.count
                    );
                }
                self.screens.close();
                self.captured = true;
                grab_cursor(ctx);
                screens_active = true;
            }
            InventoryToggle::None => {}
        }
        // E also closes an open container screen (vanilla closes
        // the current GUI on the inventory key), writing state back.
        // The anvil keeps E for the name field while it is focused
        // (`GuiTextField.textboxKeyTyped` consumes it first).
        let anvil_typing = matches!(
            &self.open_container,
            Some(OpenContainer::Anvil { state, .. }) if state.name_focused
        );
        if inv_pressed
            && !self.chat.is_open()
            && !anvil_typing
            && self.open_container.is_some()
            && matches!(
                self.screens.screen(),
                UiScreen::CraftingTable
                    | UiScreen::Chest
                    | UiScreen::Furnace
                    | UiScreen::Container
                    | UiScreen::Anvil
            )
        {
            self.close_open_container();
            self.screens.close();
            self.captured = true;
            grab_cursor(ctx);
            screens_active = true;
        }
        // Q drop: throw one item from the selected hotbar slot as a
        // world item entity (the shared DropStore owns physics and
        // pickup; it renders with the other dropped items).
        if drop_pressed && self.captured && !screens_active {
            if let Some(thrown) = throw_selected_one(&mut self.inventory) {
                let (count, item_id) = (thrown.count, thrown.id);
                let id = self.spawn_thrown_drop(&thrown);
                eprintln!(
                    "cascade-drop: threw {}x{} from slot {} as item entity id={}",
                    count,
                    item_id,
                    self.inventory.selected + 1,
                    id
                );
            }
        }

        let prev_selected = self.inventory.selected;
        if !screens_active {
            if let Some(idx) = digit {
                self.inventory.try_select(idx);
            }
            if scroll_y > 0.0 {
                let next = (self.inventory.selected + 1) % 9;
                self.inventory.try_select(next);
            } else if scroll_y < 0.0 {
                let next = (self.inventory.selected + 8) % 9;
                self.inventory.try_select(next);
            }
        }
        if self.inventory.selected != prev_selected {
            // Vanilla cancels item use on a held-slot switch (wheel
            // or digit); nothing is consumed.
            if mc189_sim::survival::cancel_eating(&mut self.eating) {
                self.hand.eating = false;
            }
        }

        if self.stream_walk && !screens_active {
            // Scripted teleports, before the
            // player tick: frames 180/420/660/900 jump to
            // (1,0)/(2,0)/(3,3)/(6,3) in fly mode with zero velocity.
            // The target chunk may be ungenerated (intended stress
            // case; height falls back accordingly). Never exits.
            if let Some(target) = walk_target_for_frame(self.frame_count) {
                let height = self
                    .world
                    .store
                    .height_at(target.x * 16 + 8, target.z * 16 + 8);
                self.player.pos = walk_teleport_pos(target, height);
                self.player.vel = [0.0, 0.0, 0.0];
                self.fly = true;
            }
        }

        // Animal RMB precedence: raycast animals
        // *before* the tick loop's eat drive and the block
        // place/eat block below. Picked on the use edge while the
        // bind is held (`use_down`): the press frame routes to
        // `interact` instead of place/eat, and holding use while
        // aiming at an animal never starts eating. Reach is the
        // gamemode reach, same conjuncts as `can_act`
        // below (recomputed there for the branch guards).
        let animal_pick_now = if use_down && was_captured && !screens_active && !escape {
            pick_animal(
                &self.animals,
                &self.animal_ids,
                self.player.eye_pos(),
                self.player.look_dir(),
                self.gamemode.reach(),
            )
        } else {
            None
        };
        let animal_pick_press = if use_pressed { animal_pick_now } else { None };
        // GUI-block aim suppresses eating the same way (block
        // activation precedes item use in vanilla): raycast once
        // while use is held, resolved through the pure dispatch.
        let gui_aim_open = if use_down && was_captured && !screens_active && !escape {
            crate::voxel::raycast(
                &self.world,
                self.player.eye_pos(),
                self.player.look_dir(),
                self.gamemode.reach(),
            )
            .is_some_and(|h| {
                matches!(
                    use_dispatch(u16::from(self.world.block(h.pos).id().get()), sneak),
                    UseDispatch::Open(_)
                )
            })
        } else {
            false
        };

        // While a screen is open the sim is frozen (vanilla
        // singleplayer pause): no player tick, no survival/eat tick,
        // no animal tick. The accumulator is drained so resuming
        // does not burst through stale ticks; streaming + rendering
        // continue below.
        //
        // Pose-shot: the player is forced every frame to
        // the centre column surface (feet at `surface_y`, so the
        // eye sits at `surface_y + 1.62`), yaw 0 / pitch 0 facing
        // the specimen 4 blocks south, velocity zeroed, and
        // movement input zeroed below (input ignored).
        let pose_active = self.pose_shot.is_some();
        if let Some(shot) = &self.pose_shot {
            self.player.pos = shot.player_pos;
            self.player.yaw = 0.0;
            self.player.pitch = shot.pitch_deg.to_radians();
            self.player.vel = [0.0, 0.0, 0.0];
        }
        let forward = if screens_active || pose_active {
            0.0
        } else {
            (w_down as i32 - s_down as i32) as f32
        };
        let strafe = if screens_active || pose_active {
            0.0
        } else {
            (a_down as i32 - d_down as i32) as f32
        };
        self.accumulator += f64::from(dt);
        // Shed debt beyond 4 ticks (200 ms): when a frame overruns,
        // drop sim time instead of spiralling into catch-up ticks
        // that make every following frame slower still.
        if self.accumulator > TICK_SECS * 4.0 {
            self.accumulator = TICK_SECS * 4.0;
        }
        let mut ticks = 0;
        while !screens_active && self.accumulator >= TICK_SECS && ticks < 4 {
            self.step_player(
                forward,
                strafe,
                jump && !pose_active,
                sneak && !pose_active,
                sprint && !pose_active,
            );
            // Fall distance for the crit predicate: accumulates
            // downward motion while airborne, resets on landing.
            self.fall_distance = fall_distance_after(
                self.fall_distance,
                self.player.on_ground,
                self.player.vel[1],
            );
            // Void guard: damage/respawn the
            // same tick the player crosses below y<0 / y<-32.
            self.apply_void_guard();
            // Hand walk-bob + swing countdown advance per tick.
            // View bobbing off: feed the frozen anchor (zero delta,
            // swing still advances — see `bob_observe_pos`).
            let (bob_pos, anchor) = bob_observe_pos(
                self.settings.view_bobbing,
                self.player.pos,
                self.hand_bob_anchor,
            );
            self.hand_bob_anchor = anchor;
            self.hand.observe_tick(bob_pos, self.player.on_ground);
            // Survival per-tick: food regen/starve against the
            // health pool (settings difficulty, natural regen on),
            // then the eat action driven by this frame's use-bind
            // held state (only while captured — the capturing click
            // never starts an eat). `tick_eating` applies the food
            // stats itself on completion; the returned report is
            // logged so live verification can attribute the change.
            // The hotbar test foods have no container/effect
            // payloads (bread/apple/steak), so nothing else applies.
            // Gamemode gate: Creative/Spectator freeze hunger/health
            // entirely (vanilla; `hunger_affects`), so neither the
            // survival tick nor eating runs there. Survival breaking
            // is timed via the tick below (see the break site).
            if self.gamemode.hunger_affects() {
                mc189_sim::survival::tick_survival(
                    &mut self.food,
                    &mut self.health,
                    sim_difficulty(self.settings.difficulty),
                    true,
                );
            }
            // Animal pick wins over eat: while aiming
            // at an animal with use held, the eat drive does not run
            // this frame (an in-progress eat pauses, then resumes
            // once the aim leaves the animal — or is cancelled by
            // the interact press below).
            if was_captured
                && self.gamemode.hunger_affects()
                && animal_pick_now.is_none()
                && !gui_aim_open
            {
                if let Some(done) = drive_eating_tick(
                    &mut self.eating,
                    &mut self.inventory,
                    &mut self.food,
                    &mut self.eat_rng,
                    use_down,
                ) {
                    eprintln!(
                        "cascade play: ate {} (id {}): +{} food, +{:.1} sat -> food {}/20 sat {:.1}, {} left in slot {}",
                        stack_display_name(&ItemStack::new(done.eaten_item, 1, done.eaten_damage)),
                        done.eaten_item,
                        done.heal,
                        done.sat,
                        self.food.food,
                        self.food.saturation,
                        done.remaining_count,
                        self.inventory.selected + 1,
                    );
                }
                self.hand.eating = self.eating.is_some();
            }
            // Animals per sim tick (same
            // accumulator — no second timer; sneak feeds the
            // ocelot tempt/tame gates). Frozen while a screen is
            // open because this whole loop is `!screens_active`.
            self.tick_animals(sneak && !pose_active);
            // Fluid hook: after animals, same
            // tick; frozen under screens by this loop's gate, runs
            // in pose mode. Period gating lives in `tick_fluids`.
            self.step_fluids();
            // World tick: one per sim tick, same accumulator (runs
            // in pose mode, frozen under screens by the loop gate).
            self.world_time = advance_world_time(self.world_time, 1);
            self.accumulator -= TICK_SECS;
            ticks += 1;
        }
        if ticks == 4 || screens_active {
            self.accumulator = 0.0;
        }
        // Furnace/brewing ticking at 20 Hz over loaded-chunk tile
        // entities. Runs under container screens (machines keep
        // working while their GUI is up, as in vanilla) but freezes
        // under pause/other screens with the rest of the sim.
        let container_sim_active = matches!(
            self.screens.screen(),
            UiScreen::None
                | UiScreen::CraftingTable
                | UiScreen::Chest
                | UiScreen::Furnace
                | UiScreen::Container
                | UiScreen::Anvil
        );
        if container_sim_active {
            self.furnace_tick_acc += dt;
            while self.furnace_tick_acc >= TICK_SECS as f32 {
                self.furnace_tick_acc -= TICK_SECS as f32;
                self.tick_furnaces();
                self.tick_brewing_stands();
            }
        } else {
            self.furnace_tick_acc = 0.0;
        }
        // Pose-shot auto-exit: once the tick budget lapses
        // (0 = never), close the window so the harness's own
        // process exits naturally after the capture.
        let pose_exit_due = match &mut self.pose_shot {
            Some(shot)
                if shot.exit_ticks > 0 && shot.ticks >= shot.exit_ticks && !shot.exit_sent =>
            {
                shot.exit_sent = true;
                true
            }
            _ => false,
        };
        if pose_exit_due {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }

        let pc = BlockPos::new(
            self.player.pos[0].floor() as i32,
            self.player.pos[1].floor() as i32,
            self.player.pos[2].floor() as i32,
        )
        .chunk_pos();
        // Budgeted streaming pump at the old `ensure_chunks` site:
        // after player ticks, before break/place.
        let stream_t0 = self.stream_log.then_some(Instant::now());
        let jobs_done = self.pump_streaming(pc);
        if let Some(t0) = stream_t0 {
            let stream_ms = t0.elapsed().as_secs_f64() * 1000.0;
            self.probe_jobs += jobs_done;
            self.probe_stream_ms += stream_ms;
            self.probe_jobs_total += jobs_done;
            self.probe_stream_ms_total += stream_ms;
        }

        // Break / place, only if the pointer was already captured
        // before this frame (the capturing click must not edit) and
        // no screen is open. Clicks ride the attack/use binds;
        // reach and break/place permission come from the gamemode.
        // Creative insta-breaks on the click edge (below, with a
        // particle burst, and no drops — creative breaks drop
        // nothing); survival timed breaking runs on the held attack
        // bind via the `tick_breaking` tick after this chain (see
        // `particles::breaking_info_from_registry`), spawning its
        // rolled drops as world item entities on completion.
        let can_act = was_captured && !escape && !screens_active;
        // Voxel raycast (voxel module; dedupe). `RayHit`
        // carries `dist`, which the edit path ignores; call-site
        // guards below are unchanged. Degenerate start-inside
        // normal differs deliberately (see voxel parity tests). Held
        // attack also raycasts in timed modes so the crack overlay
        // tracks the aimed block every frame.
        let hit = if can_act
            && (attack_pressed
                || use_pressed
                || pick_pressed
                || (attack_down
                    && self.gamemode.can_break_blocks()
                    && !self.gamemode.insta_break()))
        {
            crate::voxel::raycast(
                &self.world,
                self.player.eye_pos(),
                self.player.look_dir(),
                self.gamemode.reach(),
            )
        } else {
            None
        };
        // Pick-block (vanilla Creative-only): middle-click while
        // captured copies the raycast target block (id+meta) into
        // the selected slot. Independent of the attack/use chain
        // below (no swing, no edit); in Survival/Adventure/
        // Spectator it is refused inside `apply_pick_block` and
        // logged so live verification can see the press was seen
        // and refused. A successful pick cancels any in-progress
        // eat, like a slot switch (the slot content changed).
        if pick_pressed && can_act {
            let target_state = hit.map(|h| self.world.block(h.pos));
            let target_desc = match target_state {
                Some(state) => {
                    format!("{}:{}", state.id().get(), state.meta())
                }
                None => "none".to_string(),
            };
            let selected = self.inventory.selected;
            if apply_pick_block(&mut self.inventory, selected, target_state, self.gamemode) {
                if mc189_sim::survival::cancel_eating(&mut self.eating) {
                    self.hand.eating = false;
                }
                let slot = self.inventory.slots[self.inventory.selected]
                    .as_ref()
                    .expect("successful pick wrote the selected slot");
                eprintln!(
                    "cascade-pick: slot={} -> name={} id={} meta={} count={} mode={:?} target={}",
                    self.inventory.selected + 1,
                    stack_display_name(slot),
                    slot.id,
                    slot.damage & 0xF,
                    slot.count,
                    self.gamemode,
                    target_desc
                );
            } else {
                eprintln!(
                    "cascade-pick: refused slot={} mode={:?} target={} (pick-block is Creative-only, needs a non-air target)",
                    self.inventory.selected + 1,
                    self.gamemode,
                    target_desc
                );
            }
        }
        // GUI-block dispatch (pure `use_dispatch`): resolved from
        // the raycast hit before the use chain below. Sneak falls
        // through to placement; non-GUI blocks pass through.
        let gui_open_kind = if use_pressed && can_act {
            hit.and_then(|h| {
                let block_id = u16::from(self.world.block(h.pos).id().get());
                match use_dispatch(block_id, sneak) {
                    UseDispatch::Open(kind) => Some((h.pos, kind)),
                    UseDispatch::PassThrough => None,
                }
            })
        } else {
            None
        };
        // Melee entity target: crosshair ray vs animal AABBs
        // (0.1 border) within combat reach (3.0 survival / 6.0
        // creative), winning over the block hit only when strictly
        // closer (vanilla mouseover precedence). Computed while the
        // attack bind is held so timed breaking stays suppressed
        // under an animal across the whole hold, and resolved on
        // the press edge below. Spectators never attack.
        let combat_target =
            if can_act && !self.gamemode.spectator_noclip() && (attack_pressed || attack_down) {
                let pick = pick_animal_combat(
                    &self.animals,
                    &self.animal_ids,
                    self.player.eye_pos(),
                    self.player.look_dir(),
                    combat::entity_reach(self.gamemode),
                    combat::ENTITY_COLLISION_BORDER,
                );
                combat_entity_wins(pick, hit.map(|h| h.dist))
            } else {
                None
            };
        if attack_pressed {
            // Hand swing on attack click (vanilla swings even on a
            // miss); gated on the pre-frame capture like the edit.
            if can_act {
                self.hand.trigger_swing();
            }
            if let Some(target_id) = combat_target {
                let sprinting_now = sprint && w_down && !sneak && !self.sprint_cancelled;
                let _ = self.resolve_melee_hit(target_id, sprinting_now);
            } else if self.gamemode.can_break_blocks() && self.gamemode.insta_break() {
                if let Some(hit) = hit {
                    let broken = self.world.block(hit.pos);
                    let light = [
                        self.world.store.block_light(hit.pos),
                        self.world.store.sky_light(hit.pos),
                    ];
                    if self.world.set_block(hit.pos, BlockState::AIR).is_ok() {
                        self.reprepare_block(hit.pos);
                        clear_te_state(&mut self.world.store, hit.pos);
                        let n = self.particles.spawn_burst(
                            hit.pos,
                            broken,
                            self.renderer.atlas_index(),
                            light,
                        );
                        eprintln!(
                            "cascade-particles: burst pos={:?} block={} count={n} live={} mode=insta-break",
                            hit.pos,
                            broken.id().get(),
                            self.particles.len()
                        );
                    }
                }
            }
        } else if use_pressed && can_act && animal_pick_press.is_some() {
            // Animal interact wins over place/eat:
            // the pick was computed before the tick loop (eat
            // gated on it); on the use edge the picked animal
            // consumes the press whatever the outcome (including
            // `NotApplicable` — a squid/bat click still swings,
            // vanilla-style, and places nothing).
            self.hand.trigger_swing();
            if mc189_sim::survival::cancel_eating(&mut self.eating) {
                self.hand.eating = false;
            }
            let animal_id = animal_pick_press.expect("branch guarded by pick");
            let held = held_item_for_interact(self.tempt_item, &self.inventory);
            let outcome = self.animals.interact(animal_id, held, sneak);
            let note = apply_interact_outcome(
                outcome,
                held,
                self.tempt_item,
                &mut self.inventory,
                &mut self.animal_wool_dropped,
                &mut self.animal_milk_given,
                &mut self.animal_stew_given,
                &mut self.animal_red_mushroom_dropped,
            );
            if self.animals_log {
                eprintln!(
                    "cascade-animals: interact id={animal_id} item={held:?} sneak={sneak} outcome={outcome:?} {note}"
                );
            }
        } else if let Some((pos, kind)) = gui_open_kind {
            // Block activation wins over place/eat (sneak already
            // filtered out by the dispatch): open the container
            // screen instead of placing against the GUI block.
            // (`gui_open_kind` already incorporates the press/gate.)
            if mc189_sim::survival::cancel_eating(&mut self.eating) {
                self.hand.eating = false;
            }
            self.captured = false;
            ctx.send_viewport_cmd(ViewportCommand::CursorGrab(CursorGrab::None));
            ctx.send_viewport_cmd(ViewportCommand::CursorVisible(true));
            self.open_gui_container(pos, kind);
            opened_this_frame = true;
        } else if use_pressed
            && self.gamemode.can_place_blocks()
            && !selected_is_food(&self.inventory)
        {
            // Use bind with a food selected drives eating instead
            // (tick loop above) — no place, no swing. Block slots
            // place with their stored meta (a picked/given
            // block places its picked meta; default slots are
            // meta 0). Block ids are <= 255 by construction
            // (defaults / pick from the world / validated give).
            // Adventure / Spectator deny placement via
            // `can_place_blocks`.
            if can_act {
                self.hand.trigger_swing();
            }
            if let Some(hit) = hit {
                let target = BlockPos::new(
                    hit.pos.x + hit.normal[0],
                    hit.pos.y + hit.normal[1],
                    hit.pos.z + hit.normal[2],
                );
                let (id, meta) = match selected_stack(&self.inventory) {
                    Some(stack) => (stack.id, (stack.damage & 0xF) as u8),
                    None => (0, 0),
                };
                if let Ok(block_id) = u8::try_from(id) {
                    if block_id != 0
                        && (0..256).contains(&target.y)
                        && self.world.is_loaded(target.chunk_pos())
                        && placement_cell_ok(self.world.block(target))
                        && !block_intersects_player(&self.player, target)
                        && self
                            .world
                            .set_block(target, BlockState::new(BlockId(block_id), meta))
                            .is_ok()
                    {
                        self.reprepare_block(target);
                        // A freshly placed block starts with no
                        // tile entity (stale state must not revive).
                        clear_te_state(&mut self.world.store, target);
                    }
                }
            }
        }

        // Timed breaking (`mc189-sim::breaking::tick_breaking`, see
        // `particles::breaking_info_from_registry`). Timed modes
        // only, attack held on a raycast target: pace the tick at
        // the vanilla 20 Hz rate with a frame-dt accumulator,
        // publish `breaking_progress` for the crack overlay below,
        // and on `Completed` break the block, credit the rolled
        // drops to matching hotbar stacks, and spawn the burst.
        // Creative never reaches here (the insta-break edge above
        // handles it, dropping nothing).
        if !can_act {
            // Screens/escape/capture loss cancel any timed break.
            self.breaking_state = None;
            self.breaking_progress = None;
            self.breaking_tick_acc = 0.0;
        } else {
            let breaking_target = if attack_down
                && !use_pressed
                && combat_target.is_none()
                && self.gamemode.can_break_blocks()
                && !self.gamemode.insta_break()
            {
                hit.map(|h| (h.pos, self.world.block(h.pos)))
            } else {
                None
            };
            if breaking_target.is_some() || self.breaking_state.is_some() {
                self.breaking_tick_acc += dt;
                while self.breaking_tick_acc >= TICK_SECS as f32 {
                    self.breaking_tick_acc -= TICK_SECS as f32;
                    let (pos, target_state) = match breaking_target {
                        Some(pair) => pair,
                        None => match self.breaking_state {
                            Some(st) => (st.pos, st.target),
                            None => break,
                        },
                    };
                    let owned_info = particles::breaking_info_from_registry(target_state);
                    let info = owned_info.breaking_info();
                    let input = BreakTickInput {
                        held_attack: breaking_target.is_some(),
                        pos,
                        target: target_state,
                        info: &info,
                        // The held stack resolves by item id only:
                        // default stacks are blocks, foods and eggs,
                        // so this is the bare hand, and no Silk Touch
                        // or Fortune level is ever attached.
                        tool: HeldTool::from_item_id(
                            selected_stack(&self.inventory).map_or(0, |s| s.id),
                        ),
                        gamemode: self.gamemode,
                        // No CanDestroy NBT source exists yet (adventure
                        // stays deny-by-default inside the gate).
                        item_allows_break: false,
                    };
                    match mc189_sim::breaking::tick_breaking(
                        &mut self.breaking_state,
                        &input,
                        &mut self.breaking_rng,
                    ) {
                        BreakEvent::Progress(p) => {
                            // p == 0 is the unbreakable report
                            // (bedrock): no crack overlay for it.
                            if p > 0.0 {
                                self.breaking_progress = Some((pos, p));
                                let state = self.world.block(pos);
                                let light = [
                                    self.world.store.block_light(pos),
                                    self.world.store.sky_light(pos),
                                ];
                                self.particles.spawn_hit_puff(
                                    pos,
                                    state,
                                    self.renderer.atlas_index(),
                                    light,
                                );
                            } else {
                                self.breaking_progress = None;
                            }
                        }
                        BreakEvent::Completed(c) => {
                            self.breaking_progress = None;
                            self.breaking_tick_acc = 0.0;
                            // Contract: verify the world still holds
                            // the completed target before setting air.
                            // The drops were rolled by the tick on
                            // completion, using `breaking_rng`.
                            if self.world.block(c.pos) == c.target {
                                let light = [
                                    self.world.store.block_light(c.pos),
                                    self.world.store.sky_light(c.pos),
                                ];
                                if self.world.set_block(c.pos, BlockState::AIR).is_ok() {
                                    self.reprepare_block(c.pos);
                                    clear_te_state(&mut self.world.store, c.pos);
                                    // Spawn each rolled drop as a world
                                    // item entity at the broken block's
                                    // centre: the shared DropStore owns
                                    // physics, merge, rendering and the
                                    // pickup tick that credits the
                                    // inventory.
                                    let spawn_pos = drop_spawn_pos(c.pos);
                                    let mut spawned = Vec::new();
                                    for drop in &c.drops {
                                        let id = self.animals.spawn_dropped_stack(
                                            spawn_pos,
                                            drop,
                                            max_stack_for_id(drop.id),
                                            &mut self.drop_rng,
                                        );
                                        if id != 0 {
                                            spawned.push(id);
                                        }
                                    }
                                    if !c.drops.is_empty() {
                                        let summary = c
                                            .drops
                                            .iter()
                                            .map(|d| format!("({},{})", d.id, d.count))
                                            .collect::<Vec<_>>()
                                            .join(",");
                                        let ids = spawned
                                            .iter()
                                            .map(|id| id.to_string())
                                            .collect::<Vec<_>>()
                                            .join(",");
                                        eprintln!(
                                            "cascade-drops: pos={:?} block={} drops=[{}] entity_ids=[{}]",
                                            c.pos,
                                            c.target.id().get(),
                                            summary,
                                            ids
                                        );
                                    }
                                    let n = self.particles.spawn_burst(
                                        c.pos,
                                        c.target,
                                        self.renderer.atlas_index(),
                                        light,
                                    );
                                    eprintln!(
                                        "cascade-particles: burst pos={:?} block={} count={n} live={} mode=timed-complete",
                                        c.pos,
                                        c.target.id().get(),
                                        self.particles.len()
                                    );
                                }
                            }
                        }
                        BreakEvent::Idle | BreakEvent::Refused(_) => {
                            self.breaking_progress = None;
                            self.breaking_tick_acc = 0.0;
                        }
                    }
                }
                if breaking_target.is_none() {
                    // Release/idle frame: no dt credit carries into
                    // the next hold.
                    self.breaking_tick_acc = 0.0;
                    self.breaking_progress = None;
                }
            } else {
                self.breaking_progress = None;
                self.breaking_tick_acc = 0.0;
            }
        }

        // Graphics/smooth/mipmap toggles from settings (mutated by
        // last frame's screens draw) re-prepare all prepared chunks.
        // Applied BEFORE the settled check below: on an opts-change
        // frame the reprepares it queues (async pool) must count as
        // pending, or a spurious settled line fires on the old
        // meshes moments before the new ones are even submitted.
        self.apply_render_opts_change();

        // Settled edge (with cumulative totals): emit
        // once when the queues transition non-empty -> empty. Checked
        // after edits too, since `prepare_chunk_now` can dequeue the
        // last pending chunk outside the pump.
        let pending_now = self.stream_pending();
        if self.stream_log && self.stream_was_pending && !pending_now {
            eprintln!(
                "cascade-stream-settled: at_frame={} loaded={} prepared={} vertices_desired={} jobs_total={} stream_ms_total={:.1}",
                self.frame_count,
                self.world.store.len(),
                self.prepared.len(),
                self.desired_vertices(),
                self.probe_jobs_total,
                self.probe_stream_ms_total,
            );
            // Per-chunk vertex dump (env-gated, default off;
            // inert when unset): one additive line per desired chunk
            // at settle so a legacy-vs-budgeted diff names the culprit
            // chunk/layer. Unmeshed desired chunks emit zero counts.
            if std::env::var("CASCADE_STREAM_DEBUG_VERTS").is_ok_and(|v| v == "1") {
                for pos in desired_chunks(self.stream_center, self.stream_radius) {
                    let (solid, cutout_mipped, cutout, translucent) =
                        match self.renderer.chunk_meshes(pos) {
                            Some(m) => (
                                m.solid.vertices.len(),
                                m.cutout_mipped.vertices.len(),
                                m.cutout.vertices.len(),
                                m.translucent.vertices.len(),
                            ),
                            None => (0, 0, 0, 0),
                        };
                    eprintln!(
                        "cascade-stream-verts: center=({},{}) at_frame={} chunk=({},{}) solid={} cutout_mipped={} cutout={} translucent={} total={}",
                        self.stream_center.x,
                        self.stream_center.z,
                        self.frame_count,
                        pos.x,
                        pos.z,
                        solid,
                        cutout_mipped,
                        cutout,
                        translucent,
                        solid + cutout_mipped + cutout + translucent,
                    );
                }
            }
        }
        self.stream_was_pending = pending_now;

        let cam = Camera {
            pos: self.player.eye_pos(),
            yaw: self.player.yaw_degrees(),
            pitch: self.player.pitch.to_degrees(),
            fov: self.settings.fov,
        };
        let mut env = Environment::at_world_time(
            effective_stream_radius(self.settings.render_distance) as u32,
            self.world_time,
        );
        // Eye-in-fluid fog replaces the time-of-day colour/range with
        // vanilla's water/lava values (exponential density encoded as
        // a negative start; see `eye_in_fluid`).
        if let Some(fog) = fluid_fog_at(&self.world, cam.pos) {
            env.fog_color = fog.color;
            env.fog_start = fog.start;
            env.fog_end = fog.end;
        }
        self.last_clear_color = [env.fog_color[0], env.fog_color[1], env.fog_color[2], 1.0];
        // Lightmap sky brightness follows the time of day, but the
        // 16x16 texture only regenerates when the quantized bucket
        // (or the brightness option) actually changed.
        let bucket = lightmap_bucket(sky_state(self.world_time).sun_brightness);
        if lightmap_regen_needed(
            self.lightmap_bucket,
            self.lightmap_brightness_option,
            bucket,
            self.settings.brightness,
        ) {
            self.lightmap_bucket = bucket;
            self.lightmap_brightness_option = self.settings.brightness;
            self.renderer.set_lightmap(&Lightmap16::generate(
                quantized_sky_brightness(bucket),
                self.settings.brightness,
            ));
        }
        self.renderer.begin_frame(&cam, &env);
        // Cloud layer (after sky dome/celestials, before terrain): Fast is
        // an opaque white plane, Fancy blends the clouds texture alpha;
        // both scroll horizontally with world time for wind drift.
        if self.settings.clouds != CloudsMode::Off {
            let screen = ctx.screen_rect();
            let aspect = screen.width() / screen.height();
            let view_proj = cam.view_projection_matrix(aspect as f32);
            let drift = (self.world_time as f32) * 0.0015;
            let offset = [drift % 1.0, (drift * 0.5) % 1.0];
            let alpha = match self.settings.clouds {
                CloudsMode::Fancy => 0.75,
                CloudsMode::Fast => 1.0,
                CloudsMode::Off => 0.0,
            };
            self.renderer
                .draw_clouds(&view_proj, [cam.pos[0] as f32, cam.pos[1] as f32, cam.pos[2] as f32], offset, alpha, true);
        }
        // Two-pass translucent: opaque
        // layers for every prepared chunk first, then the
        // Translucent layer back-to-front by chunk-centre distance
        // to the camera, so water surfaces blend far-to-near
        // instead of insertion order. The opaque pass is
        // layer-major (Solid for all chunks, then CutoutMipped,
        // then Cutout) so per-layer GL state is set up once per
        // pass; within each layer the `prepared` vec order is
        // preserved. Animals/hand draw after both passes, unchanged.
        self.renderer.draw_chunks_opaque_layered(&self.prepared);
        for pos in translucent_order(&self.prepared, cam.pos) {
            self.renderer.draw_chunk_translucent(pos);
        }
        // Animals: meshes are built and drawn here
        // (64-block cull inside `render_states`), after the chunk
        // draws and before the hand draw/`present`. `draw_mesh`
        // rebinds TEXTURE0 per draw, so the following Cutout hand
        // draw samples the block atlas again.
        {
            let _animal_mesh_stats = self.build_animal_meshes(cam.pos);
        }
        // Dropped item entities (break drops, eggs, container
        // overflow): mini block cubes / camera-facing item sprites on
        // the block atlas, one batched CutoutMipped draw.
        let _drop_mesh_stats = self.build_drop_meshes(cam.pos);
        // Crit/death particles on the entity atlas (injected at
        // load), drawn with the animals on the Entity layer.
        if !self.crit_particles.is_empty() {
            if let Some((_, index)) = &self.entity_atlas {
                let mesh = self.crit_particles.build_mesh_for_camera(&cam, index);
                if !mesh.is_empty() {
                    self.renderer.draw_mesh(&mesh, particles::CRIT_LAYER);
                }
            }
        }
        if self.animals_log {
            self.animals_probe_frames += 1;
            if self.animals_probe_frames >= 120 {
                self.animals_probe_frames = 0;
                let pig0 = self
                    .animal_first_pig
                    .and_then(|id| self.animals.get(id))
                    .map(|s| {
                        format!(
                            "[{:.1}, {:.1}, {:.1}]",
                            s.entity.pos[0], s.entity.pos[1], s.entity.pos[2]
                        )
                    })
                    .unwrap_or_else(|| "none".to_string());
                eprintln!(
                    "cascade-animals: n={} tick={} pig0={} kinds={}",
                    self.animals.len(),
                    self.animals.tick_count(),
                    pig0,
                    animal_kind_count_suffix(&self.animals, &self.animal_ids)
                );
            }
        }
        // Block selection highlight (vanilla wireframe around the
        // targeted block). Drawn only while captured with no active
        // screen so the overlay does not leak into menus.
        if self.captured {
            if let Some(hit) = crate::voxel::raycast(
                &self.world,
                self.player.eye_pos(),
                self.player.look_dir(),
                self.gamemode.reach(),
            ) {
                self.renderer.draw_block_highlight(hit.pos);
            }
        }
        // Crack overlay + break particles (Translucent,
        // depth-tested, after chunks/animals, before the hand).
        if let Some((pos, progress)) = self.breaking_progress {
            let mesh =
                particles::build_crack_overlay_mesh(pos, progress, self.renderer.atlas_index());
            if !mesh.is_empty() {
                self.renderer.draw_mesh(&mesh, particles::CRACK_LAYER);
            }
        }
        if !self.particles.is_empty() {
            let mesh = self
                .particles
                .build_mesh_for_camera(&cam, self.renderer.atlas_index());
            if !mesh.is_empty() {
                self.renderer.draw_mesh(&mesh, particles::PARTICLE_LAYER);
            }
        }
        // First-person hand (held item + Steve arm), rebuilt per
        // frame from the eye pose. Depth-tested against the world
        // in this pass (Cutout layer) — no separate hand depth
        // clear, so a wall closer than the hand occludes it.
        // The picked/given block flows through this same path.
        // `hand::held_item_uvs` resolves faces from the block id at
        // meta 0 (its API carries no meta), so a meta-picked block
        // (e.g. wool 35:14) still places its meta but renders the
        // meta-0 faces in hand — documented hand.rs limitation.
        // Barrier (166) has no texture/model in vanilla assets and
        // `texture_name_for(166)` falls back to `missingno`, so the
        // held barrier renders a missingno cube (acceptable edge).
        let held_id = selected_stack(&self.inventory).map_or(0, |s| s.id);
        let held_uvs = if let Ok(block_id) = u8::try_from(held_id) {
            crate::hand::held_item_uvs(block_id, self.renderer.atlas_index())
        } else {
            // Flat item (food): sprite rect on every cube face.
            crate::hand::held_item_uvs_for_item(held_id, self.renderer.atlas_index())
        };
        let hand_mesh = crate::hand::build_hand_mesh(
            self.player.eye_pos(),
            self.player.yaw,
            self.player.pitch,
            &self.hand,
            &held_uvs,
            &crate::hand::arm_uvs(self.renderer.atlas_index()),
        );
        self.renderer.draw_mesh(&hand_mesh, RenderLayer::Cutout);
        // Invert-blend crosshair: glow paints it from an egui_glow
        // callback inside hud::draw; wgpu cannot run glow callbacks,
        // so the Vulkan backend records the same NDC quads with an
        // invert pipeline and the HUD callback is suppressed below.
        let crosshair_visible = self.captured
            && !self.screens.is_open()
            && self.hud_visibility.hud_visible()
            && !self.hud_visibility.debug_visible();
        let wgpu_backend = self.renderer.active_kind() == mc189_render::RendererKind::Vulkan;
        if wgpu_backend && crosshair_visible {
            let screen = ctx.screen_rect();
            let ppp = ctx.pixels_per_point();
            let lay = crate::hud::layout_with_setting(
                screen,
                ppp,
                self.inventory.selected.min(8),
                self.settings.gui_scale.raw(),
            );
            let arms = crate::hud::crosshair_arms(screen.center(), lay.unit);
            self.renderer
                .draw_crosshair(&arms, [screen.width() * ppp, screen.height() * ppp], ppp);
        }
        self.renderer.present();
        // Shared-pass backends (wgpu/Vulkan) hand the frame back as an
        // egui paint callback instead of submitting their own pass:
        // add it on the background layer so the HUD paints over it.
        if let Some(shape) = self.renderer.take_paint_callback(ctx.screen_rect()) {
            ctx.layer_painter(LayerId::new(Order::Background, Id::new("cascade-world")))
                .add(shape);
        }

        // --- HUD (egui paints after our GL draws; crosshair is drawn
        // by hud::draw with invert blending) --------------------------

        let yaw_deg = ((self.player.yaw_degrees() % 360.0) + 360.0) % 360.0;
        let (sel_name, sel_id, sel_meta, sel_count) = match selected_stack(&self.inventory) {
            Some(stack) => (
                stack_display_name(stack),
                stack.id,
                (stack.damage & 0xF) as u8,
                u32::from(stack.count),
            ),
            None => ("<empty>".to_string(), 0, 0, 0),
        };
        let status = format!(
            "Cascade (1.8.9 playable slice)\npos: {:.1} {:.1} {:.1}\nyaw {:.1} pitch {:.1} | fly: {} | mode: {:?}\nblock: {} (id {}, meta {}, slot {}, count {})\nfood: {}/20 sat: {:.1} health: {:.0} eating: {}\nchunks: {} (rd {} r{}) fov {:.0} | fps: {:.0}",
            self.player.pos[0],
            self.player.pos[1],
            self.player.pos[2],
            yaw_deg,
            self.player.pitch.to_degrees(),
            if self.fly { "ON" } else { "OFF" },
            self.gamemode,
            sel_name,
            sel_id,
            sel_meta,
            self.inventory.selected + 1,
            sel_count,
            self.food.food,
            self.food.saturation,
            self.health.health,
            if self.eating.is_some() { "YES" } else { "no" },
            self.world.store.len(),
            self.settings.render_distance,
            self.stream_radius,
            self.settings.fov,
            self.fps,
        );
        // Debug boxes keep their pre-zoom physical size (the egui
        // zoom for GUI scale would otherwise blow them up 2-4x).
        let ui_scale = self.last_gui_zoom.max(1.0);
        self.hud_icons
            .bitmap
            .ensure(ctx, &self.assets_root, "mc189-hud-font");
        // The debug status box is F3-gated (off by default) and
        // suppressed while a screen (pause/options/...) is open: the
        // screen's translucent dim would otherwise show it through.
        if !self.screens.is_open() && self.hud_visibility.debug_visible() {
            hud_box(
                ctx,
                &mut self.hud_icons.bitmap,
                "cascade-hud-status",
                Align2::LEFT_TOP,
                vec2(8.0 / ui_scale, 8.0 / ui_scale),
                &status,
                14.0 / ui_scale,
                150,
                6.0 / ui_scale,
                true,
            );
        }

        // Pose-shot: the click-to-capture overlay is
        // suppressed — it would cover the centred specimen in
        // harness captures (input is ignored in pose mode, so the
        // prompt has no purpose there).
        if !self.captured
            && !self.screens.is_open()
            && self.pose_shot.is_none()
            && self.hud_visibility.hud_visible()
        {
            hud_box(
                ctx,
                &mut self.hud_icons.bitmap,
                "cascade-hud-overlay",
                Align2::CENTER_CENTER,
                vec2(0.0, 0.0),
                "CLICK TO CAPTURE MOUSE\nLeft-click locks the pointer. Esc opens the pause menu.",
                18.0 / ui_scale,
                190,
                12.0 / ui_scale,
                false,
            );
        }

        // Vanilla HUD (hotbar + hearts + hunger + XP; egui paints
        // after the GL draws): over the debug boxes above, still
        // before the cursor-hide word below. XP has no source in
        // this slice yet (level 0). Selected slots past 9 (bricks +
        // foods, scroll-only) clamp to the last HUD slot.
        // Counts are the inventory counts (hud.rs hides <= 1); a
        // Creative give stack carries its real max-stack count.
        let hotbar = hud_hotbar_rows(&self.inventory);
        let mut hotbar_damage = [0u16; 9];
        for (slot, damage) in hotbar_damage.iter_mut().enumerate() {
            if let Some(stack) = self.inventory.slots.get(slot).and_then(|s| s.as_ref()) {
                *damage = stack.damage;
            }
        }
        let hud_state = crate::hud::HudState {
            health: self.health.health,
            hunger: self.food.food.clamp(0, 20) as u32,
            xp_level: 0,
            xp_progress: 0.0,
            selected_slot: self.inventory.selected.min(8),
            hotbar,
            hotbar_damage,
            show_crosshair: crosshair_visible && !wgpu_backend,
            poison: false,
            // Vanilla hides hearts/hunger and the XP strip in
            // Creative/Spectator.
            show_vitals: self.gamemode.hunger_affects(),
            show_xp: self.gamemode.hunger_affects(),
            gui_scale_setting: self.settings.gui_scale.raw(),
            saturation: self.food.saturation,
            armor: std::array::from_fn(|i| self.inventory.armor[i].as_ref().map(|s| s.id)),
            // Air supply/drowning is not modelled yet: full air, and
            // the bubble row shows while the body is in water.
            air: 300,
            max_air: 300,
            underwater: self.player.in_water,
            ..crate::hud::HudState::new()
        };
        crate::hud::draw_with_visibility(
            ctx,
            &hud_state,
            self.hud_visibility,
            &self.assets_root,
            &mut self.hud_icons,
        );
        // Held-item name above the hotbar (vanilla GuiIngame): a 2 s
        // overlay restarted when the selected stack identity changes
        // and faded over its last half second.
        let held_stack = selected_stack(&self.inventory);
        let held_ident = held_stack.map(|s| (s.id, s.damage));
        let held_name = held_stack.map(stack_display_name);
        crate::hud::draw_held_item_name(
            ctx,
            &hud_state,
            held_ident,
            held_name.as_deref().unwrap_or(""),
            self.hud_visibility,
            &self.assets_root,
            &mut self.hud_icons,
        );
        crate::hud::draw_chat(
            ctx,
            &mut self.chat,
            &self.settings.chat,
            &self.assets_root,
            &mut self.hud_icons,
            self.hud_visibility,
            self.settings.gui_scale.raw(),
        );

        // --- Pause/options screens (last, over everything) ----------
        if self.screens.is_open() && !opened_this_frame {
            let was_inventory = self.screens.screen() == UiScreen::Inventory;
            let was_container = matches!(
                self.screens.screen(),
                UiScreen::CraftingTable
                    | UiScreen::Chest
                    | UiScreen::Furnace
                    | UiScreen::Container
                    | UiScreen::Anvil
            );
            let action = if was_inventory {
                let crafting_result = inventory_crafting_result(&self.inventory);
                let creative = self.gamemode == GameMode::Creative;
                let (event, ui_action) = self.screens.draw_with_inventory(
                    ctx,
                    &mut self.settings,
                    &self.assets_root,
                    &self.inventory,
                    crafting_result.as_ref(),
                    creative,
                    &self.creative_entries,
                    &mut self.hud_icons,
                    digit.map(|d| d as u8),
                );
                match event {
                    Some(crate::screens_ui::InventoryUiEvent::Click {
                        mode,
                        button,
                        window_slot,
                        hotbar_key,
                    }) => {
                        if mode != ClickMode::Clone || self.gamemode == GameMode::Creative {
                            if let ClickOutcome::Thrown(stack) = apply_inventory_click(
                                &mut self.inventory,
                                mode,
                                button,
                                window_slot,
                                hotbar_key,
                            ) {
                                eprintln!(
                                    "cascade-drop: threw {}x{} (inventory click)",
                                    stack.count, stack.id
                                );
                            }
                        }
                    }
                    Some(crate::screens_ui::InventoryUiEvent::CreativeGive(stack)) => {
                        give_creative_stack(&mut self.inventory, stack);
                    }
                    Some(crate::screens_ui::InventoryUiEvent::TakeResult)
                        if take_crafting_result(&mut self.inventory) =>
                    {
                        eprintln!("cascade-crafting: took 2x2 result onto cursor");
                    }
                    Some(crate::screens_ui::InventoryUiEvent::TakeResult) => {}
                    None => {}
                }
                ui_action
            } else if was_container && self.open_container.is_some() {
                self.draw_open_container(ctx, digit)
            } else {
                self.screens
                    .draw(ctx, &mut self.settings, &self.assets_root)
            };
            // Persist on any change (slider drags mutate settings
            // without returning an action); Done/BackToGame below
            // save explicitly too, covering close-without-change.
            if self.settings != self.last_saved_settings {
                self.save_settings_now();
            }
            match action {
                Some(UiAction::BackToGame) => {
                    self.save_settings_now();
                    self.captured = true;
                    grab_cursor(ctx);
                }
                Some(UiAction::Done) => {
                    self.save_settings_now();
                    if was_container {
                        // Container close: persist TE state, return
                        // grid contents, stash cursor (inside).
                        self.close_open_container();
                    }
                    if was_inventory {
                        // Esc-close with a carried stack: stash it
                        // into the inventory (vanilla close rule);
                        // any remainder is dropped (logged).
                        if let Some(rest) = stash_cursor_into_inventory(&mut self.inventory) {
                            eprintln!(
                                "cascade-inventory: cursor stack {}x{} did not fit on close; dropped (no item entities in this slice)",
                                rest.id, rest.count
                            );
                        }
                    }
                    if !self.screens.is_open() {
                        self.captured = true;
                        grab_cursor(ctx);
                    }
                }
                Some(UiAction::ToggleFullscreen(on)) => {
                    eprintln!("cascade play: screens ToggleFullscreen({on})");
                    ctx.send_viewport_cmd(ViewportCommand::Fullscreen(on));
                    self.save_settings_now();
                }
                Some(UiAction::LanguageChanged(code)) => {
                    // LangMap inside screens_ui already reloaded;
                    // every screen re-renders in the new locale.
                    eprintln!("cascade play: screens LanguageChanged({code})");
                    self.save_settings_now();
                }
                Some(UiAction::OpenToLan) => {
                    eprintln!(
                        "cascade play: screens OpenToLan (stub: no LAN hosting in this slice)"
                    );
                }
                Some(UiAction::OpenAchievements) => {
                    eprintln!(
                        "cascade play: screens OpenAchievements (stub: no achievements screen in this slice)"
                    );
                }
                Some(UiAction::OpenStats) => {
                    eprintln!(
                        "cascade play: screens OpenStats (stub: no statistics screen in this slice)"
                    );
                }
                Some(UiAction::SaveAndQuitToTitle) => {
                    // Persist the world save (when bound) and the
                    // settings, then flag the root app to swap back
                    // to the title state in this same window (the
                    // root polls the flag after update). Never Close
                    // the viewport here: the window is shared.
                    self.save_world_now();
                    self.save_settings_now();
                    if let Ok(mut flag) = self.quit_to_title.lock() {
                        *flag = true;
                    }
                }
                Some(UiAction::SuperSecretSettings) => {
                    eprintln!("cascade play: screens SuperSecretSettings (stub: no post shaders in this slice)");
                }
                Some(UiAction::OpenResourcePacks) => {
                    eprintln!("cascade play: screens OpenResourcePacks (stub: no resource-pack screen in this slice)");
                }
                Some(
                    UiAction::OpenOptions
                    | UiAction::OpenVideoSettings
                    | UiAction::OpenControls
                    | UiAction::OpenMouseSettings
                    | UiAction::OpenLanguage
                    | UiAction::OpenMusicSounds
                    | UiAction::OpenChatSettings
                    | UiAction::OpenSnooperSettings,
                ) => {
                    // Informational: unified draw already navigated.
                }
                None => {}
            }
        }

        if self.captured {
            // Hide the OS cursor every captured frame, as the LAST word
            // of the pass: egui-winit applies `PlatformOutput.cursor_icon`
            // via `set_cursor_visible` before painting each frame, and
            // re-shows the cursor for any icon other than `None`. A lone
            // `CursorVisible(false)` viewport command is applied only
            // after painting, so it flickered back on every frame (this
            // was the visible-but-"locked" cursor). Running after the
            // HUD widgets also wins over any icon they set on hover.
            ctx.set_cursor_icon(CursorIcon::None);
        }

        // Software frame pacing: with vsync off the swap never
        // waits, so a finite `max_framerate` cap is honoured by
        // sleeping until this frame's deadline (the thread sleeps;
        // it does not spin) before returning to eframe to paint.
        // No-op when vsync waits, when the cap is unlimited, or
        // when this frame already overran its interval.
        let interval = software_frame_interval(self.launch_vsync, self.settings.max_framerate);
        let sleep_for = frame_pacing_sleep(now.elapsed(), interval);
        if !sleep_for.is_zero() {
            std::thread::sleep(sleep_for);
        }
    }
}

/// Run the playable slice (legacy `--play`: generated world, no
/// save persistence). Returns a process exit code: 0 on clean
/// shutdown, 1 if renderer/window creation fails.
pub fn run(seed: i64, gamemode: Option<GameMode>) -> i32 {
    run_root(RootInitial::Play {
        seed,
        gamemode,
        save: None,
    })
}

/// Run the title screen as the initial state (single-window root).
pub fn run_title_root() -> i32 {
    run_root(RootInitial::Title)
}

/// Initial state for the single-window root app.
pub enum RootInitial {
    Title,
    Play {
        seed: i64,
        gamemode: Option<GameMode>,
        save: Option<Box<SaveSession>>,
    },
}

enum RootState {
    Title(Box<crate::title::TitleApp>),
    Play(Box<PlayApp>),
}

/// A state transition queued for the next frame. Swapping inside the
/// frame that still paints the old state would free its egui textures
/// before wgpu submits that frame's command buffer (`Texture with
/// 'egui_texid_Managed(..)' has been destroyed` at Queue::submit);
/// applying the swap at the top of the next update lets the old
/// paint list retire first.
enum RootSwap {
    ToTitle,
    ToPlay(crate::title::SingleplayerLaunch),
}

/// One-window app: title and play are states of a single eframe
/// window. Transitions swap the inner app without closing or
/// recreating the window (or the event loop).
struct RootApp {
    state: RootState,
    graphics: RootGraphics,
    vsync: bool,
    quit_to_title: Arc<Mutex<bool>>,
    pending_swap: Option<RootSwap>,
}

impl RootApp {
    fn new_title(
        ctx: &eframe::egui::Context,
        graphics: RootGraphics,
        vsync: bool,
        quit_to_title: Arc<Mutex<bool>>,
    ) -> Result<Self, mc189_render::RenderError> {
        let title = crate::title::TitleApp::new_with_context(
            ctx,
            graphics.clone(),
            Arc::new(Mutex::new(crate::title::TitleOutcome::Quit)),
            true,
        )?;
        Ok(Self {
            state: RootState::Title(Box::new(title)),
            graphics,
            vsync,
            quit_to_title,
            pending_swap: None,
        })
    }

    fn new_play(
        ctx: &eframe::egui::Context,
        graphics: RootGraphics,
        seed: i64,
        gamemode: Option<GameMode>,
        save: Option<SaveSession>,
        vsync: bool,
        quit_to_title: Arc<Mutex<bool>>,
    ) -> Result<Self, mc189_render::RenderError> {
        let play = PlayApp::new_with_context(
            ctx,
            graphics.clone(),
            seed,
            gamemode,
            save,
            vsync,
            quit_to_title.clone(),
        )?;
        Ok(Self {
            state: RootState::Play(Box::new(play)),
            graphics,
            vsync,
            quit_to_title,
            pending_swap: None,
        })
    }

    fn swap_to_play(
        &mut self,
        ctx: &eframe::egui::Context,
        launch: crate::title::SingleplayerLaunch,
    ) {
        let save = match launch.open_session() {
            Ok(session) => Some(session),
            Err(e) => {
                eprintln!(
                    "cascade play: cannot open world {} ({e}); continuing without a save session",
                    launch.dir.display()
                );
                None
            }
        };
        // Release the title renderer's GL objects before swapping.
        if let RootState::Title(title) = &mut self.state {
            title.destroy_renderer();
        }
        match PlayApp::new_with_context(
            ctx,
            self.graphics.clone(),
            launch.seed,
            None,
            save,
            self.vsync,
            self.quit_to_title.clone(),
        ) {
            Ok(play) => {
                self.state = RootState::Play(Box::new(play));
            }
            Err(e) => {
                eprintln!("cascade play: renderer creation failed: {e}");
                ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
            }
        }
    }

    fn swap_to_title(&mut self, ctx: &eframe::egui::Context) {
        if let RootState::Play(play) = &mut self.state {
            play.renderer.destroy();
        }
        match crate::title::TitleApp::new_with_context(
            ctx,
            self.graphics.clone(),
            Arc::new(Mutex::new(crate::title::TitleOutcome::Quit)),
            true,
        ) {
            Ok(title) => {
                self.state = RootState::Title(Box::new(title));
            }
            Err(e) => {
                eprintln!("cascade title: renderer creation failed: {e}");
                ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
            }
        }
    }
}

impl eframe::App for RootApp {
    fn clear_color(&self, _visuals: &eframe::egui::Visuals) -> [f32; 4] {
        match &self.state {
            RootState::Title(_) => [0.0, 0.0, 0.0, 1.0],
            RootState::Play(play) => play.clear_color(),
        }
    }

    fn update(&mut self, ctx: &eframe::egui::Context, frame: &mut eframe::Frame) {
        // Apply a swap queued last frame before painting anything:
        // the previous frame's paint list (which still referenced the
        // old state's egui textures) has been submitted by now.
        match self.pending_swap.take() {
            Some(RootSwap::ToTitle) => self.swap_to_title(ctx),
            Some(RootSwap::ToPlay(launch)) => self.swap_to_play(ctx, launch),
            None => {}
        }
        match &mut self.state {
            RootState::Title(title) => {
                title.update(ctx, frame);
                if let Some(outcome) = title.take_finished_outcome() {
                    match outcome {
                        crate::title::TitleOutcome::Quit => {
                            ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
                        }
                        crate::title::TitleOutcome::LaunchSingleplayer(launch) => {
                            self.pending_swap = Some(RootSwap::ToPlay(launch));
                        }
                    }
                }
            }
            RootState::Play(play) => {
                play.update(ctx, frame);
                let quit = self
                    .quit_to_title
                    .lock()
                    .map(|mut v| {
                        let q = *v;
                        *v = false;
                        q
                    })
                    .unwrap_or(false);
                if quit {
                    self.pending_swap = Some(RootSwap::ToTitle);
                }
            }
        }
    }
}

fn run_root(initial: RootInitial) -> i32 {
    // Swap interval from the persisted `use_vsync` setting, loaded
    // here because `NativeOptions` is fixed at window creation;
    // `PlayApp::new` loads the same file for in-game use.
    // `CASCADE_VSYNC=0|1` overrides for testing.
    let (launch_settings, _) = load_settings(&default_settings_path());
    let vsync = native_vsync_enabled(
        launch_settings.use_vsync,
        parse_vsync_env(std::env::var("CASCADE_VSYNC").ok().as_deref()),
    );
    let renderer_selection =
        mc189_render::backend::select_renderer_from_env(Some(&launch_settings.renderer));
    if let Some(warning) = renderer_selection.warning() {
        eprintln!("cascade play: {warning}");
    }
    // Backend selection is fixed before the window exists, like vsync:
    // Vulkan needs eframe's wgpu integration at creation time, and an
    // adapter-less machine falls back to OpenGL here - never after the
    // window was created with one integration.
    let vulkan_adapter_available = if renderer_selection.kind == mc189_render::RendererKind::Vulkan
    {
        match mc189_render::vulkan_renderer::probe_vulkan_adapter() {
            Ok(info) => {
                eprintln!(
                    "cascade play: renderer \"vulkan\" adapter \"{}\" ({:?})",
                    info.name, info.device_type
                );
                true
            }
            Err(e) => {
                eprintln!(
                    "cascade play: renderer \"vulkan\" unavailable ({e}); falling back to opengl"
                );
                false
            }
        }
    } else {
        false
    };
    let root_renderer = root_renderer_choice(renderer_selection.kind, vulkan_adapter_available);
    let quit_to_title: Arc<Mutex<bool>> = Arc::new(Mutex::new(false));
    // Initially active/visible, best-effort (see run_inner history):
    // the pre-frame `request_repaint` kick in the app constructors
    // is the load-bearing wake lever on X11.
    let viewport = ViewportBuilder::default()
        .with_title(TITLE)
        .with_app_id("cascade")
        .with_inner_size(vec2(1280.0, 720.0))
        .with_active(true)
        .with_visible(true);
    let options = match root_renderer {
        RootRenderer::Wgpu => {
            let wgpu_options = eframe::egui_wgpu::WgpuConfiguration {
                // The selection named Vulkan: keep eframe from picking
                // the GL backend of wgpu behind our back.
                supported_backends: eframe::wgpu::Backends::VULKAN,
                present_mode: if vsync {
                    eframe::wgpu::PresentMode::AutoVsync
                } else {
                    eframe::wgpu::PresentMode::AutoNoVsync
                },
                ..Default::default()
            };
            eframe::NativeOptions {
                viewport,
                renderer: eframe::Renderer::Wgpu,
                // egui-wgpu only attaches a depth buffer when asked;
                // 32 bits (no stencil) is Depth32Float, exactly the
                // Vulkan backend's pipeline depth format.
                depth_buffer: 32,
                vsync,
                wgpu_options,
                ..Default::default()
            }
        }
        RootRenderer::Glow => eframe::NativeOptions {
            viewport,
            renderer: eframe::Renderer::Glow,
            depth_buffer: 24,
            vsync,
            ..Default::default()
        },
    };
    let flag = quit_to_title.clone();
    let result = eframe::run_native(
        TITLE,
        options,
        Box::new(move |cc| {
            let graphics = match root_renderer {
                RootRenderer::Wgpu => {
                    RootGraphics::Wgpu(cc.wgpu_render_state.clone().ok_or_else(|| {
                        Box::<dyn std::error::Error + Send + Sync>::from("no wgpu render state")
                    })?)
                }
                RootRenderer::Glow => RootGraphics::Glow(cc.gl.clone().ok_or_else(|| {
                    Box::<dyn std::error::Error + Send + Sync>::from("no GL context")
                })?),
            };
            let built = match initial {
                RootInitial::Title => {
                    RootApp::new_title(&cc.egui_ctx, graphics, vsync, flag.clone())
                }
                RootInitial::Play {
                    seed,
                    gamemode,
                    save,
                } => RootApp::new_play(
                    &cc.egui_ctx,
                    graphics,
                    seed,
                    gamemode,
                    save.map(|b| *b),
                    vsync,
                    flag.clone(),
                ),
            };
            built
                .map(|app| Box::new(app) as Box<dyn eframe::App>)
                .map_err(|e| {
                    eprintln!("cascade: app creation failed: {e}");
                    Box::new(e) as Box<dyn std::error::Error + Send + Sync>
                })
        }),
    );
    match result {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("cascade: failed to run: {e}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cp(x: i32, z: i32) -> ChunkPos {
        ChunkPos::new(x, z)
    }

    #[test]
    fn root_renderer_choice_table() {
        use mc189_render::RendererKind::{OpenGl, Vulkan};
        // OpenGL always runs the glow integration, adapter or not.
        assert_eq!(root_renderer_choice(OpenGl, false), RootRenderer::Glow);
        assert_eq!(root_renderer_choice(OpenGl, true), RootRenderer::Glow);
        // Vulkan runs eframe's wgpu integration only when an adapter was
        // found before the window; otherwise it falls back to glow.
        assert_eq!(root_renderer_choice(Vulkan, true), RootRenderer::Wgpu);
        assert_eq!(root_renderer_choice(Vulkan, false), RootRenderer::Glow);
    }

    #[test]
    fn parse_stream_jobs_table() {
        // Input table: None/empty/garbage -> 1, "0" -> 0, 1..=8 as-is,
        // larger -> 8.
        assert_eq!(parse_stream_jobs(None), 1);
        assert_eq!(parse_stream_jobs(Some(String::new())), 1);
        assert_eq!(parse_stream_jobs(Some("abc".to_string())), 1);
        assert_eq!(parse_stream_jobs(Some("-1".to_string())), 1);
        assert_eq!(parse_stream_jobs(Some("0".to_string())), 0);
        assert_eq!(parse_stream_jobs(Some("1".to_string())), 1);
        assert_eq!(parse_stream_jobs(Some("2".to_string())), 2);
        assert_eq!(parse_stream_jobs(Some("8".to_string())), 8);
        assert_eq!(parse_stream_jobs(Some("9".to_string())), 8);
        assert_eq!(parse_stream_jobs(Some("999".to_string())), 8);
    }

    #[test]
    fn async_mesh_env_table() {
        // Default (unset) and any value other than exact "0" enable
        // the pool; only "0" (trimmed) selects the synchronous path.
        assert!(parse_async_mesh_env(None));
        assert!(parse_async_mesh_env(Some("")));
        assert!(parse_async_mesh_env(Some("1")));
        assert!(parse_async_mesh_env(Some("true")));
        assert!(!parse_async_mesh_env(Some("0")));
        assert!(!parse_async_mesh_env(Some(" 0 ")));
    }

    #[test]
    fn mesh_workers_env_table() {
        // Absent / zero / garbage -> 0 (pool default); positives
        // clamp to the pool cap of 4.
        assert_eq!(parse_mesh_workers_env(None), 0);
        assert_eq!(parse_mesh_workers_env(Some("")), 0);
        assert_eq!(parse_mesh_workers_env(Some("abc")), 0);
        assert_eq!(parse_mesh_workers_env(Some("-1")), 0);
        assert_eq!(parse_mesh_workers_env(Some("0")), 0);
        assert_eq!(parse_mesh_workers_env(Some("1")), 1);
        assert_eq!(parse_mesh_workers_env(Some("2")), 2);
        assert_eq!(parse_mesh_workers_env(Some("4")), 4);
        assert_eq!(parse_mesh_workers_env(Some("9")), 4);
        assert_eq!(parse_mesh_workers_env(Some(" 3 ")), 3);
    }

    #[test]
    fn stream_pump_budget_table() {
        let budget = Duration::from_millis(8);
        assert_eq!(STREAM_PUMP_BUDGET, budget);
        // Always progress at least one job, however long it took.
        assert!(!stream_pump_should_stop(
            false,
            0,
            Duration::from_secs(60),
            budget
        ));
        // Under budget after some jobs: keep going.
        assert!(!stream_pump_should_stop(
            false,
            1,
            Duration::from_millis(7),
            budget
        ));
        // At or over budget after some jobs: stop.
        assert!(stream_pump_should_stop(
            false,
            1,
            Duration::from_millis(8),
            budget
        ));
        assert!(stream_pump_should_stop(
            false,
            3,
            Duration::from_millis(250),
            budget
        ));
        // Legacy unlimited (`CASCADE_STREAM_JOBS=0`) never stops
        // on time.
        assert!(!stream_pump_should_stop(
            true,
            0,
            Duration::from_secs(60),
            budget
        ));
        assert!(!stream_pump_should_stop(
            true,
            502,
            Duration::from_secs(60),
            budget
        ));
    }

    #[test]
    fn async_mesh_result_token_staleness() {
        let pos = cp(2, -1);
        let key = MeshJobKey::column(pos);
        let gen1 = GenerationToken { key, generation: 1 };
        let gen2 = GenerationToken { key, generation: 2 };
        let mut in_flight: BTreeMap<MeshJobKey, GenerationToken> = BTreeMap::new();
        // No entry (evicted before submission landed): reject.
        assert!(!take_async_mesh_result(&mut in_flight, gen1));
        in_flight.insert(key, gen1);
        // An edit resubmits: the stored token bumps to gen2, so the
        // pre-edit gen1 result arriving late is stale and must not
        // disturb the gen2 entry.
        in_flight.insert(key, gen2);
        assert!(!take_async_mesh_result(&mut in_flight, gen1));
        assert_eq!(in_flight.get(&key), Some(&gen2));
        // The current generation is accepted exactly once.
        assert!(take_async_mesh_result(&mut in_flight, gen2));
        assert!(!take_async_mesh_result(&mut in_flight, gen2));
        // Eviction removes the entry: a later result for the
        // evicted chunk cannot resurrect it.
        in_flight.insert(key, gen2);
        in_flight.remove(&key);
        assert!(!take_async_mesh_result(&mut in_flight, gen2));
        // A section token never matches a column entry.
        let section = GenerationToken {
            key: MeshJobKey::section(pos, 3),
            generation: 1,
        };
        in_flight.insert(key, gen1);
        assert!(!take_async_mesh_result(&mut in_flight, section));
        assert_eq!(in_flight.get(&key), Some(&gen1));
    }

    #[test]
    fn mesh_requeue_target_table() {
        // A chunk whose async result can never land must converge:
        // loaded+meshed -> reprepare (old mesh stays drawable),
        // loaded+unmeshed -> first prepare, unloaded -> nothing
        // (it re-queues on regeneration, never strand it here).
        assert_eq!(
            mesh_requeue_target(true, true),
            Some(MeshRequeue::Reprepare)
        );
        assert_eq!(mesh_requeue_target(true, false), Some(MeshRequeue::Prepare));
        assert_eq!(mesh_requeue_target(false, true), None);
        assert_eq!(mesh_requeue_target(false, false), None);
    }

    #[test]
    fn native_vsync_mapping_table() {
        // Persisted setting on -> swap waits for refresh.
        assert!(native_vsync_enabled(true, None));
        // Persisted setting off -> swap never waits; a finite cap
        // is then the software pacer's job (tested below), not the
        // swap's.
        assert!(!native_vsync_enabled(false, None));
        // Env override wins over the setting either way.
        assert!(!native_vsync_enabled(true, Some(false)));
        assert!(native_vsync_enabled(false, Some(true)));
    }

    #[test]
    fn software_frame_limiter_table() {
        let sec = Duration::from_secs(1);
        // Vsync off + finite positive cap -> pace at the cap.
        assert_eq!(
            software_frame_interval(false, 10),
            Some(Duration::from_millis(100))
        );
        assert_eq!(software_frame_interval(false, 60), Some(sec / 60));
        assert_eq!(software_frame_interval(false, 120), Some(sec / 120));
        assert_eq!(software_frame_interval(false, 250), Some(sec / 250));
        // Vsync on -> no pacing at any cap (refresh is the cap).
        assert_eq!(software_frame_interval(true, 10), None);
        assert_eq!(software_frame_interval(true, 60), None);
        assert_eq!(software_frame_interval(true, 260), None);
        // Unlimited sentinel and non-positive caps -> no pacing.
        assert_eq!(software_frame_interval(false, 260), None);
        assert_eq!(software_frame_interval(false, 261), None);
        assert_eq!(software_frame_interval(false, 0), None);
        assert_eq!(software_frame_interval(false, -30), None);
        // Sleep decision: remainder only while ahead of deadline.
        let interval = Some(Duration::from_millis(100));
        assert_eq!(
            frame_pacing_sleep(Duration::from_millis(30), interval),
            Duration::from_millis(70)
        );
        assert_eq!(
            frame_pacing_sleep(Duration::from_millis(100), interval),
            Duration::ZERO
        );
        assert_eq!(
            frame_pacing_sleep(Duration::from_millis(250), interval),
            Duration::ZERO
        );
        assert_eq!(
            frame_pacing_sleep(Duration::from_millis(30), None),
            Duration::ZERO
        );
        assert_eq!(
            frame_pacing_sleep(Duration::ZERO, interval),
            Duration::from_millis(100)
        );
    }

    #[test]
    fn partial_settings_without_vsync_key_defaults_on() {
        let dir = std::env::temp_dir().join("cascade-settings-vsync-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        // Absent key: the serde default preserves vsync on (the
        // GameSettings default), it must not flip to off.
        std::fs::write(&path, r#"{"fov": 70}"#).unwrap();
        let (loaded, _) = load_settings(&path);
        assert_eq!(loaded.fov, 70.0);
        assert!(loaded.use_vsync, "absent use_vsync key must keep vsync on");
        // Explicit values still win exactly.
        std::fs::write(&path, r#"{"fov": 70, "use_vsync": false}"#).unwrap();
        let (loaded, _) = load_settings(&path);
        assert!(!loaded.use_vsync);
        std::fs::write(&path, r#"{"fov": 70, "use_vsync": true}"#).unwrap();
        let (loaded, _) = load_settings(&path);
        assert!(loaded.use_vsync);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_vsync_env_table() {
        assert_eq!(parse_vsync_env(None), None);
        assert_eq!(parse_vsync_env(Some("")), None);
        assert_eq!(parse_vsync_env(Some("0")), Some(false));
        assert_eq!(parse_vsync_env(Some("1")), Some(true));
        assert_eq!(parse_vsync_env(Some(" 1 ")), Some(true));
        assert_eq!(parse_vsync_env(Some("2")), None);
        assert_eq!(parse_vsync_env(Some("true")), None);
        assert_eq!(parse_vsync_env(Some("off")), None);
    }

    #[test]
    fn sort_nearest_orders_by_distance_then_dz_dx() {
        // Equal-distance ties break by (dz, dx) ascending.
        let mut q = vec![cp(1, 0), cp(0, 1), cp(-1, 0), cp(0, -1), cp(2, 0)];
        sort_nearest(&mut q, cp(0, 0));
        assert_eq!(q, vec![cp(0, -1), cp(-1, 0), cp(1, 0), cp(0, 1), cp(2, 0)]);
    }

    #[test]
    fn sort_nearest_teleport_coords() {
        // Teleport-scale centres (incl. the walk target (6,3) and a
        // far-away centre) still order purely by the i64 key.
        let mut q = vec![cp(9, 6), cp(6, 3), cp(5, 3), cp(6, 4), cp(3, 3)];
        sort_nearest(&mut q, cp(6, 3));
        assert_eq!(q, vec![cp(6, 3), cp(5, 3), cp(6, 4), cp(3, 3), cp(9, 6)]);

        let mut far = vec![cp(1005, -1020), cp(1000, -1000), cp(999, -1000)];
        sort_nearest(&mut far, cp(1000, -1000));
        assert_eq!(far, vec![cp(1000, -1000), cp(999, -1000), cp(1005, -1020)]);
    }

    #[test]
    fn push_unique_dedups() {
        let mut q = Vec::new();
        assert!(push_unique(&mut q, cp(1, 2)));
        assert!(push_unique(&mut q, cp(3, 4)));
        assert!(!push_unique(&mut q, cp(1, 2)));
        assert_eq!(q, vec![cp(1, 2), cp(3, 4)]);
    }

    #[test]
    fn push_unique_sorted_keeps_nearest_first_and_dedups() {
        let mut q = Vec::new();
        assert!(push_unique_sorted(&mut q, cp(3, 0), cp(0, 0)));
        assert!(push_unique_sorted(&mut q, cp(0, 0), cp(0, 0)));
        assert!(push_unique_sorted(&mut q, cp(1, 0), cp(0, 0)));
        assert!(push_unique_sorted(&mut q, cp(0, -1), cp(0, 0)));
        assert!(!push_unique_sorted(&mut q, cp(1, 0), cp(0, 0)));
        assert_eq!(q, vec![cp(0, 0), cp(0, -1), cp(1, 0), cp(3, 0)]);
    }

    #[test]
    fn desired_chunks_is_7x7_square_around_centre() {
        let desired = desired_chunks(cp(2, -1), LOAD_RADIUS);
        assert_eq!(desired.len(), 49);
        assert!(desired.contains(&cp(2, -1)));
        assert!(desired.contains(&cp(-1, -4)));
        assert!(desired.contains(&cp(5, 2)));
        assert!(!desired.contains(&cp(6, -1)));
        let mut sorted = desired.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), 49);
    }

    #[test]
    fn effective_stream_radius_clamps_and_caps_at_six() {
        // Vanilla range 2..=32, live cap 6 (documented perf cap).
        assert_eq!(effective_stream_radius(2), 2);
        assert_eq!(effective_stream_radius(3), 3);
        assert_eq!(effective_stream_radius(6), 6);
        assert_eq!(effective_stream_radius(12), 6);
        assert_eq!(effective_stream_radius(32), 6);
        assert_eq!(effective_stream_radius(0), 2);
        assert_eq!(effective_stream_radius(999), 6);
        // Radius drives the desired square size.
        assert_eq!(
            desired_chunks(cp(0, 0), effective_stream_radius(2)).len(),
            25
        );
        assert_eq!(
            desired_chunks(cp(0, 0), effective_stream_radius(12)).len(),
            169
        );
    }

    #[test]
    fn sensitivity_multiplier_vanilla_curve() {
        // EntityRenderer: f = v*0.6F + 0.2F; f1 = f*f*f*8.0F.
        assert!((sensitivity_multiplier(0.5) - 1.0).abs() < 1e-6);
        assert!((sensitivity_multiplier(0.0) - 0.064).abs() < 1e-6);
        assert!((sensitivity_multiplier(1.0) - 4.096).abs() < 1e-5);
        // Out-of-range clamps to the endpoints.
        assert!((sensitivity_multiplier(-1.0) - sensitivity_multiplier(0.0)).abs() < 1e-9);
        assert!((sensitivity_multiplier(2.0) - sensitivity_multiplier(1.0)).abs() < 1e-9);
        // Monotonic.
        assert!(sensitivity_multiplier(0.25) < 1.0);
        assert!(sensitivity_multiplier(0.75) > 1.0);
    }

    #[test]
    fn pitch_after_invert_and_clamp() {
        let lim = std::f32::consts::FRAC_PI_2;
        assert!((pitch_after(0.0, 0.3, false) - 0.3).abs() < 1e-9);
        assert!((pitch_after(0.0, 0.3, true) + 0.3).abs() < 1e-9);
        assert!((pitch_after(1.5, 0.3, false) - lim).abs() < 1e-9);
        assert!((pitch_after(-1.5, 0.3, true) + lim).abs() < 1e-9);
    }

    #[test]
    fn bind_down_and_pressed_resolution() {
        let mut snap = InputSnapshot::default();
        snap.keys_down.insert(Key::W);
        snap.keys_pressed.insert(Key::K);
        snap.shift = true;
        snap.buttons_down[0] = true;
        snap.buttons_pressed[1] = true;
        assert!(bind_down(KeyBind::Key(Key::W), &snap));
        assert!(!bind_down(KeyBind::Key(Key::K), &snap));
        assert!(bind_pressed(KeyBind::Key(Key::K), &snap));
        assert!(bind_down(KeyBind::Shift, &snap));
        assert!(!bind_down(KeyBind::Ctrl, &snap));
        assert!(bind_down(KeyBind::Mouse(0), &snap));
        assert!(bind_pressed(KeyBind::Mouse(1), &snap));
        assert!(!bind_pressed(KeyBind::Mouse(0), &snap));
        assert!(!bind_down(KeyBind::Unbound, &snap));
        assert!(!bind_pressed(KeyBind::Unbound, &snap));
        assert!(!bind_down(KeyBind::Mouse(9), &snap));
        // Modifier binds never edge-fire (no key event for Shift/Ctrl alone).
        assert!(!bind_pressed(KeyBind::Shift, &snap));
        assert!(!bind_pressed(KeyBind::Ctrl, &snap));
    }

    #[test]
    fn bind_encode_decode_roundtrip_defaults() {
        for bind in [
            KeyBind::Unbound,
            KeyBind::Shift,
            KeyBind::Ctrl,
            KeyBind::Mouse(0),
            KeyBind::Mouse(2),
            KeyBind::Key(Key::W),
            KeyBind::Key(Key::Space),
            KeyBind::Key(Key::Num1),
            KeyBind::Key(Key::F11),
            KeyBind::Key(Key::Slash),
            KeyBind::Key(Key::ArrowUp),
        ] {
            assert_eq!(decode_bind(&encode_bind(bind)), Some(bind), "{bind:?}");
        }
        assert_eq!(decode_bind("key:K"), Some(KeyBind::Key(Key::K)));
        assert_eq!(decode_bind("garbage"), None);
        assert_eq!(decode_bind("mouse:x"), None);
        assert_eq!(decode_bind("key:NoSuchKey"), None);
    }

    #[test]
    fn gamemode_toggle_cycle_and_rules() {
        assert_eq!(
            gamemode_after_toggle(GameMode::Creative),
            GameMode::Survival
        );
        assert_eq!(
            gamemode_after_toggle(GameMode::Survival),
            GameMode::Creative
        );
        assert_eq!(
            gamemode_after_toggle(GameMode::Adventure),
            GameMode::Creative
        );
        assert_eq!(
            gamemode_after_toggle(GameMode::Spectator),
            GameMode::Creative
        );
        // Rule wiring used by update(): fly/vitals/reach per mode.
        assert!(GameMode::Creative.allows_flight());
        assert!(!GameMode::Survival.allows_flight());
        assert!(!GameMode::Creative.hunger_affects());
        assert!(GameMode::Survival.hunger_affects());
        assert!(GameMode::Adventure.hunger_affects());
        assert!(!GameMode::Spectator.hunger_affects());
        assert_eq!(GameMode::Creative.reach(), 5.0);
        assert_eq!(GameMode::Survival.reach(), 4.5);
        assert!(!GameMode::Adventure.can_break_blocks());
        assert!(!GameMode::Spectator.can_place_blocks());
        assert!(GameMode::Survival.can_break_blocks());
    }

    #[test]
    fn render_opts_and_difficulty_mapping() {
        let mut s = GameSettings::default();
        let opts = render_opts_for(&s);
        assert_eq!(opts.graphics, RenderGraphics::Fancy);
        assert!(opts.smooth_lighting);
        assert_eq!(opts.mipmap_levels, s.mipmap_levels);
        s.graphics = SettingsGraphics::Fast;
        s.smooth_lighting = SmoothLighting::Off;
        s.mipmap_levels = 2;
        let opts = render_opts_for(&s);
        assert_eq!(opts.graphics, RenderGraphics::Fast);
        assert!(!opts.smooth_lighting);
        assert_eq!(opts.mipmap_levels, 2);
        // Minimum smooth lighting maps to on (render opts is a bool).
        s.smooth_lighting = SmoothLighting::Minimum;
        assert!(render_opts_for(&s).smooth_lighting);
        assert_eq!(
            sim_difficulty(SettingsDifficulty::Peaceful),
            Difficulty::Peaceful
        );
        assert_eq!(sim_difficulty(SettingsDifficulty::Easy), Difficulty::Easy);
        assert_eq!(
            sim_difficulty(SettingsDifficulty::Normal),
            Difficulty::Normal
        );
        assert_eq!(sim_difficulty(SettingsDifficulty::Hard), Difficulty::Hard);
    }

    #[test]
    fn settings_path_from_home_table() {
        assert_eq!(
            settings_path_from_home(Some("/home/tester")),
            PathBuf::from("/home/tester/.config/cascade/settings.json")
        );
        assert_eq!(
            settings_path_from_home(None),
            PathBuf::from("cascade-settings.json")
        );
        assert_eq!(
            settings_path_from_home(Some("")),
            PathBuf::from("cascade-settings.json")
        );
        assert_eq!(
            settings_path_from_home(Some("  ")),
            PathBuf::from("cascade-settings.json")
        );
    }

    #[test]
    fn title_settings_save_keeps_brightness_and_absent_gamemode() {
        let dir = std::env::temp_dir().join("cascade-title-settings-test");
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("settings.json");
        let mut settings = GameSettings::default();
        settings.brightness = 0.9;
        assert!(save_title_settings(&path, &settings, None));
        let (loaded, gamemode) = load_settings(&path);
        assert_eq!(loaded.brightness, 0.9);
        assert_eq!(gamemode, None);
        assert!(save_title_settings(
            &path,
            &settings,
            Some(GameMode::Creative)
        ));
        let (loaded, gamemode) = load_settings(&path);
        assert_eq!(loaded.brightness, 0.9);
        assert_eq!(gamemode, Some(GameMode::Creative));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[allow(clippy::field_reassign_with_default)]
    #[test]
    fn settings_file_roundtrip_retains_binds_and_clamps() {
        let dir = std::env::temp_dir().join("cascade-settings-wire-test");
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("settings.json");
        let mut settings = GameSettings::default();
        settings.fov = 95.0;
        settings.render_distance = 4;
        settings.mouse_sensitivity = 0.25;
        settings.invert_mouse_y = true;
        settings.view_bobbing = false;
        settings.keybinds.jump = KeyBind::Key(Key::K);
        settings.keybinds.sprint = KeyBind::Key(Key::R);
        settings.sounds.set(0, 0.5);
        assert!(save_settings_file(&path, &settings, GameMode::Survival));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"jump\": \"key:K\""), "file: {text}");
        assert!(text.contains("\"fov\": 95.0"), "file: {text}");
        let (loaded, gamemode) = load_settings(&path);
        assert_eq!(gamemode, Some(GameMode::Survival));
        assert_eq!(loaded.fov, 95.0);
        assert_eq!(loaded.render_distance, 4);
        assert_eq!(loaded.mouse_sensitivity, 0.25);
        assert!(loaded.invert_mouse_y);
        assert!(!loaded.view_bobbing);
        assert_eq!(loaded.keybinds.jump, KeyBind::Key(Key::K));
        assert_eq!(loaded.keybinds.sprint, KeyBind::Key(Key::R));
        assert_eq!(loaded.keybinds.forward, KeyBind::Key(Key::W));
        assert!((loaded.sounds.master - 0.5).abs() < 1e-6);
        // Clamps on load: out-of-range file values are pulled in.
        std::fs::write(
            &path,
            r#"{"fov": 999.0, "render_distance": 999, "mouse_sensitivity": 9.0, "max_framerate": 9999}"#,
        )
        .unwrap();
        let (loaded, _) = load_settings(&path);
        assert_eq!(loaded.fov, 110.0);
        assert_eq!(loaded.render_distance, 32);
        assert_eq!(loaded.mouse_sensitivity, 1.0);
        assert!(loaded.max_framerate <= 260);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bob_observe_pos_freezes_when_disabled() {
        let pos = [10.0, 64.0, 3.0];
        let anchor = [8.5, 64.0, 8.5];
        assert_eq!(bob_observe_pos(true, pos, anchor), (pos, pos));
        assert_eq!(bob_observe_pos(false, pos, anchor), (anchor, anchor));
    }

    #[test]
    fn neighbours8_excludes_self_covers_all_adjacent() {
        let n = neighbours8(cp(4, -2));
        assert_eq!(n.len(), 8);
        assert!(!n.contains(&cp(4, -2)));
        for expected in [
            cp(3, -3),
            cp(4, -3),
            cp(5, -3),
            cp(3, -2),
            cp(5, -2),
            cp(3, -1),
            cp(4, -1),
            cp(5, -1),
        ] {
            assert!(n.contains(&expected), "missing {expected:?}");
        }
        assert!(n
            .iter()
            .all(|&p| (p.x - 4).abs() <= 1 && (p.z + 2).abs() <= 1));
    }

    #[test]
    fn queues_pending_any_nonempty() {
        assert!(!queues_pending(&[], &[], &[]));
        assert!(queues_pending(&[cp(0, 0)], &[], &[]));
        assert!(queues_pending(&[], &[cp(0, 0)], &[]));
        assert!(queues_pending(&[], &[], &[cp(0, 0)]));
    }

    #[test]
    fn pending_reprepare_retained_across_multi_chunk_teleport() {
        // Regression: a centre jump of Chebyshev > 1 (here
        // (0,0) -> (6,3), distance 6) must not drop pending
        // reprepares. The old clear dropped them, and the
        // rebuild prepare-scan only re-queues *unmeshed* chunks,
        // so an already-meshed stale chunk was stranded forever.
        let mut reprepare = Vec::new();
        for pos in [cp(0, 0), cp(1, 0), cp(-1, 1)] {
            assert!(push_unique_sorted(&mut reprepare, pos, cp(0, 0)));
        }
        // All entries still loaded (predicate true).
        retain_pending_reprepare(&mut reprepare, cp(6, 3), &|_| true);
        // Nothing dropped; re-sorted nearest-first to the new centre.
        assert_eq!(reprepare, vec![cp(1, 0), cp(0, 0), cp(-1, 1)]);
        // Pump-style drain (pop front, as the reprepare branch
        // does) empties it eventually — settle still certifies.
        let mut drained = Vec::new();
        while !reprepare.is_empty() {
            drained.push(reprepare.remove(0));
        }
        assert_eq!(drained, vec![cp(1, 0), cp(0, 0), cp(-1, 1)]);
        assert!(!queues_pending(&[], &[], &reprepare));
    }

    #[test]
    fn pending_reprepare_retain_is_bounded_and_deduped() {
        // Bounded growth: re-running the retain step for successive
        // centres never duplicates or drops entries — the queue
        // stays a deduped subset of the enqueued (loaded-meshed)
        // set, so its length is bounded by that set.
        let mut reprepare = Vec::new();
        assert!(push_unique_sorted(&mut reprepare, cp(3, 3), cp(0, 0)));
        assert!(push_unique_sorted(&mut reprepare, cp(0, 0), cp(0, 0)));
        assert!(!push_unique_sorted(&mut reprepare, cp(3, 3), cp(0, 0)));
        assert!(push_unique_sorted(&mut reprepare, cp(2, 0), cp(0, 0)));
        assert_eq!(reprepare.len(), 3);
        for center in [cp(1, 0), cp(2, 0), cp(3, 3), cp(6, 3), cp(0, 0)] {
            retain_pending_reprepare(&mut reprepare, center, &|_| true);
            assert_eq!(reprepare.len(), 3, "retain at {center:?} changed size");
            let mut deduped = reprepare.clone();
            deduped.sort();
            deduped.dedup();
            assert_eq!(deduped.len(), 3);
        }
        // Back at the origin centre the nearest entry drains first.
        retain_pending_reprepare(&mut reprepare, cp(0, 0), &|_| true);
        assert_eq!(reprepare.first(), Some(&cp(0, 0)));
    }

    #[test]
    fn retain_pending_reprepare_prunes_unloaded_entries() {
        // The `is_loaded` predicate drops
        // entries for evicted/unloaded chunks, keeping the
        // invariant `pending_reprepare ⊆ loaded` after the prune;
        // survivors are re-sorted nearest-first to the new centre.
        let mut reprepare = vec![cp(0, 0), cp(9, 9), cp(1, 0), cp(5, 5)];
        retain_pending_reprepare(&mut reprepare, cp(0, 0), &|p| {
            p == cp(0, 0) || p == cp(1, 0)
        });
        assert_eq!(reprepare, vec![cp(0, 0), cp(1, 0)]);
        assert!(reprepare.iter().all(|&p| p == cp(0, 0) || p == cp(1, 0)));
        // Everything unloaded ⇒ empty queue (settle can certify).
        retain_pending_reprepare(&mut reprepare, cp(0, 0), &|_| false);
        assert!(reprepare.is_empty());
        assert!(!queues_pending(&[], &[], &reprepare));
    }

    #[test]
    fn eviction_candidates_margin_boundary_and_sort() {
        // Chebyshev > radius(3) + margin(2)
        // ⇒ strictly beyond 5 evicts; distance exactly 5 keeps.
        assert_eq!(EVICT_MARGIN, 2, "frozen eviction margin");
        let loaded = [
            cp(6, 0),  // d=6 evict
            cp(5, 0),  // d=5 keep (boundary)
            cp(0, -6), // d=6 evict
            cp(-5, 5), // d=5 keep
            cp(6, 6),  // d=6 evict
            cp(-6, 3), // d=6 evict
            cp(0, 0),  // centre keep
            cp(3, -3), // in desired square keep
        ];
        // Output sorted (x, z) asc regardless of input order.
        assert_eq!(
            eviction_candidates(&loaded, cp(0, 0), 3),
            vec![cp(-6, 3), cp(0, -6), cp(6, 0), cp(6, 6)]
        );
        // Duplicates in the input collapse to one candidate each.
        let dup = [cp(6, 0), cp(6, 0), cp(5, 0)];
        assert_eq!(eviction_candidates(&dup, cp(0, 0), 3), vec![cp(6, 0)]);
    }

    #[test]
    fn eviction_candidates_shrink_and_empty() {
        // Radius shrink (render-distance slider 6 → 2): the old
        // ring beyond 2+2 evicts on the next centre/radius rebuild,
        // while hysteresis keeps the d<=4 ring loaded.
        let loaded = [cp(5, 0), cp(4, 0), cp(0, -5), cp(-4, -4), cp(2, 2)];
        assert_eq!(
            eviction_candidates(&loaded, cp(0, 0), 2),
            vec![cp(0, -5), cp(5, 0)]
        );
        // Nothing loaded / everything near a far centre: no eviction.
        assert!(eviction_candidates(&[], cp(0, 0), 3).is_empty());
        assert!(eviction_candidates(&[cp(100, 100)], cp(100, 100), 3).is_empty());
        // A teleport centre: (0,0) (dx 6) and (-1,1) (dx 7) are
        // beyond margin from (6,3); (1,0) sits exactly at dx 5
        // (radius 3 + margin 2) and is kept by the hysteresis.
        let origin_ring = [cp(0, 0), cp(1, 0), cp(-1, 1)];
        assert_eq!(
            eviction_candidates(&origin_ring, cp(6, 3), 3),
            vec![cp(-1, 1), cp(0, 0)]
        );
        // Negative-centre symmetry (Chebyshev is sign-free).
        assert_eq!(
            eviction_candidates(&[cp(-9, -9), cp(-4, -3)], cp(-3, -3), 3),
            vec![cp(-9, -9)]
        );
    }

    #[test]
    fn translucent_order_back_to_front_ties_and_centre() {
        // Descending chunk-centre (XZ)
        // dist² to the camera; ties by (x, z) ascending.
        assert!(translucent_order(&[], [8.5, 64.0, 8.5]).is_empty());
        // Camera inside chunk (0,0)'s centre column: that chunk
        // (centre (8,8)) is nearest ⇒ drawn last.
        let prepared = [cp(0, 0), cp(2, 0), cp(-1, 0), cp(0, 3)];
        assert_eq!(
            translucent_order(&prepared, [8.5, 64.0, 8.5]),
            vec![cp(0, 3), cp(2, 0), cp(-1, 0), cp(0, 0)]
        );
        // Exact-centre camera (8, 8): the four axis neighbours tie
        // at dist² 256 and order by (x, z) asc; centre chunk last.
        let tie = [cp(1, 0), cp(0, 1), cp(0, 0), cp(-1, 0), cp(0, -1)];
        assert_eq!(
            translucent_order(&tie, [8.0, 64.0, 8.0]),
            vec![cp(-1, 0), cp(0, -1), cp(0, 1), cp(1, 0), cp(0, 0)]
        );
        // Single chunk: identity.
        assert_eq!(
            translucent_order(&[cp(4, -2)], [0.0, 0.0, 0.0]),
            vec![cp(4, -2)]
        );
    }

    #[test]
    fn voidfall_action_table() {
        // Damage band [-32, 0), Respawn
        // below -32; immune modes skip Damage only.
        assert_eq!(voidfall_action(64.0, false), VoidAction::None);
        assert_eq!(voidfall_action(0.0, false), VoidAction::None);
        assert_eq!(voidfall_action(-0.5, false), VoidAction::Damage);
        assert_eq!(voidfall_action(-31.9, false), VoidAction::Damage);
        assert_eq!(voidfall_action(-32.0, false), VoidAction::Damage);
        assert_eq!(voidfall_action(-32.1, false), VoidAction::Respawn);
        assert_eq!(voidfall_action(-1000.0, false), VoidAction::Respawn);
        // Creative/Spectator (damage_immune): no Damage ever,
        // Respawn at/below the fall line still applies.
        assert_eq!(voidfall_action(-0.5, true), VoidAction::None);
        assert_eq!(voidfall_action(-31.9, true), VoidAction::None);
        assert_eq!(voidfall_action(-32.0, true), VoidAction::None);
        assert_eq!(voidfall_action(-32.1, true), VoidAction::Respawn);
        // Degenerate height never triggers the guard.
        assert_eq!(voidfall_action(f64::NAN, false), VoidAction::None);
        assert_eq!(VOID_FALL_Y, -32.0, "frozen void line");
    }

    #[test]
    fn void_damage_is_absolute_and_draws_no_rng() {
        // Zero-draw pin: OutOfWorld is
        // absolute, so `apply_damage` skips the EPF roll and the
        // eat_rng stream is untouched — health drops exactly 4.
        let mut health = HealthState::new(20.0);
        let mut rng = JavaRandom::new(42);
        let seed_before = rng.raw_seed();
        let lost = mc189_sim::survival::apply_damage(
            &mut health,
            4.0,
            &DamageSource::OutOfWorld,
            &DamageContext::default(),
            &mut rng,
        );
        assert_eq!(lost, Some(4.0));
        assert_eq!(health.health, 16.0);
        assert_eq!(rng.raw_seed(), seed_before, "void damage drew RNG");
        // A lethal hit floors at 0 (the guard then respawns).
        let mut doomed = HealthState::new(20.0);
        doomed.health = 3.0;
        let lost = mc189_sim::survival::apply_damage(
            &mut doomed,
            4.0,
            &DamageSource::OutOfWorld,
            &DamageContext::default(),
            &mut rng,
        );
        // `health_lost` is the pre-absorption amount (4.0), not
        // clamped to the remaining 3 HP; health floors at 0.
        assert_eq!(lost, Some(4.0));
        assert_eq!(doomed.health, 0.0);
        assert!(doomed.is_dead());
        assert_eq!(rng.raw_seed(), seed_before, "lethal void damage drew RNG");
    }

    #[test]
    fn fluid_step_applies_writes_and_gates_water_period() {
        // Adapter: a still-water source above
        // air falls one cell on its period tick (tick % 5 == 0) and
        // is inert off-period; writes land through `set_block`
        // (fluid-dirty ⇒ the next snapshot sees new cells).
        let mut world = animal_test_world();
        const WATER_SOURCE: BlockState = BlockState::new(BlockId(9), 0);
        const STONE: BlockState = BlockState::new(BlockId(1), 0);
        // Suspended source at y=67 over the stone floor (top y=63):
        // below (y=66) is air ⇒ falling write on water ticks.
        world
            .set_block(BlockPos::new(8, 67, 8), WATER_SOURCE)
            .unwrap();
        // Off-period: water does nothing.
        let (applied, affected) = fluid_step(&mut world, 1);
        assert_eq!(applied, 0, "tick 1 must be gated for water");
        assert!(affected.is_empty());
        assert_eq!(world.block(BlockPos::new(8, 66, 8)), BlockState::AIR);
        // On-period (tick 0): exactly the falling cell below lands
        // (plus any same-tick sideways/settle writes from the new
        // snapshot rules — assert the down-write at minimum).
        let (applied, affected) = fluid_step(&mut world, 0);
        assert!(applied >= 1, "falling write must apply");
        assert_eq!(
            world.block(BlockPos::new(8, 66, 8)),
            BlockState::new(BlockId(8), 8),
            "below-source cell must become falling water (8, meta 8)"
        );
        assert!(affected.iter().any(|p| p.chunk_pos() == cp(0, 0)));
        // The cache rebuild after the writes sees the new cell.
        assert!(world.fluid_cells().contains(&(8, 66, 8)));
        // Stone sanity: the fixture floor is untouched by fluids.
        assert_eq!(world.block(BlockPos::new(8, 63, 8)), STONE);
    }

    #[test]
    fn fluid_step_drops_writes_into_unloaded_chunks() {
        // Edge contract (fluids.rs caller docs): access reads
        // unloaded neighbours as air, so a source at the loaded
        // edge can emit writes outside; the adapter drops those
        // instead of erroring, and reports no affected chunk.
        let mut world = animal_test_world();
        const WATER_SOURCE: BlockState = BlockState::new(BlockId(9), 0);
        // Source on the east edge column x=15 with stone below
        // (blocked ⇒ sideways flow): the +x write targets x=16 in
        // unloaded chunk (1,0) and must be dropped, while the
        // in-chunk sideways write at x=14 applies.
        world
            .set_block(BlockPos::new(15, 66, 8), BlockState::new(BlockId(1), 0))
            .unwrap();
        world
            .set_block(BlockPos::new(15, 67, 8), WATER_SOURCE)
            .unwrap();
        let (applied, affected) = fluid_step(&mut world, 0);
        assert!(applied >= 1, "in-chunk writes must apply");
        assert_eq!(world.block(BlockPos::new(16, 67, 8)), BlockState::AIR);
        assert!(!world.is_loaded(cp(1, 0)));
        assert!(affected.iter().all(|p| p.chunk_pos() == cp(0, 0)));
    }

    #[test]
    fn flow_demo_basin_placement() {
        // Demo geometry on the flat fixture
        // (surface 64.0 ⇒ gy = 64): floor row gy-1, pillar
        // gy..=gy+2 at (14,*,8), source (9,0) at gy+3; the returned
        // reprepare anchor is a floor cell in chunk (0,0).
        let mut world = animal_test_world();
        let gy = surface_y(&world, 12.5, 8.5) as i32;
        assert_eq!(gy, 64);
        let anchor = place_flow_demo(&mut world, gy);
        assert_eq!(anchor, BlockPos::new(14, 63, 8));
        assert_eq!(anchor.chunk_pos(), cp(0, 0));
        const STONE: BlockState = BlockState::new(BlockId(1), 0);
        for y in 64..=66 {
            assert_eq!(
                world.block(BlockPos::new(14, y, 8)),
                STONE,
                "pillar cell y={y}"
            );
        }
        assert_eq!(
            world.block(BlockPos::new(14, 67, 8)),
            BlockState::new(BlockId(9), 0),
            "demo source must be still water (9,0)"
        );
        // The source is in the fluid cache for the first tick_fluids.
        assert!(world.fluid_cells().contains(&(14, 67, 8)));
    }

    #[test]
    fn walk_script_frames_and_targets() {
        assert_eq!(walk_target_for_frame(180), Some(cp(1, 0)));
        assert_eq!(walk_target_for_frame(420), Some(cp(2, 0)));
        assert_eq!(walk_target_for_frame(660), Some(cp(3, 3)));
        assert_eq!(walk_target_for_frame(900), Some(cp(6, 3)));
        assert_eq!(walk_target_for_frame(0), None);
        assert_eq!(walk_target_for_frame(179), None);
        assert_eq!(walk_target_for_frame(901), None);
    }

    #[test]
    fn walk_height_and_teleport_pos_follow_c4() {
        // Ungenerated target: height 0 -> spawn-fallback height + 2.
        assert_eq!(walk_target_y(0), 74.0);
        assert_eq!(walk_target_y(63), 65.0);
        assert_eq!(walk_target_y(255), 257.0);
        assert_eq!(walk_teleport_pos(cp(6, 3), 0), [104.5, 74.0, 56.5]);
        assert_eq!(walk_teleport_pos(cp(1, 0), 63), [24.5, 65.0, 8.5]);
    }

    #[test]
    fn look_delta_x11_halves_duplicated_motion() {
        // X11 delivered motion is 2.000x the raw counts
        // (slave+master RawMotion copies), so 200 delivered units
        // (100 raw counts) turn 100 * 0.15° = 15° = 0.26179939 rad.
        let (dx, dy) = look_delta(200.0, -200.0, false);
        assert!((dx - std::f32::consts::FRAC_PI_6 / 2.0).abs() < 1e-6);
        assert!((dy + std::f32::consts::FRAC_PI_6 / 2.0).abs() < 1e-6);
        let (dx, dy) = look_delta(2.0, 0.0, false);
        assert!((dx - std::f32::consts::FRAC_PI_6 / 200.0).abs() < 1e-9);
        assert_eq!(dy, 0.0);
    }

    #[test]
    fn look_delta_wayland_unchanged() {
        let (dx, dy) = look_delta(200.0, -200.0, true);
        assert!((dx - std::f32::consts::FRAC_PI_6).abs() < 1e-6);
        assert!((dy + std::f32::consts::FRAC_PI_6).abs() < 1e-6);
        let (dx, dy) = look_delta(1.0, 1.0, true);
        assert!((dx - std::f32::consts::FRAC_PI_6 / 200.0).abs() < 1e-9);
        assert!((dy - std::f32::consts::FRAC_PI_6 / 200.0).abs() < 1e-9);
    }

    #[test]
    fn look_delta_zero_and_unclamped() {
        // Zero motion stays zero on both backends; the helper does not
        // clamp (pitch clamp ±π/2 lives in `pitch_after` at the call site).
        assert_eq!(look_delta(0.0, 0.0, false), (0.0, 0.0));
        assert_eq!(look_delta(0.0, 0.0, true), (0.0, 0.0));
        let (dx, dy) = look_delta(0.0, 100_000.0, false);
        assert_eq!(dx, 0.0);
        assert!((dy - 130.899_69).abs() < 1e-2);
    }

    #[test]
    fn default_inventory_shape_foods_in_main_slots() {
        let mut inv = default_inventory();
        assert_eq!(HOTBAR_DEFAULTS.len(), 14);
        // Hotbar slots 0..9 are blocks (ids fit BlockId), count 1.
        assert!(inv.slots[..10].iter().all(|s| s
            .as_ref()
            .is_some_and(|st| st.id <= u16::from(u8::MAX) && st.damage == 0)));
        // Foods live in main slots 10..12, egg stack at 13.
        assert_eq!(inv.slots[10], Some(ItemStack::new(297, 3, 0)));
        assert_eq!(inv.slots[11], Some(ItemStack::new(260, 1, 0)));
        assert_eq!(inv.slots[12], Some(ItemStack::new(364, 2, 0)));
        assert_eq!(inv.slots[13], Some(ItemStack::new(344, 1, 0)));
        assert_eq!(inv.slots[14], None);
        for idx in [10usize, 11, 12] {
            inv.selected = idx;
            assert!(selected_is_food(&inv), "slot {idx} must be food");
            let stack = inv.slots[idx].as_ref().unwrap();
            assert!(mc189_sim::survival::food_def_for(stack.id, stack.damage).is_some());
        }
        for idx in 0..10 {
            inv.selected = idx;
            assert!(!selected_is_food(&inv), "slot {idx} must not be food");
        }
        inv.selected = 13;
        assert!(!selected_is_food(&inv), "egg slot must not be food");
        inv.selected = 99;
        assert!(!selected_is_food(&inv), "out of range is not food");
        assert_eq!(selected_stack(&inv), None);
    }

    #[test]
    fn pick_block_creative_replaces_selected_slot_id_meta_and_count() {
        let mut inv = default_inventory();
        let target = BlockState::new(BlockId(2), 0);
        assert!(can_pick_block(GameMode::Creative));
        assert!(apply_pick_block(
            &mut inv,
            0,
            Some(target),
            GameMode::Creative
        ));
        assert_eq!(inv.slots[0], Some(ItemStack::new(2, 1, 0)));
        assert_eq!(
            inv.slots[1],
            Some(ItemStack::new(4, 1, 0)),
            "neighbour untouched"
        );
        // Meta preserved; picking over a food slot turns it into a
        // non-food block slot.
        let mut inv = default_inventory();
        let wool = BlockState::new(BlockId(35), 14);
        assert!(apply_pick_block(
            &mut inv,
            12,
            Some(wool),
            GameMode::Creative
        ));
        assert_eq!(inv.slots[12], Some(ItemStack::new(35, 1, 14)));
        inv.selected = 12;
        assert!(!selected_is_food(&inv));
        // HUD row reads the dynamic slot id.
        assert_eq!(
            hud_hotbar_rows(&inv)[0],
            Some((1, 1)),
            "other slots unchanged"
        );
    }

    #[test]
    fn pick_block_refused_outside_creative_and_on_no_target() {
        let target = BlockState::new(BlockId(2), 0);
        for mode in [GameMode::Survival, GameMode::Adventure, GameMode::Spectator] {
            assert!(!can_pick_block(mode), "{mode:?}");
            let mut inv = default_inventory();
            let before = inv.clone();
            assert!(!apply_pick_block(&mut inv, 0, Some(target), mode));
            assert_eq!(inv, before, "{mode:?} must not mutate");
        }
        let mut inv = default_inventory();
        let before = inv.clone();
        assert!(!apply_pick_block(&mut inv, 0, None, GameMode::Creative));
        assert!(!apply_pick_block(
            &mut inv,
            0,
            Some(BlockState::AIR),
            GameMode::Creative
        ));
        assert!(!apply_pick_block(
            &mut inv,
            99,
            Some(target),
            GameMode::Creative
        ));
        assert_eq!(inv, before);
    }

    #[test]
    fn give_block_parse_table_and_apply() {
        // Valid: bare id, id:meta, surrounding whitespace.
        assert_eq!(parse_give_block(None), None);
        assert_eq!(parse_give_block(Some("")), None);
        assert_eq!(parse_give_block(Some("   ")), None);
        assert_eq!(parse_give_block(Some("166")), Some((166, 0)));
        assert_eq!(parse_give_block(Some(" 166 ")), Some((166, 0)));
        assert_eq!(parse_give_block(Some("35:14")), Some((35, 14)));
        assert_eq!(parse_give_block(Some("35:0")), Some((35, 0)));
        assert_eq!(parse_give_block(Some("1:15")), Some((1, 15)));
        assert_eq!(parse_give_block(Some("255")), Some((255, 0)));
        // Invalid: garbage, signed, air, non-block, meta > 15,
        // empty parts, extra colons, overflow.
        for bad in [
            "abc", "-1", "0", "0:0", "256", "99999", "35:16", "35:-1", "35:", ":3", "35:14:2",
            "3.5", "166x",
        ] {
            assert_eq!(parse_give_block(Some(bad)), None, "{bad:?}");
        }
        // Apply: barrier (166, registry-verified) into slot 1.
        let mut inv = default_inventory();
        assert!(apply_give_block(&mut inv, 0, 166, 0));
        assert_eq!(inv.slots[0], Some(ItemStack::new(166, 1, 0)));
        // Refusals mutate nothing.
        let before = inv.clone();
        assert!(!apply_give_block(&mut inv, 0, 0, 0));
        assert!(!apply_give_block(&mut inv, 0, 256, 0));
        assert!(!apply_give_block(&mut inv, 0, 35, 16));
        assert!(!apply_give_block(&mut inv, 99, 35, 0));
        assert_eq!(inv, before);
    }

    #[test]
    fn credit_dropped_item_egg_slot_and_misses() {
        // Default egg stack at storage slot 13 starts at 1; drops
        // merge into it up to the registry cap (16), then spill
        // into the first empty slot.
        let mut inv = default_inventory();
        assert_eq!(inv.slots[13], Some(ItemStack::new(344, 1, 0)));
        assert_eq!(credit_dropped_item(&mut inv, 344, 0, 1), 1);
        assert_eq!(inv.slots[13], Some(ItemStack::new(344, 2, 0)));
        assert_eq!(credit_dropped_item(&mut inv, 344, 0, 20), 20);
        assert_eq!(
            inv.slots[13],
            Some(ItemStack::new(344, 16, 0)),
            "registry egg cap"
        );
        assert_eq!(
            inv.slots[14],
            Some(ItemStack::new(344, 6, 0)),
            "spilled to empty slot"
        );
        // Zero-count drops credit nothing.
        assert_eq!(credit_dropped_item(&mut inv, 344, 0, 0), 0);
        assert_eq!(
            inv.slots[10],
            Some(ItemStack::new(297, 3, 0)),
            "bread untouched"
        );
        // A full inventory credits nothing.
        let mut full = Inventory::new();
        full.slots = std::array::from_fn(|_| Some(ItemStack::new(1, 64, 0)));
        assert_eq!(credit_dropped_item(&mut full, 344, 0, 4), 0);
    }

    #[test]
    fn drop_spawn_pos_is_block_center() {
        assert_eq!(drop_spawn_pos(BlockPos::new(3, 64, -2)), [3.5, 64.5, -1.5]);
        assert_eq!(drop_spawn_pos(BlockPos::new(0, 0, 0)), [0.5, 0.5, 0.5]);
    }

    #[test]
    fn inventory_toggle_action_table() {
        use InventoryToggle::*;
        // Closed + captured + E, no other screen -> open.
        assert_eq!(inventory_toggle_action(false, true, true, false), Open);
        // Open + E -> close (regardless of capture/other screens).
        assert_eq!(inventory_toggle_action(true, true, false, false), Close);
        assert_eq!(inventory_toggle_action(true, true, true, true), Close);
        // No press -> nothing.
        assert_eq!(inventory_toggle_action(false, false, true, false), None);
        assert_eq!(inventory_toggle_action(true, false, false, false), None);
        // Uncaptured (click-to-capture pending) E does not open.
        assert_eq!(inventory_toggle_action(false, true, false, false), None);
        // Another screen open blocks opening.
        assert_eq!(inventory_toggle_action(false, true, true, true), None);
    }

    #[test]
    fn use_dispatch_gui_blocks_open_sneak_places() {
        use GuiBlockKind::*;
        use UseDispatch::*;
        // Plain use on a GUI block opens its screen.
        assert_eq!(use_dispatch(58, false), Open(CraftingTable));
        assert_eq!(use_dispatch(54, false), Open(Chest));
        assert_eq!(use_dispatch(146, false), Open(TrappedChest));
        assert_eq!(use_dispatch(130, false), Open(EnderChest));
        assert_eq!(use_dispatch(61, false), Open(Furnace));
        assert_eq!(use_dispatch(62, false), Open(Furnace));
        assert_eq!(use_dispatch(145, false), Open(Anvil));
        assert_eq!(use_dispatch(116, false), Open(Enchanting));
        assert_eq!(use_dispatch(117, false), Open(Brewing));
        assert_eq!(use_dispatch(138, false), Open(Beacon));
        assert_eq!(use_dispatch(23, false), Open(Dispenser));
        assert_eq!(use_dispatch(158, false), Open(Dropper));
        assert_eq!(use_dispatch(154, false), Open(Hopper));
        // Sneak bypasses activation (place instead) for every GUI block.
        for gui in [
            58u16, 54, 146, 130, 61, 62, 116, 117, 145, 138, 23, 158, 154,
        ] {
            assert_eq!(use_dispatch(gui, true), PassThrough, "block {gui}");
        }
        // Non-GUI blocks always pass through.
        for plain in [0u16, 1, 2, 50, 64, 255] {
            assert_eq!(use_dispatch(plain, false), PassThrough, "block {plain}");
            assert_eq!(use_dispatch(plain, true), PassThrough, "block {plain}");
        }
    }

    #[test]
    fn restricted_click_keeps_brewing_slots_typed() {
        let mut inv = Inventory::new();
        let mut slots: [Option<ItemStack>; 5] = std::array::from_fn(|_| None);
        // Stone is refused by the bottle slot; cursor reverts.
        inv.cursor = Some(ItemStack::new(1, 4, 0));
        restricted_click(
            &mut slots,
            &mut inv,
            ClickMode::Pickup,
            0,
            ContainerSlot::Container(0),
            0,
            brewing_slot_valid,
        );
        assert_eq!(slots[0], None);
        assert_eq!(inv.cursor, Some(ItemStack::new(1, 4, 0)));
        // A potion is accepted (one per bottle slot).
        inv.cursor = Some(ItemStack::new(373, 1, 0));
        restricted_click(
            &mut slots,
            &mut inv,
            ClickMode::Pickup,
            0,
            ContainerSlot::Container(0),
            0,
            brewing_slot_valid,
        );
        assert_eq!(slots[0], Some(ItemStack::new(373, 1, 0)));
        assert_eq!(inv.cursor, None);
        // Blaze powder only into the fuel slot.
        inv.cursor = Some(ItemStack::new(377, 3, 0));
        restricted_click(
            &mut slots,
            &mut inv,
            ClickMode::Pickup,
            0,
            ContainerSlot::Container(1),
            0,
            brewing_slot_valid,
        );
        assert_eq!(slots[1], None);
        restricted_click(
            &mut slots,
            &mut inv,
            ClickMode::Pickup,
            0,
            ContainerSlot::Container(4),
            0,
            brewing_slot_valid,
        );
        assert_eq!(slots[4], Some(ItemStack::new(377, 3, 0)));
    }

    #[test]
    fn restricted_click_beacon_payment_whitelist() {
        let mut inv = Inventory::new();
        let mut slots: [Option<ItemStack>; 1] = [None];
        inv.cursor = Some(ItemStack::new(1, 1, 0));
        restricted_click(
            &mut slots,
            &mut inv,
            ClickMode::Pickup,
            0,
            ContainerSlot::Container(0),
            0,
            beacon_slot_valid,
        );
        assert_eq!(slots[0], None);
        assert_eq!(inv.cursor, Some(ItemStack::new(1, 1, 0)));
        inv.cursor = Some(ItemStack::new(388, 1, 0));
        restricted_click(
            &mut slots,
            &mut inv,
            ClickMode::Pickup,
            0,
            ContainerSlot::Container(0),
            0,
            beacon_slot_valid,
        );
        assert_eq!(slots[0], Some(ItemStack::new(388, 1, 0)));
    }

    #[test]
    fn container_click_pickup_merge_and_quickmove() {
        let mut inv = Inventory::new();
        let mut chest: Vec<Option<ItemStack>> = vec![None; 27];
        // Pickup: move a stack player -> chest slot 0 -> cursor.
        inv.slots[0] = Some(ItemStack::new(260, 5, 0));
        apply_container_click(
            &mut chest,
            &mut inv,
            ClickMode::Pickup,
            0,
            ContainerSlot::PlayerHotbar(0),
            0,
        );
        assert_eq!(inv.cursor, Some(ItemStack::new(260, 5, 0)));
        apply_container_click(
            &mut chest,
            &mut inv,
            ClickMode::Pickup,
            0,
            ContainerSlot::Container(0),
            0,
        );
        assert_eq!(chest[0], Some(ItemStack::new(260, 5, 0)));
        assert_eq!(inv.cursor, None);
        // Right-click place one more apple onto the stack.
        inv.cursor = Some(ItemStack::new(260, 3, 0));
        apply_container_click(
            &mut chest,
            &mut inv,
            ClickMode::Pickup,
            1,
            ContainerSlot::Container(0),
            0,
        );
        assert_eq!(chest[0], Some(ItemStack::new(260, 6, 0)));
        assert_eq!(inv.cursor, Some(ItemStack::new(260, 2, 0)));
        // Shift-click chest -> player (merge into first slot path).
        inv.cursor = None;
        apply_container_click(
            &mut chest,
            &mut inv,
            ClickMode::QuickMove,
            0,
            ContainerSlot::Container(0),
            0,
        );
        assert_eq!(chest[0], None);
        assert_eq!(inv.slots[0], Some(ItemStack::new(260, 6, 0)));
        // Shift-click player -> chest.
        apply_container_click(
            &mut chest,
            &mut inv,
            ClickMode::QuickMove,
            0,
            ContainerSlot::PlayerHotbar(0),
            0,
        );
        assert_eq!(inv.slots[0], None);
        assert_eq!(chest[0], Some(ItemStack::new(260, 6, 0)));
        // Number-key swap with hotbar slot 1.
        inv.slots[1] = Some(ItemStack::new(1, 1, 0));
        apply_container_click(
            &mut chest,
            &mut inv,
            ClickMode::SwapHotbar,
            0,
            ContainerSlot::Container(0),
            1,
        );
        assert_eq!(chest[0], Some(ItemStack::new(1, 1, 0)));
        assert_eq!(inv.slots[1], Some(ItemStack::new(260, 6, 0)));
        // Outside click throws the cursor stack.
        inv.cursor = Some(ItemStack::new(260, 2, 0));
        let outcome = apply_container_click(
            &mut chest,
            &mut inv,
            ClickMode::Pickup,
            0,
            ContainerSlot::Outside,
            0,
        );
        assert_eq!(outcome, ClickOutcome::Thrown(ItemStack::new(260, 2, 0)));
        assert_eq!(inv.cursor, None);
    }

    #[test]
    fn container_click_right_pickup_half_and_incompatible_noop() {
        let mut inv = Inventory::new();
        let mut slots: Vec<Option<ItemStack>> = vec![None; 9];
        slots[0] = Some(ItemStack::new(260, 5, 0));
        // Right pickup takes ceil(5/2) = 3.
        apply_container_click(
            &mut slots,
            &mut inv,
            ClickMode::Pickup,
            1,
            ContainerSlot::Container(0),
            0,
        );
        assert_eq!(inv.cursor, Some(ItemStack::new(260, 3, 0)));
        assert_eq!(slots[0], Some(ItemStack::new(260, 2, 0)));
        // Right-click with an incompatible cursor does nothing.
        inv.cursor = Some(ItemStack::new(1, 4, 0));
        apply_container_click(
            &mut slots,
            &mut inv,
            ClickMode::Pickup,
            1,
            ContainerSlot::Container(0),
            0,
        );
        assert_eq!(slots[0], Some(ItemStack::new(260, 2, 0)));
        assert_eq!(inv.cursor, Some(ItemStack::new(1, 4, 0)));
        // Left-click incompatible swaps.
        apply_container_click(
            &mut slots,
            &mut inv,
            ClickMode::Pickup,
            0,
            ContainerSlot::Container(0),
            0,
        );
        assert_eq!(slots[0], Some(ItemStack::new(1, 4, 0)));
        assert_eq!(inv.cursor, Some(ItemStack::new(260, 2, 0)));
    }

    #[test]
    fn furnace_tick_cook_fuel_out_and_lit_flip() {
        use mc189_sim::inventory::FurnaceState;
        // Quartz ore (153) smelts to quartz (406); blaze powder burns.
        assert_eq!(
            mc189_sim::inventory::smelt_result(153, 0),
            Some((406, 0, 1.0))
        );
        assert_eq!(mc189_sim::inventory::burn_time(377, 0), 1200);
        assert_eq!(furnace_block_id(true), 62);
        assert_eq!(furnace_block_id(false), 61);
        let mut furnace = FurnaceState::new();
        furnace.input = Some(ItemStack::new(15, 1, 0)); // iron ore
        furnace.fuel = Some(ItemStack::new(377, 1, 0)); // blaze powder
        furnace.tick();
        // Lit on the first tick (fuel consumed, burn started).
        assert!(furnace.is_burning());
        assert_eq!(furnace_block_id(furnace.is_burning()), 62);
        assert_eq!(furnace.fuel, None);
        for _ in 0..199 {
            furnace.tick();
        }
        // Cooked in 200 ticks total: iron ingot out, still lit.
        assert_eq!(furnace.result, Some(ItemStack::new(265, 1, 0)));
        assert_eq!(furnace.input, None);
        assert!(furnace.is_burning());
        // Fuel-out decay: burn the remainder with no input; the lit
        // block flips back to 61 once the flame dies.
        for _ in 0..1200 {
            furnace.tick();
        }
        assert!(!furnace.is_burning());
        assert_eq!(furnace_block_id(furnace.is_burning()), 61);
    }

    #[test]
    fn te_store_chest_retains_across_close_reopen() {
        use mc189_sim::tile_entities::{ChestState, TileEntityState};
        use mc189_world::ChunkStorage;
        let mut store = mc189_world::ChunkStore::new();
        store.insert_chunk(mc189_world::Chunk::new(ChunkPos::new(0, 0)));
        let pos = BlockPos::new(8, 64, 8);
        let mut chest = ChestState::new();
        chest.set_slot(0, Some(ItemStack::new(260, 3, 0)));
        chest.set_slot(26, Some(ItemStack::new(15, 1, 0)));
        store_te_state(&mut store, pos, &TileEntityState::Chest(Box::new(chest)));
        // Reopen: load back through the same path the GUI uses.
        match load_te_state(&store, pos) {
            Some(TileEntityState::Chest(loaded)) => {
                assert_eq!(loaded.get_slot(0), Some(&ItemStack::new(260, 3, 0)));
                assert_eq!(loaded.get_slot(26), Some(&ItemStack::new(15, 1, 0)));
            }
            other => panic!("expected chest TE, got {other:?}"),
        }
        // Furnace TE round-trip through the store as well.
        let mut furnace = mc189_sim::inventory::FurnaceState::new();
        furnace.input = Some(ItemStack::new(153, 1, 0));
        furnace.burn_time_left = 42;
        store_te_state(&mut store, pos, &TileEntityState::Furnace(furnace.clone()));
        match load_te_state(&store, pos) {
            Some(TileEntityState::Furnace(loaded)) => assert_eq!(loaded, furnace),
            other => panic!("expected furnace TE, got {other:?}"),
        }
        clear_te_state(&mut store, pos);
        assert!(load_te_state(&store, pos).is_none());
    }

    #[test]
    fn player_2x2_crafting_result_and_take() {
        let mut inv = Inventory::new();
        inv.crafting[0] = Some(ItemStack::new(5, 2, 0));
        inv.crafting[2] = Some(ItemStack::new(5, 1, 1));
        assert_eq!(
            inventory_crafting_result(&inv),
            Some(ItemStack::new(280, 4, 0))
        );
        assert!(take_crafting_result(&mut inv));
        assert_eq!(inv.cursor, Some(ItemStack::new(280, 4, 0)));
        assert_eq!(inv.crafting[0], Some(ItemStack::new(5, 1, 0)));
        assert_eq!(inv.crafting[2], None);
        // One plank remains: vanilla crafts it into a wooden
        // button (143), but the sticks on the cursor cannot merge
        // with it, so the take is refused without consuming.
        assert_eq!(
            inventory_crafting_result(&inv),
            Some(ItemStack::new(143, 1, 0))
        );
        assert!(!take_crafting_result(&mut inv));
        assert_eq!(inv.crafting[0], Some(ItemStack::new(5, 1, 0)));
        assert_eq!(inv.cursor, Some(ItemStack::new(280, 4, 0)));
    }

    #[test]
    fn inventory_click_carry_shift_and_number_swap() {
        let mut inv = default_inventory();
        // Left pickup from hotbar slot 0 (window 36) onto cursor.
        apply_inventory_click(&mut inv, ClickMode::Pickup, 0, 36, 0);
        assert_eq!(inv.cursor, Some(ItemStack::new(1, 1, 0)));
        assert_eq!(inv.slots[0], None);
        // Left place back into the same (now empty) slot.
        apply_inventory_click(&mut inv, ClickMode::Pickup, 0, 36, 0);
        assert_eq!(inv.cursor, None);
        assert_eq!(inv.slots[0], Some(ItemStack::new(1, 1, 0)));
        // Number-key swap: main slot 9 (window 9, bricks) with
        // hotbar key 0 (stone).
        apply_inventory_click(&mut inv, ClickMode::SwapHotbar, 0, 9, 0);
        assert_eq!(inv.slots[9], Some(ItemStack::new(1, 1, 0)));
        assert_eq!(inv.slots[0], Some(ItemStack::new(45, 1, 0)));
        // Shift quick-move: hotbar bricks (window 36) move to the
        // main section first empty slot (14).
        apply_inventory_click(&mut inv, ClickMode::QuickMove, 0, 36, 0);
        assert_eq!(inv.slots[0], None);
        assert_eq!(inv.slots[14], Some(ItemStack::new(45, 1, 0)));
        // Right-click take-half on bread (window 10, count 3):
        // cursor gets 2, slot keeps 1.
        let mut inv = default_inventory();
        apply_inventory_click(&mut inv, ClickMode::Pickup, 1, 10, 0);
        assert_eq!(inv.cursor, Some(ItemStack::new(297, 2, 0)));
        assert_eq!(inv.slots[10], Some(ItemStack::new(297, 1, 0)));
        // Throw one from the selected slot.
        let mut inv = default_inventory();
        assert_eq!(throw_selected_one(&mut inv), Some(ItemStack::new(1, 1, 0)));
        assert_eq!(inv.slots[0], None);
        assert_eq!(throw_selected_one(&mut inv), None);
    }

    #[test]
    fn inventory_close_stashes_cursor_and_reports_remainder() {
        let mut inv = default_inventory();
        inv.cursor = Some(ItemStack::new(344, 5, 0));
        assert_eq!(stash_cursor_into_inventory(&mut inv), None);
        assert_eq!(inv.cursor, None);
        assert_eq!(
            inv.slots[13],
            Some(ItemStack::new(344, 6, 0)),
            "merged into egg stack"
        );
        // Full inventory: remainder returned, cursor cleared.
        let mut full = Inventory::new();
        full.slots = std::array::from_fn(|_| Some(ItemStack::new(1, 64, 0)));
        full.cursor = Some(ItemStack::new(344, 3, 0));
        assert_eq!(
            stash_cursor_into_inventory(&mut full),
            Some(ItemStack::new(344, 3, 0))
        );
        assert_eq!(full.cursor, None);
    }

    #[test]
    fn creative_entries_give_and_crafting_result_display_only() {
        let entries = creative_entries();
        assert!(entries.len() > 300, "registry entries: {}", entries.len());
        assert!(entries.iter().all(|s| s.id != 0 && s.count > 0));
        let one = |id: u16| entries.iter().find(|s| s.id == id).cloned().unwrap();
        assert_eq!(one(344), ItemStack::new(344, 16, 0), "egg full stack");
        assert_eq!(one(276), ItemStack::new(276, 1, 0), "sword stack cap 1");
        assert_eq!(one(1), ItemStack::new(1, 64, 0));
        let mut inv = default_inventory();
        give_creative_stack(&mut inv, one(276));
        assert_eq!(inv.cursor, Some(ItemStack::new(276, 1, 0)));
        // No recipe table is wired: the 2x2 result is display-only.
        inv.crafting[0] = Some(ItemStack::new(17, 1, 0));
        inv.crafting[1] = Some(ItemStack::new(17, 1, 0));
        inv.crafting[2] = Some(ItemStack::new(17, 1, 0));
        inv.crafting[3] = Some(ItemStack::new(17, 1, 0));
        assert_eq!(inventory_crafting_result(&inv), None);
        let before = inv.clone();
        assert!(!take_crafting_result(&mut inv));
        assert_eq!(inv, before);
    }

    #[test]
    fn registry_stack_caps_apply_on_insert() {
        // Diamond swords stack 1 (registry): two credits land as
        // two single stacks in consecutive empty slots.
        let mut inv = default_inventory();
        assert_eq!(credit_dropped_item(&mut inv, 276, 0, 2), 2);
        assert_eq!(inv.slots[14], Some(ItemStack::new(276, 1, 0)));
        assert_eq!(inv.slots[15], Some(ItemStack::new(276, 1, 0)));
    }

    #[test]
    fn block_display_name_registry_anchors() {
        // Registry anchors (id -> registry name) behind the
        // title-cased display names; meta-0 defaults keep their
        // hotbar display names.
        assert_eq!(
            VanillaRegistry::block(BlockId::new(166)).map(|d| d.name),
            Some("barrier")
        );
        assert_eq!(
            VanillaRegistry::block(BlockId::new(90)).map(|d| d.name),
            Some("portal")
        );
        assert_eq!(
            VanillaRegistry::block(BlockId::new(51)).map(|d| d.name),
            Some("fire")
        );
        assert_eq!(block_display_name(2, 0), "Grass Block");
        assert_eq!(block_display_name(1, 0), "Stone");
        assert_eq!(block_display_name(166, 0), "Barrier");
        assert_eq!(block_display_name(90, 0), "Portal");
        assert_eq!(block_display_name(51, 0), "Fire");
        assert_eq!(block_display_name(14, 0), "Gold Ore");
        // Meta variants do not borrow the meta-0 default name.
        assert_eq!(block_display_name(5, 1), "Planks");
        assert_eq!(block_display_name(35, 14), "Wool");
        // Outside the registry table.
        assert_eq!(block_display_name(200, 0), "Block 200");
        assert_eq!(block_display_name(9999, 0), "Block 9999");
        let stack = stack_for_block(BlockState::new(BlockId(166), 0));
        assert_eq!(stack, ItemStack::new(166, 1, 0));
        assert_eq!(stack_display_name(&stack), "Barrier");
    }

    #[test]
    fn starting_food_defaults_and_override() {
        // Vanilla default: full.
        assert_eq!(starting_food(None), FoodState::default());
        assert_eq!(starting_food(Some("")), FoodState::default());
        assert_eq!(starting_food(Some("abc")), FoodState::default());
        assert_eq!(starting_food(Some("21")), FoodState::default());
        assert_eq!(starting_food(Some("-1")), FoodState::default());
        // Valid overrides clamp saturation to the food level.
        let f = starting_food(Some("12"));
        assert_eq!(f.food, 12);
        assert_eq!(f.saturation, 5.0);
        let f = starting_food(Some("3"));
        assert_eq!(f.food, 3);
        assert_eq!(f.saturation, 3.0);
        assert_eq!(starting_food(Some(" 0 ")).food, 0);
    }

    #[test]
    fn cascade_time_parse_and_default() {
        assert_eq!(parse_cascade_time(None), None);
        assert_eq!(parse_cascade_time(Some("")), None);
        assert_eq!(parse_cascade_time(Some("   ")), None);
        assert_eq!(parse_cascade_time(Some("1000")), Some(1000));
        assert_eq!(parse_cascade_time(Some(" 6000 ")), Some(6000));
        assert_eq!(parse_cascade_time(Some("0")), Some(0));
        assert_eq!(parse_cascade_time(Some("24000")), Some(24000));
        for bad in [
            "24001",
            "-1",
            "abc",
            "12.5",
            "99999999999999999999999",
            "1000x",
        ] {
            assert_eq!(parse_cascade_time(Some(bad)), None, "{bad:?}");
        }
        // Default start is the tick-1000 morning plateau.
        assert_eq!(starting_world_time_with_saved(None, None), 1000);
        assert_eq!(starting_world_time_with_saved(Some("junk"), None), 1000);
        assert_eq!(starting_world_time_with_saved(Some("18000"), None), 18000);
        assert_eq!(DEFAULT_WORLD_TIME, 1000);
        // Restore precedence: valid env > saved sidecar > default.
        assert_eq!(starting_world_time_with_saved(None, Some(43210)), 43210);
        assert_eq!(
            starting_world_time_with_saved(Some("6000"), Some(43210)),
            6000
        );
        assert_eq!(
            starting_world_time_with_saved(Some("junk"), Some(43210)),
            43210
        );
        assert_eq!(starting_world_time_with_saved(None, Some(0)), 0);
    }

    #[test]
    fn world_time_advance_is_unbounded_for_moon_phase() {
        assert_eq!(advance_world_time(1000, 1), 1001);
        assert_eq!(advance_world_time(23999, 2), 24001);
        // Crossing a day boundary advances the moon phase (the
        // tick count is never wrapped at 24000 in the app).
        let t = advance_world_time(23999, 1);
        assert_eq!(mc189_render::moon_phase(t), 1);
        assert_eq!(advance_world_time(0, 0), 0);
    }

    #[test]
    fn lightmap_regen_gate_bucket_and_option() {
        // Same bucket + same option: cached, no regeneration.
        assert!(!lightmap_regen_needed(16, 0.5, 16, 0.5));
        assert!(!lightmap_regen_needed(3, 0.0, 3, 0.0));
        // Bucket change (day-cycle) regenerates.
        assert!(lightmap_regen_needed(16, 0.5, 11, 0.5));
        assert!(lightmap_regen_needed(3, 0.5, 16, 0.5));
        // Brightness-option change regenerates even in one bucket.
        assert!(lightmap_regen_needed(16, 0.5, 16, 0.75));
        // The startup bucket for the default tick is full bright.
        let bucket = lightmap_bucket(sky_state(DEFAULT_WORLD_TIME).sun_brightness);
        assert_eq!(bucket, 16);
        assert_eq!(quantized_sky_brightness(bucket), 1.0);
        // Midnight bucket drops to the night floor.
        let night = lightmap_bucket(sky_state(18000).sun_brightness);
        assert_eq!(night, 3);
        assert!(lightmap_regen_needed(bucket, 0.5, night, 0.5));
        // A brightness-only option move regenerates a different
        // lightmap at the same sky bucket.
        let sky = quantized_sky_brightness(bucket);
        let dark = Lightmap16::generate(sky, 0.0);
        let mid = Lightmap16::generate(sky, 0.5);
        let bright = Lightmap16::generate(sky, 1.0);
        assert_ne!(dark.texels, mid.texels);
        assert_ne!(mid.texels, bright.texels);
        assert_eq!(dark.texels, Lightmap16::generate(sky, 0.0).texels);
    }

    #[test]
    fn eye_in_fluid_fog_table() {
        // Above ground: no override, the time-of-day fog stays.
        assert_eq!(eye_in_fluid(EyeFluid::Air), None);
        // Water: vanilla `updateFogColor` colour, GL_EXP density 0.1
        // encoded as start -0.1 with a 99%-opacity far cutoff.
        let water = eye_in_fluid(EyeFluid::Water).unwrap();
        assert_eq!(water.color, [0.02, 0.02, 0.2]);
        assert_eq!((water.start, water.end), (-0.1, 46.0));
        // Lava: orange, density 2.0.
        let lava = eye_in_fluid(EyeFluid::Lava).unwrap();
        assert_eq!(lava.color, [0.6, 0.1, 0.0]);
        assert_eq!((lava.start, lava.end), (-2.0, 2.3));
        // Exponential fade values at the shader level: water is ~63%
        // fogged at 10 blocks, lava ~86% at 1.
        let exp_fog = |d: f32, fog: FluidFog| 1.0 - (fog.start * d).exp();
        assert!((exp_fog(10.0, water) - 0.632).abs() < 0.001);
        assert!((exp_fog(1.0, lava) - 0.865).abs() < 0.001);
    }

    #[test]
    fn eye_fluid_viewpoint_table() {
        // Source water fills its block: the eye block wins at any height.
        assert_eq!(eye_fluid_at((9, 0), 0.99, 0), EyeFluid::Water);
        // Flowing water meta 7 has its surface at y+0.222: below it the
        // eye is in water, above it the block above decides.
        assert_eq!(eye_fluid_at((8, 7), 0.1, 0), EyeFluid::Water);
        assert_eq!(eye_fluid_at((8, 7), 0.5, 0), EyeFluid::Air);
        assert_eq!(eye_fluid_at((8, 7), 0.5, 9), EyeFluid::Water);
        // Meta >= 8 reads as a source (vanilla getLiquidHeightPercent).
        assert_eq!(eye_fluid_at((8, 8), 0.5, 0), EyeFluid::Water);
        // Lava, including an eye above a flowing lava surface.
        assert_eq!(eye_fluid_at((10, 0), 0.5, 0), EyeFluid::Lava);
        assert_eq!(eye_fluid_at((11, 7), 0.9, 0), EyeFluid::Air);
        // Air eye block ignores whatever is above it.
        assert_eq!(eye_fluid_at((0, 0), 0.5, 9), EyeFluid::Air);
    }

    #[test]
    fn eat_completes_after_32_held_ticks_and_decrements() {
        let mut inv = default_inventory();
        inv.selected = 12; // cooked steak
        let mut food = FoodState::new(12, 0.0);
        let mut eating = None;
        let mut rng = JavaRandom::new(42);
        // 31 held ticks: still eating, nothing consumed/applied.
        for t in 0..31 {
            let done = drive_eating_tick(&mut eating, &mut inv, &mut food, &mut rng, true);
            assert!(done.is_none(), "completed early at tick {}", t + 1);
            assert!(eating.is_some(), "eat dropped at tick {}", t + 1);
            assert_eq!(inv.slots[12], Some(ItemStack::new(364, 2, 0)));
            assert_eq!(food.food, 12);
        }
        // 32nd tick: completes, stats applied by tick_eating,
        // stack decremented 2 -> 1.
        let done = drive_eating_tick(&mut eating, &mut inv, &mut food, &mut rng, true)
            .expect("32nd held tick must complete");
        assert_eq!(done.eaten_item, 364);
        assert_eq!(done.heal, 8);
        assert!((done.sat - 12.8).abs() < 1e-4);
        assert_eq!(done.container, None);
        assert!(done.effects.is_empty());
        assert_eq!(done.remaining_count, 1);
        assert!(eating.is_none());
        assert_eq!(inv.slots[12], Some(ItemStack::new(364, 1, 0)));
        assert_eq!(food.food, 20);
        assert!((food.saturation - 12.8).abs() < 1e-4);
    }

    #[test]
    fn eat_refusals_and_cancels() {
        let mut rng = JavaRandom::new(7);

        // Too full (20): refused, nothing changes.
        let mut inv = default_inventory();
        inv.selected = 12;
        let mut food = FoodState::default();
        let mut eating = None;
        assert!(drive_eating_tick(&mut eating, &mut inv, &mut food, &mut rng, true).is_none());
        assert!(eating.is_none());
        assert_eq!(inv.slots[12], Some(ItemStack::new(364, 2, 0)));

        // Empty slot: refused.
        let mut inv = default_inventory();
        inv.selected = 12;
        inv.slots[12] = None;
        let mut food = FoodState::new(10, 0.0);
        let mut eating = None;
        assert!(drive_eating_tick(&mut eating, &mut inv, &mut food, &mut rng, true).is_none());
        assert!(eating.is_none());

        // Non-food slot (stone): refused.
        let mut inv = default_inventory();
        inv.selected = 0;
        let mut eating = None;
        assert!(drive_eating_tick(&mut eating, &mut inv, &mut food, &mut rng, true).is_none());
        assert!(eating.is_none());

        // Release mid-eat cancels: no consumption, no stats.
        let mut inv = default_inventory();
        inv.selected = 12;
        let mut food = FoodState::new(10, 0.0);
        let mut eating = None;
        for _ in 0..10 {
            drive_eating_tick(&mut eating, &mut inv, &mut food, &mut rng, true);
        }
        assert!(eating.is_some());
        assert!(drive_eating_tick(&mut eating, &mut inv, &mut food, &mut rng, false).is_none());
        assert!(eating.is_none());
        assert_eq!(inv.slots[12], Some(ItemStack::new(364, 2, 0)));
        assert_eq!(food.food, 10);

        // Slot switch mid-eat cancels (held-stack mismatch):
        // steak stack untouched, no stats applied.
        let mut inv = default_inventory();
        inv.selected = 12;
        let mut food = FoodState::new(10, 0.0);
        let mut eating = None;
        for _ in 0..10 {
            drive_eating_tick(&mut eating, &mut inv, &mut food, &mut rng, true);
        }
        assert!(eating.is_some());
        inv.selected = 0;
        assert!(drive_eating_tick(&mut eating, &mut inv, &mut food, &mut rng, true).is_none());
        assert!(eating.is_none());
        assert_eq!(inv.slots[12], Some(ItemStack::new(364, 2, 0)));
        assert_eq!(inv.slots[0], Some(ItemStack::new(1, 1, 0)));
        assert_eq!(food.food, 10);

        // Depleting the last item clears the slot and then
        // refuses further eats (apple stack starts at 1).
        let mut inv = default_inventory();
        inv.selected = 11;
        let mut food = FoodState::new(10, 0.0);
        let mut eating = None;
        let mut done = None;
        for _ in 0..32 {
            done = drive_eating_tick(&mut eating, &mut inv, &mut food, &mut rng, true);
        }
        let done = done.expect("apple eat must complete");
        assert_eq!(done.remaining_count, 0);
        assert_eq!(inv.slots[11], None);
        assert_eq!(food.food, 14); // apple heal 4
        assert!(drive_eating_tick(&mut eating, &mut inv, &mut food, &mut rng, true).is_none());
        assert!(eating.is_none());
    }

    #[test]
    fn hud_rows_map_first_nine_slots_with_counts() {
        let mut inv = default_inventory();
        let rows = hud_hotbar_rows(&inv);
        assert_eq!(rows[0], Some((1, 1))); // stone
        assert_eq!(rows[8], Some((20, 1))); // glass
                                            // Empty slot renders blank; count passes through.
        inv.slots[0] = None;
        inv.slots[4] = Some(ItemStack::new(2, 7, 0));
        let rows = hud_hotbar_rows(&inv);
        assert_eq!(rows[0], None);
        assert_eq!(rows[4], Some((2, 7)));
        // Main-inventory slots beyond the hotbar do not appear.
        let mut inv = default_inventory();
        inv.slots[12] = Some(ItemStack::new(364, 9, 0));
        assert_eq!(hud_hotbar_rows(&inv)[8], Some((20, 1)));
        // A picked block in a HUD slot reads its dynamic id.
        let mut picked = default_inventory();
        assert!(apply_pick_block(
            &mut picked,
            0,
            Some(BlockState::new(BlockId(2), 0)),
            GameMode::Creative
        ));
        let rows = hud_hotbar_rows(&picked);
        assert_eq!(rows[0], Some((2, 1))); // grass, was stone
    }

    #[test]
    fn animal_env_flag_and_tempt_item_parse_table() {
        // `env_is_one`: exact "1" only.
        assert!(!env_is_one(None));
        assert!(env_is_one(Some("1".to_string())));
        assert!(!env_is_one(Some("0".to_string())));
        assert!(!env_is_one(Some("true".to_string())));
        assert!(!env_is_one(Some(" 1".to_string())));
        // `parse_tempt_item`: garbage/negative/overflow ⇒ None.
        assert_eq!(parse_tempt_item(None), None);
        assert_eq!(parse_tempt_item(Some("")), None);
        assert_eq!(parse_tempt_item(Some("abc")), None);
        assert_eq!(parse_tempt_item(Some("-1")), None);
        assert_eq!(parse_tempt_item(Some("99999")), None);
        assert_eq!(parse_tempt_item(Some("296")), Some(296));
        assert_eq!(parse_tempt_item(Some(" 295 ")), Some(295));
        assert_eq!(parse_tempt_item(Some("0")), Some(0));
    }

    #[test]
    fn tempt_item_for_override_then_selected_food() {
        let mut inv = default_inventory();
        // Override wins regardless of selection.
        inv.selected = 0;
        assert_eq!(tempt_item_for(Some(296), &inv), Some(296));
        inv.selected = 12;
        assert_eq!(tempt_item_for(Some(295), &inv), Some(295));
        // No override: selected food slot with a stack ⇒ its id.
        inv.selected = 10;
        assert_eq!(tempt_item_for(None, &inv), Some(297)); // bread
        inv.selected = 12;
        assert_eq!(tempt_item_for(None, &inv), Some(364)); // steak
                                                           // Block slot ⇒ None even with a stack.
        inv.selected = 0;
        assert_eq!(tempt_item_for(None, &inv), None);
        // Depleted food slot ⇒ None.
        inv.selected = 10;
        inv.slots[10] = None;
        assert_eq!(tempt_item_for(None, &inv), None);
    }

    /// Hand-built world: chunk (0,0) stone for y < 64, air above
    /// (mirrors voxel.rs test fixtures).
    fn animal_test_world() -> VoxelWorld {
        use mc189_world::{Chunk, ChunkStorage};
        const STONE: BlockState = BlockState::new(BlockId(1), 0);
        let mut chunk = Chunk::new(ChunkPos::new(0, 0));
        for z in 0..16u8 {
            for x in 0..16u8 {
                for y in 0..64u16 {
                    chunk.set(x, y, z, STONE).unwrap();
                }
            }
        }
        let mut world = VoxelWorld::new();
        let _ = world.store.insert_chunk(chunk);
        world
    }

    #[test]
    fn surface_y_first_solid_and_fallback() {
        let world = animal_test_world();
        // Stone top at y=63 ⇒ feet at 64.0 anywhere in the chunk.
        assert_eq!(surface_y(&world, 8.5, 8.5), 64.0);
        assert_eq!(surface_y(&world, 0.0, 0.0), 64.0);
        assert_eq!(surface_y(&world, 15.9, 15.9), 64.0);
        // Unloaded column: no solid cell ⇒ fallback height.
        assert_eq!(surface_y(&world, 100.5, 100.5), ANIMAL_SURFACE_FALLBACK_Y);
        assert_eq!(surface_y(&world, -50.0, 8.5), ANIMAL_SURFACE_FALLBACK_Y);
    }

    #[test]
    fn animal_spawn_plan_shape_and_centre_chunk() {
        assert_eq!(ANIMAL_SPAWNS.len(), 5);
        let kinds: Vec<AnimalKind> = ANIMAL_SPAWNS.iter().map(|(k, _, _)| *k).collect();
        assert_eq!(
            kinds,
            vec![
                AnimalKind::Pig,
                AnimalKind::Sheep,
                AnimalKind::Cow,
                AnimalKind::Chicken,
                AnimalKind::Pig,
            ]
        );
        let babies: Vec<bool> = ANIMAL_SPAWNS.iter().map(|(_, _, b)| *b).collect();
        assert_eq!(babies, vec![false, false, false, false, true]);
        // ±2.5/±5 offsets, all inside the centre chunk from [8.5, 8.5].
        for (_, off, _) in &ANIMAL_SPAWNS {
            assert!(off[0].abs() <= 5.0 && off[1].abs() <= 5.0, "{off:?}");
            assert!((8.5 + off[0]) >= 0.0 && (8.5 + off[0]) < 16.0);
            assert!((8.5 + off[1]) >= 0.0 && (8.5 + off[1]) < 16.0);
        }
        // Yaw helper: facing +z is 0, facing -x (west) is 90.
        assert_eq!(yaw_deg_facing([0.0, 0.0], [0.0, 5.0]), 0.0);
        assert!((yaw_deg_facing([0.0, 0.0], [-5.0, 0.0]) - 90.0).abs() < 1e-4);
        assert!((yaw_deg_facing([0.0, 0.0], [5.0, 0.0]) + 90.0).abs() < 1e-4);
    }

    #[test]
    fn showcase_spawn_installs_schedulers_persistence_and_wanders() {
        let world = animal_test_world();
        let mut animals = AnimalWorld::new(1234);
        let ids = spawn_showcase_animals(&mut animals, &world, [8.5, 64.0, 8.5]);
        assert_eq!(ids.len(), 5);
        assert_eq!(animals.len(), 5);
        for &id in &ids {
            let s = animals.get(id).expect("spawned animal present");
            assert!(
                !s.scheduler.goals.is_empty(),
                "scheduler installed for {id}"
            );
            assert!(
                s.entity.persistence_required,
                "persistent showcase animal {id}"
            );
            assert!(s.entity.is_persistent());
            // Feet on the stone surface (y=64 column top).
            assert_eq!(s.entity.pos[1], 64.0, "animal {id} surface spawn");
        }
        assert!(animals.get(ids[4]).expect("baby pig").is_baby);
        // With schedulers installed the showcase animals actually
        // move within 200 ticks (an empty scheduler would only
        // settle in place). Deterministic: fixed seed above.
        let start: Vec<[f64; 3]> = ids
            .iter()
            .map(|&id| animals.get(id).unwrap().entity.pos)
            .collect();
        for _ in 0..200 {
            let _ = animals.tick_with_input(
                &world,
                AnimalTickInput {
                    player_pos: [8.5, 64.0, 8.5],
                    held_item: None,
                    sneaking: false,
                    walk_bounds: walk_bounds_for_loaded_chunks(&[(0, 0)]),
                },
            );
        }
        assert_eq!(animals.tick_count(), 200);
        let moved = ids.iter().zip(&start).any(|(&id, p0)| {
            let p = animals.get(id).unwrap().entity.pos;
            ((p[0] - p0[0]).powi(2) + (p[2] - p0[2]).powi(2)).sqrt() > 1.0
        });
        assert!(
            moved,
            "at least one showcase animal must wander >1 block in 200 ticks"
        );
    }

    #[test]
    fn showcase_tempt_moves_cow_toward_player_with_wheat() {
        let world = animal_test_world();
        let mut animals = AnimalWorld::new(7);
        let ids = spawn_showcase_animals(&mut animals, &world, [8.5, 64.0, 8.5]);
        let cow = ids[2];
        let player = [8.5, 64.0, 8.5];
        let dist = |a: &AnimalWorld| {
            let p = a.get(cow).unwrap().entity.pos;
            ((p[0] - player[0]).powi(2) + (p[2] - player[2]).powi(2)).sqrt()
        };
        let before = dist(&animals);
        for _ in 0..100 {
            let _ = animals.tick(&world, player, Some(296)); // wheat
        }
        assert!(
            dist(&animals) < before - 0.5,
            "cow must approach the wheat-holding player: {before} -> {}",
            dist(&animals)
        );
    }

    #[test]
    fn build_animal_mesh_counts_hurt_tint_and_baby_scale() {
        use std::collections::BTreeMap;
        let mut rects = BTreeMap::new();
        for name in [
            "entity/pig/pig",
            "entity/sheep/sheep",
            "entity/sheep/sheep_fur",
            "entity/cow/cow",
            "entity/cow/mooshroom",
            "entity/chicken",
        ] {
            rects.insert(name.to_string(), [0u16, 0, 64, 64]);
        }
        let image = AtlasImage {
            width: 256,
            height: 256,
            pixels: vec![0u8; 256 * 256 * 4],
        };
        let index = AtlasIndex {
            rects,
            width: 256,
            height: 256,
            skipped: Vec::new(),
        };
        let base = AnimalRenderState {
            kind: AnimalKind::Pig,
            pos: [0.0, 64.0, 0.0],
            yaw_deg: 0.0,
            walk_phase: 0.0,
            head_yaw: 0.0,
            head_pitch: 0.0,
            is_baby: false,
            hurt_ticks: 0,
            falling: false,
            tick: 0,
            sheared: false,
            // Additions.
            variant: 0,
            markings: 0,
            tamed: false,
            sitting: false,
            angry: false,
            saddled: false,
            armor: 0,
            collar_color: 14,
            hanging: false,
            love_ticks: 0,
            vel_y: 0.0,
            growth_progress: 1.0,
            health_frac: 1.0,
        };
        let adult = build_animal_mesh(&base, &image, &index);
        assert_eq!(adult.vertices.len(), 7 * 24, "pig: 7 parts x 24 verts");
        assert_eq!(adult.indices.len(), 7 * 36);
        // Unhurt shading is grey (r == g == b).
        assert!(adult
            .vertices
            .iter()
            .all(|v| v.color[0] == v.color[1] && v.color[1] == v.color[2]));
        // Hurt: red tint (r > g) on every vertex.
        let hurt = build_animal_mesh(
            &AnimalRenderState {
                hurt_ticks: 5,
                ..base
            },
            &image,
            &index,
        );
        assert!(hurt.vertices.iter().all(|v| v.color[0] > v.color[1]));
        // Baby: newborn (growth_progress 0) ⇒ 0.5 scale, strictly
        // lower top than the adult.
        let baby = build_animal_mesh(
            &AnimalRenderState {
                is_baby: true,
                growth_progress: 0.0,
                ..base
            },
            &image,
            &index,
        );
        let top = |m: &Mesh| m.vertices.iter().map(|v| v.pos[1]).fold(f32::MIN, f32::max);
        assert!(
            top(&baby) < top(&adult),
            "baby top {} < adult top {}",
            top(&baby),
            top(&adult)
        );
        // Sheep sheared vs wool: 6 vs 8 parts.
        let sheep = AnimalRenderState {
            kind: AnimalKind::Sheep,
            ..base
        };
        assert_eq!(
            build_animal_mesh(&sheep, &image, &index).vertices.len(),
            8 * 24
        );
        assert_eq!(
            build_animal_mesh(
                &AnimalRenderState {
                    sheared: true,
                    ..sheep
                },
                &image,
                &index,
            )
            .vertices
            .len(),
            6 * 24
        );
        // Cow 9 parts, chicken 8 parts.
        let cow = AnimalRenderState {
            kind: AnimalKind::Cow,
            ..base
        };
        assert_eq!(
            build_animal_mesh(&cow, &image, &index).vertices.len(),
            9 * 24
        );
        let chicken = AnimalRenderState {
            kind: AnimalKind::Chicken,
            ..base
        };
        assert_eq!(
            build_animal_mesh(&chicken, &image, &index).vertices.len(),
            8 * 24
        );
    }

    /// Full-literal render-state factory for the mesh tests
    /// (adult defaults; callers override the state arms).
    fn render_state_for(kind: AnimalKind) -> AnimalRenderState {
        AnimalRenderState {
            kind,
            pos: [0.0, 64.0, 0.0],
            yaw_deg: 0.0,
            walk_phase: 0.0,
            head_yaw: 0.0,
            head_pitch: 0.0,
            is_baby: false,
            hurt_ticks: 0,
            falling: false,
            tick: 0,
            sheared: false,
            variant: 0,
            markings: 0,
            tamed: false,
            sitting: false,
            angry: false,
            saddled: false,
            armor: 0,
            collar_color: 14,
            hanging: false,
            love_ticks: 0,
            vel_y: 0.0,
            growth_progress: 1.0,
            health_frac: 1.0,
        }
    }

    #[test]
    fn animal_variant_markings_parse_table() {
        assert_eq!(parse_animal_variant(Some("3")), 3);
        assert_eq!(parse_animal_variant(Some(" 6 ")), 6);
        assert_eq!(parse_animal_variant(Some("x")), 0);
        assert_eq!(parse_animal_variant(Some("")), 0);
        assert_eq!(parse_animal_variant(Some("-1")), 0);
        assert_eq!(parse_animal_variant(Some("999")), 0);
        assert_eq!(parse_animal_variant(None), 0);
        assert_eq!(parse_animal_markings(Some("4")), 4);
        assert_eq!(parse_animal_markings(Some("9")), 4, "markings clamped");
        assert_eq!(parse_animal_markings(Some("nope")), 0);
    }

    #[test]
    fn animal2_spawn_plan_shape_variants_and_clamps() {
        let plan = animal2_spawn_plan(9, 9, false);
        let kinds: Vec<AnimalKind> = plan.iter().map(|e| e.kind).collect();
        assert_eq!(
            kinds,
            vec![
                AnimalKind::Rabbit,
                AnimalKind::Rabbit,
                AnimalKind::Horse,
                AnimalKind::Donkey,
                AnimalKind::Wolf,
                AnimalKind::Ocelot,
                AnimalKind::Squid,
                AnimalKind::Bat,
            ]
        );
        let babies: Vec<bool> = plan.iter().map(|e| e.baby).collect();
        assert_eq!(
            babies,
            vec![false, true, false, false, false, false, false, false]
        );
        // Horse coat/markings clamped; rabbit skins brown/white.
        assert_eq!(plan[2].variant, 6);
        assert_eq!(plan[2].markings, 4);
        assert_eq!(plan[3].markings, 4);
        assert_eq!(plan[0].variant, 0);
        assert_eq!(plan[1].variant, 1);
        assert!(plan.iter().all(|e| !e.tamed), "no tame-flagged spawns");
        // Bat is the only lifted spawn; every offset stays in the
        // centre chunk from [8.5, 8.5] like the plan.
        assert_eq!(plan[7].y_offset, 6.0);
        assert!(plan[..7].iter().all(|e| e.y_offset == 0.0));
        for e in &plan {
            assert!(e.offset[0].abs() <= 5.0 && e.offset[1].abs() <= 5.0);
            assert!((8.5 + e.offset[0]) >= 0.0 && (8.5 + e.offset[0]) < 16.0);
            assert!((8.5 + e.offset[1]) >= 0.0 && (8.5 + e.offset[1]) < 16.0);
        }
        // Killer bunny flips only the adult rabbit to variant 7.
        let killer = animal2_spawn_plan(0, 0, true);
        assert_eq!(killer[0].variant, 7);
        assert_eq!(killer[1].variant, 1);
    }

    #[test]
    fn showcase2_spawn_installs_schedulers_persistence_named_and_bat_height() {
        let world = animal_test_world();
        let mut animals = AnimalWorld::new(99);
        // Variant/markings arrive clamped-by-plan (9 -> 6/4).
        let ids = spawn_showcase_animals2(&mut animals, &world, [8.5, 64.0, 8.5], 9, 9, true);
        assert_eq!(ids.len(), 8);
        assert_eq!(animals.len(), 8);
        for &id in &ids {
            let s = animals.get(id).expect("spawned animal present");
            assert!(
                !s.scheduler.goals.is_empty(),
                "scheduler installed for {id}"
            );
            assert!(s.entity.persistence_required, "persistent showcase2 {id}");
            assert_eq!(s.entity.pos[1] % 1.0, 0.0, "surface-aligned spawn {id}");
        }
        let adult_rabbit = animals.get(ids[0]).unwrap();
        assert_eq!(adult_rabbit.variant, 7);
        assert!(adult_rabbit.entity.named, "killer bunny gate");
        let baby_rabbit = animals.get(ids[1]).unwrap();
        assert!(baby_rabbit.is_baby && baby_rabbit.variant == 1);
        assert!(!baby_rabbit.entity.named);
        let horse = animals.get(ids[2]).unwrap();
        assert_eq!((horse.variant, horse.markings), (6, 4));
        // Bat spawns 6 above the stone surface (feet y=64 there).
        assert_eq!(animals.get(ids[7]).unwrap().entity.pos[1], 70.0);
        // Non-killer run: adult rabbit is plain brown + unnamed.
        let mut plain = AnimalWorld::new(5);
        let plain_ids = spawn_showcase_animals2(&mut plain, &world, [8.5, 64.0, 8.5], 0, 0, false);
        let plain_rabbit = plain.get(plain_ids[0]).unwrap();
        assert_eq!(plain_rabbit.variant, 0);
        assert!(!plain_rabbit.entity.named);
    }

    #[test]
    fn held_item_for_interact_table() {
        let mut inv = default_inventory();
        // Override wins even on an empty slot.
        inv.selected = 11;
        assert_eq!(held_item_for_interact(Some(352), &inv), Some(352));
        // Block slot reports its block id.
        inv.selected = 0;
        assert_eq!(held_item_for_interact(None, &inv), Some(1));
        // Food slot reports its food id.
        inv.selected = 11;
        assert_eq!(held_item_for_interact(None, &inv), Some(260));
        // Empty slot = empty hand.
        inv.slots[11] = None;
        assert_eq!(held_item_for_interact(None, &inv), None);
    }

    #[test]
    fn apply_interact_outcome_consume_milk_shear_rules() {
        let (mut wool, mut milk, mut stew, mut red_mushroom) = (0u32, 0u32, 0u32, 0u32);
        // Consume decrements the matching selected stack (apple slot 11).
        let mut inv = default_inventory();
        inv.selected = 11;
        let note = apply_interact_outcome(
            InteractOutcome::FedLove { consume: true },
            Some(260),
            None,
            &mut inv,
            &mut wool,
            &mut milk,
            &mut stew,
            &mut red_mushroom,
        );
        assert_eq!(inv.slots[11], None);
        assert!(note.is_empty());
        // Override mode never decrements (debug item is infinite).
        let mut inv = default_inventory();
        inv.selected = 11;
        apply_interact_outcome(
            InteractOutcome::TameRoll {
                success: false,
                consume: true,
            },
            Some(352),
            Some(352),
            &mut inv,
            &mut wool,
            &mut milk,
            &mut stew,
            &mut red_mushroom,
        );
        assert_eq!(inv.slots[11], Some(ItemStack::new(260, 1, 0)));
        // Slot-id mismatch never decrements.
        apply_interact_outcome(
            InteractOutcome::FedLove { consume: true },
            Some(296),
            None,
            &mut inv,
            &mut wool,
            &mut milk,
            &mut stew,
            &mut red_mushroom,
        );
        assert_eq!(inv.slots[11], Some(ItemStack::new(260, 1, 0)));
        // Milked: selected bucket (325) consumes and a milk bucket
        // (335) is inserted, counted + logged.
        let mut inv = default_inventory();
        inv.selected = 0;
        inv.slots[0] = Some(ItemStack::new(325, 1, 0));
        let note = apply_interact_outcome(
            InteractOutcome::Milked,
            Some(325),
            None,
            &mut inv,
            &mut wool,
            &mut milk,
            &mut stew,
            &mut red_mushroom,
        );
        assert_eq!(inv.slots[0], Some(ItemStack::new(335, 1, 0)));
        assert_eq!(milk, 1);
        assert!(note.contains("gives=335(milk_bucket)"), "{note}");
        // Sheared: wool inserted into the first empty slot, no consume.
        let note = apply_interact_outcome(
            InteractOutcome::Sheared { consume: false },
            Some(359),
            None,
            &mut inv,
            &mut wool,
            &mut milk,
            &mut stew,
            &mut red_mushroom,
        );
        assert_eq!(wool, 1);
        assert_eq!(inv.slots[14], Some(ItemStack::new(35, 1, 0)));
        assert!(note.contains("gives=35(wool)"), "{note}");
        assert!(!note.contains("dropped"), "{note}");
        // Stewed: the bowl id is not the selected slot id, so the
        // consume rule cannot decrement here (slot mismatch);
        // the stew give is inserted + logged regardless.
        // With the tempt override the debug bowl is never spent.
        assert!(outcome_consumes(InteractOutcome::Stewed { consume: true }));
        let note = apply_interact_outcome(
            InteractOutcome::Stewed { consume: true },
            Some(320),
            Some(320),
            &mut inv,
            &mut wool,
            &mut milk,
            &mut stew,
            &mut red_mushroom,
        );
        assert_eq!(stew, 1);
        assert_eq!(inv.slots[0], Some(ItemStack::new(335, 1, 0)));
        assert_eq!(inv.slots[15], Some(ItemStack::new(282, 1, 0)));
        assert!(note.contains("gives=282(mushroom_stew)"), "{note}");
        // MooshroomSheared: 5 red mushrooms per shear, repeatable
        // (sim keeps it a mooshroom). Stacks merge up to the cap.
        assert!(!outcome_consumes(InteractOutcome::MooshroomSheared {
            consume: false
        }));
        for _ in 0..2 {
            let note = apply_interact_outcome(
                InteractOutcome::MooshroomSheared { consume: false },
                Some(359),
                None,
                &mut inv,
                &mut wool,
                &mut milk,
                &mut stew,
                &mut red_mushroom,
            );
            assert!(note.contains("gives=40(red_mushroom)x5"), "{note}");
            assert!(!note.contains("dropped"), "{note}");
        }
        assert_eq!(inv.slots[16], Some(ItemStack::new(40, 10, 0)));
        assert_eq!(red_mushroom, 10);
        // Sit toggle: no stack/counter change.
        let before = inv.clone();
        apply_interact_outcome(
            InteractOutcome::SitToggled { sitting: true },
            None,
            None,
            &mut inv,
            &mut wool,
            &mut milk,
            &mut stew,
            &mut red_mushroom,
        );
        assert_eq!(inv, before);
        assert_eq!((wool, milk), (1, 1));
    }

    #[test]
    fn pick_animal_from_entries_nearest_reach_and_miss() {
        // Far listed first: nearest-within-reach must still win.
        let entries = [
            (7u32, [0.0, 64.0, 8.0], 1.0, 1.0),
            (3u32, [0.0, 64.0, 4.0], 1.0, 1.0),
        ];
        let eye = [0.0, 64.5, 0.0];
        assert_eq!(
            pick_animal_from_entries(&entries, eye, [0.0, 0.0, 1.0], 5.0),
            Some(3)
        );
        // Beyond reach (entry face at 3.5 > 2.0).
        assert_eq!(
            pick_animal_from_entries(&entries, eye, [0.0, 0.0, 1.0], 2.0),
            None
        );
        // Wrong direction misses everything.
        assert_eq!(
            pick_animal_from_entries(&entries, eye, [0.0, 0.0, -1.0], 5.0),
            None
        );
        // Parallel ray outside the slab misses; inside picks at 0.
        let inside = [(9u32, [0.0, 64.0, 0.0], 2.0, 2.0)];
        assert_eq!(
            pick_animal_from_entries(&inside, eye, [0.0, 0.0, 1.0], 5.0),
            Some(9)
        );
        // Degenerate inputs pick nothing.
        assert_eq!(
            pick_animal_from_entries(&entries, eye, [0.0, 0.0, 0.0], 5.0),
            None
        );
        assert_eq!(
            pick_animal_from_entries(&entries, eye, [0.0, 0.0, 1.0], 0.0),
            None
        );
    }

    #[test]
    fn pick_animal_world_wrapper_hit_miss_and_dead_skip() {
        let mut animals = AnimalWorld::new(42);
        let id = animals.spawn(AnimalKind::Pig.params(), [8.5, 64.0, 8.5], false);
        let ids = [id];
        let eye = [8.5, 64.6, 5.5];
        assert_eq!(
            pick_animal(&animals, &ids, eye, [0.0, 0.0, 1.0], 5.0),
            Some(id)
        );
        assert_eq!(
            pick_animal(&animals, &ids, eye, [0.0, 0.0, -1.0], 5.0),
            None
        );
        assert_eq!(pick_animal(&animals, &ids, eye, [0.0, 0.0, 1.0], 2.0), None);
        // Dead-pending animals are skipped even when aimed at.
        assert!(animals.hurt(id, 999.0, None));
        assert_eq!(pick_animal(&animals, &ids, eye, [0.0, 0.0, 1.0], 5.0), None);
    }

    #[test]
    fn combat_entity_wins_precedence_table() {
        // Entity strictly closer than the block: entity wins.
        assert_eq!(combat_entity_wins(Some((7, 2.0)), Some(3.5)), Some(7));
        // Block closer (or tied): block wins.
        assert_eq!(combat_entity_wins(Some((7, 3.5)), Some(2.0)), None);
        assert_eq!(combat_entity_wins(Some((7, 2.0)), Some(2.0)), None);
        // No block hit: entity wins at any pick distance.
        assert_eq!(combat_entity_wins(Some((7, 5.9)), None), Some(7));
        // No entity: nothing.
        assert_eq!(combat_entity_wins(None, Some(1.0)), None);
        assert_eq!(combat_entity_wins(None, None), None);
    }

    #[test]
    fn pick_combat_border_expands_box_and_reports_distance() {
        // Box face at z=3.5 from the eye: out of 3.35 reach bare,
        // inside 3.45 reach with the 0.1 collision border (face 3.4).
        let entries = [(4u32, [0.0, 64.0, 4.0], 1.0, 1.0)];
        let eye = [0.0, 64.5, 0.0];
        assert_eq!(
            pick_animal_at_from_entries(&entries, eye, [0.0, 0.0, 1.0], 3.35, 0.1),
            None
        );
        let hit = pick_animal_at_from_entries(&entries, eye, [0.0, 0.0, 1.0], 3.45, 0.1)
            .expect("border-expanded box picked");
        assert_eq!(hit.0, 4);
        assert!((hit.1 - 3.4).abs() < 1e-9, "entry distance {}", hit.1);
        // Border 0 at the same reach misses (face 3.5 > 3.45).
        assert_eq!(
            pick_animal_at_from_entries(&entries, eye, [0.0, 0.0, 1.0], 3.45, 0.0),
            None
        );
        // Survival entity reach (3.0) rejects what block reach allowed.
        assert_eq!(
            pick_animal_at_from_entries(&entries, eye, [0.0, 0.0, 1.0], 3.0, 0.1),
            None
        );
    }

    #[test]
    fn pick_animal_combat_world_wrapper_skips_dead() {
        let mut animals = AnimalWorld::new(43);
        let id = animals.spawn(AnimalKind::Pig.params(), [8.5, 64.0, 8.5], false);
        let ids = [id];
        let eye = [8.5, 64.6, 5.5];
        let hit =
            pick_animal_combat(&animals, &ids, eye, [0.0, 0.0, 1.0], 6.0, 0.1).expect("picked");
        assert_eq!(hit.0, id);
        // Dead-pending animals are skipped for combat too.
        assert!(animals.hurt(id, 999.0, None));
        assert_eq!(
            pick_animal_combat(&animals, &ids, eye, [0.0, 0.0, 1.0], 6.0, 0.1),
            None
        );
    }

    #[test]
    fn fall_distance_after_table() {
        // Landing resets.
        assert_eq!(fall_distance_after(2.5, true, -0.4), 0.0);
        assert_eq!(fall_distance_after(2.5, true, 0.3), 0.0);
        // Rising keeps the accumulated value (jump apex: still 0).
        assert_eq!(fall_distance_after(0.0, false, 0.42), 0.0);
        assert_eq!(fall_distance_after(1.5, false, 0.1), 1.5);
        // Falling accumulates downward speed per tick.
        assert!((fall_distance_after(0.0, false, -0.08) - 0.08).abs() < 1e-6);
        assert!((fall_distance_after(0.08, false, -0.16) - 0.24).abs() < 1e-6);
        // Level flight and non-finite velocity keep the value.
        assert_eq!(fall_distance_after(1.5, false, 0.0), 1.5);
        assert_eq!(fall_distance_after(1.5, false, f64::NAN), 1.5);
    }

    #[test]
    fn animal_kind_count_suffix_counts_tracked_ids() {
        let mut animals = AnimalWorld::new(3);
        let p1 = animals.spawn(AnimalKind::Pig.params(), [0.0, 64.0, 0.0], false);
        let p2 = animals.spawn(AnimalKind::Pig.params(), [1.0, 64.0, 0.0], false);
        let r = animals.spawn(AnimalKind::Rabbit.params(), [2.0, 64.0, 0.0], false);
        let suffix = animal_kind_count_suffix(&animals, &[p1, p2, r]);
        assert!(suffix.contains("Pig=2"), "{suffix}");
        assert!(suffix.contains("Rabbit=1"), "{suffix}");
        assert!(
            suffix.find("Pig=2").unwrap() < suffix.find("Rabbit=1").unwrap(),
            "all() order: {suffix}"
        );
        assert_eq!(animal_kind_count_suffix(&animals, &[]), "none");
    }

    #[test]
    fn render_scale_continuous_growth() {
        let baby = |growth_progress: f32| AnimalRenderState {
            is_baby: true,
            growth_progress,
            ..render_state_for(AnimalKind::Rabbit)
        };
        assert_eq!(render_scale(&baby(0.0)), 0.5);
        assert_eq!(render_scale(&baby(0.5)), 0.75);
        assert_eq!(render_scale(&baby(1.0)), 1.0);
        // Adults are exactly 1.0 regardless of the progress field.
        assert_eq!(render_scale(&render_state_for(AnimalKind::Pig)), 1.0);
    }

    #[test]
    fn build_animal_mesh_all_kinds_and_state_arms() {
        use std::collections::BTreeMap;
        let mut rects = BTreeMap::new();
        for name in [
            "entity/pig/pig",
            "entity/pig/pig_saddle",
            "entity/cow/mooshroom",
            "entity/rabbit/brown",
            "entity/rabbit/white",
            "entity/rabbit/caerbannog",
            "entity/squid",
            "entity/bat",
            "entity/horse/horse_black",
            "entity/horse/horse_markings_white",
            "entity/horse/armor/horse_armor_iron",
            "entity/horse/donkey",
            "entity/horse/mule",
            "entity/horse/horse_skeleton",
            "entity/horse/horse_zombie",
            "entity/wolf/wolf",
            "entity/wolf/wolf_tame",
            "entity/wolf/wolf_angry",
            "entity/wolf/wolf_collar",
            "entity/cat/ocelot",
            "entity/cat/black",
        ] {
            rects.insert(name.to_string(), [0u16, 0, 128, 128]);
        }
        let image = AtlasImage {
            width: 256,
            height: 256,
            pixels: vec![0u8; 256 * 256 * 4],
        };
        let index = AtlasIndex {
            rects,
            width: 256,
            height: 256,
            skipped: Vec::new(),
        };
        let verts = |s: &AnimalRenderState| build_animal_mesh(s, &image, &index).vertices.len();
        // Rabbit: every skin builds the same geometry (variant
        // only swaps the texture rect).
        let rabbit0 = verts(&render_state_for(AnimalKind::Rabbit));
        assert!(rabbit0 > 0);
        assert_eq!(
            verts(&AnimalRenderState {
                variant: 7,
                ..render_state_for(AnimalKind::Rabbit)
            }),
            rabbit0
        );
        // Squid + bat build real geometry.
        assert!(verts(&render_state_for(AnimalKind::Squid)) > 0);
        let bat_fly = build_animal_mesh(&render_state_for(AnimalKind::Bat), &image, &index);
        assert!(!bat_fly.vertices.is_empty());
        // Hanging bat is the π body-pitch inversion: same vertex
        // count, different positions.
        let bat_hang = build_animal_mesh(
            &AnimalRenderState {
                hanging: true,
                ..render_state_for(AnimalKind::Bat)
            },
            &image,
            &index,
        );
        assert_eq!(bat_hang.vertices.len(), bat_fly.vertices.len());
        assert!(bat_hang
            .vertices
            .iter()
            .zip(&bat_fly.vertices)
            .any(|(a, b)| a.pos != b.pos));
        // Horse: plain coat; +markings layer strictly more; +armor
        // strictly more than plain.
        let horse_plain = verts(&render_state_for(AnimalKind::Horse));
        assert!(horse_plain > 0);
        assert!(
            verts(&AnimalRenderState {
                markings: 1,
                ..render_state_for(AnimalKind::Horse)
            }) > horse_plain
        );
        assert!(
            verts(&AnimalRenderState {
                armor: 1,
                ..render_state_for(AnimalKind::Horse)
            }) > horse_plain
        );
        // The rest of the horse family builds on its own texture.
        for kind in [
            AnimalKind::Donkey,
            AnimalKind::Mule,
            AnimalKind::SkeletonHorse,
            AnimalKind::ZombieHorse,
        ] {
            assert!(verts(&render_state_for(kind)) > 0, "{kind:?} builds");
        }
        // Wolf: 9 wild parts; tamed adds the collar overlay part;
        // angry swaps texture only (same count); sitting changes
        // the pose (positions differ at equal count).
        let wolf_wild = verts(&render_state_for(AnimalKind::Wolf));
        assert_eq!(wolf_wild, 9 * 24);
        assert_eq!(
            verts(&AnimalRenderState {
                tamed: true,
                ..render_state_for(AnimalKind::Wolf)
            }),
            10 * 24
        );
        assert_eq!(
            verts(&AnimalRenderState {
                angry: true,
                ..render_state_for(AnimalKind::Wolf)
            }),
            wolf_wild
        );
        let wolf_stand = build_animal_mesh(&render_state_for(AnimalKind::Wolf), &image, &index);
        let wolf_sit = build_animal_mesh(
            &AnimalRenderState {
                tamed: true,
                sitting: true,
                ..render_state_for(AnimalKind::Wolf)
            },
            &image,
            &index,
        );
        assert!(wolf_sit
            .vertices
            .iter()
            .zip(&wolf_stand.vertices)
            .any(|(a, b)| a.pos != b.pos));
        // The snapshot health_frac now drives the
        // sitting wolf's tail droop — a 0-health sitting wolf
        // poses differently from a full-health one (was hardcoded
        // 1.0; `wolf_sit` above is the health_frac=1.0 arm).
        let wolf_hurt_sit = build_animal_mesh(
            &AnimalRenderState {
                tamed: true,
                sitting: true,
                health_frac: 0.0,
                ..render_state_for(AnimalKind::Wolf)
            },
            &image,
            &index,
        );
        assert_eq!(wolf_hurt_sit.vertices.len(), wolf_sit.vertices.len());
        assert!(wolf_hurt_sit
            .vertices
            .iter()
            .zip(&wolf_sit.vertices)
            .any(|(a, b)| a.pos != b.pos));
        // Mooshroom arm: the 9-part cow clone at 64x32.
        assert_eq!(
            verts(&render_state_for(AnimalKind::Mooshroom)),
            9 * 24,
            "mooshroom: 9 parts x 24 verts"
        );
        // Ocelot wild + tamed morph both build.
        assert!(verts(&render_state_for(AnimalKind::Ocelot)) > 0);
        assert!(
            verts(&AnimalRenderState {
                tamed: true,
                variant: 1,
                ..render_state_for(AnimalKind::Ocelot)
            }) > 0
        );
        // Saddled pig gains the saddle overlay part (7 -> 8).
        assert_eq!(
            verts(&AnimalRenderState {
                saddled: true,
                ..render_state_for(AnimalKind::Pig)
            }),
            8 * 24
        );
    }

    #[test]
    fn animal3_spawn_plan_shape_and_spawn_installs() {
        // Adult + baby mooshroom at centre ±2.5x.
        assert_eq!(ANIMAL3_SPAWNS.len(), 2);
        assert!(ANIMAL3_SPAWNS
            .iter()
            .all(|(k, _, _)| *k == AnimalKind::Mooshroom));
        assert!(!ANIMAL3_SPAWNS[0].2);
        assert!(ANIMAL3_SPAWNS[1].2);
        assert_eq!(ANIMAL3_SPAWNS[0].1[0].abs(), 2.5);
        assert_eq!(ANIMAL3_SPAWNS[1].1[0].abs(), 2.5);
        for (_, off, _) in &ANIMAL3_SPAWNS {
            assert!((8.5 + off[0]) >= 0.0 && (8.5 + off[0]) < 16.0);
            assert!((8.5 + off[1]) >= 0.0 && (8.5 + off[1]) < 16.0);
        }
        let world = animal_test_world();
        let mut animals = AnimalWorld::new(31);
        let ids = spawn_showcase_animals3(&mut animals, &world, [8.5, 64.0, 8.5]);
        assert_eq!(ids.len(), 2);
        for &id in &ids {
            let s = animals.get(id).expect("spawned mooshroom present");
            assert!(!s.scheduler.goals.is_empty(), "scheduler installed {id}");
            assert!(s.entity.persistence_required, "persistent showcase3 {id}");
            assert_eq!(s.entity.pos[1], 64.0, "surface spawn {id}");
        }
        assert!(!animals.get(ids[0]).unwrap().is_baby);
        assert!(animals.get(ids[1]).unwrap().is_baby);
        // Facing the centre: adult at (+2.5,+2.5) looks back NW
        // (yaw 135), baby at (-2.5,+2.5) looks back NE (yaw -135).
        let yaw_a = animals.get(ids[0]).unwrap().entity.yaw;
        let yaw_b = animals.get(ids[1]).unwrap().entity.yaw;
        assert!((yaw_a - 135.0).abs() < 1e-3, "adult yaw {yaw_a}");
        assert!((yaw_b + 135.0).abs() < 1e-3, "baby yaw {yaw_b}");
    }

    #[test]
    fn pose_shot_token_table_15_kinds_and_garbage() {
        // All 15 lowercase tokens × both ages, in
        // `AnimalKind::all()` spawn-id order.
        let token_kinds: Vec<AnimalKind> = POSE_KIND_TOKENS.iter().map(|(_, k)| *k).collect();
        assert_eq!(token_kinds, AnimalKind::all().to_vec());
        for (name, kind) in POSE_KIND_TOKENS {
            assert_eq!(
                parse_pose_shot_token(&format!("{name}:adult")),
                Some((kind, name, false)),
                "{name}:adult"
            );
            assert_eq!(
                parse_pose_shot_token(&format!("{name}:baby")),
                Some((kind, name, true)),
                "{name}:baby"
            );
        }
        for garbage in [
            "",
            "pig",
            "pig:",
            ":adult",
            "pig:old",
            "dragon:adult",
            "Pig:adult",
            "pig:ADULT",
            "pig:adult:extra",
            "skeleton-horse:adult",
            "skeletonhorse:adult",
        ] {
            assert_eq!(parse_pose_shot_token(garbage), None, "{garbage:?}");
        }
    }

    #[test]
    fn pose_env_parse_tables() {
        // CASCADE_POSE: the 7 frozen values; absent/garbage ⇒ idle.
        assert_eq!(PoseKind::parse(Some("idle")), PoseKind::Idle);
        assert_eq!(PoseKind::parse(Some("walk")), PoseKind::Walk);
        assert_eq!(PoseKind::parse(Some("graze")), PoseKind::Graze);
        assert_eq!(PoseKind::parse(Some("sit")), PoseKind::Sit);
        assert_eq!(PoseKind::parse(Some("hang")), PoseKind::Hang);
        assert_eq!(PoseKind::parse(Some("fly")), PoseKind::Fly);
        assert_eq!(PoseKind::parse(Some("swim")), PoseKind::Swim);
        assert_eq!(PoseKind::parse(None), PoseKind::Idle);
        assert_eq!(PoseKind::parse(Some("dance")), PoseKind::Idle);
        for pose in [
            PoseKind::Idle,
            PoseKind::Walk,
            PoseKind::Graze,
            PoseKind::Sit,
            PoseKind::Hang,
            PoseKind::Fly,
            PoseKind::Swim,
        ] {
            assert_eq!(PoseKind::parse(Some(pose.name())), pose, "{}", pose.name());
        }
        // Yaw: decimal, garbage/non-finite ⇒ 0.
        assert_eq!(parse_pose_yaw_deg(Some("90")), 90.0);
        assert_eq!(parse_pose_yaw_deg(Some(" 45.5 ")), 45.5);
        assert_eq!(parse_pose_yaw_deg(Some("-180")), -180.0);
        assert_eq!(parse_pose_yaw_deg(Some("junk")), 0.0);
        assert_eq!(parse_pose_yaw_deg(Some("inf")), 0.0);
        assert_eq!(parse_pose_yaw_deg(Some("NaN")), 0.0);
        assert_eq!(parse_pose_yaw_deg(None), 0.0);
        assert_eq!(fmt_pose_yaw(90.0), "90");
        assert_eq!(fmt_pose_yaw(0.0), "0");
        assert_eq!(fmt_pose_yaw(-0.0), "0");
        assert_eq!(fmt_pose_yaw(45.5), "45.5");
        // Pitch: decimal in Minecraft convention (+down, -up).
        assert_eq!(parse_pose_pitch_deg(Some("-90")), -90.0);
        assert_eq!(parse_pose_pitch_deg(Some(" 12.5 ")), 12.5);
        assert_eq!(parse_pose_pitch_deg(Some("junk")), 0.0);
        assert_eq!(parse_pose_pitch_deg(Some("inf")), 0.0);
        assert_eq!(parse_pose_pitch_deg(Some("NaN")), 0.0);
        assert_eq!(parse_pose_pitch_deg(None), 0.0);
        // Exit ticks: default 40, 0 = never, garbage ⇒ default.
        assert_eq!(parse_pose_exit_ticks(None), 40);
        assert_eq!(parse_pose_exit_ticks(Some("0")), 0);
        assert_eq!(parse_pose_exit_ticks(Some("12")), 12);
        assert_eq!(parse_pose_exit_ticks(Some(" 7 ")), 7);
        assert_eq!(parse_pose_exit_ticks(Some("junk")), 40);
        assert_eq!(parse_pose_exit_ticks(Some("-1")), 40);
    }

    #[test]
    fn pose_override_all_seven_poses() {
        let base = AnimalRenderState {
            walk_phase: 9.0,
            head_pitch: 0.1,
            sitting: false,
            hanging: false,
            vel_y: -3.0,
            ..render_state_for(AnimalKind::Pig)
        };
        // Idle (and mismatch-by-omission) is the identity.
        assert_eq!(pose_override(base, PoseKind::Idle), base);
        let walked = pose_override(base, PoseKind::Walk);
        assert_eq!(walked.walk_phase, 2.0);
        assert_eq!(walked.head_pitch, 0.1);
        let grazed = pose_override(base, PoseKind::Graze);
        assert_eq!(grazed.head_pitch, 0.85);
        assert_eq!(grazed.walk_phase, 9.0);
        let sat = pose_override(base, PoseKind::Sit);
        assert!(sat.sitting);
        assert!(!sat.hanging);
        let hung = pose_override(base, PoseKind::Hang);
        assert!(hung.hanging);
        // Fly clears a hanging snapshot.
        let flying = pose_override(
            AnimalRenderState {
                hanging: true,
                ..base
            },
            PoseKind::Fly,
        );
        assert!(!flying.hanging);
        let swam = pose_override(base, PoseKind::Swim);
        assert_eq!(swam.vel_y, 0.05);
    }

    #[test]
    fn spawn_adapter_loaded_list_and_walk_bounds() {
        let world = animal_test_world(); // chunk (0,0) only, stone y<64
                                         // Adapter probes over the store.
        let adapter = SpawnWorldAdapter(&world);
        assert_eq!(adapter.spawn_block_id(8, 63, 8), 1, "stone top");
        assert_eq!(adapter.spawn_block_id(8, 64, 8), 0, "air above");
        assert_eq!(adapter.spawn_block_id(100, 63, 100), 0, "unloaded = air");
        assert_eq!(adapter.spawn_biome_raw(8, 8), 0);
        let pos = BlockPos::new(8, 200, 8);
        assert_eq!(
            adapter.spawn_light(8, 200, 8),
            world.store.sky_light(pos).max(world.store.block_light(pos))
        );
        assert!(adapter.spawn_chunk_loaded(0, 0));
        assert!(!adapter.spawn_chunk_loaded(1, 0));
        // Loaded-desired list: only the loaded centre chunk.
        assert_eq!(loaded_desired_chunk_list(&world, cp(0, 0), 1), vec![(0, 0)]);
        assert!(loaded_desired_chunk_list(&world, cp(9, 9), 2).is_empty());
        // Walk rect: chunk-block edges, empty ⇒ None.
        assert_eq!(walk_bounds_for_loaded_chunks(&[]), None);
        assert_eq!(
            walk_bounds_for_loaded_chunks(&[(0, 0)]),
            Some(WalkBounds {
                min_x: 0.0,
                max_x: 16.0,
                min_z: 0.0,
                max_z: 16.0,
            })
        );
        assert_eq!(
            walk_bounds_for_loaded_chunks(&[(-1, 2), (3, -2)]),
            Some(WalkBounds {
                min_x: -16.0,
                max_x: 64.0,
                min_z: -32.0,
                max_z: 48.0,
            })
        );
    }

    #[test]
    fn prune_animal_ids_drops_stale_entries() {
        let mut animals = AnimalWorld::new(3);
        let live = animals.spawn(AnimalKind::Pig.params(), [0.0, 64.0, 0.0], false);
        let mut ids = vec![live, 9999, live];
        prune_animal_ids(&mut ids, &animals);
        assert_eq!(ids, vec![live, live], "stale id dropped, live kept");
        prune_animal_ids(&mut ids, &animals);
        assert_eq!(ids, vec![live, live]);
    }

    #[test]
    fn placement_cell_ok_air_and_fluids() {
        assert!(placement_cell_ok(BlockState::AIR));
        for id in [8u8, 9, 10, 11] {
            assert!(
                placement_cell_ok(BlockState::new(BlockId(id), 0)),
                "fluid id {id}"
            );
        }
        assert!(placement_cell_ok(BlockState::new(BlockId(8), 3)));
        assert!(!placement_cell_ok(BlockState::new(BlockId(1), 0)));
        assert!(!placement_cell_ok(BlockState::new(BlockId(7), 0)));
    }
}
