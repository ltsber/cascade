//! Exact 1.8.9 chest loot, enchanted-book rolls, mob drops, fishing and a
//! few block-drop helpers (Agent 44 tables).
//!
//! Behavioral spec only: every table below is the factual 1.8.9
//! `WeightedRandomChestContent` data and every function reproduces the
//! original game's `java.util.Random` consumption order exactly, because
//! downstream world generation shares one stream with these rolls.
//!
//! ## Load-bearing RNG order (chests)
//!
//! Vanilla consumes draws in the order: book pre-roll → roll-count draw
//! → per-roll draws. Getting this order wrong desyncs the shared stream.
//!
//! 1. If (and only if) the table contains an enchanted book, the book's
//!    enchantments are pre-rolled FIRST ([`pre_roll_book`], power 30) —
//!    the structure code built the book entry before generating contents.
//!    This happens even if no roll ever picks the book, and even if the
//!    book stack is later overwritten by another roll in the same slot.
//! 2. The roll-count draw comes SECOND. For variable-count tables use
//!    [`roll_chest_counted`] with a [`ChestRolls`] spec: it performs the
//!    book pre-roll (step 1) and then the count roll internally, in that
//!    order. Do NOT roll the count yourself before [`roll_chest`] (e.g.
//!    `let n = roll_count_temple(r); roll_chest(r, TEMPLE, n, 27)`): that
//!    old composition consumed count → book → rolls, the reverse of
//!    vanilla's book → count → rolls. [`roll_chest`] on its own is only
//!    order-correct when there is no count draw at all (fixed rolls:
//!    dungeon [`DUNGEON_ROLLS`], bonus [`BONUS_ROLLS`]) — with a
//!    [`ChestRolls::Fixed`] spec, [`roll_chest_counted`] is equivalent.
//! 3. Per roll: weighted item pick (`nextInt(total_weight)`), then stack
//!    size (`nextInt(max - min + 1)` — always consumed, even when
//!    `min == max`), then slot `nextInt(slot_count)` with OVERWRITE.
//!    If the rolled size exceeds the item's max stack size (only the
//!    stronghold-library book, 1–5 copies of a stack-of-1 item), the
//!    vanilla loop instead rolls one slot per single copy.
//!
//! ## Enchantment candidate order note
//!
//! Candidates are kept in enchantment registration (legacy-id ascending)
//! order. The original built them in a `HashMap`, whose bucket iteration
//! order is JVM-implementation detail; the weighted *set* and all draws
//! (power roll, 50% continuation loop) are exact, only the walk order of
//! the candidate list differs from a specific JVM's HashMap layout.

use mc189_java_math::JavaRandom;

/// Item id of the enchanted book (the pre-rolled chest entry / fishing book).
pub const ENCHANTED_BOOK: u16 = 403;

/// One weighted chest-loot entry: pick `item_id`/`meta` with probability
/// `weight / total_weight`, stack size uniform in `min..=max`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LootEntry {
    pub item_id: u16,
    pub meta: u16,
    pub min: u8,
    pub max: u8,
    pub weight: u32,
}

impl LootEntry {
    pub const fn new(item_id: u16, meta: u16, min: u8, max: u8, weight: u32) -> Self {
        Self {
            item_id,
            meta,
            min,
            max,
            weight,
        }
    }
}

/// One generated stack placed into a chest slot. `enchantments` is only
/// non-empty for [`ENCHANTED_BOOK`] stacks drawn from a table that
/// contains the book entry (their pre-rolled [`BookSpec`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackOut {
    pub item_id: u16,
    pub meta: u16,
    pub count: u8,
    pub enchantments: Vec<(u16, u8)>,
}

/// Sum of entry weights (the bound of the per-roll `nextInt`).
pub fn total_weight(table: &[LootEntry]) -> u32 {
    table.iter().map(|e| e.weight).sum()
}

/// Vanilla max stack size for the items that can appear in these tables
/// with a rolled size above 1 (everything else stacks to 64).
fn max_stack_size(item_id: u16) -> u8 {
    match item_id {
        ENCHANTED_BOOK | 329 | 417..=419 | 2256..=2267 => 1,
        _ => 64,
    }
}

/// Weighted pick: exactly one `nextInt(total_weight)` draw, then the
/// vanilla subtract-in-order walk. Panics on an empty/zero-weight table,
/// like the original.
fn weighted_pick<'a>(rand: &mut JavaRandom, table: &'a [LootEntry]) -> &'a LootEntry {
    let total = total_weight(table) as i32;
    assert!(total > 0, "loot table has no positive total weight");
    let mut roll = rand.next_int_bound(total);
    for entry in table {
        roll -= entry.weight as i32;
        if roll < 0 {
            return entry;
        }
    }
    unreachable!("weighted pick fell through table")
}

/// Whether `table` contains an enchanted-book entry (and therefore a
/// book pre-roll happens before the count/roll draws).
fn table_has_book(table: &[LootEntry]) -> bool {
    table.iter().any(|e| e.item_id == ENCHANTED_BOOK)
}

/// Core chest loop shared by [`roll_chest`] and [`roll_chest_counted`]:
/// generates `rolls` stacks into a `slot_count`-slot inventory. The
/// caller supplies any already-rolled `book_spec` (drawn before the
/// roll-count draw, per the module-level order) so the two public
/// entry points can sequence the pre-roll and count draws differently.
///
/// Returns one `(slot, stack)` per placement (later placements may
/// overwrite the same slot; applying that is the caller's job).
///
/// Panics if `slot_count == 0` or the table has no positive weight.
fn roll_chest_inner(
    rand: &mut JavaRandom,
    table: &[LootEntry],
    rolls: usize,
    slot_count: usize,
    book_spec: Option<&BookSpec>,
) -> Vec<(usize, StackOut)> {
    assert!(slot_count > 0, "slot_count must be positive");
    let mut out = Vec::new();
    for _ in 0..rolls {
        let entry = weighted_pick(rand, table);
        let span = (entry.max - entry.min + 1) as i32;
        let count = entry.min + rand.next_int_bound(span) as u8;
        let enchantments = if entry.item_id == ENCHANTED_BOOK {
            book_spec
                .expect("book entry implies pre-rolled spec")
                .enchantments
                .clone()
        } else {
            Vec::new()
        };
        if max_stack_size(entry.item_id) >= count {
            let slot = rand.next_int_bound(slot_count as i32) as usize;
            out.push((
                slot,
                StackOut {
                    item_id: entry.item_id,
                    meta: entry.meta,
                    count,
                    enchantments,
                },
            ));
        } else {
            // Vanilla split: one slot roll per single copy.
            for _ in 0..count {
                let slot = rand.next_int_bound(slot_count as i32) as usize;
                out.push((
                    slot,
                    StackOut {
                        item_id: entry.item_id,
                        meta: entry.meta,
                        count: 1,
                        enchantments: enchantments.clone(),
                    },
                ));
            }
        }
    }
    out
}

/// Generate `rolls` stacks into a `slot_count`-slot inventory, in the
/// exact vanilla order documented at the module level. Returns one
/// `(slot, stack)` per placement (later placements may overwrite the
/// same slot; applying that is the caller's job).
///
/// The enchanted-book pre-roll (when the table has a book entry) runs
/// inside this function, before the per-roll draws.
///
/// # Ordering warning
///
/// This function takes the roll count as already-known, so it is only
/// order-correct when there is no roll-count draw (fixed-count tables,
/// e.g. dungeon/bonus). For variable-count tables do NOT roll the count
/// before calling this (`let n = roll_count_temple(r); roll_chest(..)`):
/// that consumes count → book → rolls, the reverse of vanilla's
/// book → count → rolls. Use [`roll_chest_counted`] with a [`ChestRolls`]
/// spec instead, which sequences book → count → rolls internally.
///
/// Panics if `slot_count == 0` or the table has no positive weight.
pub fn roll_chest(
    rand: &mut JavaRandom,
    table: &[LootEntry],
    rolls: usize,
    slot_count: usize,
) -> Vec<(usize, StackOut)> {
    assert!(slot_count > 0, "slot_count must be positive");
    // The book entry was built (and its enchantments rolled with the
    // world RNG) before any chest roll, but only for tables that have one.
    let book_spec = if table_has_book(table) {
        Some(pre_roll_book(rand))
    } else {
        None
    };
    roll_chest_inner(rand, table, rolls, slot_count, book_spec.as_ref())
}

// ---------------------------------------------------------------------------
// Roll-count helpers (the caller-side `2 + nextInt(5)` style draws).
// Each consumes exactly one `nextInt` call.
// ---------------------------------------------------------------------------

/// Dungeon chest: fixed 8 rolls (no draw).
pub const DUNGEON_ROLLS: usize = 8;
/// Bonus chest: fixed 10 rolls (no draw).
pub const BONUS_ROLLS: usize = 10;
/// Desert/jungle temple: `2 + nextInt(5)` (2–6 rolls).
pub fn roll_count_temple(rand: &mut JavaRandom) -> usize {
    2 + rand.next_int_bound(5) as usize
}
/// Village blacksmith: `3 + nextInt(6)` (3–8 rolls).
pub fn roll_count_blacksmith(rand: &mut JavaRandom) -> usize {
    3 + rand.next_int_bound(6) as usize
}
/// Mineshaft corridor/minecart: `3 + nextInt(4)` (3–6 rolls).
pub fn roll_count_mineshaft(rand: &mut JavaRandom) -> usize {
    3 + rand.next_int_bound(4) as usize
}
/// Stronghold chest corridor: `2 + nextInt(2)` (2–3 rolls).
pub fn roll_count_stronghold_corridor(rand: &mut JavaRandom) -> usize {
    2 + rand.next_int_bound(2) as usize
}
/// Stronghold room crossing: `1 + nextInt(4)` (1–4 rolls).
pub fn roll_count_crossing(rand: &mut JavaRandom) -> usize {
    1 + rand.next_int_bound(4) as usize
}
/// Stronghold library (per chest): `1 + nextInt(4)` (1–4 rolls).
pub fn roll_count_library(rand: &mut JavaRandom) -> usize {
    1 + rand.next_int_bound(4) as usize
}
/// Nether bridge/fortress: `2 + nextInt(4)` (2–5 rolls).
pub fn roll_count_nether_bridge(rand: &mut JavaRandom) -> usize {
    2 + rand.next_int_bound(4) as usize
}

/// How a chest's roll count is determined. Bundles the count draw with
/// the chest roll (see [`roll_chest_counted`]) so the vanilla order —
/// book pre-roll first, count draw second — cannot be inverted by the
/// caller. Each variant delegates to the matching `roll_count_*` helper
/// above; [`ChestRolls::Fixed`] consumes no draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChestRolls {
    /// Fixed number of rolls, no draw (dungeon, bonus chest).
    Fixed(usize),
    /// Desert/jungle temple: `2 + nextInt(5)`.
    Temple,
    /// Village blacksmith: `3 + nextInt(6)`.
    Blacksmith,
    /// Mineshaft corridor/minecart: `3 + nextInt(4)`.
    Mineshaft,
    /// Stronghold chest corridor: `2 + nextInt(2)`.
    StrongholdCorridor,
    /// Stronghold room crossing: `1 + nextInt(4)`.
    Crossing,
    /// Stronghold library (per chest): `1 + nextInt(4)`.
    Library,
    /// Nether bridge/fortress: `2 + nextInt(4)`.
    NetherBridge,
}

impl ChestRolls {
    /// Roll the count for this spec: delegates to the matching
    /// `roll_count_*` helper (exactly one `nextInt` draw), except
    /// [`ChestRolls::Fixed`], which consumes no draw.
    pub fn roll_count(&self, rand: &mut JavaRandom) -> usize {
        match self {
            Self::Fixed(n) => *n,
            Self::Temple => roll_count_temple(rand),
            Self::Blacksmith => roll_count_blacksmith(rand),
            Self::Mineshaft => roll_count_mineshaft(rand),
            Self::StrongholdCorridor => roll_count_stronghold_corridor(rand),
            Self::Crossing => roll_count_crossing(rand),
            Self::Library => roll_count_library(rand),
            Self::NetherBridge => roll_count_nether_bridge(rand),
        }
    }
}

/// Generate a chest's stacks, rolling the count from `spec`, in the
/// exact vanilla order documented at the module level:
///
/// 1. enchanted-book pre-roll — only if `table` contains a book entry
///    ([`pre_roll_book`], power 30);
/// 2. roll-count draw via `spec.roll_count(rand)` (no draw for
///    [`ChestRolls::Fixed`]);
/// 3. per-roll weighted pick / stack-size / slot draws
///    (via [`roll_chest_inner`]).
///
/// For book tables this book-BEFORE-count order is load-bearing: rolling
/// the count first (the old caller composition) consumes
/// count → book → rolls and silently desyncs the shared stream. For
/// no-book tables step 1 consumes nothing, so the order reduces to
/// count → rolls, matching a manual count-first composition.
///
/// Returns one `(slot, stack)` per placement (later placements may
/// overwrite the same slot; applying that is the caller's job).
///
/// Panics if `slot_count == 0` or the table has no positive weight.
pub fn roll_chest_counted(
    rand: &mut JavaRandom,
    table: &[LootEntry],
    spec: ChestRolls,
    slot_count: usize,
) -> Vec<(usize, StackOut)> {
    assert!(slot_count > 0, "slot_count must be positive");
    // Vanilla order: book pre-roll FIRST (only for tables that have a
    // book), then the roll-count draw, then the per-roll loop.
    let book_spec = if table_has_book(table) {
        Some(pre_roll_book(rand))
    } else {
        None
    };
    let rolls = spec.roll_count(rand);
    roll_chest_inner(rand, table, rolls, slot_count, book_spec.as_ref())
}

// ---------------------------------------------------------------------------
// Chest tables. Item ids are the 1.8.9 numeric registry ids; block items
// use their block id (planks 5, sapling 6, log 17, rail 28, obsidian 49,
// waterlily 111, tripwire_hook 131, log2 162, wool 35). Entry order is
// the original list order (it decides weighted-pick residues), with the
// caller-appended enchanted book last where the original appended it.
// ---------------------------------------------------------------------------

/// Dungeon (monster room), 8 fixed rolls, total weight 108 including the
/// pre-rolled enchanted book (weight 1).
pub const DUNGEON: &[LootEntry] = &[
    LootEntry::new(329, 0, 1, 1, 10), // saddle
    LootEntry::new(265, 0, 1, 4, 10), // iron_ingot
    LootEntry::new(297, 0, 1, 1, 10), // bread
    LootEntry::new(296, 0, 1, 4, 10), // wheat
    LootEntry::new(289, 0, 1, 4, 10), // gunpowder
    LootEntry::new(287, 0, 1, 4, 10), // string
    LootEntry::new(325, 0, 1, 1, 10), // bucket
    LootEntry::new(322, 0, 1, 1, 1),  // golden_apple
    LootEntry::new(331, 0, 1, 4, 10), // redstone
    LootEntry::new(2256, 0, 1, 1, 4), // record_13
    LootEntry::new(2257, 0, 1, 1, 4), // record_cat
    LootEntry::new(421, 0, 1, 1, 10), // name_tag
    LootEntry::new(418, 0, 1, 1, 2),  // golden_horse_armor
    LootEntry::new(417, 0, 1, 1, 5),  // iron_horse_armor
    LootEntry::new(419, 0, 1, 1, 1),  // diamond_horse_armor
    LootEntry::new(403, 0, 1, 1, 1),  // enchanted_book (pre-rolled)
];

/// Desert temple and jungle temple chest (identical in 1.8.9),
/// `2 + nextInt(5)` rolls via [`roll_count_temple`], total weight 73.
pub const TEMPLE: &[LootEntry] = &[
    LootEntry::new(264, 0, 1, 3, 3),  // diamond
    LootEntry::new(265, 0, 1, 5, 10), // iron_ingot
    LootEntry::new(266, 0, 2, 7, 15), // gold_ingot
    LootEntry::new(388, 0, 1, 3, 2),  // emerald
    LootEntry::new(352, 0, 4, 6, 20), // bone
    LootEntry::new(367, 0, 3, 7, 16), // rotten_flesh
    LootEntry::new(329, 0, 1, 1, 3),  // saddle
    LootEntry::new(417, 0, 1, 1, 1),  // iron_horse_armor
    LootEntry::new(418, 0, 1, 1, 1),  // golden_horse_armor
    LootEntry::new(419, 0, 1, 1, 1),  // diamond_horse_armor
    LootEntry::new(403, 0, 1, 1, 1),  // enchanted_book (pre-rolled)
];

/// Village blacksmith (smithy house), `3 + nextInt(6)` rolls via
/// [`roll_count_blacksmith`], total weight 94. No enchanted book:
/// a roll consumes no book pre-roll.
pub const BLACKSMITH: &[LootEntry] = &[
    LootEntry::new(264, 0, 1, 3, 3),  // diamond
    LootEntry::new(265, 0, 1, 5, 10), // iron_ingot
    LootEntry::new(266, 0, 1, 3, 5),  // gold_ingot
    LootEntry::new(297, 0, 1, 3, 15), // bread
    LootEntry::new(260, 0, 1, 3, 15), // apple
    LootEntry::new(257, 0, 1, 1, 5),  // iron_pickaxe
    LootEntry::new(267, 0, 1, 1, 5),  // iron_sword
    LootEntry::new(307, 0, 1, 1, 5),  // iron_chestplate
    LootEntry::new(306, 0, 1, 1, 5),  // iron_helmet
    LootEntry::new(308, 0, 1, 1, 5),  // iron_leggings
    LootEntry::new(309, 0, 1, 1, 5),  // iron_boots
    LootEntry::new(49, 0, 3, 7, 5),   // obsidian
    LootEntry::new(6, 0, 3, 7, 5),    // sapling (oak)
    LootEntry::new(329, 0, 1, 1, 3),  // saddle
    LootEntry::new(417, 0, 1, 1, 1),  // iron_horse_armor
    LootEntry::new(418, 0, 1, 1, 1),  // golden_horse_armor
    LootEntry::new(419, 0, 1, 1, 1),  // diamond_horse_armor
];

/// Bonus chest, fixed 10 rolls ([`BONUS_ROLLS`]), total weight 64.
/// Every entry is meta 0 (oak planks / oak log / dark-oak log2).
pub const BONUS_CHEST: &[LootEntry] = &[
    LootEntry::new(280, 0, 1, 3, 10), // stick
    LootEntry::new(5, 0, 1, 3, 10),   // planks (oak)
    LootEntry::new(17, 0, 1, 3, 10),  // log (oak)
    LootEntry::new(275, 0, 1, 1, 3),  // stone_axe
    LootEntry::new(271, 0, 1, 1, 5),  // wooden_axe
    LootEntry::new(274, 0, 1, 1, 3),  // stone_pickaxe
    LootEntry::new(270, 0, 1, 1, 5),  // wooden_pickaxe
    LootEntry::new(260, 0, 2, 3, 5),  // apple
    LootEntry::new(297, 0, 2, 3, 3),  // bread
    LootEntry::new(162, 0, 1, 3, 10), // log2 (dark oak, meta 0)
];

/// Mineshaft corridor chest-minecart, `3 + nextInt(4)` rolls via
/// [`roll_count_mineshaft`], total weight 80. The lapis entry is dye
/// (351) meta 4 (blue).
pub const MINESHAFT: &[LootEntry] = &[
    LootEntry::new(265, 0, 1, 5, 10), // iron_ingot
    LootEntry::new(266, 0, 1, 3, 5),  // gold_ingot
    LootEntry::new(331, 0, 4, 9, 5),  // redstone
    LootEntry::new(351, 4, 4, 9, 5),  // dye (lapis, meta 4)
    LootEntry::new(264, 0, 1, 2, 3),  // diamond
    LootEntry::new(263, 0, 3, 8, 10), // coal
    LootEntry::new(297, 0, 1, 3, 15), // bread
    LootEntry::new(257, 0, 1, 1, 1),  // iron_pickaxe
    LootEntry::new(28, 0, 4, 8, 1),   // rail
    LootEntry::new(362, 0, 2, 4, 10), // melon_seeds
    LootEntry::new(361, 0, 2, 4, 10), // pumpkin_seeds
    LootEntry::new(329, 0, 1, 1, 3),  // saddle
    LootEntry::new(417, 0, 1, 1, 1),  // iron_horse_armor
    LootEntry::new(403, 0, 1, 1, 1),  // enchanted_book (pre-rolled)
];

/// Stronghold chest corridor, `2 + nextInt(2)` rolls via
/// [`roll_count_stronghold_corridor`], total weight 99.
pub const STRONGHOLD_CORRIDOR: &[LootEntry] = &[
    LootEntry::new(368, 0, 1, 1, 10), // ender_pearl
    LootEntry::new(264, 0, 1, 3, 3),  // diamond
    LootEntry::new(265, 0, 1, 5, 10), // iron_ingot
    LootEntry::new(266, 0, 1, 3, 5),  // gold_ingot
    LootEntry::new(331, 0, 4, 9, 5),  // redstone
    LootEntry::new(297, 0, 1, 3, 15), // bread
    LootEntry::new(260, 0, 1, 3, 15), // apple
    LootEntry::new(257, 0, 1, 1, 5),  // iron_pickaxe
    LootEntry::new(267, 0, 1, 1, 5),  // iron_sword
    LootEntry::new(307, 0, 1, 1, 5),  // iron_chestplate
    LootEntry::new(306, 0, 1, 1, 5),  // iron_helmet
    LootEntry::new(308, 0, 1, 1, 5),  // iron_leggings
    LootEntry::new(309, 0, 1, 1, 5),  // iron_boots
    LootEntry::new(322, 0, 1, 1, 1),  // golden_apple
    LootEntry::new(329, 0, 1, 1, 1),  // saddle
    LootEntry::new(417, 0, 1, 1, 1),  // iron_horse_armor
    LootEntry::new(418, 0, 1, 1, 1),  // golden_horse_armor
    LootEntry::new(419, 0, 1, 1, 1),  // diamond_horse_armor
    LootEntry::new(403, 0, 1, 1, 1),  // enchanted_book (pre-rolled)
];

/// Stronghold library, `1 + nextInt(4)` rolls per chest via
/// [`roll_count_library`], total weight 44. The enchanted book entry
/// rolls 1–5 copies (weight 2); because the book stacks to 1, a roll
/// above 1 is split into individual slot placements by [`roll_chest`].
pub const LIBRARY: &[LootEntry] = &[
    LootEntry::new(340, 0, 1, 3, 20), // book
    LootEntry::new(339, 0, 2, 7, 20), // paper
    LootEntry::new(358, 0, 1, 1, 1),  // map (filled)
    LootEntry::new(345, 0, 1, 1, 1),  // compass
    LootEntry::new(403, 0, 1, 5, 2),  // enchanted_book (pre-rolled)
];

/// Stronghold room crossing, `1 + nextInt(4)` rolls via
/// [`roll_count_crossing`], total weight 62.
pub const CROSSING: &[LootEntry] = &[
    LootEntry::new(265, 0, 1, 5, 10), // iron_ingot
    LootEntry::new(266, 0, 1, 3, 5),  // gold_ingot
    LootEntry::new(331, 0, 4, 9, 5),  // redstone
    LootEntry::new(263, 0, 3, 8, 10), // coal
    LootEntry::new(297, 0, 1, 3, 15), // bread
    LootEntry::new(260, 0, 1, 3, 15), // apple
    LootEntry::new(257, 0, 1, 1, 1),  // iron_pickaxe
    LootEntry::new(403, 0, 1, 1, 1),  // enchanted_book (pre-rolled)
];

/// Nether bridge (fortress) chest, `2 + nextInt(4)` rolls via
/// [`roll_count_nether_bridge`], total weight 73. No enchanted book.
pub const NETHER_BRIDGE: &[LootEntry] = &[
    LootEntry::new(264, 0, 1, 3, 5),  // diamond
    LootEntry::new(265, 0, 1, 5, 5),  // iron_ingot
    LootEntry::new(266, 0, 1, 3, 15), // gold_ingot
    LootEntry::new(283, 0, 1, 1, 5),  // golden_sword
    LootEntry::new(315, 0, 1, 1, 5),  // golden_chestplate
    LootEntry::new(259, 0, 1, 1, 5),  // flint_and_steel
    LootEntry::new(372, 0, 3, 7, 5),  // nether_wart
    LootEntry::new(329, 0, 1, 1, 10), // saddle
    LootEntry::new(418, 0, 1, 1, 8),  // golden_horse_armor
    LootEntry::new(417, 0, 1, 1, 5),  // iron_horse_armor
    LootEntry::new(419, 0, 1, 1, 3),  // diamond_horse_armor
    LootEntry::new(49, 0, 2, 4, 2),   // obsidian
];

// ---------------------------------------------------------------------------
// Enchanted books (`addRandomEnchantment` at power 30, book enchantability 1)
// ---------------------------------------------------------------------------

/// Enchantments rolled onto a pre-rolled book (also reused as the
/// enchantment payload of enchantable fishing results).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookSpec {
    pub enchantments: Vec<(u16, u8)>,
}

/// (legacy enchantment id, weight, max level) for the 25 enchantments,
/// in legacy-id (registration) order.
const ENCHANTMENTS: &[(u16, u32, u8)] = &[
    (0, 10, 4),  // protection
    (1, 5, 4),   // fire_protection
    (2, 5, 4),   // feather_falling
    (3, 2, 4),   // blast_protection
    (4, 5, 4),   // projectile_protection
    (5, 2, 3),   // respiration
    (6, 2, 1),   // aqua_affinity
    (7, 1, 3),   // thorns
    (8, 2, 3),   // depth_strider
    (16, 10, 5), // sharpness
    (17, 5, 5),  // smite
    (18, 5, 5),  // bane_of_arthropods
    (19, 5, 2),  // knockback
    (20, 2, 2),  // fire_aspect
    (21, 2, 3),  // looting
    (32, 10, 5), // efficiency
    (33, 1, 1),  // silk_touch
    (34, 5, 3),  // unbreaking
    (35, 2, 3),  // fortune
    (48, 10, 5), // power
    (49, 2, 2),  // punch
    (50, 2, 1),  // flame
    (51, 1, 1),  // infinity
    (61, 2, 3),  // luck_of_the_sea
    (62, 2, 3),  // lure
];

fn enchantment_weight(id: u16) -> u32 {
    ENCHANTMENTS
        .iter()
        .find(|(eid, _, _)| *eid == id)
        .map(|(_, w, _)| *w)
        .unwrap_or(0)
}

/// Minimum enchantability power at which `level` of enchantment `id`
/// can appear (1.8.9 subclass formulas).
fn min_enchantability(id: u16, level: i32) -> i32 {
    match id {
        0 => 1 + (level - 1) * 11,
        1 => 10 + (level - 1) * 8,
        2 => 5 + (level - 1) * 6,
        3 => 5 + (level - 1) * 8,
        4 => 3 + (level - 1) * 6,
        5 => 10 * level,
        6 => 1,
        7 => 10 + 20 * (level - 1),
        8 => 10 * level,
        16 => 1 + (level - 1) * 11,
        17 | 18 => 5 + (level - 1) * 8,
        19 => 5 + 20 * (level - 1),
        20 => 10 + 20 * (level - 1),
        21 | 35 | 61 => 15 + 9 * (level - 1),
        32 => 1 + 10 * (level - 1),
        33 => 15,
        34 => 5 + 8 * (level - 1),
        48 => 1 + 10 * (level - 1),
        49 => 12 + 20 * (level - 1),
        50 | 51 => 20,
        62 => 15 + 9 * (level - 1),
        _ => i32::MAX,
    }
}

/// Maximum enchantability power at which `level` of enchantment `id`
/// can appear. Several subclasses define max via the *base* class
/// minimum (`1 + 10 * level`) plus 50 — reproduced exactly.
fn max_enchantability(id: u16, level: i32) -> i32 {
    let base_plus_50 = 1 + 10 * level + 50;
    match id {
        0 => min_enchantability(id, level) + 20,
        1 | 3 => min_enchantability(id, level) + 12,
        2 => min_enchantability(id, level) + 10,
        4 => min_enchantability(id, level) + 15,
        5 => min_enchantability(id, level) + 30,
        6 => min_enchantability(id, level) + 40,
        7 | 19 | 20 | 21 | 32 | 33 | 34 | 35 | 61 | 62 => base_plus_50,
        8 => min_enchantability(id, level) + 15,
        16..=18 => min_enchantability(id, level) + 20,
        48 => min_enchantability(id, level) + 15,
        49 => min_enchantability(id, level) + 25,
        50 | 51 => 50,
        _ => i32::MIN,
    }
}

/// The original `canApplyTogether` relation, asymmetric exactly as in
/// 1.8.9: the *chosen* enchantment's class decides. Protection types
/// 0/1/3/4 (ids 0/1/3/4) are mutually exclusive, feather falling (2)
/// combines with all of them; sharpness/smite/bane (16/17/18) are
/// mutually exclusive; any loot-bonus enchantment (21/35/61) rejects
/// silk touch (33), and silk touch rejects fortune (35) — but silk
/// touch chosen first does *not* reject looting/luck-of-the-sea.
fn can_apply_together(chosen: u16, candidate: u16) -> bool {
    if chosen == candidate {
        return false;
    }
    match chosen {
        // protection family: feather (2) is compatible with 0/1/3/4,
        // the others are not compatible with each other.
        0 | 1 | 3 | 4 => !(matches!(candidate, 0 | 1 | 3 | 4)),
        2 => true,
        16..=18 => !matches!(candidate, 16..=18),
        21 | 35 | 61 => candidate != 33,
        33 => candidate != 35,
        _ => true,
    }
}

/// Weighted pick over the candidate enchantment list (one `nextInt`
/// draw over the summed candidate weights, reject-and-walk).
fn pick_enchantment(rand: &mut JavaRandom, candidates: &[(u16, u8)]) -> (u16, u8) {
    let total: u32 = candidates
        .iter()
        .map(|(id, _)| enchantment_weight(*id))
        .sum();
    let mut roll = rand.next_int_bound(total as i32);
    for &(id, level) in candidates {
        roll -= enchantment_weight(id) as i32;
        if roll < 0 {
            return (id, level);
        }
    }
    unreachable!("enchantment pick fell through candidates")
}

/// The shared `addRandomEnchantment(rand, stack, power)` core for an
/// item of enchantability 1 (book, bow and fishing rod all have 1).
/// `allowed == None` means every enchantment may apply (book);
/// otherwise only the listed ids are candidates (item-type filter).
///
/// Draw order is exact: two `nextInt(1)` (enchantability 1 halved to 0,
/// bound 1 — kept to consume the stream), two `nextFloat`, one weighted
/// pick, then the `nextInt(50) <= l` continuation loop (a fresh
/// `nextInt(50)` per check, `l >>= 1` after each accepted round).
fn add_random_enchantment(
    rand: &mut JavaRandom,
    power: i32,
    allowed: Option<&[u16]>,
) -> Vec<(u16, u8)> {
    let i = 1 + rand.next_int_bound(1) + rand.next_int_bound(1);
    let j = i + power;
    let f = (rand.next_float() + rand.next_float() - 1.0) * 0.15;
    let mut k = (j as f32 * (1.0 + f) + 0.5) as i32;
    if k < 1 {
        k = 1;
    }
    // Candidate map: id -> level, later qualifying levels overwrite
    // earlier ones (windows overlap), position stays at first insert.
    let mut candidates: Vec<(u16, u8)> = Vec::new();
    for &(id, _, max_level) in ENCHANTMENTS {
        if let Some(ids) = allowed {
            if !ids.contains(&id) {
                continue;
            }
        }
        for level in 1..=max_level {
            let l = level as i32;
            if k >= min_enchantability(id, l) && k <= max_enchantability(id, l) {
                match candidates.iter_mut().find(|(eid, _)| *eid == id) {
                    Some(slot) => slot.1 = level,
                    None => candidates.push((id, level)),
                }
            }
        }
    }
    let mut chosen: Vec<(u16, u8)> = Vec::new();
    if !candidates.is_empty() {
        chosen.push(pick_enchantment(rand, &candidates));
        let mut l = k;
        while rand.next_int_bound(50) <= l {
            l >>= 1;
            candidates.retain(|&(cid, _)| {
                chosen
                    .iter()
                    .all(|&(chid, _)| can_apply_together(chid, cid))
            });
            if !candidates.is_empty() {
                let next = pick_enchantment(rand, &candidates);
                chosen.push(next);
            }
        }
    }
    chosen
}

/// Pre-roll the enchanted book for a chest table: power 30, all 25
/// enchantments eligible. Callers of [`roll_chest`] do not call this
/// separately (it rolls internally when the table has a book entry);
/// it is public because structure code and tests roll it directly.
pub fn pre_roll_book(rand: &mut JavaRandom) -> BookSpec {
    BookSpec {
        enchantments: add_random_enchantment(rand, 30, None),
    }
}

// ---------------------------------------------------------------------------
// Mob drops
// ---------------------------------------------------------------------------

/// Mobs with verified 1.8.9 `dropFewItems` formulas. Scope notes:
/// `Slime` is a size-1 slime (larger slimes split and drop nothing);
/// `MagmaCube` is a size > 1 cube (the 1.8.9 code drops magma cream
/// only for size > 1 — size-1 cubes drop nothing). Animal meat always
/// returns the raw item id; a caller whose mob died burning maps to
/// the cooked id (porkchop 319→320, beef 363→364, chicken 365→366,
/// mutton 423→424). `Sheep` assumes an unsheared white sheep (wool
/// 35 meta 0, one block); `Pig` assumes an unsaddled pig.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MobKind {
    Zombie,
    PigZombie,
    Skeleton,
    WitherSkeleton,
    Creeper,
    Spider,
    CaveSpider,
    Enderman,
    Blaze,
    Witch,
    Ghast,
    Slime,
    MagmaCube,
    Pig,
    Cow,
    Chicken,
    Sheep,
    Squid,
}

/// Push `count` copies of an item (skipped when zero, mirroring the
/// drop loops that run zero times), aggregating repeats while keeping
/// first-drop order.
fn push_drop(out: &mut Vec<(u16, u16, u8)>, item: u16, meta: u16, count: i32) {
    if count <= 0 {
        return;
    }
    match out.iter_mut().find(|(i, m, _)| *i == item && *m == meta) {
        Some((_, _, c)) => *c = (*c).saturating_add(count as u8),
        None => out.push((item, meta, count as u8)),
    }
}

/// The generic `dropFewItems` count: `nextInt(3)`, plus
/// `nextInt(looting + 1)` *only when looting > 0*.
fn generic_count(rand: &mut JavaRandom, looting: u8) -> i32 {
    let mut i = rand.next_int_bound(3);
    if looting > 0 {
        i += rand.next_int_bound(looting as i32 + 1);
    }
    i
}

/// Roll the `dropFewItems` table for a mob (not rare drops, not
/// equipment). RNG consumption per mob matches 1.8.9 exactly,
/// including conditional draws (spider eye, blaze, looting bonuses).
/// Returns aggregated `(item_id, meta, count)` in drop order.
pub fn roll_mob_drops(
    rand: &mut JavaRandom,
    mob: MobKind,
    looting: u8,
    recently_hit: bool,
) -> Vec<(u16, u16, u8)> {
    let l = looting as i32;
    let mut out: Vec<(u16, u16, u8)> = Vec::new();
    match mob {
        MobKind::Zombie => push_drop(&mut out, 367, 0, generic_count(rand, looting)),
        MobKind::Creeper => push_drop(&mut out, 289, 0, generic_count(rand, looting)),
        MobKind::Slime => push_drop(&mut out, 341, 0, generic_count(rand, looting)),
        MobKind::PigZombie => {
            push_drop(&mut out, 367, 0, rand.next_int_bound(2 + l));
            push_drop(&mut out, 371, 0, rand.next_int_bound(2 + l));
        }
        MobKind::Skeleton => {
            push_drop(&mut out, 262, 0, rand.next_int_bound(3 + l));
            push_drop(&mut out, 352, 0, rand.next_int_bound(3 + l));
        }
        MobKind::WitherSkeleton => {
            push_drop(&mut out, 263, 0, rand.next_int_bound(3 + l) - 1);
            push_drop(&mut out, 352, 0, rand.next_int_bound(3 + l));
        }
        MobKind::Spider | MobKind::CaveSpider => {
            push_drop(&mut out, 287, 0, generic_count(rand, looting));
            // Eye roll, exact short-circuit: the second draw is only
            // consumed when the first is non-zero (and both only when
            // recently hit). At looting 0 the second draw is nextInt(1).
            if recently_hit && (rand.next_int_bound(3) == 0 || rand.next_int_bound(1 + l) > 0) {
                push_drop(&mut out, 375, 0, 1);
            }
        }
        MobKind::Enderman => push_drop(&mut out, 368, 0, rand.next_int_bound(2 + l)),
        MobKind::Blaze => {
            if recently_hit {
                push_drop(&mut out, 369, 0, rand.next_int_bound(2 + l));
            }
        }
        MobKind::Witch => {
            const WITCH_DROPS: [u16; 8] = [
                348, // glowstone_dust
                353, // sugar
                331, // redstone
                375, // spider_eye
                374, // glass_bottle
                289, // gunpowder
                280, // stick
                280, // stick (listed twice in 1.8.9)
            ];
            let groups = rand.next_int_bound(3) + 1;
            for _ in 0..groups {
                // Order: count die, item pick, then looting bonus die.
                let mut k = rand.next_int_bound(3);
                let item = WITCH_DROPS[rand.next_int_bound(8) as usize];
                if looting > 0 {
                    k += rand.next_int_bound(l + 1);
                }
                push_drop(&mut out, item, 0, k);
            }
        }
        MobKind::Ghast => {
            // Both looting dice are always consumed (nextInt(1) at L0).
            push_drop(
                &mut out,
                370,
                0,
                rand.next_int_bound(2) + rand.next_int_bound(1 + l),
            );
            push_drop(
                &mut out,
                289,
                0,
                rand.next_int_bound(3) + rand.next_int_bound(1 + l),
            );
        }
        MobKind::MagmaCube => {
            let mut i = rand.next_int_bound(4) - 2;
            if looting > 0 {
                i += rand.next_int_bound(l + 1);
            }
            push_drop(&mut out, 378, 0, i);
        }
        MobKind::Pig => {
            push_drop(
                &mut out,
                319,
                0,
                rand.next_int_bound(3) + 1 + rand.next_int_bound(1 + l),
            );
        }
        MobKind::Cow => {
            push_drop(
                &mut out,
                334,
                0,
                rand.next_int_bound(3) + rand.next_int_bound(1 + l),
            );
            push_drop(
                &mut out,
                363,
                0,
                rand.next_int_bound(3) + 1 + rand.next_int_bound(1 + l),
            );
        }
        MobKind::Chicken => {
            push_drop(
                &mut out,
                288,
                0,
                rand.next_int_bound(3) + rand.next_int_bound(1 + l),
            );
            push_drop(&mut out, 365, 0, 1);
        }
        MobKind::Sheep => {
            push_drop(&mut out, 35, 0, 1);
            push_drop(
                &mut out,
                423,
                0,
                rand.next_int_bound(2) + 1 + rand.next_int_bound(1 + l),
            );
        }
        MobKind::Squid => {
            push_drop(&mut out, 351, 15, rand.next_int_bound(3 + l) + 1);
        }
    }
    out
}

/// Vanilla-named alias for [`roll_mob_drops`].
pub fn drop_few_items(
    rand: &mut JavaRandom,
    mob: MobKind,
    looting: u8,
    recently_hit: bool,
) -> Vec<(u16, u16, u8)> {
    roll_mob_drops(rand, mob, looting, recently_hit)
}

/// Per-slot equipment drop chance before looting: `0.085 + 0.01 * looting`
/// (the default `equipmentDropChances` entry is 0.085 for every slot).
pub fn equipment_chance(looting: u8) -> f32 {
    0.085 + looting as f32 * 0.01
}

/// One equipment slot's drop predicate. The float is consumed only when
/// the gate passes (recently hit, or the slot's chance is forced above
/// 1.0 for picked-up gear): vanilla tests
/// `nextFloat() - looting * 0.01 < equipmentDropChances[slot]`.
pub fn roll_equipment_drop(
    rand: &mut JavaRandom,
    looting: u8,
    recently_hit: bool,
    guaranteed: bool,
) -> bool {
    (recently_hit || guaranteed) && rand.next_float() - looting as f32 * 0.01 < 0.085
}

/// Rare drop (`addRandomDrop`): only when recently hit, one float is
/// consumed and compared against `0.025 + 0.01 * looting`; on success
/// the mob's rare pick is rolled (zombie only: one `nextInt(3)`).
/// Mobs without a rare drop return `None` but still consume the float.
pub fn roll_rare_drop(
    rand: &mut JavaRandom,
    mob: MobKind,
    looting: u8,
    recently_hit: bool,
) -> Option<(u16, u16)> {
    if !recently_hit {
        return None;
    }
    if rand.next_float() >= 0.025 + looting as f32 * 0.01 {
        return None;
    }
    match mob {
        MobKind::Zombie => Some(match rand.next_int_bound(3) {
            0 => (265, 0), // iron_ingot
            1 => (391, 0), // carrot
            _ => (392, 0), // potato
        }),
        MobKind::PigZombie => Some((266, 0)),      // gold_ingot
        MobKind::WitherSkeleton => Some((397, 1)), // skull (wither)
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Fishing
// ---------------------------------------------------------------------------

/// Which fishing category a roll landed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FishingCategory {
    Junk,
    Treasure,
    Fish,
}

/// One fishing catch. `damage` is the rolled item damage value for the
/// damaged entries (leather boots / fishing rod / bow), else 0.
/// `enchantments` is non-empty only for enchantable treasure entries
/// (bow, fishing rod, book), rolled at power 30 after the damage roll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FishingResult {
    pub category: FishingCategory,
    pub item_id: u16,
    pub meta: u16,
    pub damage: u16,
    pub enchantments: Vec<(u16, u8)>,
    pub xp: u8,
}

/// (item, meta, weight, max_damage_percent, max_damage, enchantable,
/// enchantment filter for the item type)
struct FishEntry {
    item_id: u16,
    meta: u16,
    weight: u32,
    max_damage_percent: f32,
    max_damage: i32,
    enchantable: bool,
    allowed: Option<&'static [u16]>,
}

const FISH_BOW_ENCHS: &[u16] = &[48, 49, 50, 51];
const FISH_ROD_ENCHS: &[u16] = &[61, 62];

const FISH_JUNK: &[FishEntry] = &[
    FishEntry {
        item_id: 301,
        meta: 0,
        weight: 10,
        max_damage_percent: 0.9,
        max_damage: 65,
        enchantable: false,
        allowed: None,
    }, // leather_boots
    FishEntry {
        item_id: 334,
        meta: 0,
        weight: 10,
        max_damage_percent: 0.0,
        max_damage: 0,
        enchantable: false,
        allowed: None,
    }, // leather
    FishEntry {
        item_id: 352,
        meta: 0,
        weight: 10,
        max_damage_percent: 0.0,
        max_damage: 0,
        enchantable: false,
        allowed: None,
    }, // bone
    FishEntry {
        item_id: 373,
        meta: 0,
        weight: 10,
        max_damage_percent: 0.0,
        max_damage: 0,
        enchantable: false,
        allowed: None,
    }, // potion (water)
    FishEntry {
        item_id: 287,
        meta: 0,
        weight: 5,
        max_damage_percent: 0.0,
        max_damage: 0,
        enchantable: false,
        allowed: None,
    }, // string
    FishEntry {
        item_id: 346,
        meta: 0,
        weight: 2,
        max_damage_percent: 0.9,
        max_damage: 64,
        enchantable: false,
        allowed: None,
    }, // fishing_rod
    FishEntry {
        item_id: 281,
        meta: 0,
        weight: 10,
        max_damage_percent: 0.0,
        max_damage: 0,
        enchantable: false,
        allowed: None,
    }, // bowl
    FishEntry {
        item_id: 280,
        meta: 0,
        weight: 5,
        max_damage_percent: 0.0,
        max_damage: 0,
        enchantable: false,
        allowed: None,
    }, // stick
    FishEntry {
        item_id: 351,
        meta: 15,
        weight: 1,
        max_damage_percent: 0.0,
        max_damage: 0,
        enchantable: false,
        allowed: None,
    }, // dye (ink sac)
    FishEntry {
        item_id: 131,
        meta: 0,
        weight: 10,
        max_damage_percent: 0.0,
        max_damage: 0,
        enchantable: false,
        allowed: None,
    }, // tripwire_hook
    FishEntry {
        item_id: 367,
        meta: 0,
        weight: 10,
        max_damage_percent: 0.0,
        max_damage: 0,
        enchantable: false,
        allowed: None,
    }, // rotten_flesh
];

const FISH_TREASURE: &[FishEntry] = &[
    FishEntry {
        item_id: 111,
        meta: 0,
        weight: 1,
        max_damage_percent: 0.0,
        max_damage: 0,
        enchantable: false,
        allowed: None,
    }, // waterlily
    FishEntry {
        item_id: 421,
        meta: 0,
        weight: 1,
        max_damage_percent: 0.0,
        max_damage: 0,
        enchantable: false,
        allowed: None,
    }, // name_tag
    FishEntry {
        item_id: 329,
        meta: 0,
        weight: 1,
        max_damage_percent: 0.0,
        max_damage: 0,
        enchantable: false,
        allowed: None,
    }, // saddle
    FishEntry {
        item_id: 261,
        meta: 0,
        weight: 1,
        max_damage_percent: 0.25,
        max_damage: 384,
        enchantable: true,
        allowed: Some(FISH_BOW_ENCHS),
    }, // bow
    FishEntry {
        item_id: 346,
        meta: 0,
        weight: 1,
        max_damage_percent: 0.25,
        max_damage: 64,
        enchantable: true,
        allowed: Some(FISH_ROD_ENCHS),
    }, // fishing_rod
    FishEntry {
        item_id: 340,
        meta: 0,
        weight: 1,
        max_damage_percent: 0.0,
        max_damage: 0,
        enchantable: true,
        allowed: None,
    }, // book
];

const FISH_FISH: &[FishEntry] = &[
    FishEntry {
        item_id: 349,
        meta: 0,
        weight: 60,
        max_damage_percent: 0.0,
        max_damage: 0,
        enchantable: false,
        allowed: None,
    }, // cod
    FishEntry {
        item_id: 349,
        meta: 1,
        weight: 25,
        max_damage_percent: 0.0,
        max_damage: 0,
        enchantable: false,
        allowed: None,
    }, // salmon
    FishEntry {
        item_id: 349,
        meta: 2,
        weight: 2,
        max_damage_percent: 0.0,
        max_damage: 0,
        enchantable: false,
        allowed: None,
    }, // clownfish
    FishEntry {
        item_id: 349,
        meta: 3,
        weight: 13,
        max_damage_percent: 0.0,
        max_damage: 0,
        enchantable: false,
        allowed: None,
    }, // pufferfish
];

fn pick_fish<'a>(rand: &mut JavaRandom, table: &'a [FishEntry]) -> &'a FishEntry {
    let total: u32 = table.iter().map(|e| e.weight).sum();
    let mut roll = rand.next_int_bound(total as i32);
    for entry in table {
        roll -= entry.weight as i32;
        if roll < 0 {
            return entry;
        }
    }
    unreachable!("fishing pick fell through table")
}

/// Roll one fishing catch in exact vanilla order:
/// 1. one `nextFloat` against junk/treasure thresholds
///    (`junkP = .10 − .025·LotS − .01·Lure`,
///    `treasureP = .05 + .010·LotS − .01·Lure`, both clamped to [0,1];
///    a single float with subtraction between categories),
/// 2. weighted category pick (one `nextInt(total)`),
/// 3. damage roll for damaged entries (two `nextInt`:
///    inner `nextInt(i)`, outer `nextInt(inner + 1)`, `i` from the
///    float32 percent × max-damage truncation, clamped as in 1.8.9),
/// 4. enchant roll at power 30 for enchantable entries (item-type
///    filtered for bow/rod, all-25 for the book),
/// 5. XP `nextInt(6) + 1` LAST.
pub fn roll_fishing(rand: &mut JavaRandom, luck_of_sea: u8, lure: u8) -> FishingResult {
    let f = rand.next_float();
    let junk_p = (0.10f32 - luck_of_sea as f32 * 0.025 - lure as f32 * 0.01).clamp(0.0, 1.0);
    let treasure_p = (0.05f32 + luck_of_sea as f32 * 0.010 - lure as f32 * 0.01).clamp(0.0, 1.0);
    let (category, table) = if f < junk_p {
        (FishingCategory::Junk, FISH_JUNK)
    } else if f - junk_p < treasure_p {
        (FishingCategory::Treasure, FISH_TREASURE)
    } else {
        (FishingCategory::Fish, FISH_FISH)
    };
    let entry = pick_fish(rand, table);
    let mut damage = 0u16;
    if entry.max_damage_percent > 0.0 {
        let i = (entry.max_damage_percent * entry.max_damage as f32) as i32;
        let inner = rand.next_int_bound(i);
        let mut j = entry.max_damage - rand.next_int_bound(inner + 1);
        if j > i {
            j = i;
        }
        if j < 1 {
            j = 1;
        }
        damage = j as u16;
    }
    let enchantments = if entry.enchantable {
        add_random_enchantment(rand, 30, entry.allowed)
    } else {
        Vec::new()
    };
    let xp = rand.next_int_bound(6) as u8 + 1;
    FishingResult {
        category,
        item_id: entry.item_id,
        meta: entry.meta,
        damage,
        enchantments,
        xp,
    }
}

// ---------------------------------------------------------------------------
// Block drop helpers
// ---------------------------------------------------------------------------

/// Tall-grass seed roll: `1 + nextInt(2·fortune + 1)` attempts, each
/// succeeding on `nextInt(8) == 0`; returns the seed count. (The
/// vanilla block-drop loop additionally spends one `nextFloat` per
/// attempt on its chance check and three floats per spawned item on
/// spawn offsets — those belong to the harvest caller, not this roll.)
pub fn tall_grass_seed_attempts(rand: &mut JavaRandom, fortune: u8) -> usize {
    let attempts = 1 + rand.next_int_bound(2 * fortune as i32 + 1);
    (0..attempts)
        .filter(|_| rand.next_int_bound(8) == 0)
        .count()
}

/// Leaves sapling denominator for the default `getSaplingDropChance`
/// of 20: with fortune > 0 subtract `2 << fortune`, floored at 10.
pub fn leaves_sapling_denominator(fortune: u8) -> i32 {
    leaves_sapling_denominator_with_base(fortune, 20)
}

/// Leaves sapling denominator from an explicit base chance
/// (e.g. jungle leaves use 40 in 1.8.9).
pub fn leaves_sapling_denominator_with_base(fortune: u8, base: i32) -> i32 {
    let mut i = base;
    if fortune > 0 {
        i -= 2 << fortune;
        if i < 10 {
            i = 10;
        }
    }
    i
}

/// Leaves apple denominator (oak leaves only ever roll it in vanilla):
/// base 200, with fortune > 0 subtract `10 << fortune`, floored at 40.
pub fn leaves_apple_denominator(fortune: u8) -> i32 {
    let mut i = 200;
    if fortune > 0 {
        i -= 10 << fortune;
        if i < 40 {
            i = 40;
        }
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_totals_match_agent44() {
        assert_eq!(total_weight(DUNGEON), 108);
        assert_eq!(total_weight(TEMPLE), 73);
        assert_eq!(total_weight(BLACKSMITH), 94);
        assert_eq!(total_weight(BONUS_CHEST), 64);
        assert_eq!(total_weight(MINESHAFT), 80);
        assert_eq!(total_weight(STRONGHOLD_CORRIDOR), 99);
        assert_eq!(total_weight(LIBRARY), 44);
        assert_eq!(total_weight(CROSSING), 62);
        assert_eq!(total_weight(NETHER_BRIDGE), 73);
    }

    #[test]
    fn book_weights_and_roll_counts() {
        // Dungeon/temple/mineshaft/corridor/crossing book weight 1,
        // library book weight 2 with stack 1-5; no-book tables have none.
        for (table, w) in [
            (DUNGEON, 1),
            (TEMPLE, 1),
            (MINESHAFT, 1),
            (STRONGHOLD_CORRIDOR, 1),
            (CROSSING, 1),
        ] {
            let e = table.iter().find(|e| e.item_id == ENCHANTED_BOOK).unwrap();
            assert_eq!(e.weight, w);
            assert_eq!((e.min, e.max), (1, 1));
        }
        let lib = LIBRARY
            .iter()
            .find(|e| e.item_id == ENCHANTED_BOOK)
            .unwrap();
        assert_eq!((lib.weight, lib.min, lib.max), (2, 1, 5));
        for table in [BLACKSMITH, BONUS_CHEST, NETHER_BRIDGE] {
            assert!(table.iter().all(|e| e.item_id != ENCHANTED_BOOK));
        }
        for seed in 0..2000 {
            let mut r = JavaRandom::new(seed);
            assert!((2..=6).contains(&roll_count_temple(&mut r)));
            let mut r = JavaRandom::new(seed);
            assert!((3..=8).contains(&roll_count_blacksmith(&mut r)));
            let mut r = JavaRandom::new(seed);
            assert!((3..=6).contains(&roll_count_mineshaft(&mut r)));
            let mut r = JavaRandom::new(seed);
            assert!((2..=3).contains(&roll_count_stronghold_corridor(&mut r)));
            let mut r = JavaRandom::new(seed);
            assert!((1..=4).contains(&roll_count_crossing(&mut r)));
            let mut r = JavaRandom::new(seed);
            assert!((1..=4).contains(&roll_count_library(&mut r)));
            let mut r = JavaRandom::new(seed);
            assert!((2..=5).contains(&roll_count_nether_bridge(&mut r)));
        }
    }

    #[test]
    fn dungeon_seed42_recorded_and_book_preroll_consumed() {
        // Recorded 2026-12-13 from JavaRandom(42): the book pre-roll
        // runs first (see pre_roll_book test), then 8 rolls of
        // pick/size/slot over 27 slots. BOOK_PREROLL_SEED42 below is
        // the spec consumed before the first roll.
        let mut r = JavaRandom::new(42);
        let out = roll_chest(&mut r, DUNGEON, DUNGEON_ROLLS, 27);
        let got: Vec<(usize, u16, u8)> = out
            .iter()
            .map(|(s, st)| (*s, st.item_id, st.count))
            .collect();
        // Placements 4 and 5 share slot 8: the second overwrites the
        // first in the real inventory (recorded stream, vanilla order).
        assert_eq!(
            got,
            vec![
                (20, 289, 1),
                (9, 297, 1),
                (6, 289, 3),
                (8, 329, 1),
                (8, 417, 1),
                (0, 417, 1),
                (10, 296, 4),
                (21, 296, 3),
            ]
        );
        // A fresh stream at the same seed diverges immediately: the
        // pre-roll consumed draws even though no book need be picked
        // (and would be consumed even if a later roll overwrote it).
        let fresh = JavaRandom::new(42);
        assert_ne!(fresh.raw_seed(), r.raw_seed());
    }

    #[test]
    fn blacksmith_seed7_recorded_no_preroll() {
        // No-book table: the first draw is the first weighted pick.
        let mut r = JavaRandom::new(7);
        let out = roll_chest(&mut r, BLACKSMITH, 3, 27);
        let got: Vec<(usize, u16, u8)> = out
            .iter()
            .map(|(s, st)| (*s, st.item_id, st.count))
            .collect();
        assert_eq!(got, vec![(6, 257, 1), (10, 297, 2), (9, 266, 3)]);
    }

    #[test]
    fn library_book_splits_into_single_copies() {
        // Custom one-entry book table: size roll > 1 splits into
        // single-copy placements, one slot draw each (seed recorded).
        let table = &[LootEntry::new(ENCHANTED_BOOK, 0, 1, 5, 1)];
        let mut r = JavaRandom::new(1234);
        // Pre-roll consumes the front of the stream (table has a book).
        let out = roll_chest(&mut r, table, 1, 27);
        assert!(out.iter().all(|(_, s)| s.item_id == ENCHANTED_BOOK));
        assert!(out.iter().all(|(_, s)| s.count == 1));
        assert!(!out.is_empty());
        assert!(out.iter().all(|(_, s)| !s.enchantments.is_empty()));
        // Recorded exact placements (size roll 5 -> five single copies):
        let got: Vec<(usize, u8)> = out.iter().map(|(s, st)| (*s, st.count)).collect();
        assert_eq!(got, vec![(12, 1), (25, 1), (16, 1), (5, 1), (14, 1)]);
        assert!(out.iter().all(|(_, s)| s.enchantments == vec![(1, 3)]));
    }

    #[test]
    fn pre_roll_book_seed42_recorded() {
        let mut r = JavaRandom::new(42);
        let spec = pre_roll_book(&mut r);
        assert_eq!(spec.enchantments, vec![(32, 3), (0, 3)]);
        // Stream position after the pre-roll (recorded):
        assert_eq!(r.next_int_bound(1000), 519);
    }

    #[test]
    fn fishing_distribution_and_thresholds() {
        // L0/Lure0: junk 10%, treasure 5% — 10000 rolls, wide bands.
        let mut r = JavaRandom::new(20261213);
        let (mut junk, mut treasure, mut fish) = (0u32, 0u32, 0u32);
        for _ in 0..10000 {
            match roll_fishing(&mut r, 0, 0).category {
                FishingCategory::Junk => junk += 1,
                FishingCategory::Treasure => treasure += 1,
                FishingCategory::Fish => fish += 1,
            }
        }
        assert!((500..=1500).contains(&junk), "junk={junk}");
        assert!((250..=750).contains(&treasure), "treasure={treasure}");
        assert_eq!(junk + treasure + fish, 10000);
        // Luck of the Sea 3, Lure 0: junk shrinks to 2.5%, treasure 8%.
        let mut r = JavaRandom::new(20261213);
        let (mut junk, mut treasure) = (0u32, 0u32);
        for _ in 0..10000 {
            match roll_fishing(&mut r, 3, 0).category {
                FishingCategory::Junk => junk += 1,
                FishingCategory::Treasure => treasure += 1,
                FishingCategory::Fish => {}
            }
        }
        assert!(junk < 500, "junk={junk}");
        assert!(treasure > 600, "treasure={treasure}");
        // XP is always in 1..=6 and rolled last (seed-recorded below).
        let mut r = JavaRandom::new(99);
        for _ in 0..1000 {
            let res = roll_fishing(&mut r, 0, 0);
            assert!((1..=6).contains(&res.xp));
        }
    }

    #[test]
    fn fishing_seed99_first_results_recorded() {
        let mut r = JavaRandom::new(99);
        let a = roll_fishing(&mut r, 0, 0);
        let b = roll_fishing(&mut r, 0, 0);
        let c = roll_fishing(&mut r, 0, 0);
        assert_eq!(
            (a.category, a.item_id, a.meta, a.damage, a.xp),
            (FishingCategory::Fish, 349, 0, 0, 4)
        );
        assert_eq!(
            (b.category, b.item_id, b.meta, b.damage, b.xp),
            (FishingCategory::Fish, 349, 0, 0, 3)
        );
        assert_eq!(
            (c.category, c.item_id, c.meta, c.damage, c.xp),
            (FishingCategory::Fish, 349, 0, 0, 3)
        );
    }

    #[test]
    fn rare_drop_requires_recent_hit_and_float() {
        // Not recently hit: no draw at all.
        let mut r = JavaRandom::new(555);
        let before = r.raw_seed();
        assert_eq!(roll_rare_drop(&mut r, MobKind::Zombie, 3, false), None);
        assert_eq!(r.raw_seed(), before);
        // Recently hit but failing the float: exactly the float consumed
        // (recorded seed 555 L3 zombie -> None, stream advanced by one
        // nextFloat = one next(24) step).
        let mut r = JavaRandom::new(555);
        let res = roll_rare_drop(&mut r, MobKind::Zombie, 3, true);
        assert_eq!(res, None);
        assert_eq!(r.raw_seed(), 191_855_727_482_329);
    }

    #[test]
    fn mob_drop_formulas_recorded() {
        let mut r = JavaRandom::new(31415);
        assert_eq!(
            roll_mob_drops(&mut r, MobKind::Spider, 0, true),
            vec![(287, 0, 1)]
        );
        let mut r = JavaRandom::new(2718);
        assert_eq!(
            roll_mob_drops(&mut r, MobKind::Witch, 0, false),
            vec![(348, 0, 2), (353, 0, 1)]
        );
        let mut r = JavaRandom::new(161);
        assert_eq!(
            roll_mob_drops(&mut r, MobKind::Skeleton, 3, false),
            vec![(262, 0, 4), (352, 0, 4)]
        );
        let mut r = JavaRandom::new(161);
        assert_eq!(
            roll_mob_drops(&mut r, MobKind::WitherSkeleton, 3, false),
            vec![(263, 0, 3), (352, 0, 4)]
        );
        // Blaze not recently hit: no draw, no rods.
        let mut r = JavaRandom::new(161);
        let before = r.raw_seed();
        assert!(roll_mob_drops(&mut r, MobKind::Blaze, 3, false).is_empty());
        assert_eq!(r.raw_seed(), before);
    }

    #[test]
    fn equipment_and_block_helpers() {
        assert_eq!(equipment_chance(0), 0.085);
        assert!((equipment_chance(3) - 0.115).abs() < 1e-6);
        // Gate closed: no float consumed.
        let mut r = JavaRandom::new(8);
        let before = r.raw_seed();
        assert!(!roll_equipment_drop(&mut r, 3, false, false));
        assert_eq!(r.raw_seed(), before);
        // Recorded: seed 8, gate open at L3 still fails the float test.
        let mut r = JavaRandom::new(8);
        assert!(!roll_equipment_drop(&mut r, 3, true, false));

        assert_eq!(leaves_sapling_denominator(0), 20);
        assert_eq!(leaves_sapling_denominator(1), 16);
        assert_eq!(leaves_sapling_denominator(2), 12);
        assert_eq!(leaves_sapling_denominator(3), 10);
        assert_eq!(leaves_sapling_denominator_with_base(0, 40), 40);
        assert_eq!(leaves_apple_denominator(0), 200);
        assert_eq!(leaves_apple_denominator(1), 180);
        assert_eq!(leaves_apple_denominator(2), 160);
        assert_eq!(leaves_apple_denominator(3), 120);

        let mut r = JavaRandom::new(60606);
        assert_eq!(tall_grass_seed_attempts(&mut r, 0), 0);
    }

    #[test]
    fn counted_temple_book_before_count_order() {
        // Hand-trace (seed 1234, vanilla order book -> count -> rolls):
        // 1. TEMPLE contains a book, so pre_roll_book runs FIRST:
        //    nextInt(1), nextInt(1), nextFloat, nextFloat, the weighted
        //    enchantment pick and the nextInt(50) continuation loop
        //    yield enchantments [(1, 3)] (verified by running
        //    pre_roll_book on a fresh seed-1234 stream).
        // 2. Temple count SECOND: 2 + nextInt(5) = 6 rolls.
        // 3. Per roll: nextInt(73) weighted pick, nextInt(size span),
        //    nextInt(27) slot — six times, giving the recorded
        //    placements below. No book is picked, so the pre-rolled
        //    spec never surfaces in the output, but its draws still
        //    shifted every subsequent roll.
        let mut r = JavaRandom::new(1234);
        let counted = roll_chest_counted(&mut r, TEMPLE, ChestRolls::Temple, 27);
        let got: Vec<(usize, u16, u8)> = counted
            .iter()
            .map(|(s, st)| (*s, st.item_id, st.count))
            .collect();
        assert_eq!(
            got,
            vec![
                (25, 329, 1),
                (14, 352, 6),
                (0, 264, 3),
                (22, 266, 2),
                (7, 266, 4),
                (9, 367, 4),
            ]
        );

        // The old count-first composition from the same seed consumes
        // count -> book -> rolls and diverges immediately (verified:
        // manual n = 5 with first placement (5, 352, 5), versus the
        // counted n = 6 placements above).
        let mut r = JavaRandom::new(1234);
        let n = roll_count_temple(&mut r);
        let manual = roll_chest(&mut r, TEMPLE, n, 27);
        let manual_got: Vec<(usize, u16, u8)> = manual
            .iter()
            .map(|(s, st)| (*s, st.item_id, st.count))
            .collect();
        assert_ne!(got, manual_got);

        // ChestRolls::Fixed consumes no draw (counted ≡ roll_chest).
        let mut r = JavaRandom::new(99);
        let before = r.raw_seed();
        assert_eq!(ChestRolls::Fixed(3).roll_count(&mut r), 3);
        assert_eq!(r.raw_seed(), before);
        let mut r = JavaRandom::new(99);
        let counted_fixed = roll_chest_counted(&mut r, DUNGEON, ChestRolls::Fixed(8), 27);
        let mut r = JavaRandom::new(99);
        assert_eq!(counted_fixed, roll_chest(&mut r, DUNGEON, 8, 27));
    }
}
