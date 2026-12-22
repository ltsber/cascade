//! Anvil repair / rename / combine logic for Minecraft 1.8.9.
//!
//! Data model behind the anvil GUI, reimplementing the vanilla
//! `ContainerRepair.updateRepairOutput` rules from observed 1.8.9
//! behaviour (no Mojang code): two input slots plus a computed result,
//! a name field, a level cost and a material count.
//!
//! Cost = prior-work penalty of both inputs + operation cost, where the
//! operation cost is:
//! - unit repair with the item's repair material: 1 per material used;
//! - combining two damageable copies of an item: +2 when durability is
//!   actually transferred (plus enchantment costs below);
//! - transferring/merging enchantments: rarity weight x resulting level
//!   (weights 1/2/5/10 map to 8/4/2/1; enchanted books halve, min 1);
//! - renaming (or clearing a custom name): 1.
//!
//! Incompatible enchantments are dropped and add 1 each. The output's
//! `RepairCost` NBT becomes `2 * max(input penalties) + 1`, which is why
//! repeated anvil work gets exponentially more expensive. At 40 levels
//! survival gets no output ("Too Expensive!"), except that a pure rename
//! is clamped to 39. Creative ignores the cap.
//!
//! This crate has no player-experience model: [`AnvilState::can_take`]
//! accepts the player's level as an `Option` and treats `None` as
//! "affordability unknown" (allowed). The integrator owns the actual
//! level deduction from [`AnvilTake::xp_cost`].

use std::collections::BTreeMap;

use mc189_nbt::Tag;

use crate::inventory::ItemStack;

/// Longest name the vanilla anvil text field accepts (`GuiRepair` sets
/// `GuiTextField` max string length 30).
pub const ANVIL_NAME_MAX: usize = 30;

/// Level cost at which survival anvils refuse the operation.
pub const ANVIL_COST_LIMIT: i32 = 40;

/// Enchanted-book item id (1.8.9).
const ENCHANTED_BOOK: u16 = 403;

/// Computed anvil result for the current inputs.
#[derive(Clone, Debug, PartialEq)]
pub struct AnvilOutput {
    /// Result stack, or `None` when the inputs cannot be combined or the
    /// operation is refused (40-level cap in survival).
    pub result: Option<ItemStack>,
    /// Level cost (`ContainerRepair.maximumCost`), still meaningful when
    /// the result is refused (the GUI shows "Too Expensive!").
    pub cost: i32,
    /// How many items of the right input a take consumes.
    pub material_cost: u8,
}

impl AnvilOutput {
    /// No operation: no output, no cost.
    pub fn empty() -> AnvilOutput {
        AnvilOutput {
            result: None,
            cost: 0,
            material_cost: 0,
        }
    }
}

/// One successful result take.
#[derive(Clone, Debug, PartialEq)]
pub struct AnvilTake {
    /// Stack that goes to the cursor.
    pub result: ItemStack,
    /// Levels the operation costs (0 in Creative, where vanilla skips
    /// `addExperienceLevel(-maximumCost)`).
    pub xp_cost: i32,
}

/// One text-field edit, decoded from the GUI event stream so the
/// container model stays egui-free.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NameEdit {
    /// Insert printable text at the cursor.
    Insert(String),
    Backspace,
    Delete,
    Left,
    Right,
    Home,
    End,
}

/// Live anvil container state: inputs, name field and the recomputed
/// result. Mirrors the fields of vanilla `ContainerRepair` plus the
/// client-side `GuiTextField` text/cursor (`GuiRepair`).
#[derive(Clone, Debug, PartialEq)]
pub struct AnvilState {
    pub left: Option<ItemStack>,
    pub right: Option<ItemStack>,
    /// Text of the name field.
    pub name: String,
    /// Cursor position as a character index into `name` (0..=len).
    pub name_cursor: usize,
    /// Whether the name field owns keyboard input (`GuiTextField` focus:
    /// set by clicking the field, cleared by clicking elsewhere).
    pub name_focused: bool,
    /// Recomputed result stack.
    pub output: Option<ItemStack>,
    /// Recomputed level cost.
    pub cost: i32,
    /// Recomputed material count.
    pub material_cost: u8,
    /// Left stack the name field was last synced from: vanilla resets the
    /// field to the stack's display name whenever slot 0 changes.
    synced_left: Option<ItemStack>,
}

impl Default for AnvilState {
    fn default() -> AnvilState {
        AnvilState::new()
    }
}

impl AnvilState {
    pub fn new() -> AnvilState {
        AnvilState {
            left: None,
            right: None,
            name: String::new(),
            name_cursor: 0,
            name_focused: false,
            output: None,
            cost: 0,
            material_cost: 0,
            synced_left: None,
        }
    }

    /// Mirror `GuiRepair.sendSlotContents(0, stack)`: when the left input
    /// changes, the field shows the stack's display name (or clears), with
    /// the cursor at the end.
    pub fn sync_name(&mut self, left_default_name: &str) {
        if self.left == self.synced_left {
            return;
        }
        self.name = self
            .left
            .as_ref()
            .map(|stack| display_name(stack, left_default_name))
            .unwrap_or_default();
        self.name_cursor = self.name.chars().count();
        self.synced_left = self.left.clone();
    }

    /// Recompute result/cost from the current inputs and name.
    pub fn recompute(&mut self, left_default_name: &str, creative: bool) {
        self.sync_name(left_default_name);
        let out = update_repair_output(
            self.left.as_ref(),
            self.right.as_ref(),
            &self.name,
            left_default_name,
            creative,
        );
        self.output = out.result;
        self.cost = out.cost;
        self.material_cost = out.material_cost;
    }

    /// Apply one text-field edit (cursor-aware, 30-character cap).
    pub fn apply_name_edit(&mut self, edit: &NameEdit) {
        let mut chars: Vec<char> = self.name.chars().collect();
        self.name_cursor = self.name_cursor.min(chars.len());
        match edit {
            NameEdit::Insert(text) => {
                for c in text.chars().filter(|c| !c.is_control()) {
                    if chars.len() >= ANVIL_NAME_MAX {
                        break;
                    }
                    chars.insert(self.name_cursor, c);
                    self.name_cursor += 1;
                }
            }
            NameEdit::Backspace => {
                if self.name_cursor > 0 {
                    self.name_cursor -= 1;
                    chars.remove(self.name_cursor);
                }
            }
            NameEdit::Delete => {
                if self.name_cursor < chars.len() {
                    chars.remove(self.name_cursor);
                }
            }
            NameEdit::Left => self.name_cursor = self.name_cursor.saturating_sub(1),
            NameEdit::Right => self.name_cursor = (self.name_cursor + 1).min(chars.len()),
            NameEdit::Home => self.name_cursor = 0,
            NameEdit::End => self.name_cursor = chars.len(),
        }
        self.name = chars.into_iter().collect();
    }

    /// Set name-field focus (`GuiTextField.setFocused`).
    pub fn set_focused(&mut self, focused: bool) {
        self.name_focused = focused;
    }

    /// Whether the result can be taken now. Vanilla also requires
    /// `experienceLevel >= maximumCost`; without an experience model,
    /// `None` means unknown and is allowed (only the 40 cap applies).
    pub fn can_take(&self, creative: bool, player_level: Option<u32>) -> bool {
        self.cost > 0
            && self.output.is_some()
            && (creative
                || player_level.map_or(true, |level| i64::from(level) >= i64::from(self.cost)))
    }

    /// Take the result: consumes the left input, `material_cost` items of
    /// the right input (or the whole right stack), clears the name field
    /// and returns the stack plus the level cost. The caller must have
    /// checked that the result fits the cursor first.
    pub fn take(&mut self, creative: bool, player_level: Option<u32>) -> Option<AnvilTake> {
        if !self.can_take(creative, player_level) {
            return None;
        }
        let result = self.output.clone()?;
        let xp_cost = if creative { 0 } else { self.cost };
        self.left = None;
        if self.material_cost > 0 {
            if let Some(right) = self.right.as_mut() {
                right.count = right.count.saturating_sub(self.material_cost);
                if right.count == 0 {
                    self.right = None;
                }
            }
        } else {
            self.right = None;
        }
        self.output = None;
        self.cost = 0;
        self.material_cost = 0;
        self.name.clear();
        self.name_cursor = 0;
        self.synced_left = None;
        Some(AnvilTake { result, xp_cost })
    }
}

/// `ContainerRepair.updateRepairOutput`: compute the anvil result, level
/// cost and material count for the two inputs and the name field text.
/// `left_default_name` is the registry display name of the left item
/// (used when it carries no custom name). `creative` bypasses the
/// 40-level refusal and lets enchantments apply to any item.
pub fn update_repair_output(
    left: Option<&ItemStack>,
    right: Option<&ItemStack>,
    name: &str,
    left_default_name: &str,
    creative: bool,
) -> AnvilOutput {
    let Some(left) = left else {
        return AnvilOutput::empty();
    };
    let mut out = left.clone();
    let mut enchants = enchantments(&out);
    let mut op_cost: i32 = 0;
    let mut material_cost: u8 = 0;
    let extra = prior_work_penalty(left).saturating_add(right.map_or(0, prior_work_penalty));

    if let Some(right) = right {
        let is_book = right.id == ENCHANTED_BOOK && !enchantments(right).is_empty();
        let max = max_damage(out.id);
        if let Some(max) = max.filter(|_| is_repair_material_for(out.id, right.id)) {
            let Some((cost, used)) = apply_material_repair(&mut out, right, max) else {
                return AnvilOutput::empty();
            };
            op_cost += cost;
            material_cost = used;
        } else {
            if !is_book && (out.id != right.id || max.is_none()) {
                return AnvilOutput::empty();
            }
            if let Some(max) = max.filter(|_| !is_book) {
                let max = i32::from(max);
                let remaining_left = max - i32::from(left.damage);
                let remaining_right = max - i32::from(right.damage);
                let combined = remaining_left + remaining_right + max * 12 / 100;
                let new_damage = (max - combined).max(0);
                if new_damage < i32::from(out.damage) {
                    out.damage = new_damage as u16;
                    op_cost += 2;
                }
            }
            op_cost += merge_enchantments(&mut enchants, left, right, is_book, creative);
        }
    }

    // Rename / clear the custom name (vanilla compares against the left
    // item's display name, so typing the default name is free).
    let mut name_cost = 0;
    if name.trim().is_empty() {
        if custom_name(&out).is_some() {
            name_cost = 1;
            op_cost += 1;
            clear_display_name(&mut out);
        }
    } else if name != display_name(left, left_default_name) {
        name_cost = 1;
        op_cost += 1;
        set_display_name(&mut out, name);
    }

    let mut cost = extra.saturating_add(op_cost);
    let mut keep = op_cost > 0;
    // A pure rename is clamped to 39 so it is always affordable.
    if name_cost == op_cost && name_cost > 0 && cost >= ANVIL_COST_LIMIT {
        cost = 39;
    }
    if cost >= ANVIL_COST_LIMIT && !creative {
        keep = false;
    }
    if keep {
        let mut penalty = prior_work_penalty(&out);
        if let Some(right) = right {
            penalty = penalty.max(prior_work_penalty(right));
        }
        set_prior_work_penalty(&mut out, penalty.saturating_mul(2).saturating_add(1));
        write_enchantments(&mut out, &enchants);
        AnvilOutput {
            result: Some(out),
            cost,
            material_cost,
        }
    } else {
        AnvilOutput {
            result: None,
            cost,
            material_cost,
        }
    }
}

/// Unit repair: each material item repairs `min(current damage,
/// max_damage / 4)` and costs one level. Returns the level cost and the
/// number of material items consumed.
fn apply_material_repair(out: &mut ItemStack, right: &ItemStack, max: u16) -> Option<(i32, u8)> {
    let max = i32::from(max);
    let mut unit = i32::from(out.damage).min(max / 4);
    if unit <= 0 {
        return None;
    }
    let mut cost = 0;
    let mut used = 0u8;
    while unit > 0 && used < right.count {
        out.damage = (i32::from(out.damage) - unit) as u16;
        used += 1;
        cost += 1;
        unit = i32::from(out.damage).min(max / 4);
    }
    Some((cost, used))
}

/// Enchantment merge (the `map1` loop of `updateRepairOutput`). Returns
/// the added operation cost; mutates `enchants` with applied transfers.
fn merge_enchantments(
    enchants: &mut BTreeMap<i16, i16>,
    left: &ItemStack,
    right: &ItemStack,
    is_book: bool,
    creative: bool,
) -> i32 {
    let mut cost = 0;
    for (id, right_level) in enchantments(right) {
        let Some(def) = enchant_def(id) else {
            // Vanilla skips ids with no Enchantment object.
            continue;
        };
        let left_level = enchants.get(&id).copied().unwrap_or(0);
        let mut level = if left_level == right_level {
            right_level + 1
        } else {
            right_level.max(left_level)
        };
        let mut applies = can_apply(def, left.id);
        if creative || left.id == ENCHANTED_BOOK {
            applies = true;
        }
        for existing in enchants.keys().copied().collect::<Vec<_>>() {
            if existing != id && !can_apply_together(def, existing) {
                applies = false;
                cost += 1;
            }
        }
        if applies {
            level = level.min(def.max_level);
            enchants.insert(id, level);
            let mut weight = weight_cost(def.weight);
            if is_book {
                weight = (weight / 2).max(1);
            }
            cost += weight * i32::from(level);
        }
    }
    cost
}

// ---------------------------------------------------------------------------
// Item durability / repair materials
// ---------------------------------------------------------------------------

/// 1.8.9 maximum durability for the damageable items the anvil can work
/// on; `None` for everything else (including unknown ids).
pub fn max_damage(item_id: u16) -> Option<u16> {
    Some(match item_id {
        // wooden tools + hoe
        268..=271 | 290 => 59,
        // stone tools + hoe
        272..=275 | 291 => 131,
        // iron tools, iron sword + hoe
        256..=258 | 267 | 292 => 250,
        // diamond tools, diamond sword + hoe
        276..=279 | 293 => 1561,
        // golden tools, golden sword + hoe
        283..=286 | 294 => 32,
        // leather armour: helmet, chest, legs, boots
        298 => 55,
        299 => 80,
        300 => 75,
        301 => 65,
        // chain armour
        302 => 165,
        303 => 240,
        304 => 225,
        305 => 195,
        // iron armour
        306 => 165,
        307 => 240,
        308 => 225,
        309 => 195,
        // diamond armour
        310 => 363,
        311 => 528,
        312 => 495,
        313 => 429,
        // golden armour
        314 => 77,
        315 => 112,
        316 => 105,
        317 => 91,
        // bow, flint and steel, fishing rod, shears, carrot on a stick
        261 => 384,
        259 => 64,
        346 => 64,
        359 => 238,
        398 => 25,
        _ => return None,
    })
}

/// Item consumed to repair `item_id` in the anvil (vanilla
/// `Item.getIsRepairable` material): planks for wooden tools, cobblestone
/// for stone, the ingot/gem for iron/gold/diamond gear, leather for
/// leather armour, string for bows and fishing rods.
pub fn repair_material(item_id: u16) -> Option<u16> {
    Some(match item_id {
        268..=271 | 290 => 5,                           // planks
        272..=275 | 291 => 4,                           // cobblestone
        256..=258 | 267 | 292 | 302..=309 | 359 => 265, // iron ingot
        276..=279 | 293 | 310..=313 => 264,             // diamond
        283..=286 | 294 | 314..=317 => 266,             // gold ingot
        298..=301 => 334,                               // leather
        261 | 346 => 287,                               // string
        _ => return None,
    })
}

/// `Item.getIsRepairable`: the right stack is this item's repair material.
pub fn is_repair_material_for(item_id: u16, material_id: u16) -> bool {
    repair_material(item_id) == Some(material_id)
}

/// Whether a stack is damageable (has durability) in this model.
pub fn is_damageable(stack: &ItemStack) -> bool {
    max_damage(stack.id).is_some()
}

// ---------------------------------------------------------------------------
// Item NBT (1.8.9 ItemStack tag shape)
// ---------------------------------------------------------------------------

/// Custom display name from `display.Name`, if any.
pub fn custom_name(stack: &ItemStack) -> Option<&str> {
    stack.nbt.as_ref()?.get("display")?.get("Name")?.as_str()
}

/// Display name: custom name when set, else `default_name`.
pub fn display_name(stack: &ItemStack, default_name: &str) -> String {
    match custom_name(stack) {
        Some(name) => name.to_string(),
        None => default_name.to_string(),
    }
}

/// Set `display.Name`.
pub fn set_display_name(stack: &mut ItemStack, name: &str) {
    let root = root_mut(stack);
    let display = ensure_compound(root, "display");
    set_key(display, "Name", Tag::Str(name.to_string()));
}

/// Remove `display.Name` (and `display` when it becomes empty).
pub fn clear_display_name(stack: &mut ItemStack) {
    let mut drop_display = false;
    if let Some(Tag::Compound(root)) = stack.nbt.as_mut() {
        if let Some(Tag::Compound(display)) = root
            .iter_mut()
            .find(|(key, _)| key == "display")
            .map(|(_, tag)| tag)
        {
            display.retain(|(key, _)| key != "Name");
            drop_display = display.is_empty();
        }
        if drop_display {
            root.retain(|(key, _)| key != "display");
        }
    }
    normalize_root(stack);
}

/// Prior-work penalty (`RepairCost` NBT; 0 when absent).
pub fn prior_work_penalty(stack: &ItemStack) -> i32 {
    stack
        .nbt
        .as_ref()
        .and_then(|tag| tag.get("RepairCost"))
        .and_then(Tag::as_i32)
        .unwrap_or(0)
}

/// Set `RepairCost` NBT.
pub fn set_prior_work_penalty(stack: &mut ItemStack, penalty: i32) {
    let root = root_mut(stack);
    set_key(root, "RepairCost", Tag::Int(penalty));
}

/// Enchantments as id -> level. Books use `StoredEnchantments`, every
/// other item `ench` (`EnchantmentHelper.getEnchantments`).
pub fn enchantments(stack: &ItemStack) -> BTreeMap<i16, i16> {
    let key = if stack.id == ENCHANTED_BOOK {
        "StoredEnchantments"
    } else {
        "ench"
    };
    let Some(list) = stack
        .nbt
        .as_ref()
        .and_then(|tag| tag.get(key))
        .and_then(Tag::as_list)
    else {
        return BTreeMap::new();
    };
    let mut out = BTreeMap::new();
    for entry in list {
        let id = entry.get("id").and_then(Tag::as_i32).unwrap_or(0) as i16;
        let level = entry.get("lvl").and_then(Tag::as_i32).unwrap_or(0) as i16;
        if id > 0 && level > 0 {
            out.insert(id, level);
        }
    }
    out
}

/// Write the enchantment map back to `ench` / `StoredEnchantments`.
pub fn write_enchantments(stack: &mut ItemStack, enchants: &BTreeMap<i16, i16>) {
    let key = if stack.id == ENCHANTED_BOOK {
        "StoredEnchantments"
    } else {
        "ench"
    };
    if enchants.is_empty() {
        if let Some(Tag::Compound(root)) = stack.nbt.as_mut() {
            root.retain(|(k, _)| k != key);
        }
        normalize_root(stack);
        return;
    }
    let items = enchants
        .iter()
        .map(|(&id, &level)| {
            Tag::Compound(vec![
                ("id".to_string(), Tag::Short(id)),
                ("lvl".to_string(), Tag::Short(level)),
            ])
        })
        .collect();
    let root = root_mut(stack);
    set_key(
        root,
        key,
        Tag::List {
            elem_type: 10,
            items,
        },
    );
}

fn root_mut(stack: &mut ItemStack) -> &mut Vec<(String, Tag)> {
    if !matches!(stack.nbt, Some(Tag::Compound(_))) {
        stack.nbt = Some(Tag::Compound(Vec::new()));
    }
    match stack.nbt.as_mut() {
        Some(Tag::Compound(entries)) => entries,
        _ => unreachable!("root_mut just installed a compound"),
    }
}

fn normalize_root(stack: &mut ItemStack) {
    if matches!(&stack.nbt, Some(Tag::Compound(entries)) if entries.is_empty()) {
        stack.nbt = None;
    }
}

fn set_key(entries: &mut Vec<(String, Tag)>, key: &str, value: Tag) {
    match entries.iter_mut().find(|(k, _)| k == key) {
        Some(entry) => entry.1 = value,
        None => entries.push((key.to_string(), value)),
    }
}

fn ensure_compound<'a>(
    entries: &'a mut Vec<(String, Tag)>,
    key: &str,
) -> &'a mut Vec<(String, Tag)> {
    let index = match entries.iter().position(|(k, _)| k == key) {
        Some(index) => index,
        None => {
            entries.push((key.to_string(), Tag::Compound(Vec::new())));
            entries.len() - 1
        }
    };
    if !matches!(entries[index].1, Tag::Compound(_)) {
        entries[index].1 = Tag::Compound(Vec::new());
    }
    match &mut entries[index].1 {
        Tag::Compound(inner) => inner,
        _ => unreachable!("ensure_compound just installed a compound"),
    }
}

// ---------------------------------------------------------------------------
// Enchantment table (1.8.9 ids, weights, applicability, conflicts)
// ---------------------------------------------------------------------------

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
const C_DIGGER: u16 = C_AXE | C_PICKAXE | C_SHOVEL | C_HOE | C_SHEARS;

struct EnchantDef {
    id: i16,
    /// Vanilla rarity weight (10 common .. 1 very rare).
    weight: u8,
    max_level: i16,
    /// Item classes this enchantment applies to.
    applies: u16,
    /// Enchantment ids this one cannot coexist with.
    conflicts: &'static [i16],
    /// Only applies to items with durability (Unbreaking, Mending).
    durability_only: bool,
}

const ENCHANTS: &[EnchantDef] = &[
    // Protection family (Feather Falling is separate and compatible).
    EnchantDef {
        id: 0,
        weight: 10,
        max_level: 4,
        applies: C_ARMOR,
        conflicts: &[1, 3, 4],
        durability_only: false,
    },
    EnchantDef {
        id: 1,
        weight: 5,
        max_level: 4,
        applies: C_ARMOR,
        conflicts: &[0, 3, 4],
        durability_only: false,
    },
    EnchantDef {
        id: 2,
        weight: 5,
        max_level: 4,
        applies: C_BOOTS,
        conflicts: &[],
        durability_only: false,
    },
    EnchantDef {
        id: 3,
        weight: 2,
        max_level: 4,
        applies: C_ARMOR,
        conflicts: &[0, 1, 4],
        durability_only: false,
    },
    EnchantDef {
        id: 4,
        weight: 2,
        max_level: 4,
        applies: C_ARMOR,
        conflicts: &[0, 1, 3],
        durability_only: false,
    },
    // Respiration, Aqua Affinity (helmet), Thorns (armour), Depth Strider (boots).
    EnchantDef {
        id: 5,
        weight: 2,
        max_level: 3,
        applies: C_HELMET,
        conflicts: &[],
        durability_only: false,
    },
    EnchantDef {
        id: 6,
        weight: 2,
        max_level: 1,
        applies: C_HELMET,
        conflicts: &[],
        durability_only: false,
    },
    EnchantDef {
        id: 7,
        weight: 1,
        max_level: 3,
        applies: C_ARMOR,
        conflicts: &[],
        durability_only: false,
    },
    EnchantDef {
        id: 8,
        weight: 2,
        max_level: 3,
        applies: C_BOOTS,
        conflicts: &[],
        durability_only: false,
    },
    // Weapon damage family.
    EnchantDef {
        id: 16,
        weight: 10,
        max_level: 5,
        applies: C_SWORD | C_AXE,
        conflicts: &[17, 18],
        durability_only: false,
    },
    EnchantDef {
        id: 17,
        weight: 5,
        max_level: 5,
        applies: C_SWORD | C_AXE,
        conflicts: &[16, 18],
        durability_only: false,
    },
    EnchantDef {
        id: 18,
        weight: 5,
        max_level: 5,
        applies: C_SWORD | C_AXE,
        conflicts: &[16, 17],
        durability_only: false,
    },
    EnchantDef {
        id: 19,
        weight: 5,
        max_level: 2,
        applies: C_SWORD,
        conflicts: &[],
        durability_only: false,
    },
    EnchantDef {
        id: 20,
        weight: 2,
        max_level: 2,
        applies: C_SWORD,
        conflicts: &[],
        durability_only: false,
    },
    EnchantDef {
        id: 21,
        weight: 2,
        max_level: 3,
        applies: C_SWORD,
        conflicts: &[],
        durability_only: false,
    },
    // Tools.
    EnchantDef {
        id: 32,
        weight: 10,
        max_level: 5,
        applies: C_DIGGER,
        conflicts: &[],
        durability_only: false,
    },
    EnchantDef {
        id: 33,
        weight: 1,
        max_level: 1,
        applies: C_DIGGER,
        conflicts: &[35],
        durability_only: false,
    },
    EnchantDef {
        id: 34,
        weight: 5,
        max_level: 3,
        applies: u16::MAX,
        conflicts: &[],
        durability_only: true,
    },
    EnchantDef {
        id: 35,
        weight: 2,
        max_level: 3,
        applies: C_DIGGER,
        conflicts: &[33],
        durability_only: false,
    },
    // Bow.
    EnchantDef {
        id: 48,
        weight: 10,
        max_level: 5,
        applies: C_BOW,
        conflicts: &[],
        durability_only: false,
    },
    EnchantDef {
        id: 49,
        weight: 2,
        max_level: 2,
        applies: C_BOW,
        conflicts: &[],
        durability_only: false,
    },
    EnchantDef {
        id: 50,
        weight: 2,
        max_level: 1,
        applies: C_BOW,
        conflicts: &[],
        durability_only: false,
    },
    EnchantDef {
        id: 51,
        weight: 1,
        max_level: 1,
        applies: C_BOW,
        conflicts: &[70],
        durability_only: false,
    },
    // Fishing rod.
    EnchantDef {
        id: 61,
        weight: 2,
        max_level: 3,
        applies: C_FISHING,
        conflicts: &[],
        durability_only: false,
    },
    EnchantDef {
        id: 62,
        weight: 2,
        max_level: 3,
        applies: C_FISHING,
        conflicts: &[],
        durability_only: false,
    },
    // Mending (1.8.9 id 70) applies to any damageable item.
    EnchantDef {
        id: 70,
        weight: 2,
        max_level: 1,
        applies: u16::MAX,
        conflicts: &[51],
        durability_only: true,
    },
];

fn enchant_def(id: i16) -> Option<&'static EnchantDef> {
    ENCHANTS.iter().find(|def| def.id == id)
}

fn can_apply(def: &EnchantDef, item_id: u16) -> bool {
    if def.durability_only && max_damage(item_id).is_none() {
        return false;
    }
    let class = item_class(item_id);
    class != 0 && def.applies & class != 0
}

fn can_apply_together(def: &EnchantDef, other_id: i16) -> bool {
    !def.conflicts.contains(&other_id)
}

/// Vanilla rarity weight -> anvil cost (10/5/2/1 -> 1/2/4/8).
fn weight_cost(weight: u8) -> i32 {
    match weight {
        1 => 8,
        2 => 4,
        5 => 2,
        10 => 1,
        _ => 0,
    }
}

/// Coarse item classification used for enchantment applicability.
fn item_class(item_id: u16) -> u16 {
    match item_id {
        267 | 268 | 272 | 276 | 283 => C_SWORD,
        258 | 271 | 275 | 279 | 286 => C_AXE,
        257 | 270 | 274 | 278 | 285 => C_PICKAXE,
        256 | 269 | 273 | 277 | 284 => C_SHOVEL,
        290..=294 => C_HOE,
        261 => C_BOW,
        346 => C_FISHING,
        359 => C_SHEARS,
        298 | 302 | 306 | 310 | 314 => C_HELMET,
        299 | 303 | 307 | 311 | 315 => C_CHEST,
        300 | 304 | 308 | 312 | 316 => C_LEGS,
        301 | 305 | 309 | 313 | 317 => C_BOOTS,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stack(id: u16, damage: u16) -> ItemStack {
        ItemStack::new(id, 1, damage)
    }

    fn with_penalty(mut stack: ItemStack, penalty: i32) -> ItemStack {
        set_prior_work_penalty(&mut stack, penalty);
        stack
    }

    fn with_enchant(mut stack: ItemStack, id: i16, level: i16) -> ItemStack {
        let mut enchants = enchantments(&stack);
        enchants.insert(id, level);
        write_enchantments(&mut stack, &enchants);
        stack
    }

    fn with_name(mut stack: ItemStack, name: &str) -> ItemStack {
        set_display_name(&mut stack, name);
        stack
    }

    #[test]
    fn rename_cost_is_one_plus_prior_work_capped_at_39() {
        let sword = stack(276, 0);
        let out = update_repair_output(Some(&sword), None, "Edge", "Diamond Sword", false);
        assert_eq!(out.cost, 1);
        let result = out.result.expect("rename output");
        assert_eq!(custom_name(&result), Some("Edge"));
        assert_eq!(prior_work_penalty(&result), 1);

        // Name length does not change the cost.
        let long = "A".repeat(ANVIL_NAME_MAX);
        assert_eq!(
            update_repair_output(Some(&sword), None, &long, "Diamond Sword", false).cost,
            1
        );

        // Prior work adds on top.
        let worked = with_penalty(sword.clone(), 20);
        assert_eq!(
            update_repair_output(Some(&worked), None, "Edge", "Diamond Sword", false).cost,
            21
        );

        // Pure renames clamp 40+ to 39 and stay takeable.
        for penalty in [39, 60] {
            let near = with_penalty(sword.clone(), penalty);
            let out = update_repair_output(Some(&near), None, "Edge", "Diamond Sword", false);
            assert_eq!(out.cost, 39, "penalty {penalty}");
            assert!(out.result.is_some(), "penalty {penalty}");
        }
    }

    #[test]
    fn typing_the_default_name_is_free() {
        let sword = stack(276, 0);
        let out = update_repair_output(Some(&sword), None, "Diamond Sword", "Diamond Sword", false);
        assert_eq!(out.cost, 0);
        assert!(out.result.is_none());
    }

    #[test]
    fn blank_name_clears_custom_name_for_one_level() {
        let named = with_name(stack(276, 0), "Old");
        let out = update_repair_output(Some(&named), None, "", "Diamond Sword", false);
        assert_eq!(out.cost, 1);
        let result = out.result.expect("clear-name output");
        assert_eq!(custom_name(&result), None);
    }

    #[test]
    fn combine_two_swords_transfers_durability_for_two_levels() {
        // Plenty of durability left: the result is capped to full.
        let out = update_repair_output(
            Some(&stack(276, 100)),
            Some(&stack(276, 200)),
            "",
            "Diamond Sword",
            false,
        );
        assert_eq!(out.cost, 2);
        assert_eq!(out.material_cost, 0);
        let result = out.result.expect("combined");
        assert_eq!(result.damage, 0);
        assert_eq!(prior_work_penalty(&result), 1);

        // Both badly damaged: 1561 max, 161 + 161 + 187 = 509 kept,
        // so the result sits at damage 1052.
        let out = update_repair_output(
            Some(&stack(276, 1400)),
            Some(&stack(276, 1400)),
            "",
            "Diamond Sword",
            false,
        );
        let result = out.result.expect("combined");
        assert_eq!(result.damage, 1052);
        assert_eq!(out.cost, 2);
    }

    #[test]
    fn material_repair_consumes_one_ingot_per_level() {
        let out = update_repair_output(
            Some(&stack(267, 100)),
            Some(&ItemStack::new(265, 3, 0)),
            "",
            "Iron Sword",
            false,
        );
        assert_eq!(out.material_cost, 2);
        assert_eq!(out.cost, 2);
        assert_eq!(out.result.expect("repaired").damage, 0);

        // Wrong material: no output, no cost.
        let out = update_repair_output(
            Some(&stack(276, 100)),
            Some(&ItemStack::new(265, 3, 0)),
            "",
            "Diamond Sword",
            false,
        );
        assert_eq!(out.cost, 0);
        assert!(out.result.is_none());
    }

    #[test]
    fn prior_work_penalty_adds_to_cost_and_doubles_on_output() {
        let left = with_penalty(stack(276, 100), 1);
        let right = with_penalty(stack(276, 100), 3);
        let out = update_repair_output(Some(&left), Some(&right), "", "Diamond Sword", false);
        assert_eq!(out.cost, 6, "1 + 3 prior work + 2 durability");
        let result = out.result.expect("combined");
        assert_eq!(prior_work_penalty(&result), 7, "max(1, 3) * 2 + 1");
    }

    #[test]
    fn cost_cap_refuses_survival_but_not_creative() {
        let left = with_penalty(stack(276, 100), 20);
        let right = with_penalty(stack(276, 100), 20);
        let out = update_repair_output(Some(&left), Some(&right), "", "Diamond Sword", false);
        assert_eq!(out.cost, 42);
        assert!(out.result.is_none(), "survival refuses at 40+");
        let out = update_repair_output(Some(&left), Some(&right), "", "Diamond Sword", true);
        assert_eq!(out.cost, 42);
        assert!(out.result.is_some(), "creative ignores the cap");
    }

    #[test]
    fn enchantment_merge_levels_and_costs() {
        let sharp2 = with_enchant(stack(276, 0), 16, 2);
        // Equal levels upgrade by one: weight 1 * level 3.
        let out = update_repair_output(
            Some(&sharp2),
            Some(&with_enchant(stack(276, 0), 16, 2)),
            "",
            "Diamond Sword",
            false,
        );
        assert_eq!(out.cost, 3);
        assert_eq!(
            enchantments(&out.result.expect("merged")).get(&16),
            Some(&3)
        );

        // Different levels keep the max: weight 1 * level 2.
        let out = update_repair_output(
            Some(&sharp2),
            Some(&with_enchant(stack(276, 0), 16, 1)),
            "",
            "Diamond Sword",
            false,
        );
        assert_eq!(out.cost, 2);
    }

    #[test]
    fn enchanted_book_halves_weight_cost() {
        let book = with_enchant(stack(403, 0), 16, 1);
        let out = update_repair_output(
            Some(&stack(276, 0)),
            Some(&book),
            "",
            "Diamond Sword",
            false,
        );
        assert_eq!(out.cost, 1, "weight 1 halved, minimum 1");
        assert_eq!(
            enchantments(&out.result.expect("book merge")).get(&16),
            Some(&1)
        );
    }

    #[test]
    fn incompatible_enchant_is_dropped_with_a_penalty() {
        let silk = with_enchant(stack(278, 0), 33, 1);
        let fortune = with_enchant(stack(278, 0), 35, 3);
        let out = update_repair_output(Some(&silk), Some(&fortune), "", "Diamond Pickaxe", false);
        assert_eq!(out.cost, 1, "conflict penalty only");
        let result = out.result.expect("left item still outputs");
        assert_eq!(enchantments(&result).get(&33), Some(&1));
        assert_eq!(enchantments(&result).get(&35), None);
    }

    #[test]
    fn non_damageable_same_item_without_enchantments_yields_nothing() {
        let out = update_repair_output(
            Some(&stack(264, 0)),
            Some(&stack(264, 0)),
            "",
            "Diamond",
            false,
        );
        assert!(out.result.is_none());
    }

    #[test]
    fn take_consumes_inputs_and_reports_xp() {
        let mut state = AnvilState::new();
        state.left = Some(stack(267, 100));
        state.right = Some(ItemStack::new(265, 3, 0));
        state.recompute("Iron Sword", false);
        assert_eq!(state.cost, 2);

        // Too few levels: refused and nothing consumed.
        assert!(state.take(false, Some(1)).is_none());
        assert!(state.left.is_some());

        let take = state.take(false, Some(2)).expect("take");
        assert_eq!(take.xp_cost, 2);
        assert_eq!(take.result.damage, 0);
        assert!(state.left.is_none());
        assert_eq!(state.right.as_ref().map(|s| s.count), Some(1));
        assert!(state.output.is_none());
    }

    #[test]
    fn unknown_experience_allows_take_and_creative_costs_nothing() {
        let mut state = AnvilState::new();
        state.left = Some(stack(276, 0));
        // First recompute syncs the field from the new left stack ...
        state.recompute("Diamond Sword", false);
        // ... then a typed name survives later recomputes.
        state.name = "Edge".to_string();
        state.recompute("Diamond Sword", false);
        assert_eq!(state.take(false, None).expect("unknown level").xp_cost, 1);

        state.left = Some(stack(276, 0));
        state.recompute("Diamond Sword", true);
        state.name = "Edge".to_string();
        state.recompute("Diamond Sword", true);
        assert_eq!(state.take(true, Some(0)).expect("creative").xp_cost, 0);
    }

    #[test]
    fn name_edits_move_cursor_and_respect_limit() {
        let mut state = AnvilState::new();
        state.apply_name_edit(&NameEdit::Insert("Edge".into()));
        assert_eq!(state.name, "Edge");
        assert_eq!(state.name_cursor, 4);
        state.apply_name_edit(&NameEdit::Left);
        state.apply_name_edit(&NameEdit::Backspace);
        assert_eq!(state.name, "Ede");
        assert_eq!(state.name_cursor, 2);
        state.apply_name_edit(&NameEdit::End);
        state.apply_name_edit(&NameEdit::Insert("x".repeat(40)));
        assert_eq!(state.name.chars().count(), ANVIL_NAME_MAX);
        assert_eq!(state.name_cursor, ANVIL_NAME_MAX);
    }

    #[test]
    fn durability_and_material_anchors() {
        assert_eq!(max_damage(276), Some(1561));
        assert_eq!(max_damage(267), Some(250));
        assert_eq!(max_damage(310), Some(363));
        assert_eq!(max_damage(261), Some(384));
        assert_eq!(max_damage(264), None);
        assert_eq!(repair_material(276), Some(264));
        assert_eq!(repair_material(267), Some(265));
        assert_eq!(repair_material(302), Some(265));
        assert_eq!(repair_material(261), Some(287));
        assert_eq!(repair_material(264), None);
    }
}
