//! Pure player-inventory, crafting and furnace logic for Minecraft 1.8.9.
//!
//! This module deliberately has no registry/items dependency yet: stack
//! limits, slot validators and (later) ore-dictionary equivalence are
//! supplied by callers. Item ids / damage values are the numeric 1.8.9 ids.
//! OreDictionary matching is intentionally NOT implemented here; the
//! damage wildcard below is the only generic-ingredient mechanism until
//! the Forge layer supplies an equivalence predicate.

/// A single item stack. `id == 0` (air) / `count == 0` stacks are treated
/// as empty by slot-normalising helpers in this module.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemStack {
    pub id: u16,
    pub count: u8,
    pub damage: u16,
    pub nbt: Option<mc189_nbt::Tag>,
}

impl ItemStack {
    pub fn new(id: u16, count: u8, damage: u16) -> Self {
        Self {
            id,
            count,
            damage,
            nbt: None,
        }
    }

    pub fn with_nbt(id: u16, count: u8, damage: u16, nbt: Option<mc189_nbt::Tag>) -> Self {
        Self {
            id,
            count,
            damage,
            nbt,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0 || self.id == 0
    }

    /// Stacks merge iff id, damage and NBT are all equal (count ignored).
    pub fn can_merge_with(&self, other: &ItemStack) -> bool {
        !self.is_empty()
            && !other.is_empty()
            && self.id == other.id
            && self.damage == other.damage
            && self.nbt == other.nbt
    }

    /// Move as much of `*self` as possible into `slot` (at most
    /// `max_stack` total in the destination), mutating `*self` to the
    /// remainder. Returns the remaining stack (`None` when fully moved).
    pub fn merge_into(&mut self, slot: &mut Option<ItemStack>, max_stack: u8) -> Option<ItemStack> {
        if self.count == 0 || max_stack == 0 {
            return if self.count == 0 {
                None
            } else {
                Some(self.clone())
            };
        }
        match slot {
            None => {
                let moved = self.count.min(max_stack);
                *slot = Some(ItemStack {
                    id: self.id,
                    count: moved,
                    damage: self.damage,
                    nbt: self.nbt.clone(),
                });
                self.count -= moved;
            }
            Some(existing) => {
                if self.can_merge_with(existing) {
                    let space = max_stack.saturating_sub(existing.count);
                    let moved = self.count.min(space);
                    existing.count = existing.count.saturating_add(moved);
                    self.count -= moved;
                }
            }
        }
        if self.count == 0 {
            None
        } else {
            Some(self.clone())
        }
    }

    /// Take up to `n` items out of `self`, returning them as a stack.
    pub fn split(&mut self, n: u8) -> Option<ItemStack> {
        if self.count == 0 || n == 0 {
            return None;
        }
        let taken = n.min(self.count);
        self.count -= taken;
        Some(ItemStack {
            id: self.id,
            count: taken,
            damage: self.damage,
            nbt: self.nbt.clone(),
        })
    }
}

/// Free-function form of [`ItemStack::merge_into`]: move from `stack`
/// into `slot`, returning whatever remains of `stack`.
pub fn merge_into(
    slot: &mut Option<ItemStack>,
    mut stack: ItemStack,
    max_stack: u8,
) -> Option<ItemStack> {
    stack.merge_into(slot, max_stack)
}

fn normalized(stack: Option<ItemStack>) -> Option<ItemStack> {
    stack.filter(|s| s.count > 0 && s.id != 0)
}

/// Reference to a slot in the player-inventory window, resolved to the
/// storage that actually holds it. `Armor` indices are in struct order
/// (feet..head): 0=boots, 1=leggings, 2=chestplate, 3=helmet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvRef {
    Crafting(usize),
    Armor(usize),
    Slot(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowSlotError {
    /// Window slot 0 is the crafting result; it is owned by the crafting
    /// container ([`CraftingGrid`]), not by player storage.
    CraftingResult,
    OutOfRange(i32),
}

/// Map a player-window slot (0..=44) to player storage.
///
/// 0 = crafting result (error, see [`WindowSlotError::CraftingResult`]),
/// 1..=4 = 2x2 crafting grid, 5..=8 = armor head..feet (reverse of the
/// struct order), 9..=35 = main inventory, 36..=44 = hotbar.
pub fn window_slot_to_inventory(slot: i32) -> Result<InvRef, WindowSlotError> {
    match slot {
        0 => Err(WindowSlotError::CraftingResult),
        1..=4 => Ok(InvRef::Crafting((slot - 1) as usize)),
        5..=8 => Ok(InvRef::Armor((8 - slot) as usize)),
        9..=35 => Ok(InvRef::Slot(slot as usize)),
        36..=44 => Ok(InvRef::Slot((slot - 36) as usize)),
        other => Err(WindowSlotError::OutOfRange(other)),
    }
}

/// Inverse of [`window_slot_to_inventory`] for valid references.
pub fn inventory_to_window_slot(reference: InvRef) -> i32 {
    match reference {
        InvRef::Crafting(i) => 1 + i as i32,
        InvRef::Armor(i) => 8 - i as i32,
        InvRef::Slot(i) if i < 9 => 36 + i as i32,
        InvRef::Slot(i) => i as i32,
    }
}

/// True for the crafting-result window slot (slot 0 in both the player
/// and workbench containers). Result slots reject placement; taking the
/// result is [`CraftingGrid::take_result`]'s job.
pub fn slot_is_result(window_slot: i32) -> bool {
    window_slot == 0
}

/// Vanilla 1.8.9 wearable-armor ids mapped to struct armor indices
/// (0=boots, 1=leggings, 2=chestplate, 3=helmet). Used only for
/// shift-click auto-equip priority; validators remain the authority on
/// whether an armor slot accepts a stack.
pub fn armor_index_for_stack(stack: &ItemStack) -> Option<usize> {
    match stack.id {
        // boots: leather, chain, iron, diamond, gold
        301 | 305 | 309 | 313 | 317 => Some(0),
        // leggings
        300 | 304 | 308 | 312 | 316 => Some(1),
        // chestplate
        299 | 303 | 307 | 311 | 315 => Some(2),
        // helmet
        298 | 302 | 306 | 310 | 314 => Some(3),
        _ => None,
    }
}

/// Sim-level click kinds (not wire bytes; the protocol layer translates).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickMode {
    /// Left (button 0) / right (button 1) pickup-place.
    Pickup,
    /// Shift-click: move the whole slot stack to the other section.
    QuickMove,
    /// Number-key swap with a hotbar slot (`hotbar_key` 0..=8).
    SwapHotbar,
    /// Middle-click creative clone: cursor becomes a full stack copy.
    Clone,
    /// Throw/drop: button 0 = one item, button >= 1 = whole stack.
    /// Slot -999 acts on the cursor stack.
    Throw,
    /// One step of drag-distribution ("quick craft"): place exactly one
    /// item from the cursor into the entered slot. Callers driving a
    /// drag invoke this once per slot entered, in order.
    QuickCraft,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ClickOutcome {
    None,
    /// A stack left the inventory/world cursor (drop entity to spawn).
    Thrown(ItemStack),
}

/// Player inventory: hotbar 0..=8 and main 9..=35 in `slots`, `armor`
/// in feet..head order, plus the 2x2 player crafting grid, the selected
/// hotbar index and the stack carried on the cursor.
#[derive(Debug, Clone, PartialEq)]
pub struct Inventory {
    pub slots: [Option<ItemStack>; 36],
    pub armor: [Option<ItemStack>; 4],
    pub crafting: [Option<ItemStack>; 4],
    pub selected: usize,
    pub cursor: Option<ItemStack>,
}

impl Default for Inventory {
    fn default() -> Self {
        Self::new()
    }
}

impl Inventory {
    pub fn new() -> Self {
        Self {
            slots: std::array::from_fn(|_| None),
            armor: [None, None, None, None],
            crafting: [None, None, None, None],
            selected: 0,
            cursor: None,
        }
    }

    pub fn get_slot(&self, index: usize) -> Option<&ItemStack> {
        self.slots.get(index).and_then(|s| s.as_ref())
    }

    pub fn set_slot(&mut self, index: usize, stack: Option<ItemStack>) {
        if let Some(slot) = self.slots.get_mut(index) {
            *slot = normalized(stack);
        }
    }

    pub fn selected_stack(&self) -> Option<&ItemStack> {
        self.get_slot(self.selected)
    }

    /// Select hotbar index 0..=8. Returns false (no change) otherwise.
    pub fn try_select(&mut self, index: usize) -> bool {
        if index < 9 {
            self.selected = index;
            true
        } else {
            false
        }
    }

    fn slot_ref(&mut self, reference: InvRef) -> &mut Option<ItemStack> {
        match reference {
            InvRef::Crafting(i) => &mut self.crafting[i],
            InvRef::Armor(i) => &mut self.armor[i],
            InvRef::Slot(i) => &mut self.slots[i],
        }
    }

    fn slot_get(&self, reference: InvRef) -> Option<ItemStack> {
        let slot: &Option<ItemStack> = match reference {
            InvRef::Crafting(i) => &self.crafting[i],
            InvRef::Armor(i) => &self.armor[i],
            InvRef::Slot(i) => &self.slots[i],
        };
        normalized(slot.clone())
    }

    fn slot_set(&mut self, reference: InvRef, stack: Option<ItemStack>) {
        *self.slot_ref(reference) = normalized(stack);
    }

    fn merge_cursor_into<F, V>(
        &mut self,
        target: InvRef,
        max_stack_for: &F,
        validator: &mut V,
    ) -> bool
    where
        F: Fn(u16) -> u8,
        V: FnMut(InvRef, &ItemStack) -> bool,
    {
        let Some(mut cursor_stack) = self.cursor.clone() else {
            return false;
        };
        if cursor_stack.count == 0 {
            self.cursor = None;
            return false;
        }
        if !validator(target, &cursor_stack) {
            return false;
        }
        let before = cursor_stack.count;
        let remaining =
            cursor_stack.merge_into(self.slot_ref(target), max_stack_for(cursor_stack.id));
        self.cursor = remaining;
        cursor_stack.count != before
    }

    fn move_one_from_cursor<F, V>(
        &mut self,
        target: InvRef,
        max_stack_for: &F,
        validator: &mut V,
    ) -> bool
    where
        F: Fn(u16) -> u8,
        V: FnMut(InvRef, &ItemStack) -> bool,
    {
        let Some(mut cursor_stack) = self.cursor.clone() else {
            return false;
        };
        if cursor_stack.count == 0 {
            self.cursor = None;
            return false;
        }
        if !validator(target, &cursor_stack) {
            return false;
        }
        let max_stack = max_stack_for(cursor_stack.id);
        match self.slot_get(target) {
            None => {
                if max_stack == 0 {
                    return false;
                }
                let mut one = cursor_stack.clone();
                one.count = 1;
                cursor_stack.count -= 1;
                self.slot_set(target, Some(one));
                self.cursor = normalized(Some(cursor_stack));
                true
            }
            Some(mut existing) => {
                if cursor_stack.can_merge_with(&existing) && existing.count < max_stack {
                    existing.count += 1;
                    cursor_stack.count -= 1;
                    self.slot_set(target, Some(existing));
                    self.cursor = normalized(Some(cursor_stack));
                    true
                } else {
                    false
                }
            }
        }
    }

    fn quick_move_from<F, V>(
        &mut self,
        source: InvRef,
        max_stack_for: &F,
        validator: &mut V,
    ) -> bool
    where
        F: Fn(u16) -> u8,
        V: FnMut(InvRef, &ItemStack) -> bool,
    {
        let Some(mut stack) = self.slot_get(source) else {
            return false;
        };
        let original = stack.count;
        let armor_target = armor_index_for_stack(&stack).map(InvRef::Armor);
        let main: Vec<InvRef> = (9..36).map(InvRef::Slot).collect();
        let hotbar: Vec<InvRef> = (0..9).map(InvRef::Slot).collect();
        let mut targets: Vec<InvRef> = Vec::new();
        match source {
            InvRef::Armor(_) => {
                targets.extend(main);
                targets.extend(hotbar);
            }
            InvRef::Crafting(_) => {
                targets.extend(main);
                targets.extend(hotbar);
            }
            InvRef::Slot(i) if i < 9 => {
                if let Some(t) = armor_target {
                    targets.push(t);
                }
                targets.extend(main);
            }
            InvRef::Slot(_) => {
                if let Some(t) = armor_target {
                    targets.push(t);
                }
                targets.extend(hotbar);
            }
        }
        // Vanilla mergeItemStack order: merge into existing mergeable
        // stacks first, then fill empty slots.
        for existing_pass in [true, false] {
            for target in &targets {
                if stack.count == 0 {
                    break;
                }
                if *target == source || !validator(*target, &stack) {
                    continue;
                }
                let mut existing = self.slot_get(*target);
                if existing.is_some() != existing_pass {
                    continue;
                }
                let _ = stack.merge_into(&mut existing, max_stack_for(stack.id));
                self.slot_set(*target, existing);
            }
        }
        let moved = stack.count != original;
        self.slot_set(source, normalized(Some(stack)));
        moved
    }

    /// Apply one click in player-window coordinates.
    ///
    /// `slot_index` is a window slot (see [`window_slot_to_inventory`]),
    /// or -999 for "outside the window". Slot 0 (crafting result) and
    /// out-of-range slots are rejected no-ops here; use
    /// [`CraftingGrid::take_result`] for the result.
    ///
    /// `max_stack_for` maps an item id to its stack limit (registry
    /// stand-in) and `validator` decides whether a slot kind accepts a
    /// stack being placed/swapped into it. Pickup-from-slot and the
    /// destination leg of a swap consult the validator exactly like
    /// placement does.
    pub fn click<F, V>(
        &mut self,
        mode: ClickMode,
        button: u8,
        slot_index: i32,
        hotbar_key: u8,
        max_stack_for: F,
        mut validator: V,
    ) -> ClickOutcome
    where
        F: Fn(u16) -> u8,
        V: FnMut(InvRef, &ItemStack) -> bool,
    {
        // Clicking outside the window.
        if slot_index == -999 {
            return match mode {
                ClickMode::Pickup => match self.cursor.take() {
                    Some(stack) => ClickOutcome::Thrown(stack),
                    None => ClickOutcome::None,
                },
                ClickMode::Throw => {
                    let thrown = match self.cursor.clone() {
                        Some(mut stack) => {
                            if button == 0 {
                                let one = stack.split(1);
                                self.cursor = normalized(Some(stack));
                                one
                            } else {
                                self.cursor.take()
                            }
                        }
                        None => None,
                    };
                    match thrown {
                        Some(stack) => ClickOutcome::Thrown(stack),
                        None => ClickOutcome::None,
                    }
                }
                _ => ClickOutcome::None,
            };
        }

        let Ok(reference) = window_slot_to_inventory(slot_index) else {
            return ClickOutcome::None;
        };

        match mode {
            ClickMode::Pickup => {
                let slot_stack = self.slot_get(reference);
                match button {
                    0 => {
                        // Left: take all / place all / merge / swap.
                        match (self.cursor.clone(), slot_stack) {
                            (None, Some(_)) => {
                                self.cursor = self.slot_ref(reference).take();
                                ClickOutcome::None
                            }
                            (Some(_), None) => {
                                self.merge_cursor_into(reference, &max_stack_for, &mut validator);
                                ClickOutcome::None
                            }
                            (Some(cursor_stack), Some(existing)) => {
                                if cursor_stack.can_merge_with(&existing) {
                                    self.merge_cursor_into(
                                        reference,
                                        &max_stack_for,
                                        &mut validator,
                                    );
                                } else if validator(reference, &cursor_stack) {
                                    let old_slot = self.slot_ref(reference).take();
                                    let held = self.cursor.take();
                                    self.slot_set(reference, held);
                                    self.cursor = old_slot;
                                }
                                ClickOutcome::None
                            }
                            (None, None) => ClickOutcome::None,
                        }
                    }
                    1 => {
                        // Right: take ceil-half / place one / add one.
                        match (self.cursor.clone(), slot_stack) {
                            (None, Some(mut existing)) => {
                                // Deliberate behavior change at count == 255 only:
                                // the old `(count + 1) / 2` on u8 overflowed there
                                // (debug panic / release wrap to split(0) no-op).
                                // `div_ceil` gives the correct take of 128, leaving
                                // 127; counts 0..254 are unchanged.
                                let take = existing.count.div_ceil(2);
                                if let Some(taken) = existing.split(take) {
                                    self.cursor = Some(taken);
                                    self.slot_set(reference, normalized(Some(existing)));
                                }
                                ClickOutcome::None
                            }
                            (Some(_), None) => {
                                self.move_one_from_cursor(
                                    reference,
                                    &max_stack_for,
                                    &mut validator,
                                );
                                ClickOutcome::None
                            }
                            (Some(_), Some(_)) => {
                                self.move_one_from_cursor(
                                    reference,
                                    &max_stack_for,
                                    &mut validator,
                                );
                                ClickOutcome::None
                            }
                            (None, None) => ClickOutcome::None,
                        }
                    }
                    _ => ClickOutcome::None,
                }
            }
            ClickMode::QuickMove => {
                self.quick_move_from(reference, &max_stack_for, &mut validator);
                ClickOutcome::None
            }
            ClickMode::SwapHotbar => {
                let hotbar_ref = InvRef::Slot(hotbar_key as usize);
                if hotbar_key < 9 && hotbar_ref != reference {
                    let slot_stack = self.slot_get(reference);
                    let hotbar_stack = self.slot_get(hotbar_ref);
                    let accepts_hotbar = match &hotbar_stack {
                        None => true,
                        Some(stack) => validator(reference, stack),
                    };
                    let accepts_slot = match &slot_stack {
                        None => true,
                        Some(stack) => validator(hotbar_ref, stack),
                    };
                    if accepts_hotbar && accepts_slot {
                        self.slot_set(reference, hotbar_stack);
                        self.slot_set(hotbar_ref, slot_stack);
                    }
                }
                ClickOutcome::None
            }
            ClickMode::Clone => {
                if let Some(mut stack) = self.slot_get(reference) {
                    let max_stack = max_stack_for(stack.id);
                    if max_stack > 0 {
                        stack.count = max_stack;
                    }
                    self.cursor = Some(stack);
                }
                ClickOutcome::None
            }
            ClickMode::Throw => {
                let thrown = match self.slot_get(reference) {
                    Some(mut stack) => {
                        if button == 0 {
                            let one = stack.split(1);
                            self.slot_set(reference, normalized(Some(stack)));
                            one
                        } else {
                            self.slot_set(reference, None);
                            Some(stack)
                        }
                    }
                    None => None,
                };
                match thrown {
                    Some(stack) => ClickOutcome::Thrown(stack),
                    None => ClickOutcome::None,
                }
            }
            ClickMode::QuickCraft => {
                // One drag-distribution step into this slot.
                self.move_one_from_cursor(reference, &max_stack_for, &mut validator);
                ClickOutcome::None
            }
        }
    }

    /// Click with stack limit 64 for everything and an accept-all
    /// validator (the result slot is still rejected).
    pub fn click_simple(
        &mut self,
        mode: ClickMode,
        button: u8,
        slot_index: i32,
        hotbar_key: u8,
    ) -> ClickOutcome {
        self.click(mode, button, slot_index, hotbar_key, |_| 64, |_, _| true)
    }

    /// Consume one item from storage slot `index` (0..36): decrements
    /// the stack, clearing the slot when it empties. Returns the
    /// consumed single item, or `None` if the slot was empty/out of
    /// range. This is the inventory side of eating one food
    /// (`survival::tick_eating` decrements the held stack it is
    /// handed directly; integrators that keep the stack in `slots`
    /// can pass `&mut inv.slots[inv.selected]` instead).
    pub fn consume_from_slot(&mut self, index: usize) -> Option<ItemStack> {
        if index >= 36 {
            return None;
        }
        let mut stack = self.slot_get(InvRef::Slot(index))?;
        if stack.count <= 1 {
            self.slot_set(InvRef::Slot(index), None);
        } else {
            stack.count -= 1;
            self.slot_set(InvRef::Slot(index), Some(stack.clone()));
        }
        let mut one = stack;
        one.count = 1;
        Some(one)
    }

    /// [`Inventory::consume_from_slot`] on the selected hotbar slot.
    pub fn consume_selected(&mut self) -> Option<ItemStack> {
        self.consume_from_slot(self.selected)
    }

    /// Insert `stack` into the 36 storage slots (vanilla
    /// `addItemStackToInventory`): merge into existing mergeable
    /// stacks first, then fill empty slots. Returns whatever does
    /// not fit (`None` when everything was inserted, or the input
    /// was empty).
    pub fn insert_stack_into_inventory<F>(
        &mut self,
        stack: ItemStack,
        max_stack_for: F,
    ) -> Option<ItemStack>
    where
        F: Fn(u16) -> u8,
    {
        let max_stack = max_stack_for(stack.id);
        let mut remaining = stack;
        // Pass 1: merge into existing stacks.
        for index in 0..36 {
            if remaining.count == 0 {
                break;
            }
            let mut slot = self.slots[index].clone();
            if slot
                .as_ref()
                .is_some_and(|existing| remaining.can_merge_with(existing))
            {
                match remaining.merge_into(&mut slot, max_stack) {
                    None => {
                        self.slots[index] = normalized(slot);
                        remaining.count = 0;
                    }
                    Some(rest) => {
                        self.slots[index] = normalized(slot);
                        remaining = rest;
                    }
                }
            }
        }
        // Pass 2: fill empty slots.
        for index in 0..36 {
            if remaining.count == 0 {
                break;
            }
            if self.slots[index].is_none() {
                let mut slot = None;
                match remaining.merge_into(&mut slot, max_stack) {
                    None => {
                        self.slots[index] = normalized(slot);
                        remaining.count = 0;
                    }
                    Some(rest) => {
                        self.slots[index] = normalized(slot);
                        remaining = rest;
                    }
                }
            }
        }
        if remaining.count == 0 {
            None
        } else {
            Some(remaining)
        }
    }
}

/// Recipe ingredient damage matching: -1 and the vanilla 32767 are both
/// wildcards (any damage).
pub fn damage_matches(pattern_damage: i32, actual_damage: u16) -> bool {
    pattern_damage == -1 || pattern_damage == 32767 || pattern_damage == actual_damage as i32
}

#[derive(Debug, Clone, PartialEq)]
pub enum RecipeKind {
    /// Rows of cells; `None` must be empty. Ragged rows pad with `None`.
    Shaped(Vec<Vec<Option<(u16, i32)>>>),
    /// Ingredients in any placement; each matches a distinct grid stack.
    Shapeless(Vec<(u16, i32)>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Recipe {
    pub kind: RecipeKind,
    pub result: ItemStack,
}

impl Recipe {
    pub fn shaped(pattern: Vec<Vec<Option<(u16, i32)>>>, result: ItemStack) -> Self {
        Self {
            kind: RecipeKind::Shaped(pattern),
            result,
        }
    }

    pub fn shapeless(ingredients: Vec<(u16, i32)>, result: ItemStack) -> Self {
        Self {
            kind: RecipeKind::Shapeless(ingredients),
            result,
        }
    }

    pub fn matches(&self, grid: &[Option<ItemStack>], width: usize, height: usize) -> bool {
        if width == 0 || height == 0 || grid.len() != width.saturating_mul(height) {
            return false;
        }
        match &self.kind {
            RecipeKind::Shaped(pattern) => shaped_matches(pattern, grid, width, height),
            RecipeKind::Shapeless(ingredients) => shapeless_matches(ingredients, grid),
        }
    }
}

fn shaped_matches(
    pattern: &[Vec<Option<(u16, i32)>>],
    grid: &[Option<ItemStack>],
    width: usize,
    height: usize,
) -> bool {
    let pattern_height = pattern.len();
    let pattern_width = pattern.iter().map(|row| row.len()).max().unwrap_or(0);
    if pattern_height == 0
        || pattern_width == 0
        || pattern_width > width
        || pattern_height > height
        || !pattern.iter().flatten().any(|cell| cell.is_some())
    {
        return false;
    }
    let cell = |x: usize, y: usize, mirrored: bool| -> Option<(u16, i32)> {
        let row = pattern.get(y)?;
        let source_x = if mirrored { pattern_width - 1 - x } else { x };
        row.get(source_x).copied().flatten()
    };
    for mirrored in [false, true] {
        for offset_y in 0..=(height - pattern_height) {
            for offset_x in 0..=(width - pattern_width) {
                let mut matches = true;
                'cells: for gy in 0..height {
                    for gx in 0..width {
                        let expected = if gx >= offset_x
                            && gx < offset_x + pattern_width
                            && gy >= offset_y
                            && gy < offset_y + pattern_height
                        {
                            cell(gx - offset_x, gy - offset_y, mirrored)
                        } else {
                            None
                        };
                        let actual = grid[gy * width + gx]
                            .as_ref()
                            .filter(|s| s.count > 0 && s.id != 0);
                        let ok = match (expected, actual) {
                            (None, None) => true,
                            (Some((id, damage)), Some(stack)) => {
                                stack.id == id && damage_matches(damage, stack.damage)
                            }
                            _ => false,
                        };
                        if !ok {
                            matches = false;
                            break 'cells;
                        }
                    }
                }
                if matches {
                    return true;
                }
            }
        }
    }
    false
}

fn shapeless_matches(ingredients: &[(u16, i32)], grid: &[Option<ItemStack>]) -> bool {
    let stacks: Vec<&ItemStack> = grid
        .iter()
        .filter_map(|s| s.as_ref())
        .filter(|s| s.count > 0 && s.id != 0)
        .collect();
    if stacks.len() != ingredients.len() {
        return false;
    }
    fn assign(
        ingredients: &[(u16, i32)],
        stacks: &[&ItemStack],
        index: usize,
        used: &mut [bool],
    ) -> bool {
        if index == ingredients.len() {
            return true;
        }
        let (id, damage) = ingredients[index];
        for (i, stack) in stacks.iter().enumerate() {
            if !used[i] && stack.id == id && damage_matches(damage, stack.damage) {
                used[i] = true;
                if assign(ingredients, stacks, index + 1, used) {
                    return true;
                }
                used[i] = false;
            }
        }
        false
    }
    let mut used = vec![false; stacks.len()];
    assign(ingredients, &stacks, 0, &mut used)
}

/// First matching recipe for `grid` (row-major, `width` x `height`).
/// Returns the recipe index and a clone of its result stack.
/// Shaped recipes may be placed at any offset and mirrored horizontally;
/// cells outside the placed pattern must be empty.
pub fn find_recipe(
    grid: &[Option<ItemStack>],
    width: usize,
    height: usize,
    recipes: &[Recipe],
) -> Option<(usize, ItemStack)> {
    recipes
        .iter()
        .position(|recipe| recipe.matches(grid, width, height))
        .map(|index| (index, recipes[index].result.clone()))
}

/// A crafting grid container: 2x2 (player) or 3x3 (workbench) via
/// `width`/`height`, stored in the first `width * height` cells of a
/// fixed 9-slot array. `result` is recomputed on every mutation.
#[derive(Debug, Clone, PartialEq)]
pub struct CraftingGrid<'a> {
    pub grid: [Option<ItemStack>; 9],
    pub width: usize,
    pub height: usize,
    pub result: Option<ItemStack>,
    pub recipes: &'a [Recipe],
}

impl<'a> CraftingGrid<'a> {
    /// Square grid: width 2 (player) or 3 (workbench); height = width.
    pub fn new(width: usize, recipes: &'a [Recipe]) -> Self {
        Self::new_rect(width, width, recipes)
    }

    pub fn new_rect(width: usize, height: usize, recipes: &'a [Recipe]) -> Self {
        assert!(
            width >= 1 && height >= 1 && width.saturating_mul(height) <= 9,
            "crafting grid must fit in 9 slots"
        );
        Self {
            grid: std::array::from_fn(|_| None),
            width,
            height,
            result: None,
            recipes,
        }
    }

    pub fn len(&self) -> usize {
        self.width * self.height
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn get(&self, index: usize) -> Option<&ItemStack> {
        if index < self.len() {
            self.grid[index].as_ref()
        } else {
            None
        }
    }

    pub fn set(&mut self, index: usize, stack: Option<ItemStack>) {
        if index < self.len() {
            self.grid[index] = normalized(stack);
            self.refresh();
        }
    }

    pub fn get_xy(&self, x: usize, y: usize) -> Option<&ItemStack> {
        if x < self.width && y < self.height {
            self.get(y * self.width + x)
        } else {
            None
        }
    }

    pub fn set_xy(&mut self, x: usize, y: usize, stack: Option<ItemStack>) {
        if x < self.width && y < self.height {
            self.set(y * self.width + x, stack);
        }
    }

    pub fn refresh(&mut self) {
        let len = self.len();
        self.result = find_recipe(&self.grid[..len], self.width, self.height, self.recipes)
            .map(|(_, result)| result)
            .filter(|s| s.count > 0);
    }

    fn consume_ingredients(&mut self) {
        let len = self.len();
        for cell in self.grid[..len].iter_mut() {
            if let Some(stack) = cell {
                if stack.count <= 1 {
                    *cell = None;
                } else {
                    stack.count -= 1;
                }
            }
        }
    }

    /// Take the crafting result onto `cursor`. Succeeds only when the
    /// whole result fits (empty cursor, or a mergeable cursor with at
    /// least `result.count` free space under `max_stack`); on success
    /// one item is consumed from every non-empty grid cell (the exact
    /// matched ingredient set) and the result is refreshed. On failure
    /// nothing changes and `None` is returned.
    pub fn take_result(
        &mut self,
        cursor: &mut Option<ItemStack>,
        max_stack: u8,
    ) -> Option<ItemStack> {
        let result = self.result.clone()?;
        let taken = match cursor.clone() {
            None => {
                *cursor = Some(result.clone());
                result
            }
            Some(mut existing) => {
                if !existing.can_merge_with(&result) {
                    return None;
                }
                if existing.count.saturating_add(result.count) > max_stack {
                    return None;
                }
                existing.count += result.count;
                *cursor = Some(existing);
                result
            }
        };
        self.consume_ingredients();
        self.refresh();
        Some(taken)
    }
}

/// (item id, damage or -1 for any, burn ticks). See `burn_time`.
pub const FUEL_BURN_TICKS: &[(u16, i32, u32)] = &[
    (327, -1, 20000), // lava bucket: 1000 s
    (173, -1, 16000), // coal block: 800 s
    (369, -1, 2400),  // blaze rod: 120 s
    (377, -1, 1200),  // blaze powder: 60 s
    (263, -1, 1600),  // coal / charcoal: 80 s
    (5, -1, 300),     // planks: 15 s
    (17, -1, 300),    // log: 15 s
    (162, -1, 300),   // log2: 15 s
    (268, -1, 200),   // wooden sword
    (269, -1, 200),   // wooden shovel
    (270, -1, 200),   // wooden pickaxe
    (271, -1, 200),   // wooden axe
    (290, -1, 200),   // wooden hoe
    (126, -1, 150),   // wooden slab: 7.5 s
    (280, -1, 100),   // stick: 5 s
    (6, -1, 100),     // sapling: 5 s
];

/// Ticks a fuel item burns for (0 = not fuel).
pub fn burn_time(id: u16, damage: u16) -> u32 {
    let damage = damage as i32;
    for &(fuel_id, fuel_damage, ticks) in FUEL_BURN_TICKS {
        if fuel_id == id && (fuel_damage == -1 || fuel_damage == damage) {
            return ticks;
        }
    }
    0
}

/// (input id, input damage or -1 for any, result id, result damage, xp).
/// Vanilla 1.8.9 smelting recipes only; no ore-dictionary entries.
pub const SMELT_MAP: &[(u16, i32, u16, u16, f32)] = &[
    (15, -1, 265, 0, 0.7),   // iron ore -> iron ingot
    (14, -1, 266, 0, 1.0),   // gold ore -> gold ingot
    (1, 0, 4, 0, 0.1),       // stone -> cobblestone
    (4, -1, 1, 0, 0.1),      // cobblestone -> stone
    (12, -1, 20, 0, 0.1),    // sand -> glass
    (87, -1, 405, 0, 0.1),   // netherrack -> nether brick
    (17, -1, 263, 1, 0.15),  // log -> charcoal
    (162, -1, 263, 1, 0.15), // log2 -> charcoal
    (82, -1, 172, 0, 0.35),  // clay block -> hardened clay
    (81, -1, 351, 2, 0.2),   // cactus -> green dye
    (19, 1, 19, 0, 0.15),    // wet sponge -> sponge
    (319, -1, 320, 0, 0.35), // raw porkchop -> cooked porkchop
    (363, -1, 364, 0, 0.35), // raw beef -> cooked beef
    (365, -1, 366, 0, 0.35), // raw chicken -> cooked chicken
    (423, -1, 424, 0, 0.35), // raw mutton -> cooked mutton
    (413, -1, 414, 0, 0.35), // raw rabbit -> cooked rabbit
    (349, 0, 349, 1, 0.35),  // raw fish (cod) -> cooked fish
    (349, 1, 350, 1, 0.35),  // raw salmon -> cooked salmon
    (153, -1, 406, 0, 1.0),  // nether quartz ore -> quartz
    (392, -1, 393, 0, 0.35), // potato -> baked potato
];

/// Smelt output for an input: (result id, result damage, xp).
pub fn smelt_result(id: u16, damage: u16) -> Option<(u16, u16, f32)> {
    let damage_in = damage as i32;
    for &(input_id, input_damage, result_id, result_damage, xp) in SMELT_MAP {
        if input_id == id && (input_damage == -1 || input_damage == damage_in) {
            return Some((result_id, result_damage, xp));
        }
    }
    None
}

pub const COOK_DURATION_TICKS: u32 = 200;

/// Furnace state machine. `total_burn` is the burn time of the fuel
/// currently/last burning (GUI flame denominator); `pending_xp`
/// accumulates smelt XP until the result is taken.
#[derive(Debug, Clone, PartialEq)]
pub struct FurnaceState {
    pub input: Option<ItemStack>,
    pub fuel: Option<ItemStack>,
    pub result: Option<ItemStack>,
    pub burn_time_left: u32,
    pub cook_time: u32,
    pub total_burn: u32,
    pub pending_xp: f32,
}

impl Default for FurnaceState {
    fn default() -> Self {
        Self::new()
    }
}

impl FurnaceState {
    pub fn new() -> Self {
        Self {
            input: None,
            fuel: None,
            result: None,
            burn_time_left: 0,
            cook_time: 0,
            total_burn: 0,
            pending_xp: 0.0,
        }
    }

    pub fn is_burning(&self) -> bool {
        self.burn_time_left > 0
    }

    pub fn can_smelt(&self) -> bool {
        self.can_smelt_with_max(64)
    }

    /// Input smelts to something and the result slot can accept one
    /// more of it (result stacks are capped at `max_stack`; vanilla
    /// smelt outputs are all 64-stackable).
    pub fn can_smelt_with_max(&self, max_stack: u8) -> bool {
        let Some(input) = self.input.as_ref() else {
            return false;
        };
        if input.count == 0 || input.id == 0 {
            return false;
        }
        let Some((result_id, result_damage, _)) = smelt_result(input.id, input.damage) else {
            return false;
        };
        match self.result.as_ref() {
            None => true,
            Some(existing) => {
                existing.count > 0
                    && existing.id == result_id
                    && existing.damage == result_damage
                    && existing.nbt.is_none()
                    && existing.count < max_stack
            }
        }
    }

    fn consume_fuel(&mut self) {
        let Some(mut fuel) = self.fuel.clone() else {
            return;
        };
        if fuel.count <= 1 {
            // A consumed lava bucket leaves an empty bucket behind.
            self.fuel = if fuel.id == 327 {
                Some(ItemStack::new(325, 1, 0))
            } else {
                None
            };
        } else {
            fuel.count -= 1;
            self.fuel = Some(fuel);
        }
    }

    fn smelt_one(&mut self) {
        let Some(input) = self.input.clone() else {
            return;
        };
        let Some((result_id, result_damage, xp)) = smelt_result(input.id, input.damage) else {
            return;
        };
        if input.count <= 1 {
            self.input = None;
        } else {
            let mut remaining = input.clone();
            remaining.count -= 1;
            self.input = Some(remaining);
        }
        match self.result.as_mut() {
            None => {
                self.result = Some(ItemStack::new(result_id, 1, result_damage));
            }
            Some(existing) => {
                existing.count = existing.count.saturating_add(1);
            }
        }
        self.pending_xp += xp;
    }

    /// Advance one tick (20/s), following vanilla 1.8.9 order:
    /// burn down, refuel only if the furnace can smelt, then cook.
    /// Cook time decays by 2/tick only while NOT burning; while
    /// burning-but-blocked (`can_smelt == false`, e.g. output full)
    /// the cook time is preserved even though fuel keeps draining.
    pub fn tick(&mut self) {
        if self.burn_time_left > 0 {
            self.burn_time_left -= 1;
        }
        if self.burn_time_left == 0 && self.can_smelt() {
            if let Some(fuel) = self.fuel.clone() {
                let burn = burn_time(fuel.id, fuel.damage);
                if burn > 0 {
                    self.burn_time_left = burn;
                    self.total_burn = burn;
                    self.consume_fuel();
                }
            }
        }
        if self.burn_time_left > 0 && self.can_smelt() {
            self.cook_time += 1;
            if self.cook_time >= COOK_DURATION_TICKS {
                self.cook_time = 0;
                self.smelt_one();
            }
        } else if self.burn_time_left == 0 && self.cook_time > 0 {
            self.cook_time = self.cook_time.saturating_sub(2);
        }
    }

    /// Take the whole result stack plus accumulated XP.
    pub fn take_result(&mut self) -> Option<(ItemStack, f32)> {
        let result = self.result.take()?;
        if result.count == 0 {
            return None;
        }
        let xp = self.pending_xp;
        self.pending_xp = 0.0;
        Some((result, xp))
    }

    pub fn cook_progress(&self) -> f32 {
        self.cook_time as f32 / COOK_DURATION_TICKS as f32
    }

    pub fn burn_progress(&self) -> f32 {
        if self.total_burn == 0 {
            0.0
        } else {
            self.burn_time_left as f32 / self.total_burn as f32
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stack(id: u16, count: u8, damage: u16) -> Option<ItemStack> {
        Some(ItemStack::new(id, count, damage))
    }

    fn count_of(slot: &Option<ItemStack>) -> u8 {
        slot.as_ref().map(|s| s.count).unwrap_or(0)
    }

    #[test]
    fn window_mapping_player() {
        assert_eq!(
            window_slot_to_inventory(0),
            Err(WindowSlotError::CraftingResult)
        );
        assert!(slot_is_result(0));
        assert_eq!(window_slot_to_inventory(1), Ok(InvRef::Crafting(0)));
        assert_eq!(window_slot_to_inventory(4), Ok(InvRef::Crafting(3)));
        // armor: window head..feet -> struct feet..head
        assert_eq!(window_slot_to_inventory(5), Ok(InvRef::Armor(3)));
        assert_eq!(window_slot_to_inventory(6), Ok(InvRef::Armor(2)));
        assert_eq!(window_slot_to_inventory(7), Ok(InvRef::Armor(1)));
        assert_eq!(window_slot_to_inventory(8), Ok(InvRef::Armor(0)));
        assert_eq!(window_slot_to_inventory(9), Ok(InvRef::Slot(9)));
        assert_eq!(window_slot_to_inventory(35), Ok(InvRef::Slot(35)));
        assert_eq!(window_slot_to_inventory(36), Ok(InvRef::Slot(0)));
        assert_eq!(window_slot_to_inventory(44), Ok(InvRef::Slot(8)));
        assert_eq!(
            window_slot_to_inventory(45),
            Err(WindowSlotError::OutOfRange(45))
        );
        assert_eq!(inventory_to_window_slot(InvRef::Armor(3)), 5);
        assert_eq!(inventory_to_window_slot(InvRef::Slot(0)), 36);
        assert_eq!(inventory_to_window_slot(InvRef::Slot(9)), 9);
    }

    #[test]
    fn merge_into_rules() {
        let mut slot = stack(1, 60, 0);
        let remaining = merge_into(&mut slot, ItemStack::new(1, 10, 0), 64);
        assert_eq!(count_of(&slot), 64);
        assert_eq!(remaining.map(|s| s.count), Some(6));

        // incompatible id: nothing moves
        let mut slot = stack(1, 60, 0);
        let remaining = merge_into(&mut slot, ItemStack::new(4, 10, 0), 64);
        assert_eq!(count_of(&slot), 60);
        assert_eq!(remaining.map(|s| s.count), Some(10));

        // differing damage or NBT blocks merging; identical NBT merges
        let mut slot = stack(1, 1, 0);
        let tagged = ItemStack::with_nbt(
            1,
            5,
            0,
            Some(mc189_nbt::Tag::Compound(vec![(
                "x".into(),
                mc189_nbt::Tag::Int(1),
            )])),
        );
        assert_eq!(
            merge_into(&mut slot, tagged.clone(), 64).map(|s| s.count),
            Some(5)
        );
        assert_eq!(count_of(&slot), 1);
        // identical NBT does merge
        slot = Some(ItemStack::with_nbt(1, 1, 0, tagged.nbt.clone()));
        let same = merge_into(&mut slot, tagged, 64).map(|s| s.count);
        assert_eq!(same, None);
        assert_eq!(count_of(&slot), 6);
    }

    #[test]
    fn left_pickup_place_merge_and_swap() {
        let mut inv = Inventory::new();
        inv.set_slot(0, stack(1, 20, 0)); // hotbar, window 36
        inv.click_simple(ClickMode::Pickup, 0, 36, 0);
        assert_eq!(inv.cursor.as_ref().map(|s| s.count), Some(20));
        assert_eq!(inv.get_slot(0), None);

        // place all into an empty main slot (window 9)
        inv.click_simple(ClickMode::Pickup, 0, 9, 0);
        assert_eq!(count_of(&inv.slots[9]), 20);
        assert_eq!(inv.cursor, None);

        // merge up to the stack limit, remainder stays on cursor
        inv.set_slot(9, stack(1, 60, 0));
        inv.cursor = stack(1, 10, 0);
        inv.click_simple(ClickMode::Pickup, 0, 9, 0);
        assert_eq!(count_of(&inv.slots[9]), 64);
        assert_eq!(inv.cursor.as_ref().map(|s| s.count), Some(6));

        // incompatible stacks swap on left click
        inv.cursor = stack(4, 3, 0);
        inv.click_simple(ClickMode::Pickup, 0, 9, 0);
        assert_eq!(inv.slots[9].as_ref().map(|s| s.id), Some(4));
        assert_eq!(inv.cursor.as_ref().map(|s| s.id), Some(1));
    }

    #[test]
    fn right_pickup_half_ceil_and_place_one() {
        let mut inv = Inventory::new();
        inv.set_slot(0, stack(1, 5, 0));
        inv.click_simple(ClickMode::Pickup, 1, 36, 0);
        // ceil half to cursor, floor half remains
        assert_eq!(inv.cursor.as_ref().map(|s| s.count), Some(3));
        assert_eq!(count_of(&inv.slots[0]), 2);

        // right-click an empty slot places exactly one
        inv.click_simple(ClickMode::Pickup, 1, 10, 0);
        assert_eq!(count_of(&inv.slots[10]), 1);
        assert_eq!(inv.cursor.as_ref().map(|s| s.count), Some(2));

        // right-click a mergeable slot adds exactly one
        inv.click_simple(ClickMode::Pickup, 1, 10, 0);
        assert_eq!(count_of(&inv.slots[10]), 2);
        assert_eq!(inv.cursor.as_ref().map(|s| s.count), Some(1));

        // right-click an incompatible slot does nothing (no swap)
        inv.set_slot(11, stack(4, 7, 0));
        inv.click_simple(ClickMode::Pickup, 1, 11, 0);
        assert_eq!(count_of(&inv.slots[11]), 7);
        assert_eq!(inv.cursor.as_ref().map(|s| s.id), Some(1));
    }

    #[test]
    fn right_pickup_half_ceil_255() {
        // Pin: 255 previously overflowed u8 in `(count + 1) / 2`
        // (debug panic / release wrap to a split(0) no-op); now the
        // correct ceil-half split is cursor 128 / slot 127.
        let mut inv = Inventory::new();
        inv.set_slot(0, Some(ItemStack::new(1, 255, 0)));
        inv.click_simple(ClickMode::Pickup, 1, 36, 0);
        assert_eq!(inv.cursor.as_ref().map(|s| s.count), Some(128));
        assert_eq!(count_of(&inv.slots[0]), 127);
    }

    #[test]
    fn right_pickup_half_ceil_sweep() {
        // (count, cursor, remaining); 0 is filtered by set_slot's
        // normalisation, so it stays a no-op. 1 empties the slot
        // (take == count, normalised remainder is None).
        let cases: [(u8, Option<u8>, Option<u8>); 6] = [
            (0, None, None),
            (1, Some(1), None),
            (2, Some(1), Some(1)),
            (3, Some(2), Some(1)),
            (254, Some(127), Some(127)),
            (255, Some(128), Some(127)),
        ];
        for (count, cursor, remaining) in cases {
            let mut inv = Inventory::new();
            inv.set_slot(0, stack(1, count, 0));
            inv.click_simple(ClickMode::Pickup, 1, 36, 0);
            assert_eq!(
                inv.cursor.as_ref().map(|s| s.count),
                cursor,
                "count={count}"
            );
            assert_eq!(inv.get_slot(0).map(|s| s.count), remaining, "count={count}");
        }
    }

    #[test]
    fn quick_move_swap_throw_clone_quick_craft() {
        let mut inv = Inventory::new();
        // hotbar -> main
        inv.set_slot(0, stack(1, 12, 0));
        inv.click_simple(ClickMode::QuickMove, 0, 36, 0);
        assert_eq!(inv.get_slot(0), None);
        assert_eq!(count_of(&inv.slots[9]), 12);
        // main -> hotbar
        inv.click_simple(ClickMode::QuickMove, 0, 9, 0);
        assert_eq!(count_of(&inv.slots[0]), 12);
        assert_eq!(inv.get_slot(9), None);

        // number-key swap of a main slot with hotbar slot 1
        inv.set_slot(1, stack(4, 4, 0));
        inv.set_slot(10, stack(3, 6, 0));
        inv.click_simple(ClickMode::SwapHotbar, 0, 10, 1);
        assert_eq!(inv.slots[10].as_ref().map(|s| s.id), Some(4));
        assert_eq!(inv.slots[1].as_ref().map(|s| s.id), Some(3));

        // shift-click auto-equips a helmet into the armor head slot
        inv.cursor = None;
        inv.set_slot(12, stack(310, 1, 0)); // diamond helmet
        inv.click_simple(ClickMode::QuickMove, 0, 12, 0);
        assert_eq!(inv.armor[3].as_ref().map(|s| s.id), Some(310));
        assert_eq!(inv.get_slot(12), None);
        // and shift-clicking armor un-equips into main/hotbar
        inv.click_simple(ClickMode::QuickMove, 0, 5, 0);
        assert_eq!(inv.armor[3], None);
        assert!(inv.slots[12].is_some() || inv.slots[0].is_some());

        // throw one (button 0) and whole stack (button 1)
        inv.set_slot(2, stack(1, 5, 0));
        match inv.click_simple(ClickMode::Throw, 0, 38, 0) {
            ClickOutcome::Thrown(s) => assert_eq!(s.count, 1),
            other => panic!("expected Thrown, got {other:?}"),
        }
        assert_eq!(count_of(&inv.slots[2]), 4);
        match inv.click_simple(ClickMode::Throw, 1, 38, 0) {
            ClickOutcome::Thrown(s) => assert_eq!(s.count, 4),
            other => panic!("expected Thrown, got {other:?}"),
        }
        assert_eq!(inv.get_slot(2), None);

        // clone fills the cursor with a full stack, slot untouched
        inv.set_slot(3, stack(1, 7, 0));
        inv.click_simple(ClickMode::Clone, 2, 39, 0);
        assert_eq!(inv.cursor.as_ref().map(|s| s.count), Some(64));
        assert_eq!(count_of(&inv.slots[3]), 7);
        inv.cursor = None;

        // quick-craft: one item per call into the entered slot
        inv.cursor = stack(1, 4, 0);
        inv.click_simple(ClickMode::QuickCraft, 0, 20, 0);
        inv.click_simple(ClickMode::QuickCraft, 0, 21, 0);
        assert_eq!(count_of(&inv.slots[20]), 1);
        assert_eq!(count_of(&inv.slots[21]), 1);
        assert_eq!(inv.cursor.as_ref().map(|s| s.count), Some(2));

        // clicking outside with a held stack throws the cursor
        match inv.click_simple(ClickMode::Pickup, 0, -999, 0) {
            ClickOutcome::Thrown(s) => assert_eq!(s.count, 2),
            other => panic!("expected Thrown, got {other:?}"),
        }
        assert_eq!(inv.cursor, None);
    }

    #[test]
    fn quick_move_merges_existing_before_empty_slots() {
        let mut inv = Inventory::new();
        inv.set_slot(0, stack(1, 10, 0)); // hotbar source
                                          // slot 9 (main) is empty, slot 10 already holds a partial stack
        inv.set_slot(10, stack(1, 60, 0));
        inv.click_simple(ClickMode::QuickMove, 0, 36, 0);
        assert_eq!(count_of(&inv.slots[10]), 64);
        assert_eq!(count_of(&inv.slots[9]), 6);
    }

    #[test]
    fn validator_and_result_slot_reject_placement() {
        let mut inv = Inventory::new();
        inv.cursor = stack(1, 4, 0);
        // validator rejects the armor head slot only
        inv.click(
            ClickMode::Pickup,
            0,
            5,
            0,
            |_| 64,
            |reference, _| reference != InvRef::Armor(3),
        );
        assert_eq!(inv.armor[3], None);
        assert_eq!(inv.cursor.as_ref().map(|s| s.count), Some(4));

        // result slot 0 is never player storage
        inv.click_simple(ClickMode::Pickup, 0, 0, 0);
        assert_eq!(inv.cursor.as_ref().map(|s| s.count), Some(4));
    }

    #[test]
    fn shaped_mirror_and_outside_empty() {
        // two cobble over [empty, diamond]
        let recipe = Recipe::shaped(
            vec![vec![Some((4, 0)), Some((4, 0))], vec![None, Some((264, 0))]],
            ItemStack::new(1, 1, 0),
        );
        let recipes = vec![recipe];
        let mut grid: Vec<Option<ItemStack>> = vec![None; 9];
        // mirrored placement: diamond bottom-left
        grid[0] = stack(4, 1, 0);
        grid[1] = stack(4, 1, 0);
        grid[3] = stack(264, 1, 0);
        let found = find_recipe(&grid, 3, 3, &recipes);
        assert_eq!(found.map(|(i, _)| i), Some(0));

        // an extra item outside the placed pattern breaks the match
        grid[2] = stack(4, 1, 0);
        assert_eq!(find_recipe(&grid, 3, 3, &recipes), None);
    }

    #[test]
    fn wildcard_damage_minus_one_and_32767() {
        let recipes = vec![
            Recipe::shapeless(vec![(35, -1)], ItemStack::new(35, 1, 0)),
            Recipe::shapeless(vec![(35, 32767)], ItemStack::new(36, 1, 0)),
        ];
        // wool of any meta matches the -1 wildcard (first recipe wins)
        let grid = (vec![stack(35, 3, 5), None, None, None], 2, 2);
        let found = find_recipe(&grid.0, grid.1, grid.2, &recipes);
        assert_eq!(found.map(|(i, _)| i), Some(0));
        // nothing but the 32767 recipe available: still matches any meta
        let found = find_recipe(&grid.0, grid.1, grid.2, &recipes[1..]);
        assert_eq!(found.map(|(i, _)| i), Some(0));
        // a specific damage does not match a different damage
        let exact = vec![Recipe::shapeless(vec![(35, 3)], ItemStack::new(35, 1, 0))];
        let other = vec![stack(35, 1, 4), None, None, None];
        assert_eq!(find_recipe(&other, 2, 2, &exact), None);
    }

    #[test]
    fn shapeless_distinct_and_order_independent() {
        let recipes = vec![Recipe::shapeless(
            vec![(4, 0), (4, 0), (264, 0)],
            ItemStack::new(1, 1, 0),
        )];
        let grid = vec![stack(264, 1, 0), stack(4, 9, 0), None, stack(4, 1, 0)];
        assert!(find_recipe(&grid, 2, 2, &recipes).is_some());
        // only one cobble stack (count does not substitute for cells)
        let grid2 = vec![stack(264, 1, 0), stack(4, 9, 0), None, None];
        assert_eq!(find_recipe(&grid2, 2, 2, &recipes), None);
    }

    #[test]
    fn crafting_grid_take_result_consumes_ingredients() {
        let recipes = vec![Recipe::shapeless(vec![(17, -1)], ItemStack::new(5, 4, 0))];
        let mut grid = CraftingGrid::new_rect(2, 2, &recipes);
        grid.set(0, stack(17, 3, 2)); // log, any meta
        assert_eq!(grid.result.as_ref().map(|s| s.count), Some(4));
        let mut cursor = None;
        let taken = grid.take_result(&mut cursor, 64);
        assert_eq!(taken.map(|s| s.count), Some(4));
        assert_eq!(cursor.as_ref().map(|s| s.count), Some(4));
        assert_eq!(grid.get(0).map(|s| s.count), Some(2));
        // remaining log still crafts
        assert!(grid.result.is_some());
    }

    #[test]
    fn furnace_burn_times_and_smelt_map() {
        assert_eq!(burn_time(327, 0), 20000);
        assert_eq!(burn_time(173, 0), 16000);
        assert_eq!(burn_time(369, 0), 2400);
        assert_eq!(burn_time(263, 0), 1600);
        assert_eq!(burn_time(263, 1), 1600);
        assert_eq!(burn_time(5, 3), 300);
        assert_eq!(burn_time(17, 0), 300);
        assert_eq!(burn_time(270, 0), 200); // wooden pickaxe
        assert_eq!(burn_time(271, 0), 200); // wooden axe
        assert_eq!(burn_time(126, 0), 150); // wooden slab
        assert_eq!(burn_time(280, 0), 100); // stick
        assert_eq!(burn_time(6, 0), 100); // sapling
        assert_eq!(burn_time(1, 0), 0);

        assert_eq!(smelt_result(15, 0), Some((265, 0, 0.7)));
        assert_eq!(smelt_result(14, 0), Some((266, 0, 1.0)));
        assert_eq!(smelt_result(12, 0), Some((20, 0, 0.1)));
        assert_eq!(smelt_result(17, 1), Some((263, 1, 0.15)));
        assert_eq!(smelt_result(1, 0), Some((4, 0, 0.1)));
        assert_eq!(smelt_result(349, 1), Some((350, 1, 0.35)));
    }

    #[test]
    fn furnace_smelts_iron_ore_and_consumes_fuel() {
        let mut furnace = FurnaceState::new();
        furnace.input = stack(15, 1, 0);
        furnace.fuel = stack(263, 1, 0); // coal
        for _ in 0..200 {
            furnace.tick();
        }
        assert_eq!(furnace.input, None);
        assert_eq!(furnace.fuel, None); // the coal was consumed
        assert_eq!(
            furnace.result.as_ref().map(|s| (s.id, s.count)),
            Some((265, 1))
        );
        assert!(furnace.is_burning());
        let (taken, xp) = furnace.take_result().expect("result");
        assert_eq!(taken.id, 265);
        assert!((xp - 0.7).abs() < f32::EPSILON);
        assert_eq!(furnace.result, None);
    }

    #[test]
    fn furnace_lava_bucket_leaves_empty_bucket() {
        let mut furnace = FurnaceState::new();
        furnace.input = stack(15, 1, 0);
        furnace.fuel = stack(327, 1, 0);
        furnace.tick();
        assert_eq!(furnace.fuel.as_ref().map(|s| s.id), Some(325));
        assert_eq!(furnace.total_burn, 20000);
    }

    #[test]
    fn furnace_blocked_burning_preserves_cook_then_decays_when_unlit() {
        let mut furnace = FurnaceState::new();
        furnace.input = stack(15, 2, 0);
        furnace.fuel = stack(263, 1, 0);
        for _ in 0..10 {
            furnace.tick();
        }
        assert_eq!(furnace.cook_time, 10);
        assert!(furnace.is_burning());

        // Block the output while still burning: fuel drains, cook holds.
        furnace.result = stack(266, 64, 0); // full, incompatible
        let burn_before = furnace.burn_time_left;
        furnace.tick();
        assert_eq!(furnace.burn_time_left, burn_before - 1);
        assert!(furnace.is_burning());
        assert_eq!(furnace.cook_time, 10);

        // Unlit with progress left: cook decays by 2 per tick.
        furnace.result = None;
        furnace.fuel = None;
        furnace.burn_time_left = 0;
        furnace.tick();
        assert_eq!(furnace.cook_time, 8);
    }

    #[test]
    fn consume_from_slot_and_selected_decrements_then_clears() {
        let mut inv = Inventory::new();
        inv.set_slot(0, stack(260, 3, 0)); // apples in hotbar 0
        inv.selected = 0;
        let eaten = inv.consume_selected().expect("one apple");
        assert_eq!((eaten.id, eaten.count), (260, 1));
        assert_eq!(count_of(&inv.slots[0]), 2);
        let _ = inv.consume_from_slot(0);
        let _ = inv.consume_selected();
        assert_eq!(inv.get_slot(0), None); // emptied slot cleared
        assert_eq!(inv.consume_selected(), None);
        assert_eq!(inv.consume_from_slot(36), None); // out of range
    }

    #[test]
    fn insert_stack_merges_existing_first_then_empty_slots() {
        // Bowl return flavour: existing bowls merge before empties fill.
        let mut inv = Inventory::new();
        inv.set_slot(5, stack(281, 60, 0)); // bowls (281; bucket is 325)
        let leftover = inv.insert_stack_into_inventory(ItemStack::new(281, 10, 0), |_| 64);
        assert_eq!(leftover, None);
        assert_eq!(count_of(&inv.slots[5]), 64); // topped up first
        assert_eq!(count_of(&inv.slots[0]), 6); // remainder in first empty
                                                // max_stack respected via the lookup
        let mut inv2 = Inventory::new();
        let leftover2 = inv2.insert_stack_into_inventory(ItemStack::new(281, 20, 0), |_| 16);
        assert_eq!(leftover2, None);
        assert_eq!(count_of(&inv2.slots[0]), 16);
        assert_eq!(count_of(&inv2.slots[1]), 4);
    }

    #[test]
    fn insert_stack_full_inventory_returns_remainder() {
        let mut inv = Inventory::new();
        for i in 0..36 {
            inv.set_slot(i, stack(1, 64, 0)); // stone everywhere
        }
        let leftover = inv
            .insert_stack_into_inventory(ItemStack::new(260, 1, 0), |_| 64)
            .expect("apple does not fit");
        assert_eq!((leftover.id, leftover.count), (260, 1));
        // Empty/low inserts are no-ops.
        assert_eq!(
            inv.insert_stack_into_inventory(ItemStack::new(0, 0, 0), |_| 64),
            None
        );
    }
}
