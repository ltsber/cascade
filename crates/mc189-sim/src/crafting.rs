//! Vanilla 1.8.9 crafting recipes (core set) and the matcher shared
//! by the player 2x2 grid and the workbench 3x3 grid.
//!
//! The matcher extends [`crate::inventory::Recipe`] in one way: an
//! ingredient may name a small group of equivalent stacks
//! ([`Ingredient::AnyOf`]), which is how the original's
//! ore-dictionary entries (any log, any plank type, any wool colour)
//! behave. Damage matching follows the inventory rules: a pattern
//! damage of -1 (or 32767) matches any damage, otherwise the damage
//! must be equal. Shaped recipes match at any offset in the grid and
//! under horizontal mirroring; cells outside the placed pattern must
//! be empty. Shapeless recipes match the ingredient multiset against
//! the nonempty grid cells in any placement.
//!
//! [`vanilla_recipes`] builds the table once (lazily) from the
//! builder helpers below. Per-wood-type outputs (stairs, doors,
//! fences, fence gates, slabs, planks from logs) are generated per
//! wood type because their result damage/id varies by type; recipes
//! the original accepts from any plank type (sticks, tools, chest,
//! ...) use a damage-wildcard plank ingredient, so mixed plank types
//! in one recipe match, as in the original.

use crate::inventory::{damage_matches, ItemStack};
use std::sync::OnceLock;

/// One crafting ingredient slot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ingredient {
    /// Exact item id with a damage rule (-1/32767 = any damage).
    Item(u16, i32),
    /// Any of a static group of (id, damage-rule) pairs (the
    /// ore-dictionary stand-in: e.g. any log is
    /// `[(17, -1), (162, -1)]`).
    AnyOf(&'static [(u16, i32)]),
}

impl Ingredient {
    pub fn item(id: u16, damage: i32) -> Self {
        Ingredient::Item(id, damage)
    }

    /// Any damage of `id` (the usual plank/log/wool form).
    pub fn any_damage(id: u16) -> Self {
        Ingredient::Item(id, -1)
    }

    pub fn matches(&self, stack: &ItemStack) -> bool {
        if stack.is_empty() {
            return false;
        }
        match self {
            Ingredient::Item(id, damage) => {
                stack.id == *id && damage_matches(*damage, stack.damage)
            }
            Ingredient::AnyOf(group) => group
                .iter()
                .any(|&(id, damage)| stack.id == id && damage_matches(damage, stack.damage)),
        }
    }
}

/// Shaped (pattern grid) or shapeless (ingredient multiset) recipe.
#[derive(Debug, Clone, PartialEq)]
pub enum CraftKind {
    /// Rows of cells; `None` must be empty. Ragged rows pad empty.
    Shaped(Vec<Vec<Option<Ingredient>>>),
    /// Ingredients in any placement; each takes a distinct stack.
    Shapeless(Vec<Ingredient>),
}

/// One recipe: kind plus the result stack it produces.
#[derive(Debug, Clone, PartialEq)]
pub struct CraftRecipe {
    /// Short stable recipe name (diagnostics/tests).
    pub name: &'static str,
    pub kind: CraftKind,
    pub result: ItemStack,
}

impl CraftRecipe {
    pub fn matches(&self, grid: &[Option<ItemStack>], width: usize, height: usize) -> bool {
        if width == 0 || height == 0 || grid.len() != width.saturating_mul(height) {
            return false;
        }
        match &self.kind {
            CraftKind::Shaped(pattern) => shaped_matches(pattern, grid, width, height),
            CraftKind::Shapeless(ingredients) => shapeless_matches(ingredients, grid),
        }
    }
}

fn shaped_matches(
    pattern: &[Vec<Option<Ingredient>>],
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
    let cell = |x: usize, y: usize, mirrored: bool| -> Option<Ingredient> {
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
                        let actual = grid[gy * width + gx].as_ref().filter(|s| !s.is_empty());
                        let ok = match (expected, actual) {
                            (None, None) => true,
                            (Some(ingredient), Some(stack)) => ingredient.matches(stack),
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

fn shapeless_matches(ingredients: &[Ingredient], grid: &[Option<ItemStack>]) -> bool {
    let stacks: Vec<&ItemStack> = grid
        .iter()
        .filter_map(|s| s.as_ref())
        .filter(|s| !s.is_empty())
        .collect();
    if stacks.len() != ingredients.len() {
        return false;
    }
    fn assign(
        ingredients: &[Ingredient],
        stacks: &[&ItemStack],
        index: usize,
        used: &mut [bool],
    ) -> bool {
        if index == ingredients.len() {
            return true;
        }
        for (i, stack) in stacks.iter().enumerate() {
            if !used[i] && ingredients[index].matches(stack) {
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

/// Result stack for `grid` (row-major, `width` x `height`) under the
/// vanilla recipe table, or `None` when no recipe matches. This is
/// the single matcher behind both the 2x2 player grid and the 3x3
/// workbench grid.
pub fn crafting_result(
    grid: &[Option<ItemStack>],
    width: usize,
    height: usize,
) -> Option<ItemStack> {
    vanilla_recipes()
        .iter()
        .find(|recipe| recipe.matches(grid, width, height))
        .map(|recipe| recipe.result.clone())
        .filter(|s| !s.is_empty())
}

/// Take the crafting result for `grid` onto `cursor`, consuming one
/// item from every nonempty grid cell on success (the ingredients
/// the match used). Succeeds only when the whole result fits the
/// cursor (empty, or mergeable with room under `max_stack`); on
/// failure nothing changes. Returns the taken result stack.
pub fn take_crafting_result(
    grid: &mut [Option<ItemStack>],
    width: usize,
    height: usize,
    cursor: &mut Option<ItemStack>,
    max_stack: u8,
) -> Option<ItemStack> {
    let result = crafting_result(grid, width, height)?;
    match cursor.clone() {
        None => *cursor = Some(result.clone()),
        Some(mut existing) => {
            if !existing.can_merge_with(&result)
                || existing.count.saturating_add(result.count) > max_stack
            {
                return None;
            }
            existing.count += result.count;
            *cursor = Some(existing);
        }
    }
    for cell in grid.iter_mut() {
        if let Some(stack) = cell {
            if stack.count <= 1 {
                *cell = None;
            } else {
                stack.count -= 1;
            }
        }
    }
    Some(result)
}

/// The vanilla recipe table (built once, lazily).
pub fn vanilla_recipes() -> &'static [CraftRecipe] {
    static RECIPES: OnceLock<Vec<CraftRecipe>> = OnceLock::new();
    RECIPES.get_or_init(build_recipes)
}

/// Number of recipes in the table.
pub fn recipe_count() -> usize {
    vanilla_recipes().len()
}

// ---------------------------------------------------------------------
// Table builder. Ids are numeric 1.8.9 ids (registry blocks/items).
// ---------------------------------------------------------------------

fn it(id: u16) -> Ingredient {
    Ingredient::Item(id, 0)
}

fn itd(id: u16, damage: i32) -> Ingredient {
    Ingredient::Item(id, damage)
}

fn any(id: u16) -> Ingredient {
    Ingredient::Item(id, -1)
}

fn o(ingredient: Ingredient) -> Option<Ingredient> {
    Some(ingredient)
}

fn out(id: u16, count: u8, damage: u16) -> ItemStack {
    ItemStack::new(id, count, damage)
}

fn shaped(
    recipes: &mut Vec<CraftRecipe>,
    name: &'static str,
    rows: Vec<Vec<Option<Ingredient>>>,
    result: ItemStack,
) {
    recipes.push(CraftRecipe {
        name,
        kind: CraftKind::Shaped(rows),
        result,
    });
}

fn shapeless(
    recipes: &mut Vec<CraftRecipe>,
    name: &'static str,
    ingredients: Vec<Ingredient>,
    result: ItemStack,
) {
    recipes.push(CraftRecipe {
        name,
        kind: CraftKind::Shapeless(ingredients),
        result,
    });
}

/// 2x2 square of four identical ingredients (snow block, clay block,
/// wool from string, prismarine, ...).
fn sq22(recipes: &mut Vec<CraftRecipe>, name: &'static str, ing: Ingredient, result: ItemStack) {
    shaped(
        recipes,
        name,
        vec![vec![o(ing), o(ing)], vec![o(ing), o(ing)]],
        result,
    );
}

/// Ring of eight `ring` around one `center` (3x3): note block, jukebox,
/// compass, clock, map, dark prismarine, stained glass, golden apple.
fn ring(
    recipes: &mut Vec<CraftRecipe>,
    name: &'static str,
    ring: Ingredient,
    center: Ingredient,
    result: ItemStack,
) {
    shaped(
        recipes,
        name,
        vec![
            vec![o(ring), o(ring), o(ring)],
            vec![o(ring), o(center), o(ring)],
            vec![o(ring), o(ring), o(ring)],
        ],
        result,
    );
}

/// Hollow ring of eight `ring` around an empty centre (chest, furnace).
fn hollow(recipes: &mut Vec<CraftRecipe>, name: &'static str, ring: Ingredient, result: ItemStack) {
    shaped(
        recipes,
        name,
        vec![
            vec![o(ring), o(ring), o(ring)],
            vec![o(ring), None, o(ring)],
            vec![o(ring), o(ring), o(ring)],
        ],
        result,
    );
}

fn build_recipes() -> Vec<CraftRecipe> {
    let mut r: Vec<CraftRecipe> = Vec::with_capacity(300);

    // Shared ingredient shorthands.
    let planks = any(5); // block 5, any wood-type damage
    let stick = it(280);
    let cobble = it(4);
    let iron = it(265);
    let gold = it(266);
    let diamond = it(264);
    let wool = any(35);

    // -- Per-wood-type recipes (result varies by type) ---------------
    // (plank damage, log (id, damage), stairs block, door item,
    //  fence block, fence-gate block)
    type WoodRow = (u16, (u16, u16), u16, u16, u16, u16);
    let woods: [WoodRow; 6] = [
        (0, (17, 0), 53, 324, 85, 107),    // oak
        (1, (17, 1), 134, 427, 188, 183),  // spruce
        (2, (17, 2), 135, 428, 189, 184),  // birch
        (3, (17, 3), 136, 429, 190, 185),  // jungle
        (4, (162, 0), 163, 430, 192, 187), // acacia
        (5, (162, 1), 164, 431, 191, 186), // dark oak
    ];
    for &(plank_dmg, (log_id, log_dmg), stairs, door, fence, gate) in &woods {
        let p = itd(5, i32::from(plank_dmg));
        // Log -> 4 planks of its type (shapeless single).
        shapeless(
            &mut r,
            "planks_from_log",
            vec![itd(log_id, i32::from(log_dmg))],
            out(5, 4, plank_dmg),
        );
        // 3 planks in a row -> 6 wooden slabs of the type.
        shaped(
            &mut r,
            "wooden_slab",
            vec![vec![o(p), o(p), o(p)]],
            out(126, 6, plank_dmg),
        );
        // Staircase -> 4 stairs of the type.
        shaped(
            &mut r,
            "wooden_stairs",
            vec![
                vec![o(p), None, None],
                vec![o(p), o(p), None],
                vec![o(p), o(p), o(p)],
            ],
            out(stairs, 4, 0),
        );
        // Two columns of three planks -> 3 doors of the type.
        shaped(
            &mut r,
            "wooden_door",
            vec![vec![o(p), o(p)], vec![o(p), o(p)], vec![o(p), o(p)]],
            out(door, 3, 0),
        );
        // Planks and sticks -> 3 fences of the type.
        shaped(
            &mut r,
            "wooden_fence",
            vec![vec![o(p), o(stick), o(p)], vec![o(p), o(stick), o(p)]],
            out(fence, 3, 0),
        );
        // Stick/plank frame -> 1 fence gate of the type.
        shaped(
            &mut r,
            "wooden_fence_gate",
            vec![
                vec![o(stick), o(p), o(stick)],
                vec![o(stick), o(p), o(stick)],
            ],
            out(gate, 1, 0),
        );
    }
    // Oak trapdoor only in 1.8 (per-type trapdoors are later).
    shaped(
        &mut r,
        "oak_trapdoor",
        vec![
            vec![o(planks), o(planks)],
            vec![o(planks), o(planks)],
            vec![o(planks), o(planks)],
        ],
        out(96, 2, 0),
    );

    // -- Any-plank basics ---------------------------------------------
    // Two planks vertical -> 4 sticks.
    shaped(
        &mut r,
        "sticks",
        vec![vec![o(planks)], vec![o(planks)]],
        out(280, 4, 0),
    );
    // 2x2 planks -> crafting table.
    shaped(
        &mut r,
        "crafting_table",
        vec![vec![o(planks), o(planks)], vec![o(planks), o(planks)]],
        out(58, 1, 0),
    );
    // Eight planks in a ring, centre empty -> chest.
    hollow(&mut r, "chest", planks, out(54, 1, 0));
    // U of five planks -> boat (single boat item 333 in 1.8).
    shaped(
        &mut r,
        "boat",
        vec![
            vec![o(planks), None, o(planks)],
            vec![o(planks), o(planks), o(planks)],
        ],
        out(333, 1, 0),
    );
    // Bowl: three planks in a shallow V.
    shaped(
        &mut r,
        "bowl",
        vec![
            vec![o(planks), None, o(planks)],
            vec![None, o(planks), None],
        ],
        out(281, 4, 0),
    );
    // Two planks side by side -> wooden pressure plate (any type).
    shaped(
        &mut r,
        "wooden_pressure_plate",
        vec![vec![o(planks), o(planks)]],
        out(72, 1, 0),
    );
    // One plank -> wooden button.
    shapeless(&mut r, "wooden_button", vec![planks], out(143, 1, 0));
    // Two plank rows over a stick -> 3 signs.
    shaped(
        &mut r,
        "sign",
        vec![
            vec![o(planks), o(planks), o(planks)],
            vec![o(planks), o(planks), o(planks)],
            vec![None, o(stick), None],
        ],
        out(323, 3, 0),
    );
    // Stick lattice -> 3 ladders.
    shaped(
        &mut r,
        "ladder",
        vec![
            vec![o(stick), None, o(stick)],
            vec![o(stick), o(stick), o(stick)],
            vec![o(stick), None, o(stick)],
        ],
        out(65, 3, 0),
    );
    // Wool row over plank row -> bed.
    shaped(
        &mut r,
        "bed",
        vec![
            vec![o(wool), o(wool), o(wool)],
            vec![o(planks), o(planks), o(planks)],
        ],
        out(355, 1, 0),
    );
    // Six wool of one colour over a stick -> banner. The item damage
    // is the dye damage (15 - wool colour meta), as in RecipesBanners.
    for color in 0u16..16 {
        let w = itd(35, i32::from(color));
        shaped(
            &mut r,
            "banner",
            vec![
                vec![o(w), o(w), o(w)],
                vec![o(w), o(w), o(w)],
                vec![None, o(stick), None],
            ],
            out(425, 1, 15 - color),
        );
    }

    // -- Tools (per material: sword, shovel, pickaxe, axe, hoe) ------
    // (head ingredient, sword, shovel, pickaxe, axe, hoe)
    let tool_mats: [(Ingredient, u16, u16, u16, u16, u16); 5] = [
        (planks, 268, 269, 270, 271, 290),  // wooden
        (cobble, 272, 273, 274, 275, 291),  // stone
        (iron, 267, 256, 257, 258, 292),    // iron
        (gold, 283, 284, 285, 286, 294),    // golden
        (diamond, 276, 277, 278, 279, 293), // diamond
    ];
    for &(head, sword, shovel, pickaxe, axe, hoe) in &tool_mats {
        shaped(
            &mut r,
            "sword",
            vec![vec![o(head)], vec![o(head)], vec![o(stick)]],
            out(sword, 1, 0),
        );
        shaped(
            &mut r,
            "shovel",
            vec![vec![o(head)], vec![o(stick)], vec![o(stick)]],
            out(shovel, 1, 0),
        );
        shaped(
            &mut r,
            "pickaxe",
            vec![
                vec![o(head), o(head), o(head)],
                vec![None, o(stick), None],
                vec![None, o(stick), None],
            ],
            out(pickaxe, 1, 0),
        );
        shaped(
            &mut r,
            "axe",
            vec![
                vec![o(head), o(head), None],
                vec![o(head), o(stick), None],
                vec![None, o(stick), None],
            ],
            out(axe, 1, 0),
        );
        shaped(
            &mut r,
            "hoe",
            vec![
                vec![o(head), o(head), None],
                vec![None, o(stick), None],
                vec![None, o(stick), None],
            ],
            out(hoe, 1, 0),
        );
    }

    // -- Armor (per material: helmet, chestplate, leggings, boots) ---
    let armor_mats: [(Ingredient, u16, u16, u16, u16); 4] = [
        (it(334), 298, 299, 300, 301), // leather
        (iron, 306, 307, 308, 309),    // iron
        (gold, 314, 315, 316, 317),    // golden
        (diamond, 310, 311, 312, 313), // diamond
    ];
    for &(mat, helmet, chestplate, leggings, boots) in &armor_mats {
        shaped(
            &mut r,
            "helmet",
            vec![vec![o(mat), o(mat), o(mat)], vec![o(mat), None, o(mat)]],
            out(helmet, 1, 0),
        );
        shaped(
            &mut r,
            "chestplate",
            vec![
                vec![o(mat), None, o(mat)],
                vec![o(mat), o(mat), o(mat)],
                vec![o(mat), o(mat), o(mat)],
            ],
            out(chestplate, 1, 0),
        );
        shaped(
            &mut r,
            "leggings",
            vec![
                vec![o(mat), o(mat), o(mat)],
                vec![o(mat), None, o(mat)],
                vec![o(mat), None, o(mat)],
            ],
            out(leggings, 1, 0),
        );
        shaped(
            &mut r,
            "boots",
            vec![vec![o(mat), None, o(mat)], vec![o(mat), None, o(mat)]],
            out(boots, 1, 0),
        );
    }

    // -- Stone-family slabs and stairs --------------------------------
    // Stone slab (44) metas follow the registry double-slab variant
    // order with meta 2 reserved: stone 0, sandstone 1, cobble 3,
    // brick 4, stone brick 5, nether brick 6, quartz 7.
    let slab_mats: [(Ingredient, u16); 7] = [
        (itd(1, 0), 0),
        (itd(24, 0), 1),
        (cobble, 3),
        (it(45), 4),
        (itd(98, 0), 5),
        (it(112), 6),
        (it(155), 7),
    ];
    for &(mat, meta) in &slab_mats {
        shaped(
            &mut r,
            "stone_slab",
            vec![vec![o(mat), o(mat), o(mat)]],
            out(44, 6, meta),
        );
    }
    // (material, stairs block)
    let stair_mats: [(Ingredient, u16); 7] = [
        (cobble, 67),
        (it(45), 108),
        (itd(98, 0), 109),
        (it(112), 114),
        (itd(24, 0), 128),
        (it(155), 156),
        (itd(179, 0), 180),
    ];
    for &(mat, stairs) in &stair_mats {
        shaped(
            &mut r,
            "stone_stairs",
            vec![
                vec![o(mat), None, None],
                vec![o(mat), o(mat), None],
                vec![o(mat), o(mat), o(mat)],
            ],
            out(stairs, 4, 0),
        );
    }

    // -- Torches, furnace, piston family ------------------------------
    // Coal or charcoal over a stick -> 4 torches.
    shaped(
        &mut r,
        "torch",
        vec![vec![o(any(263))], vec![o(stick)]],
        out(50, 4, 0),
    );
    // Redstone over a stick -> redstone torch.
    shaped(
        &mut r,
        "redstone_torch",
        vec![vec![o(it(331))], vec![o(stick)]],
        out(76, 1, 0),
    );
    // Hollow cobblestone ring -> furnace.
    hollow(&mut r, "furnace", cobble, out(61, 1, 0));
    // Dispenser: seven cobble with a bow in the centre and redstone
    // below it. Dropper: seven cobble with redstone at bottom centre.
    shaped(
        &mut r,
        "dispenser",
        vec![
            vec![o(cobble), o(cobble), o(cobble)],
            vec![o(cobble), o(it(261)), o(cobble)],
            vec![o(cobble), o(it(331)), o(cobble)],
        ],
        out(23, 1, 0),
    );
    shaped(
        &mut r,
        "dropper",
        vec![
            vec![o(cobble), o(cobble), o(cobble)],
            vec![o(cobble), None, o(cobble)],
            vec![o(cobble), o(it(331)), o(cobble)],
        ],
        out(158, 1, 0),
    );
    // Plank ring with a redstone centre -> note block.
    ring(&mut r, "note_block", planks, it(331), out(25, 1, 0));
    // Plank ring with a diamond centre -> jukebox.
    ring(&mut r, "jukebox", planks, diamond, out(84, 1, 0));
    // Iron ring with redstone centre -> compass; gold ring -> clock.
    ring(&mut r, "compass", iron, it(331), out(345, 1, 0));
    ring(&mut r, "clock", gold, it(331), out(347, 1, 0));
    // Paper ring around a compass -> empty map.
    ring(&mut r, "empty_map", it(339), it(345), out(395, 1, 0));
    // Piston: planks over cobble/iron/cobble over cobble/redstone/cobble.
    shaped(
        &mut r,
        "piston",
        vec![
            vec![o(planks), o(planks), o(planks)],
            vec![o(cobble), o(iron), o(cobble)],
            vec![o(cobble), o(it(331)), o(cobble)],
        ],
        out(33, 1, 0),
    );
    shaped(
        &mut r,
        "sticky_piston",
        vec![vec![o(it(341))], vec![o(it(33))]],
        out(29, 1, 0),
    );
    // Lever: stick over cobblestone.
    shaped(
        &mut r,
        "lever",
        vec![vec![o(stick)], vec![o(cobble)]],
        out(69, 1, 0),
    );

    // -- Metal smallwares ---------------------------------------------
    // V of three iron ingots -> bucket.
    shaped(
        &mut r,
        "bucket",
        vec![vec![o(iron), None, o(iron)], vec![None, o(iron), None]],
        out(325, 1, 0),
    );
    // Two iron ingots diagonal -> shears.
    shaped(
        &mut r,
        "shears",
        vec![vec![None, o(iron)], vec![o(iron), None]],
        out(359, 1, 0),
    );
    // Iron over flint -> flint and steel.
    shaped(
        &mut r,
        "flint_and_steel",
        vec![vec![o(iron)], vec![o(it(318))]],
        out(259, 1, 0),
    );
    // Bow: sticks and strings in a C.
    shaped(
        &mut r,
        "bow",
        vec![
            vec![None, o(stick), o(it(287))],
            vec![o(stick), None, o(it(287))],
            vec![None, o(stick), o(it(287))],
        ],
        out(261, 1, 0),
    );
    // Fishing rod: stick diagonal with two strings ("  #", " #X", "# X").
    shaped(
        &mut r,
        "fishing_rod",
        vec![
            vec![None, None, o(stick)],
            vec![None, o(stick), o(it(287))],
            vec![o(stick), None, o(it(287))],
        ],
        out(346, 1, 0),
    );
    // Minecart: "# #", "###" (five iron ingots).
    shaped(
        &mut r,
        "minecart",
        vec![
            vec![o(iron), None, o(iron)],
            vec![o(iron), o(iron), o(iron)],
        ],
        out(328, 1, 0),
    );
    // Cauldron: iron walls.
    shaped(
        &mut r,
        "cauldron",
        vec![
            vec![o(iron), None, o(iron)],
            vec![o(iron), None, o(iron)],
            vec![o(iron), o(iron), o(iron)],
        ],
        out(380, 1, 0),
    );
    // Hopper: five iron ingots around a chest.
    shaped(
        &mut r,
        "hopper",
        vec![
            vec![o(iron), None, o(iron)],
            vec![o(iron), o(it(54)), o(iron)],
            vec![None, o(iron), None],
        ],
        out(154, 1, 0),
    );
    // Six iron ingots over a stick -> iron door x3.
    shaped(
        &mut r,
        "iron_door",
        vec![
            vec![o(iron), o(iron)],
            vec![o(iron), o(iron)],
            vec![o(iron), o(iron)],
        ],
        out(330, 3, 0),
    );
    // Four iron ingots in a 2x2 -> one iron trapdoor.
    shaped(
        &mut r,
        "iron_trapdoor",
        vec![vec![o(iron), o(iron)], vec![o(iron), o(iron)]],
        out(167, 1, 0),
    );
    // Tripwire hook: iron over stick over planks -> 2 hooks.
    shaped(
        &mut r,
        "tripwire_hook",
        vec![
            vec![None, o(iron), None],
            vec![None, o(stick), None],
            vec![None, o(planks), None],
        ],
        out(131, 2, 0),
    );

    // -- Rails ---------------------------------------------------------
    // Rail: "X X", "X#X", "X X" (iron with a stick in the centre).
    shaped(
        &mut r,
        "rail",
        vec![
            vec![o(iron), None, o(iron)],
            vec![o(iron), o(stick), o(iron)],
            vec![o(iron), None, o(iron)],
        ],
        out(66, 16, 0),
    );
    // Powered rail: "X X", "X#X", "XRX" (gold, stick, redstone).
    shaped(
        &mut r,
        "powered_rail",
        vec![
            vec![o(gold), None, o(gold)],
            vec![o(gold), o(stick), o(gold)],
            vec![o(gold), o(it(331)), o(gold)],
        ],
        out(27, 6, 0),
    );
    // Detector rail: "X X", "X#X", "XRX" (iron, stone pressure plate,
    // redstone).
    shaped(
        &mut r,
        "detector_rail",
        vec![
            vec![o(iron), None, o(iron)],
            vec![o(iron), o(itd(70, 0)), o(iron)],
            vec![o(iron), o(it(331)), o(iron)],
        ],
        out(28, 6, 0),
    );
    // Activator rail: "XSX", "X#X", "XSX" (iron, stick sides, redstone
    // torch centre).
    shaped(
        &mut r,
        "activator_rail",
        vec![
            vec![o(iron), o(stick), o(iron)],
            vec![o(iron), o(it(76)), o(iron)],
            vec![o(iron), o(stick), o(iron)],
        ],
        out(157, 6, 0),
    );

    // -- Redstone components -------------------------------------------
    // Repeater: redstone between two redstone torches over a stone row.
    shaped(
        &mut r,
        "repeater",
        vec![
            vec![o(it(76)), o(it(331)), o(it(76))],
            vec![o(itd(1, 0)), o(itd(1, 0)), o(itd(1, 0))],
        ],
        out(356, 1, 0),
    );
    // Comparator: torch over redstone and quartz, over stone.
    shaped(
        &mut r,
        "comparator",
        vec![
            vec![None, o(it(76)), None],
            vec![o(it(331)), o(it(406)), o(it(331))],
            vec![o(itd(1, 0)), o(itd(1, 0)), o(itd(1, 0))],
        ],
        out(404, 1, 0),
    );
    // Two ingots side by side -> weighted pressure plates.
    shaped(
        &mut r,
        "light_weighted_pressure_plate",
        vec![vec![o(gold), o(gold)]],
        out(147, 1, 0),
    );
    shaped(
        &mut r,
        "heavy_weighted_pressure_plate",
        vec![vec![o(iron), o(iron)]],
        out(148, 1, 0),
    );

    // -- Workbench specials ---------------------------------------------
    // Enchanting table: book; diamond, obsidian, diamond; obsidian row.
    shaped(
        &mut r,
        "enchanting_table",
        vec![
            vec![None, o(it(340)), None],
            vec![o(diamond), o(it(49)), o(diamond)],
            vec![o(it(49)), o(it(49)), o(it(49))],
        ],
        out(116, 1, 0),
    );
    // Anvil: iron blocks over an ingot over ingots.
    shaped(
        &mut r,
        "anvil",
        vec![
            vec![o(it(42)), o(it(42)), o(it(42))],
            vec![None, o(iron), None],
            vec![o(iron), o(iron), o(iron)],
        ],
        out(145, 1, 0),
    );
    // Beacon: glass row; glass, nether star, glass; obsidian row.
    shaped(
        &mut r,
        "beacon",
        vec![
            vec![o(it(20)), o(it(20)), o(it(20))],
            vec![o(it(20)), o(it(399)), o(it(20))],
            vec![o(it(49)), o(it(49)), o(it(49))],
        ],
        out(138, 1, 0),
    );
    // Brewing stand item: blaze rod over three cobblestone.
    shaped(
        &mut r,
        "brewing_stand",
        vec![
            vec![None, o(it(369)), None],
            vec![o(cobble), o(cobble), o(cobble)],
        ],
        out(379, 1, 0),
    );
    // Flower pot: V of three bricks.
    shaped(
        &mut r,
        "flower_pot",
        vec![
            vec![o(it(336)), None, o(it(336))],
            vec![None, o(it(336)), None],
        ],
        out(390, 1, 0),
    );
    // Item frame: leather centre in a stick ring.
    ring(&mut r, "item_frame", stick, it(334), out(389, 1, 0));
    // Painting: sticks ring around any wool.
    ring(&mut r, "painting", stick, wool, out(321, 1, 0));
    // Armor stand: "///", " / ", "/_/" (stick frame with a stone slab).
    shaped(
        &mut r,
        "armor_stand",
        vec![
            vec![o(stick), o(stick), o(stick)],
            vec![None, o(stick), None],
            vec![o(stick), o(itd(44, 0)), o(stick)],
        ],
        out(416, 1, 0),
    );

    // -- Food and misc shaped ------------------------------------------
    shaped(
        &mut r,
        "cake",
        vec![
            vec![o(it(335)), o(it(335)), o(it(335))],
            vec![o(it(353)), o(it(344)), o(it(353))],
            vec![o(it(296)), o(it(296)), o(it(296))],
        ],
        out(354, 1, 0),
    );
    shaped(
        &mut r,
        "bread",
        vec![vec![o(it(296)), o(it(296)), o(it(296))]],
        out(297, 1, 0),
    );
    // Wheat either side of cocoa beans (dye damage 3) -> 8 cookies.
    shaped(
        &mut r,
        "cookie",
        vec![vec![o(it(296)), o(itd(351, 3)), o(it(296))]],
        out(357, 8, 0),
    );
    // Book: three paper + leather (shapeless).
    shapeless(
        &mut r,
        "book",
        vec![it(339), it(339), it(339), it(334)],
        out(340, 1, 0),
    );
    shaped(
        &mut r,
        "bookshelf",
        vec![
            vec![o(planks), o(planks), o(planks)],
            vec![o(it(340)), o(it(340)), o(it(340))],
            vec![o(planks), o(planks), o(planks)],
        ],
        out(47, 1, 0),
    );
    // TNT: alternating sand and gunpowder.
    shaped(
        &mut r,
        "tnt",
        vec![
            vec![o(it(12)), o(it(289)), o(it(12))],
            vec![o(it(289)), o(it(12)), o(it(289))],
            vec![o(it(12)), o(it(289)), o(it(12))],
        ],
        out(46, 1, 0),
    );
    // Six glass -> 16 panes; six iron -> 16 bars.
    shaped(
        &mut r,
        "glass_pane",
        vec![
            vec![o(it(20)), o(it(20)), o(it(20))],
            vec![o(it(20)), o(it(20)), o(it(20))],
        ],
        out(102, 16, 0),
    );
    shaped(
        &mut r,
        "iron_bars",
        vec![
            vec![o(iron), o(iron), o(iron)],
            vec![o(iron), o(iron), o(iron)],
        ],
        out(101, 16, 0),
    );
    // 2x2 blocks: stone bricks come from smooth stone, not cobble.
    shaped(
        &mut r,
        "stone_bricks",
        vec![
            vec![o(itd(1, 0)), o(itd(1, 0))],
            vec![o(itd(1, 0)), o(itd(1, 0))],
        ],
        out(98, 4, 0),
    );
    shaped(
        &mut r,
        "sandstone",
        vec![
            vec![o(itd(12, 0)), o(itd(12, 0))],
            vec![o(itd(12, 0)), o(itd(12, 0))],
        ],
        out(24, 1, 0),
    );
    shaped(
        &mut r,
        "red_sandstone",
        vec![
            vec![o(itd(12, 1)), o(itd(12, 1))],
            vec![o(itd(12, 1)), o(itd(12, 1))],
        ],
        out(179, 1, 0),
    );
    shaped(
        &mut r,
        "chiseled_sandstone",
        vec![vec![o(itd(44, 1))], vec![o(itd(44, 1))]],
        out(24, 1, 1),
    );
    shaped(
        &mut r,
        "smooth_sandstone",
        vec![
            vec![o(itd(24, 0)), o(itd(24, 0))],
            vec![o(itd(24, 0)), o(itd(24, 0))],
        ],
        out(24, 4, 2),
    );
    shaped(
        &mut r,
        "chiseled_red_sandstone",
        vec![vec![o(itd(182, 0))], vec![o(itd(182, 0))]],
        out(179, 1, 1),
    );
    shaped(
        &mut r,
        "smooth_red_sandstone",
        vec![
            vec![o(itd(179, 0)), o(itd(179, 0))],
            vec![o(itd(179, 0)), o(itd(179, 0))],
        ],
        out(179, 4, 2),
    );
    shaped(
        &mut r,
        "red_sandstone_slab",
        vec![vec![o(itd(179, 0)), o(itd(179, 0)), o(itd(179, 0))]],
        out(182, 6, 0),
    );
    // Golden yields.
    ring(&mut r, "golden_apple", gold, it(260), out(322, 1, 0));
    ring(
        &mut r,
        "enchanted_golden_apple",
        it(41),
        it(260),
        out(322, 1, 1),
    );
    ring(&mut r, "golden_carrot", it(371), it(391), out(396, 1, 0));
    ring(&mut r, "glistering_melon", it(371), it(360), out(382, 1, 0));

    // -- Core gaps: stone/redstone hardware, walls, ender chest -------
    shaped(
        &mut r,
        "stone_pressure_plate",
        vec![vec![o(itd(1, 0)), o(itd(1, 0))]],
        out(70, 1, 0),
    );
    shaped(
        &mut r,
        "stone_button",
        vec![vec![o(itd(1, 0))]],
        out(77, 1, 0),
    );
    shaped(
        &mut r,
        "redstone_lamp",
        vec![
            vec![None, o(it(331)), None],
            vec![o(it(331)), o(it(89)), o(it(331))],
            vec![None, o(it(331)), None],
        ],
        out(123, 1, 0),
    );
    shaped(
        &mut r,
        "daylight_detector",
        vec![
            vec![o(it(20)), o(it(20)), o(it(20))],
            vec![o(it(406)), o(it(406)), o(it(406))],
            vec![o(any(126)), o(any(126)), o(any(126))],
        ],
        out(151, 1, 0),
    );
    ring(&mut r, "ender_chest", it(49), it(381), out(130, 1, 0));
    shaped(
        &mut r,
        "cobblestone_wall",
        vec![
            vec![o(cobble), o(cobble), o(cobble)],
            vec![o(cobble), o(cobble), o(cobble)],
        ],
        out(139, 6, 0),
    );
    shaped(
        &mut r,
        "mossy_cobblestone_wall",
        vec![
            vec![o(it(48)), o(it(48)), o(it(48))],
            vec![o(it(48)), o(it(48)), o(it(48))],
        ],
        out(139, 6, 2),
    );
    shaped(
        &mut r,
        "nether_brick_fence",
        vec![
            vec![o(it(112)), o(it(112)), o(it(112))],
            vec![o(it(112)), o(it(112)), o(it(112))],
        ],
        out(113, 6, 0),
    );

    // -- Core gaps: stone variants, quartz/stonebrick carvings --------
    // Diorite: CQ/QC -> 2; granite: diorite + quartz -> 1; andesite:
    // diorite + cobblestone -> 2. Smooth variants: 2x2 -> 4.
    shaped(
        &mut r,
        "diorite",
        vec![vec![o(cobble), o(it(406))], vec![o(it(406)), o(cobble)]],
        out(1, 2, 3),
    );
    shapeless(&mut r, "granite", vec![itd(1, 3), it(406)], out(1, 1, 1));
    shapeless(&mut r, "andesite", vec![itd(1, 3), cobble], out(1, 2, 5));
    for (name, smooth_meta, kind_meta) in [
        ("smooth_granite", 2u16, 1u16),
        ("smooth_diorite", 4, 3),
        ("smooth_andesite", 6, 5),
    ] {
        shaped(
            &mut r,
            name,
            vec![
                vec![
                    o(itd(1, i32::from(kind_meta))),
                    o(itd(1, i32::from(kind_meta))),
                ],
                vec![
                    o(itd(1, i32::from(kind_meta))),
                    o(itd(1, i32::from(kind_meta))),
                ],
            ],
            out(1, 4, smooth_meta),
        );
    }
    shaped(
        &mut r,
        "chiseled_quartz_block",
        vec![vec![o(itd(44, 7))], vec![o(itd(44, 7))]],
        out(155, 1, 1),
    );
    shaped(
        &mut r,
        "quartz_pillar",
        vec![vec![o(itd(155, 0))], vec![o(itd(155, 0))]],
        out(155, 2, 2),
    );
    shaped(
        &mut r,
        "chiseled_stone_brick",
        vec![vec![o(itd(44, 5))], vec![o(itd(44, 5))]],
        out(98, 1, 3),
    );
    shapeless(
        &mut r,
        "mossy_stone_brick",
        vec![itd(98, 0), it(106)],
        out(98, 1, 1),
    );
    shaped(
        &mut r,
        "coarse_dirt",
        vec![vec![o(itd(3, 0)), o(it(13))], vec![o(it(13)), o(itd(3, 0))]],
        out(3, 4, 1),
    );

    // -- Core gaps: minecart variants, pie, prismarine family ---------
    // Minecart variants: the container above a plain minecart ("A","B").
    for (name, container, result) in [
        ("chest_minecart", 54u16, 342u16),
        ("furnace_minecart", 61, 343),
        ("tnt_minecart", 46, 407),
        ("hopper_minecart", 154, 408),
    ] {
        shaped(
            &mut r,
            name,
            vec![vec![o(it(container))], vec![o(it(328))]],
            out(result, 1, 0),
        );
    }
    shapeless(
        &mut r,
        "pumpkin_pie",
        vec![it(86), it(353), it(344)],
        out(400, 1, 0),
    );
    shaped(
        &mut r,
        "prismarine",
        vec![vec![o(it(409)), o(it(409))], vec![o(it(409)), o(it(409))]],
        out(168, 1, 0),
    );
    shaped(
        &mut r,
        "prismarine_bricks",
        vec![
            vec![o(it(409)), o(it(409)), o(it(409))],
            vec![o(it(409)), o(it(409)), o(it(409))],
            vec![o(it(409)), o(it(409)), o(it(409))],
        ],
        out(168, 1, 1),
    );
    ring(
        &mut r,
        "dark_prismarine",
        it(409),
        itd(351, 0),
        out(168, 1, 2),
    );
    // Sea lantern: "SCS", "CCC", "SCS" (shards in the corners, crystals
    // on the edges and in the centre).
    shaped(
        &mut r,
        "sea_lantern",
        vec![
            vec![o(it(409)), o(it(410)), o(it(409))],
            vec![o(it(410)), o(it(410)), o(it(410))],
            vec![o(it(409)), o(it(410)), o(it(409))],
        ],
        out(169, 1, 0),
    );

    // -- Carpets (any wool colour -> matching carpet meta) -------------
    for color in 0u16..16 {
        shaped(
            &mut r,
            "carpet",
            vec![vec![
                o(itd(35, i32::from(color))),
                o(itd(35, i32::from(color))),
            ]],
            out(171, 3, color),
        );
    }

    // -- Shapeless set ---------------------------------------------------
    shaped(
        &mut r,
        "paper",
        vec![vec![o(it(338)), o(it(338)), o(it(338))]],
        out(339, 3, 0),
    );
    shapeless(&mut r, "sugar", vec![it(338)], out(353, 1, 0));
    shapeless(
        &mut r,
        "mushroom_stew",
        vec![it(281), it(40), it(39)],
        out(282, 1, 0),
    );
    // Lead: "~~ ", "~O ", "  ~" (four string + slimeball -> 2 leads).
    shaped(
        &mut r,
        "lead",
        vec![
            vec![o(it(287)), o(it(287)), None],
            vec![o(it(287)), o(it(341)), None],
            vec![None, None, o(it(287))],
        ],
        out(422, 2, 0),
    );
    shapeless(&mut r, "name_tag", vec![it(339), it(287)], out(421, 1, 0));
    shapeless(
        &mut r,
        "eye_of_ender",
        vec![it(368), it(377)],
        out(381, 1, 0),
    );
    shapeless(&mut r, "blaze_powder", vec![it(369)], out(377, 2, 0));
    shapeless(
        &mut r,
        "magma_cream",
        vec![it(341), it(377)],
        out(378, 1, 0),
    );
    shapeless(
        &mut r,
        "fermented_spider_eye",
        vec![it(375), it(353), it(39)],
        out(376, 1, 0),
    );
    // Gunpowder + blaze powder + coal/charcoal -> 3 fire charges.
    shapeless(
        &mut r,
        "fire_charge",
        vec![any(263), it(289), it(377)],
        out(385, 3, 0),
    );
    // Rabbit stew: " R ", "CPM", " B " with either brown (M) or red (D)
    // mushroom (one mushroom, not two).
    for (name, mushroom) in [("rabbit_stew", 39u16), ("rabbit_stew_red", 40u16)] {
        shaped(
            &mut r,
            name,
            vec![
                vec![None, o(it(414)), None],
                vec![o(it(391)), o(it(393)), o(it(mushroom))],
                vec![None, o(it(281)), None],
            ],
            out(415, 1, 0),
        );
    }
    sq22(&mut r, "leather_from_hide", it(411), out(334, 1, 0));
    sq22(&mut r, "wool_from_string", it(287), out(35, 1, 0));
    sq22(&mut r, "bricks_block", it(336), out(45, 1, 0));
    sq22(&mut r, "clay_block", it(337), out(82, 1, 0));
    shapeless(&mut r, "clay_balls", vec![it(82)], out(337, 4, 0));
    sq22(&mut r, "nether_bricks_block", it(405), out(112, 1, 0));
    shapeless(
        &mut r,
        "mossy_cobblestone",
        vec![cobble, it(106)],
        out(48, 1, 0),
    );
    sq22(&mut r, "glowstone", it(348), out(89, 1, 0));
    sq22(&mut r, "snow_block", it(332), out(80, 1, 0));
    shapeless(&mut r, "snowballs", vec![it(80)], out(332, 4, 0));
    // Three snow blocks in a row -> 6 snow layers.
    shaped(
        &mut r,
        "snow_layer",
        vec![vec![o(it(80)), o(it(80)), o(it(80))]],
        out(78, 6, 0),
    );
    shapeless(&mut r, "pumpkin_seeds", vec![it(86)], out(361, 4, 0));
    shapeless(&mut r, "melon_seeds", vec![it(360)], out(362, 1, 0));
    sq22(&mut r, "quartz_block", it(406), out(155, 1, 0));
    shapeless(&mut r, "hay_block", vec![it(296); 9], out(170, 1, 0));
    shapeless(&mut r, "wheat_from_hay", vec![it(170)], out(296, 9, 0));
    shapeless(&mut r, "slime_block", vec![it(341); 9], out(165, 1, 0));
    shapeless(
        &mut r,
        "slime_balls_from_block",
        vec![it(165)],
        out(341, 9, 0),
    );
    // Nine-in-a-row compression (and the reverse unpacking).
    shapeless(&mut r, "iron_block", vec![iron; 9], out(42, 1, 0));
    shapeless(&mut r, "iron_ingots", vec![it(42)], out(265, 9, 0));
    shapeless(&mut r, "gold_block", vec![gold; 9], out(41, 1, 0));
    shapeless(&mut r, "gold_ingots", vec![it(41)], out(266, 9, 0));
    shapeless(&mut r, "diamond_block", vec![diamond; 9], out(57, 1, 0));
    shapeless(&mut r, "diamonds", vec![it(57)], out(264, 9, 0));
    shapeless(&mut r, "emerald_block", vec![it(388); 9], out(133, 1, 0));
    shapeless(&mut r, "emeralds", vec![it(133)], out(388, 9, 0));
    shapeless(&mut r, "redstone_block", vec![it(331); 9], out(152, 1, 0));
    shapeless(&mut r, "redstone_dust", vec![it(152)], out(331, 9, 0));
    // Coal block takes coal (damage 0) only; charcoal does not count.
    shapeless(&mut r, "coal_block", vec![it(263); 9], out(173, 1, 0));
    shapeless(&mut r, "coal_and_charcoal", vec![it(173)], out(263, 9, 0));
    shapeless(&mut r, "lapis_block", vec![itd(351, 4); 9], out(22, 1, 0));
    shapeless(&mut r, "lapis_lazuli", vec![it(22)], out(351, 9, 4));
    shapeless(
        &mut r,
        "gold_nuggets_from_ingot",
        vec![gold],
        out(371, 9, 0),
    );
    shapeless(
        &mut r,
        "gold_ingot_from_nuggets",
        vec![it(371); 9],
        out(266, 1, 0),
    );
    // Flower dyes. Dye damages (EnumDyeColor.getDyeDamage): 0 black,
    // 1 red, 2 green, 3 brown, 4 blue, 5 purple, 6 cyan, 7 silver
    // (grey), 8 gray (light grey), 9 pink, 10 lime, 11 yellow,
    // 12 light blue, 13 magenta, 14 orange, 15 white.
    // Single flowers yield 1; double plants yield 2.
    shapeless(&mut r, "yellow_dye", vec![itd(37, 0)], out(351, 1, 11));
    shapeless(&mut r, "rose_red_dye", vec![itd(38, 0)], out(351, 1, 1));
    shapeless(&mut r, "light_blue_dye", vec![itd(38, 1)], out(351, 1, 12));
    shapeless(&mut r, "magenta_dye", vec![itd(38, 2)], out(351, 1, 13));
    shapeless(
        &mut r,
        "light_gray_dye_azure",
        vec![itd(38, 3)],
        out(351, 1, 7),
    );
    shapeless(&mut r, "red_tulip_dye", vec![itd(38, 4)], out(351, 1, 1));
    shapeless(
        &mut r,
        "orange_tulip_dye",
        vec![itd(38, 5)],
        out(351, 1, 14),
    );
    shapeless(&mut r, "white_tulip_dye", vec![itd(38, 6)], out(351, 1, 7));
    shapeless(&mut r, "pink_tulip_dye", vec![itd(38, 7)], out(351, 1, 9));
    shapeless(
        &mut r,
        "light_gray_dye_oxeye",
        vec![itd(38, 8)],
        out(351, 1, 7),
    );
    shapeless(
        &mut r,
        "yellow_dye_sunflower",
        vec![itd(175, 0)],
        out(351, 2, 11),
    );
    shapeless(
        &mut r,
        "magenta_dye_lilac",
        vec![itd(175, 1)],
        out(351, 2, 13),
    );
    shapeless(
        &mut r,
        "rose_red_dye_bush",
        vec![itd(175, 4)],
        out(351, 2, 1),
    );
    shapeless(&mut r, "pink_dye_peony", vec![itd(175, 5)], out(351, 2, 9));

    // -- Core gaps: arrows, trapped chest, utility items ----------------
    // Flint over stick over feather -> 4 arrows.
    shaped(
        &mut r,
        "arrow",
        vec![vec![o(it(318))], vec![o(stick)], vec![o(it(288))]],
        out(262, 4, 0),
    );
    // Trapped chest: chest then tripwire hook ("#-").
    shaped(
        &mut r,
        "trapped_chest",
        vec![vec![o(it(54)), o(it(131))]],
        out(146, 1, 0),
    );
    // Carrot on a stick: fishing rod top-left, carrot bottom-right.
    shaped(
        &mut r,
        "carrot_on_a_stick",
        vec![vec![o(it(346)), None], vec![None, o(it(391))]],
        out(398, 1, 0),
    );
    shapeless(
        &mut r,
        "book_and_quill",
        vec![it(340), itd(351, 0), it(288)],
        out(386, 1, 0),
    );
    shapeless(&mut r, "bone_meal", vec![it(352)], out(351, 3, 15));
    // Three glass in a V -> 3 glass bottles.
    shaped(
        &mut r,
        "glass_bottle",
        vec![
            vec![o(it(20)), None, o(it(20))],
            vec![None, o(it(20)), None],
        ],
        out(374, 3, 0),
    );
    // Jack o'lantern: pumpkin over a torch.
    shaped(
        &mut r,
        "lit_pumpkin",
        vec![vec![o(it(86))], vec![o(it(50))]],
        out(91, 1, 0),
    );
    // Nine melon slices -> one melon block.
    shapeless(&mut r, "melon_block", vec![it(360); 9], out(103, 1, 0));

    // -- Core gaps: dye mixing (RecipesDyes; yields 2/3/4) --------------
    // There is no red+green brown mix in vanilla (brown comes from
    // cocoa beans, damage 3) and no magenta+white pink mix.
    shapeless(
        &mut r,
        "pink_dye_mix",
        vec![itd(351, 1), itd(351, 15)],
        out(351, 2, 9),
    );
    shapeless(
        &mut r,
        "orange_dye_mix",
        vec![itd(351, 1), itd(351, 11)],
        out(351, 2, 14),
    );
    shapeless(
        &mut r,
        "lime_dye_mix",
        vec![itd(351, 2), itd(351, 15)],
        out(351, 2, 10),
    );
    shapeless(
        &mut r,
        "gray_dye_mix",
        vec![itd(351, 0), itd(351, 15)],
        out(351, 2, 8),
    );
    shapeless(
        &mut r,
        "silver_dye_mix",
        vec![itd(351, 8), itd(351, 15)],
        out(351, 2, 7),
    );
    shapeless(
        &mut r,
        "silver_dye_mix3",
        vec![itd(351, 0), itd(351, 15), itd(351, 15)],
        out(351, 3, 7),
    );
    shapeless(
        &mut r,
        "light_blue_dye_mix",
        vec![itd(351, 4), itd(351, 15)],
        out(351, 2, 12),
    );
    shapeless(
        &mut r,
        "cyan_dye_mix",
        vec![itd(351, 4), itd(351, 2)],
        out(351, 2, 6),
    );
    shapeless(
        &mut r,
        "purple_dye_mix",
        vec![itd(351, 4), itd(351, 1)],
        out(351, 2, 5),
    );
    shapeless(
        &mut r,
        "magenta_dye_mix",
        vec![itd(351, 5), itd(351, 9)],
        out(351, 2, 13),
    );
    shapeless(
        &mut r,
        "magenta_dye_mix3",
        vec![itd(351, 4), itd(351, 1), itd(351, 9)],
        out(351, 3, 13),
    );
    shapeless(
        &mut r,
        "magenta_dye_mix4",
        vec![itd(351, 4), itd(351, 1), itd(351, 1), itd(351, 15)],
        out(351, 4, 13),
    );

    // -- Core gaps: coloured wool, stained glass, stained clay ----------
    // Wool: any dye damage 0..15 on white wool gives colour 15 - dye
    // (dye 15 on white wool is the vanilla no-op white wool recipe).
    for dye in 0u16..16 {
        let color = 15 - dye;
        shapeless(
            &mut r,
            "wool_dye",
            vec![itd(35, 0), itd(351, i32::from(dye))],
            out(35, 1, color),
        );
    }
    for dye in 0u16..16 {
        let color = 15 - dye;
        let d = itd(351, i32::from(dye));
        ring(&mut r, "stained_glass", it(20), d, out(95, 8, color));
        shaped(
            &mut r,
            "stained_glass_pane",
            vec![
                vec![
                    o(itd(95, i32::from(color))),
                    o(itd(95, i32::from(color))),
                    o(itd(95, i32::from(color))),
                ],
                vec![
                    o(itd(95, i32::from(color))),
                    o(itd(95, i32::from(color))),
                    o(itd(95, i32::from(color))),
                ],
            ],
            out(160, 16, color),
        );
        ring(&mut r, "stained_clay", itd(172, 0), d, out(172, 8, color));
    }

    // -- Core gaps: fireworks (flight/explosion data rides in NBT in
    // vanilla; the plain stacks here carry id/damage only). A rocket is
    // 1 paper + 1..3 gunpowder (+ optional star) -> 1 rocket. ----------
    shapeless(
        &mut r,
        "firework_star",
        vec![it(289), any(351)],
        out(402, 1, 0),
    );
    for powder in 1u8..=3 {
        let mut plain = vec![it(339)];
        let mut starred = vec![it(339)];
        for _ in 0..powder {
            plain.push(it(289));
            starred.push(it(289));
        }
        starred.push(it(402));
        shapeless(&mut r, "firework_rocket", plain, out(401, 1, 0));
        shapeless(&mut r, "firework_rocket_star", starred, out(401, 1, 0));
    }

    r
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stack(id: u16, damage: u16) -> Option<ItemStack> {
        Some(ItemStack::new(id, 1, damage))
    }

    fn grid3(cells: &[(usize, u16, u16)]) -> Vec<Option<ItemStack>> {
        let mut grid = vec![None; 9];
        for &(index, id, damage) in cells {
            grid[index] = stack(id, damage);
        }
        grid
    }

    fn find(
        name: &str,
        grid: &[Option<ItemStack>],
        width: usize,
        height: usize,
    ) -> Option<ItemStack> {
        // Several materials share a family name; take any match.
        vanilla_recipes()
            .iter()
            .filter(|recipe| recipe.name == name)
            .find(|recipe| recipe.matches(grid, width, height))
            .map(|recipe| recipe.result.clone())
    }

    #[test]
    fn shaped_sticks_any_planks_mixed_damage() {
        // Two planks of different types stacked: sticks (a 1-wide
        // pattern matches at any offset in a 2x2 or 3x3 grid).
        let grid2 = vec![stack(5, 0), None, stack(5, 3), None];
        assert_eq!(
            crafting_result(&grid2, 2, 2),
            Some(ItemStack::new(280, 4, 0))
        );
        let grid3 = grid3(&[(4, 5, 5), (7, 5, 1)]);
        assert_eq!(
            find("sticks", &grid3, 3, 3),
            Some(ItemStack::new(280, 4, 0))
        );
        // A single plank is not sticks; the button claims it instead.
        let one = vec![stack(5, 2), None, None, None];
        assert_eq!(find("sticks", &one, 2, 2), None);
        assert_eq!(crafting_result(&one, 2, 2), Some(ItemStack::new(143, 1, 0)));
    }

    #[test]
    fn shaped_mirror_axe_both_hands() {
        // Right-handed axe: head top-left.
        let right = grid3(&[
            (0, 264, 0),
            (1, 264, 0),
            (3, 264, 0),
            (4, 280, 0),
            (7, 280, 0),
        ]);
        assert_eq!(find("axe", &right, 3, 3), Some(ItemStack::new(279, 1, 0)));
        // Mirrored axe: head top-right.
        let left = grid3(&[
            (1, 264, 0),
            (2, 264, 0),
            (5, 264, 0),
            (4, 280, 0),
            (7, 280, 0),
        ]);
        assert_eq!(find("axe", &left, 3, 3), Some(ItemStack::new(279, 1, 0)));
        // A broken axe head does not match.
        let broken = grid3(&[(0, 264, 0), (1, 264, 0), (4, 280, 0), (7, 280, 0)]);
        assert_eq!(find("axe", &broken, 3, 3), None);
    }

    #[test]
    fn shapeless_paper_and_stew_anywhere() {
        // Paper is a shaped row of three sugar cane.
        let row = grid3(&[(0, 338, 0), (1, 338, 0), (2, 338, 0)]);
        assert_eq!(crafting_result(&row, 3, 3), Some(ItemStack::new(339, 3, 0)));
        // Scattered sugar cane is not paper.
        let spread = grid3(&[(0, 338, 0), (4, 338, 0), (8, 338, 0)]);
        assert_eq!(find("paper", &spread, 3, 3), None);
        // Mushroom stew is shapeless: it matches anywhere.
        let stew = grid3(&[(2, 281, 0), (6, 40, 0), (7, 39, 0)]);
        assert_eq!(
            find("mushroom_stew", &stew, 3, 3),
            Some(ItemStack::new(282, 1, 0))
        );
        // Extra cell content blocks a match.
        let extra = grid3(&[(0, 338, 0), (1, 338, 0), (2, 338, 0), (3, 1, 0)]);
        assert_eq!(find("paper", &extra, 3, 3), None);
    }

    #[test]
    fn damage_rules_torch_charcoal_and_exact_log() {
        // Charcoal (263 damage 1) works for torches via the wildcard.
        let torch = grid3(&[(4, 263, 1), (7, 280, 0)]);
        assert_eq!(
            crafting_result(&torch, 3, 3),
            Some(ItemStack::new(50, 4, 0))
        );
        // Logs yield planks of their own type only (exact damage).
        let acacia_log = vec![stack(162, 0), None, None, None];
        assert_eq!(
            crafting_result(&acacia_log, 2, 2),
            Some(ItemStack::new(5, 4, 4))
        );
        let oak_log = vec![stack(17, 0), None, None, None];
        assert_eq!(
            crafting_result(&oak_log, 2, 2),
            Some(ItemStack::new(5, 4, 0))
        );
        // The 32767 wildcard behaves like -1 at the ingredient level.
        let any_dmg = Ingredient::Item(5, 32767);
        assert!(any_dmg.matches(&ItemStack::new(5, 1, 4)));
        assert!(!any_dmg.matches(&ItemStack::new(17, 1, 0)));
    }

    #[test]
    fn ingredient_group_matches_any_log() {
        let logs: Ingredient = Ingredient::AnyOf(&[(17, -1), (162, -1)]);
        assert!(logs.matches(&ItemStack::new(17, 1, 2)));
        assert!(logs.matches(&ItemStack::new(162, 1, 1)));
        assert!(!logs.matches(&ItemStack::new(5, 1, 0)));
    }

    #[test]
    fn workbench_furnace_ring_and_table_2x2() {
        // Furnace is a hollow ring of eight cobblestone: a filled 3x3
        // (nine cobble) is not a furnace.
        let mut furnace = vec![None; 9];
        for i in [0usize, 1, 2, 3, 5, 6, 7, 8] {
            furnace[i] = stack(4, 0);
        }
        assert_eq!(
            crafting_result(&furnace, 3, 3),
            Some(ItemStack::new(61, 1, 0))
        );
        furnace[4] = stack(4, 0);
        assert_eq!(crafting_result(&furnace, 3, 3), None);
        // Chest is likewise a hollow plank ring (no stick in the centre).
        let mut chest: Vec<Option<ItemStack>> = (0..9)
            .map(|i| if i == 4 { None } else { stack(5, 0) })
            .collect();
        assert_eq!(
            crafting_result(&chest, 3, 3),
            Some(ItemStack::new(54, 1, 0))
        );
        chest[4] = stack(280, 0);
        assert_eq!(find("chest", &chest, 3, 3), None);
        // The 2x2 player grid crafts the table itself.
        let table = vec![stack(5, 0), stack(5, 1), stack(5, 2), stack(5, 3)];
        assert_eq!(
            crafting_result(&table, 2, 2),
            Some(ItemStack::new(58, 1, 0))
        );
        // A 3x3-only recipe does not fire in a 2x2 grid.
        let ring2 = vec![stack(4, 0), stack(4, 0), stack(4, 0), stack(4, 0)];
        assert_ne!(
            crafting_result(&ring2, 2, 2),
            Some(ItemStack::new(61, 1, 0))
        );
    }

    #[test]
    fn take_result_consumes_ingredients() {
        let mut grid = vec![
            Some(ItemStack::new(5, 3, 0)),
            None,
            Some(ItemStack::new(5, 2, 1)),
            None,
        ];
        let mut cursor: Option<ItemStack> = None;
        assert_eq!(
            take_crafting_result(&mut grid, 2, 2, &mut cursor, 64),
            Some(ItemStack::new(280, 4, 0))
        );
        assert_eq!(cursor, Some(ItemStack::new(280, 4, 0)));
        assert_eq!(grid[0], Some(ItemStack::new(5, 2, 0)));
        assert_eq!(grid[2], Some(ItemStack::new(5, 1, 1)));
        // A non-mergeable cursor refuses without consuming.
        let mut blocked_cursor = Some(ItemStack::new(1, 1, 0));
        assert_eq!(
            take_crafting_result(&mut grid, 2, 2, &mut blocked_cursor, 64),
            None
        );
        assert_eq!(grid[0], Some(ItemStack::new(5, 2, 0)));
        // Empty grid takes nothing.
        let mut empty: Vec<Option<ItemStack>> = vec![None; 4];
        let mut cursor2: Option<ItemStack> = None;
        assert_eq!(
            take_crafting_result(&mut empty, 2, 2, &mut cursor2, 64),
            None
        );
    }

    #[test]
    fn table_is_comprehensive_and_unique_results_exist() {
        // 373 rows after the vanilla 1.8.9 source audit.
        assert_eq!(
            recipe_count(),
            373,
            "recipe count {} (audited table: 373)",
            recipe_count()
        );
        // Spot-check a spread of families.
        let cake = grid3(&[
            (0, 335, 0),
            (1, 335, 0),
            (2, 335, 0),
            (3, 353, 0),
            (4, 344, 0),
            (5, 353, 0),
            (6, 296, 0),
            (7, 296, 0),
            (8, 296, 0),
        ]);
        assert_eq!(
            crafting_result(&cake, 3, 3),
            Some(ItemStack::new(354, 1, 0))
        );
        // Iron sword is 267, diamond sword 276 (registration order).
        let iron_sword = grid3(&[(1, 265, 0), (4, 265, 0), (7, 280, 0)]);
        assert_eq!(
            find("sword", &iron_sword, 3, 3),
            Some(ItemStack::new(267, 1, 0))
        );
    }

    #[test]
    fn core_gap_recipes_match() {
        // Ender chest ring: obsidian around an eye of ender.
        let mut ender = vec![None; 9];
        for i in [0usize, 1, 2, 3, 5, 6, 7, 8] {
            ender[i] = stack(49, 0);
        }
        ender[4] = stack(381, 0);
        assert_eq!(
            crafting_result(&ender, 3, 3),
            Some(ItemStack::new(130, 1, 0))
        );
        // Stone variants chain: CQ/QC -> 2 diorite; diorite+quartz -> 1
        // granite; diorite+cobble -> 2 andesite; 2x2 -> 4 polished.
        let dio = grid3(&[(0, 4, 0), (1, 406, 0), (3, 406, 0), (4, 4, 0)]);
        assert_eq!(find("diorite", &dio, 3, 3), Some(ItemStack::new(1, 2, 3)));
        let gra = grid3(&[(2, 1, 3), (7, 406, 0)]);
        assert_eq!(find("granite", &gra, 3, 3), Some(ItemStack::new(1, 1, 1)));
        let and = grid3(&[(1, 1, 3), (5, 4, 0)]);
        assert_eq!(find("andesite", &and, 3, 3), Some(ItemStack::new(1, 2, 5)));
        let smooth_and = grid3(&[(0, 1, 5), (1, 1, 5), (3, 1, 5), (4, 1, 5)]);
        assert_eq!(
            find("smooth_andesite", &smooth_and, 3, 3),
            Some(ItemStack::new(1, 4, 6))
        );
        // Chiseled sandstone comes from slabs, smooth yields four.
        let chisel = grid3(&[(4, 44, 1), (7, 44, 1)]);
        assert_eq!(
            find("chiseled_sandstone", &chisel, 3, 3),
            Some(ItemStack::new(24, 1, 1))
        );
        let smooth = grid3(&[(0, 24, 0), (1, 24, 0), (3, 24, 0), (4, 24, 0)]);
        assert_eq!(
            find("smooth_sandstone", &smooth, 3, 3),
            Some(ItemStack::new(24, 4, 2))
        );
        // Minecart variants consume the plain minecart.
        let chest_cart = grid3(&[(1, 54, 0), (4, 328, 0)]);
        assert_eq!(
            find("chest_minecart", &chest_cart, 3, 3),
            Some(ItemStack::new(342, 1, 0))
        );
        // Cobble wall yields six.
        let wall = grid3(&[
            (0, 4, 0),
            (1, 4, 0),
            (2, 4, 0),
            (3, 4, 0),
            (4, 4, 0),
            (5, 4, 0),
        ]);
        assert_eq!(
            find("cobblestone_wall", &wall, 3, 3),
            Some(ItemStack::new(139, 6, 0))
        );
        // Sea lantern: "SCS", "CCC", "SCS" (shards in the corners,
        // crystals on the edges and in the centre).
        let lantern = grid3(&[
            (0, 409, 0),
            (1, 410, 0),
            (2, 409, 0),
            (3, 410, 0),
            (4, 410, 0),
            (5, 410, 0),
            (6, 409, 0),
            (7, 410, 0),
            (8, 409, 0),
        ]);
        assert_eq!(
            find("sea_lantern", &lantern, 3, 3),
            Some(ItemStack::new(169, 1, 0))
        );
    }

    #[test]
    fn matcher_edges_mirror_offset_and_damage() {
        // Hoe mirrors horizontally like the axe.
        let hoe_right = grid3(&[(0, 264, 0), (1, 264, 0), (4, 280, 0), (7, 280, 0)]);
        assert_eq!(
            find("hoe", &hoe_right, 3, 3),
            Some(ItemStack::new(293, 1, 0))
        );
        let hoe_left = grid3(&[(1, 264, 0), (2, 264, 0), (4, 280, 0), (7, 280, 0)]);
        assert_eq!(
            find("hoe", &hoe_left, 3, 3),
            Some(ItemStack::new(293, 1, 0))
        );
        // Vertical flipping is not a mirror: an upside-down sword
        // (stick on top) matches no sword recipe.
        let inverted = grid3(&[(1, 280, 0), (4, 264, 0), (7, 264, 0)]);
        assert_eq!(find("sword", &inverted, 3, 3), None);
        // A vertical recipe matches at the left grid edge (offset 0).
        let sword_edge = grid3(&[(0, 265, 0), (3, 265, 0), (6, 280, 0)]);
        assert_eq!(
            crafting_result(&sword_edge, 3, 3),
            Some(ItemStack::new(267, 1, 0))
        );
        // Mixed plank damages still craft wooden tools (the wooden
        // head ingredient is a damage wildcard), by type for stairs.
        let mixed_pick = grid3(&[(0, 5, 0), (1, 5, 1), (2, 5, 2), (4, 280, 0), (7, 280, 0)]);
        assert_eq!(
            crafting_result(&mixed_pick, 3, 3),
            Some(ItemStack::new(270, 1, 0))
        );
        let spruce_stairs = grid3(&[
            (0, 5, 1),
            (3, 5, 1),
            (4, 5, 1),
            (6, 5, 1),
            (7, 5, 1),
            (8, 5, 1),
        ]);
        assert_eq!(
            find("wooden_stairs", &spruce_stairs, 3, 3),
            Some(ItemStack::new(134, 4, 0))
        );
        let mixed_stairs = grid3(&[
            (0, 5, 0),
            (3, 5, 1),
            (4, 5, 1),
            (6, 5, 1),
            (7, 5, 1),
            (8, 5, 1),
        ]);
        assert_eq!(find("wooden_stairs", &mixed_stairs, 3, 3), None);
        // Tool ingredients keep exact damage (pattern damage 0): a
        // damaged bow does not craft a dispenser, a damaged minecart
        // does not craft a chest minecart.
        // Dispenser: seven cobble + bow in the centre + redstone below.
        let mut dispenser = vec![Some(ItemStack::new(4, 1, 0)); 9];
        dispenser[4] = stack(261, 0);
        dispenser[7] = stack(331, 0);
        assert_eq!(
            crafting_result(&dispenser, 3, 3),
            Some(ItemStack::new(23, 1, 0))
        );
        dispenser[4] = stack(261, 1);
        assert_eq!(find("dispenser", &dispenser, 3, 3), None);
        let damaged_cart = grid3(&[(1, 54, 0), (4, 328, 1)]);
        assert_eq!(find("chest_minecart", &damaged_cart, 3, 3), None);
    }

    #[test]
    fn core_gap2_recipes_and_dye_families() {
        // Banners take the wool colour as their damage; mixed wool fails.
        // The item damage is the dye damage (15 - wool colour meta):
        // black wool (15) -> damage 0, white wool (0) -> damage 15.
        let black_banner = grid3(&[
            (0, 35, 15),
            (1, 35, 15),
            (2, 35, 15),
            (3, 35, 15),
            (4, 35, 15),
            (5, 35, 15),
            (7, 280, 0),
        ]);
        assert_eq!(
            crafting_result(&black_banner, 3, 3),
            Some(ItemStack::new(425, 1, 0))
        );
        let white_banner = grid3(&[
            (0, 35, 0),
            (1, 35, 0),
            (2, 35, 0),
            (3, 35, 0),
            (4, 35, 0),
            (5, 35, 0),
            (7, 280, 0),
        ]);
        assert_eq!(
            crafting_result(&white_banner, 3, 3),
            Some(ItemStack::new(425, 1, 15))
        );
        let mixed_banner = grid3(&[
            (0, 35, 1),
            (1, 35, 15),
            (2, 35, 15),
            (3, 35, 15),
            (4, 35, 15),
            (5, 35, 15),
            (7, 280, 0),
        ]);
        assert_eq!(find("banner", &mixed_banner, 3, 3), None);
        // Arrows, trapped chest, and utility shapeless recipes.
        let arrow = grid3(&[(1, 318, 0), (4, 280, 0), (7, 288, 0)]);
        assert_eq!(
            crafting_result(&arrow, 3, 3),
            Some(ItemStack::new(262, 4, 0))
        );
        // Trapped chest is a shaped "#-" (chest beside tripwire hook).
        let trapped = grid3(&[(0, 54, 0), (1, 131, 0)]);
        assert_eq!(
            crafting_result(&trapped, 3, 3),
            Some(ItemStack::new(146, 1, 0))
        );
        let trapped_diag = grid3(&[(0, 54, 0), (4, 131, 0)]);
        assert_eq!(find("trapped_chest", &trapped_diag, 3, 3), None);
        // Carrot on a stick is shaped "# " / " X" (diagonal).
        let carrot_stick = grid3(&[(3, 346, 0), (7, 391, 0)]);
        assert_eq!(
            crafting_result(&carrot_stick, 3, 3),
            Some(ItemStack::new(398, 1, 0))
        );
        let quill = grid3(&[(0, 340, 0), (4, 351, 0), (8, 288, 0)]);
        assert_eq!(
            crafting_result(&quill, 3, 3),
            Some(ItemStack::new(386, 1, 0))
        );
        let bone_meal = grid3(&[(5, 352, 0)]);
        assert_eq!(
            crafting_result(&bone_meal, 3, 3),
            Some(ItemStack::new(351, 3, 15))
        );
        let mut melons = vec![None; 9];
        for cell in melons.iter_mut() {
            *cell = stack(360, 0);
        }
        assert_eq!(
            crafting_result(&melons, 3, 3),
            Some(ItemStack::new(103, 1, 0))
        );
        // A single melon slice makes one melon seed.
        let melon_slice = grid3(&[(2, 360, 0)]);
        assert_eq!(
            crafting_result(&melon_slice, 3, 3),
            Some(ItemStack::new(362, 1, 0))
        );
        // Rabbit stew: " R ", "CPM", " B " with one mushroom (brown or
        // red). Without the baked potato there is no stew.
        let stew = grid3(&[
            (1, 414, 0),
            (3, 391, 0),
            (4, 393, 0),
            (5, 39, 0),
            (7, 281, 0),
        ]);
        assert_eq!(
            crafting_result(&stew, 3, 3),
            Some(ItemStack::new(415, 1, 0))
        );
        let stew_red = grid3(&[
            (1, 414, 0),
            (3, 391, 0),
            (4, 393, 0),
            (5, 40, 0),
            (7, 281, 0),
        ]);
        assert_eq!(
            crafting_result(&stew_red, 3, 3),
            Some(ItemStack::new(415, 1, 0))
        );
        let stew_short = grid3(&[(1, 414, 0), (3, 391, 0), (5, 39, 0), (7, 281, 0)]);
        assert_eq!(find("rabbit_stew", &stew_short, 3, 3), None);
        // Remaining flower dyes and dye mixing.
        let allium = grid3(&[(4, 38, 2)]);
        assert_eq!(
            find("magenta_dye", &allium, 3, 3),
            Some(ItemStack::new(351, 1, 13))
        );
        let peony = grid3(&[(4, 175, 5)]);
        assert_eq!(
            find("pink_dye_peony", &peony, 3, 3),
            Some(ItemStack::new(351, 2, 9))
        );
        let orange_mix = grid3(&[(0, 351, 1), (8, 351, 11)]);
        assert_eq!(
            crafting_result(&orange_mix, 3, 3),
            Some(ItemStack::new(351, 2, 14))
        );
        // Dyed wool, stained glass/pane, stained clay (colour meta
        // is 15 - dye damage).
        let red_wool = grid3(&[(2, 35, 0), (7, 351, 1)]);
        assert_eq!(
            crafting_result(&red_wool, 3, 3),
            Some(ItemStack::new(35, 1, 14))
        );
        let mut stained_glass = vec![None; 9];
        for i in [0usize, 1, 2, 3, 5, 6, 7, 8] {
            stained_glass[i] = stack(20, 0);
        }
        stained_glass[4] = stack(351, 14);
        assert_eq!(
            crafting_result(&stained_glass, 3, 3),
            Some(ItemStack::new(95, 8, 1))
        );
        let pane = grid3(&[
            (0, 95, 1),
            (1, 95, 1),
            (2, 95, 1),
            (3, 95, 1),
            (4, 95, 1),
            (5, 95, 1),
        ]);
        assert_eq!(
            crafting_result(&pane, 3, 3),
            Some(ItemStack::new(160, 16, 1))
        );
        let mut stained_clay = vec![None; 9];
        for i in [0usize, 1, 2, 3, 5, 6, 7, 8] {
            stained_clay[i] = stack(172, 0);
        }
        stained_clay[4] = stack(351, 4);
        assert_eq!(
            crafting_result(&stained_clay, 3, 3),
            Some(ItemStack::new(172, 8, 11))
        );
        // Fireworks: star, plain rocket, starred rocket (each crafts 1;
        // flight/explosion data lives in NBT in vanilla).
        let star = grid3(&[(0, 289, 0), (4, 351, 1)]);
        assert_eq!(
            crafting_result(&star, 3, 3),
            Some(ItemStack::new(402, 1, 0))
        );
        let rocket = grid3(&[(0, 339, 0), (1, 289, 0), (2, 289, 0)]);
        assert_eq!(
            crafting_result(&rocket, 3, 3),
            Some(ItemStack::new(401, 1, 0))
        );
        let rocket_star = grid3(&[(0, 339, 0), (1, 289, 0), (2, 402, 0)]);
        assert_eq!(
            crafting_result(&rocket_star, 3, 3),
            Some(ItemStack::new(401, 1, 0))
        );
    }

    #[test]
    fn source_audited_recipes_match_vanilla_189() {
        // Piston: TTT / #X# / #R#.
        let piston = grid3(&[
            (0, 5, 0),
            (1, 5, 0),
            (2, 5, 0),
            (3, 4, 0),
            (4, 265, 0),
            (5, 4, 0),
            (6, 4, 0),
            (7, 331, 0),
            (8, 4, 0),
        ]);
        assert_eq!(
            crafting_result(&piston, 3, 3),
            Some(ItemStack::new(33, 1, 0))
        );
        // Minecart: "# #", "###".
        let cart = grid3(&[
            (0, 265, 0),
            (2, 265, 0),
            (3, 265, 0),
            (4, 265, 0),
            (5, 265, 0),
        ]);
        assert_eq!(
            find("minecart", &cart, 3, 3),
            Some(ItemStack::new(328, 1, 0))
        );
        // Rail: "X X", "X#X", "X X".
        let rail = grid3(&[
            (0, 265, 0),
            (2, 265, 0),
            (3, 265, 0),
            (4, 280, 0),
            (5, 265, 0),
            (6, 265, 0),
            (8, 265, 0),
        ]);
        assert_eq!(find("rail", &rail, 3, 3), Some(ItemStack::new(66, 16, 0)));
        // Detector rail: stone pressure plate in the centre.
        let detector = grid3(&[
            (0, 265, 0),
            (2, 265, 0),
            (3, 265, 0),
            (4, 70, 0),
            (5, 265, 0),
            (6, 265, 0),
            (7, 331, 0),
            (8, 265, 0),
        ]);
        assert_eq!(
            find("detector_rail", &detector, 3, 3),
            Some(ItemStack::new(28, 6, 0))
        );
        // Activator rail: "XSX", "X#X", "XSX" with a redstone torch.
        let activator = grid3(&[
            (0, 265, 0),
            (1, 280, 0),
            (2, 265, 0),
            (3, 265, 0),
            (4, 76, 0),
            (5, 265, 0),
            (6, 265, 0),
            (7, 280, 0),
            (8, 265, 0),
        ]);
        assert_eq!(
            find("activator_rail", &activator, 3, 3),
            Some(ItemStack::new(157, 6, 0))
        );
        // Iron trapdoor: 2x2 iron -> 1.
        let trapdoor = grid3(&[(0, 265, 0), (1, 265, 0), (3, 265, 0), (4, 265, 0)]);
        assert_eq!(
            find("iron_trapdoor", &trapdoor, 3, 3),
            Some(ItemStack::new(167, 1, 0))
        );
        // Book: shapeless paper x3 + leather.
        let book = grid3(&[(0, 339, 0), (2, 334, 0), (4, 339, 0), (8, 339, 0)]);
        assert_eq!(find("book", &book, 3, 3), Some(ItemStack::new(340, 1, 0)));
        // Enchanting table: " B ", "D#D", "###" with # obsidian.
        let table = grid3(&[
            (1, 340, 0),
            (3, 264, 0),
            (4, 49, 0),
            (5, 264, 0),
            (6, 49, 0),
            (7, 49, 0),
            (8, 49, 0),
        ]);
        assert_eq!(
            find("enchanting_table", &table, 3, 3),
            Some(ItemStack::new(116, 1, 0))
        );
        // Brewing stand: blaze rod over a cobblestone row.
        let brew = grid3(&[(1, 369, 0), (3, 4, 0), (4, 4, 0), (5, 4, 0)]);
        assert_eq!(
            find("brewing_stand", &brew, 3, 3),
            Some(ItemStack::new(379, 1, 0))
        );
        // Daylight detector uses wooden slabs in the bottom row.
        let day = grid3(&[
            (0, 20, 0),
            (1, 20, 0),
            (2, 20, 0),
            (3, 406, 0),
            (4, 406, 0),
            (5, 406, 0),
            (6, 126, 0),
            (7, 126, 0),
            (8, 126, 0),
        ]);
        assert_eq!(
            find("daylight_detector", &day, 3, 3),
            Some(ItemStack::new(151, 1, 0))
        );
        // Beacon: glass beside the nether star.
        let beacon = grid3(&[
            (0, 20, 0),
            (1, 20, 0),
            (2, 20, 0),
            (3, 20, 0),
            (4, 399, 0),
            (5, 20, 0),
            (6, 49, 0),
            (7, 49, 0),
            (8, 49, 0),
        ]);
        assert_eq!(
            find("beacon", &beacon, 3, 3),
            Some(ItemStack::new(138, 1, 0))
        );
        // Flower pot: V of three bricks.
        let pot = grid3(&[(0, 336, 0), (2, 336, 0), (4, 336, 0)]);
        assert_eq!(
            find("flower_pot", &pot, 3, 3),
            Some(ItemStack::new(390, 1, 0))
        );
        // Armor stand: "///", " / ", "/_/".
        let stand = grid3(&[
            (0, 280, 0),
            (1, 280, 0),
            (2, 280, 0),
            (4, 280, 0),
            (6, 280, 0),
            (7, 44, 0),
            (8, 280, 0),
        ]);
        assert_eq!(
            find("armor_stand", &stand, 3, 3),
            Some(ItemStack::new(416, 1, 0))
        );
        // Nether brick fence: 2 rows of 3 -> 6.
        let fence = grid3(&[
            (0, 112, 0),
            (1, 112, 0),
            (2, 112, 0),
            (3, 112, 0),
            (4, 112, 0),
            (5, 112, 0),
        ]);
        assert_eq!(
            find("nether_brick_fence", &fence, 3, 3),
            Some(ItemStack::new(113, 6, 0))
        );
        // Weighted pressure plates: two ingots side by side.
        let gold_plate = grid3(&[(0, 266, 0), (1, 266, 0)]);
        assert_eq!(
            find("light_weighted_pressure_plate", &gold_plate, 3, 3),
            Some(ItemStack::new(147, 1, 0))
        );
        // Lead: "~~ ", "~O ", "  ~" -> 2 leads.
        let lead = grid3(&[
            (0, 287, 0),
            (1, 287, 0),
            (3, 287, 0),
            (4, 341, 0),
            (8, 287, 0),
        ]);
        assert_eq!(find("lead", &lead, 3, 3), Some(ItemStack::new(422, 2, 0)));
        // Glass bottle: V of three glass -> 3.
        let bottles = grid3(&[(0, 20, 0), (2, 20, 0), (4, 20, 0)]);
        assert_eq!(
            find("glass_bottle", &bottles, 3, 3),
            Some(ItemStack::new(374, 3, 0))
        );
        // Jack o'lantern: pumpkin over torch.
        let pumpkin = grid3(&[(1, 86, 0), (4, 50, 0)]);
        assert_eq!(
            find("lit_pumpkin", &pumpkin, 3, 3),
            Some(ItemStack::new(91, 1, 0))
        );
        // Snow layer: three snow blocks in a row -> 6.
        let layers = grid3(&[(0, 80, 0), (1, 80, 0), (2, 80, 0)]);
        assert_eq!(
            find("snow_layer", &layers, 3, 3),
            Some(ItemStack::new(78, 6, 0))
        );
        // Tripwire hook -> 2; fire charge -> 3.
        let hook = grid3(&[(1, 265, 0), (4, 280, 0), (7, 5, 0)]);
        assert_eq!(
            find("tripwire_hook", &hook, 3, 3),
            Some(ItemStack::new(131, 2, 0))
        );
        let fire = grid3(&[(0, 289, 0), (4, 377, 0), (8, 263, 0)]);
        assert_eq!(
            find("fire_charge", &fire, 3, 3),
            Some(ItemStack::new(385, 3, 0))
        );
        // Packed ice has no crafting recipe in 1.8.9.
        let ice_cells: Vec<(usize, u16, u16)> = (0..9).map(|i| (i, 79, 0)).collect();
        let ice = grid3(&ice_cells);
        assert_eq!(find("packed_ice", &ice, 3, 3), None);
    }
}
