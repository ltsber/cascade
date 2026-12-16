//! Vanilla 1.8.9 block table: all 198 block IDs `0..=197`, indexed by ID.
//!
//! Provenance (behavioural data only, no Mojang code copied):
//! - ID → registry name and the base lang name (`setBlockName` argument)
//!   were read from the registration table of the user's own locally
//!   installed 1.8.9 client JAR (string/int constants in the block
//!   registration method; names are pre-1.13 registry names such as
//!   `planks`, `log`, `wooden_door`, `flowing_water`).
//! - `lang_key`s were cross-checked against `en_US.lang` in the repo's
//!   local assets: every non-empty key below exists there. The key is
//!   the meta-0-specific one where vanilla has one (stone ->
//!   `tile.stone.stone.name`, planks -> `tile.wood.oak.name`,
//!   wool -> `tile.cloth.white.name`), otherwise `tile.<base>.name`.
//!   Doors/skull/banner/repeater/comparator use their `item.*` key
//!   because no `tile.*` key exists for them in `en_US.lang`.
//!   `""` means vanilla has no lang key at all (air, piston_extension,
//!   end_portal). Vanilla quirks kept: melon_stem (105) really uses
//!   `tile.pumpkinStem.name`, same as pumpkin_stem (104), and
//!   cobblestone's (4) key really is `tile.stonebrick.name`
//!   (= "Cobblestone" in `en_US.lang`).
//! - Variant names follow blockstate-file naming where a dedicated
//!   blockstate file exists for that meta (`granite`, `white_wool`,
//!   `oak_planks`); colour order is the standard dye order
//!   (0 white .. 8 silver/light-gray .. 15 black). Orientation/state
//!   metas (facing, open, hinge, age, ...) are *not* listed as
//!   variants; see `VanillaRegistry::block_state_def` for the
//!   subtype-code fallbacks on axis/half-bit blocks.
//!
//! `item_form` definition: the item ID that places this block —
//! - the block-item ID for plain item blocks, which equals the block
//!   ID (150 blocks), including jar-verified surprises `lit_furnace`
//!   (62) and `lit_pumpkin` (91), which do have item blocks;
//! - or the special placing item for dual-registered content:
//!   bed 26->355, standing_sign 63->323, wooden_door 64->324,
//!   iron_door 71->330, reeds 83->338 (sugar cane),
//!   cake 92->354, unpowered_repeater 93->356, brewing_stand 117->379,
//!   cauldron 118->380, flower_pot 140->390, skull 144->397,
//!   unpowered_comparator 149->404, standing_banner 176->425,
//!   spruce/birch/jungle/acacia/dark_oak doors 193..=197 -> 427..=431.
//!   (Item 426 is a gap in the vanilla item registry.)
//! - otherwise `None` (30 blocks): air, the four fluid blocks,
//!   piston_head/piston_extension, double slabs (43, 125, 181), fire,
//!   portal/end_portal, redstone_wire, tripwire, the powered/lit
//!   technical states (94, 150, 74, 75, 124, 178), wall variants
//!   (68, 177), and crop blocks with no item form (wheat 59,
//!   pumpkin_stem 104, melon_stem 105, nether_wart 115, cocoa 127,
//!   carrots 141, potatoes 142 — seed/food items plant these, they
//!   are not the crop's item form; this is a documented judgement
//!   call, flip those rows if the freeze wants seed items counted).
//!
//! UNCERTAIN mappings (marked here, everything else is jar/lang
//! verified): sponge variant metas (0 dry / 1 wet assumed), tallgrass
//! variant names (`shrub`/`tall_grass`/`fern`), monster_egg variant
//! order, cobblestone_wall mossy variant at meta 2, and the seed-item
//! exclusion above. The repeater/comparator/cake/brewing/cauldron/
//! flower-pot specials are jar-verified registrations; if the freeze
//! wants strict item-block-only `item_form`, those seven rows are the
//! only ones to flip to `None`.

use crate::{BlockDef, VariantEntry};
use mc189_core::{BlockId, ItemId};

/// Number of vanilla block IDs (0..=197).
pub const BLOCK_COUNT: usize = 198;

const fn blk(
    id: u8,
    name: &'static str,
    lang_key: &'static str,
    item_form: Option<u16>,
    variants: &'static [VariantEntry],
) -> BlockDef {
    BlockDef {
        id: BlockId(id),
        name,
        lang_key,
        item_form: match item_form {
            Some(v) => Some(ItemId(v)),
            None => None,
        },
        variants,
    }
}

const fn v(meta: u8, name: &'static str) -> VariantEntry {
    VariantEntry { meta, name }
}

// === variant tables ===
pub const STONE_VARIANTS: &[VariantEntry] = &[
    v(0, "stone"),
    v(1, "granite"),
    v(2, "smooth_granite"),
    v(3, "diorite"),
    v(4, "smooth_diorite"),
    v(5, "andesite"),
    v(6, "smooth_andesite"),
];
pub const DIRT_VARIANTS: &[VariantEntry] = &[v(0, "dirt"), v(1, "coarse_dirt"), v(2, "podzol")];
pub const PLANKS_VARIANTS: &[VariantEntry] = &[
    v(0, "oak_planks"),
    v(1, "spruce_planks"),
    v(2, "birch_planks"),
    v(3, "jungle_planks"),
    v(4, "acacia_planks"),
    v(5, "dark_oak_planks"),
];
pub const SAPLING_VARIANTS: &[VariantEntry] = &[
    v(0, "oak_sapling"),
    v(1, "spruce_sapling"),
    v(2, "birch_sapling"),
    v(3, "jungle_sapling"),
    v(4, "acacia_sapling"),
    v(5, "dark_oak_sapling"),
];
pub const SAND_VARIANTS: &[VariantEntry] = &[v(0, "sand"), v(1, "red_sand")];
pub const LOG_VARIANTS: &[VariantEntry] = &[
    v(0, "oak_log"),
    v(1, "spruce_log"),
    v(2, "birch_log"),
    v(3, "jungle_log"),
];
pub const LEAVES_VARIANTS: &[VariantEntry] = &[
    v(0, "oak_leaves"),
    v(1, "spruce_leaves"),
    v(2, "birch_leaves"),
    v(3, "jungle_leaves"),
];
pub const SPONGE_VARIANTS: &[VariantEntry] = &[v(0, "dry_sponge"), v(1, "wet_sponge")];
pub const SANDSTONE_VARIANTS: &[VariantEntry] = &[
    v(0, "sandstone"),
    v(1, "chiseled_sandstone"),
    v(2, "smooth_sandstone"),
];
pub const TALLGRASS_VARIANTS: &[VariantEntry] = &[v(0, "shrub"), v(1, "tall_grass"), v(2, "fern")];
pub const WOOL_VARIANTS: &[VariantEntry] = &[
    v(0, "white_wool"),
    v(1, "orange_wool"),
    v(2, "magenta_wool"),
    v(3, "light_blue_wool"),
    v(4, "yellow_wool"),
    v(5, "lime_wool"),
    v(6, "pink_wool"),
    v(7, "gray_wool"),
    v(8, "silver_wool"),
    v(9, "cyan_wool"),
    v(10, "purple_wool"),
    v(11, "blue_wool"),
    v(12, "brown_wool"),
    v(13, "green_wool"),
    v(14, "red_wool"),
    v(15, "black_wool"),
];
pub const RED_FLOWER_VARIANTS: &[VariantEntry] = &[
    v(0, "poppy"),
    v(1, "blue_orchid"),
    v(2, "allium"),
    v(3, "houstonia"),
    v(4, "red_tulip"),
    v(5, "orange_tulip"),
    v(6, "white_tulip"),
    v(7, "pink_tulip"),
    v(8, "oxeye_daisy"),
];
pub const DOUBLE_STONE_SLAB_VARIANTS: &[VariantEntry] = &[
    v(0, "stone_double_slab"),
    v(1, "sandstone_double_slab"),
    v(2, "wood_old_double_slab"),
    v(3, "cobblestone_double_slab"),
    v(4, "brick_double_slab"),
    v(5, "stone_brick_double_slab"),
    v(6, "nether_brick_double_slab"),
    v(7, "quartz_double_slab"),
];
pub const STONE_SLAB_VARIANTS: &[VariantEntry] = &[
    v(0, "stone_slab"),
    v(1, "sandstone_slab"),
    v(2, "wood_old_slab"),
    v(3, "cobblestone_slab"),
    v(4, "brick_slab"),
    v(5, "stone_brick_slab"),
    v(6, "nether_brick_slab"),
    v(7, "quartz_slab"),
];
pub const STAINED_GLASS_VARIANTS: &[VariantEntry] = &[
    v(0, "white_stained_glass"),
    v(1, "orange_stained_glass"),
    v(2, "magenta_stained_glass"),
    v(3, "light_blue_stained_glass"),
    v(4, "yellow_stained_glass"),
    v(5, "lime_stained_glass"),
    v(6, "pink_stained_glass"),
    v(7, "gray_stained_glass"),
    v(8, "silver_stained_glass"),
    v(9, "cyan_stained_glass"),
    v(10, "purple_stained_glass"),
    v(11, "blue_stained_glass"),
    v(12, "brown_stained_glass"),
    v(13, "green_stained_glass"),
    v(14, "red_stained_glass"),
    v(15, "black_stained_glass"),
];
pub const MONSTER_EGG_VARIANTS: &[VariantEntry] = &[
    v(0, "stone_monster_egg"),
    v(1, "cobblestone_monster_egg"),
    v(2, "stone_brick_monster_egg"),
    v(3, "mossy_cobblestone_monster_egg"),
    v(4, "cracked_brick_monster_egg"),
    v(5, "mossy_brick_monster_egg"),
];
pub const STONEBRICK_VARIANTS: &[VariantEntry] = &[
    v(0, "stonebrick"),
    v(1, "mossy_stonebrick"),
    v(2, "cracked_stonebrick"),
    v(3, "chiseled_stonebrick"),
];
pub const DOUBLE_WOODEN_SLAB_VARIANTS: &[VariantEntry] = &[
    v(0, "oak_double_slab"),
    v(1, "spruce_double_slab"),
    v(2, "birch_double_slab"),
    v(3, "jungle_double_slab"),
    v(4, "acacia_double_slab"),
    v(5, "dark_oak_double_slab"),
];
pub const WOODEN_SLAB_VARIANTS: &[VariantEntry] = &[
    v(0, "oak_slab"),
    v(1, "spruce_slab"),
    v(2, "birch_slab"),
    v(3, "jungle_slab"),
    v(4, "acacia_slab"),
    v(5, "dark_oak_slab"),
];
pub const COBBLESTONE_WALL_VARIANTS: &[VariantEntry] =
    &[v(0, "cobblestone_wall"), v(2, "mossy_cobblestone_wall")];
pub const QUARTZ_BLOCK_VARIANTS: &[VariantEntry] = &[
    v(0, "quartz_block"),
    v(1, "chiseled_quartz_block"),
    v(2, "quartz_column"),
];
pub const STAINED_HARDENED_CLAY_VARIANTS: &[VariantEntry] = &[
    v(0, "white_stained_hardened_clay"),
    v(1, "orange_stained_hardened_clay"),
    v(2, "magenta_stained_hardened_clay"),
    v(3, "light_blue_stained_hardened_clay"),
    v(4, "yellow_stained_hardened_clay"),
    v(5, "lime_stained_hardened_clay"),
    v(6, "pink_stained_hardened_clay"),
    v(7, "gray_stained_hardened_clay"),
    v(8, "silver_stained_hardened_clay"),
    v(9, "cyan_stained_hardened_clay"),
    v(10, "purple_stained_hardened_clay"),
    v(11, "blue_stained_hardened_clay"),
    v(12, "brown_stained_hardened_clay"),
    v(13, "green_stained_hardened_clay"),
    v(14, "red_stained_hardened_clay"),
    v(15, "black_stained_hardened_clay"),
];
pub const STAINED_GLASS_PANE_VARIANTS: &[VariantEntry] = &[
    v(0, "white_stained_glass_pane"),
    v(1, "orange_stained_glass_pane"),
    v(2, "magenta_stained_glass_pane"),
    v(3, "light_blue_stained_glass_pane"),
    v(4, "yellow_stained_glass_pane"),
    v(5, "lime_stained_glass_pane"),
    v(6, "pink_stained_glass_pane"),
    v(7, "gray_stained_glass_pane"),
    v(8, "silver_stained_glass_pane"),
    v(9, "cyan_stained_glass_pane"),
    v(10, "purple_stained_glass_pane"),
    v(11, "blue_stained_glass_pane"),
    v(12, "brown_stained_glass_pane"),
    v(13, "green_stained_glass_pane"),
    v(14, "red_stained_glass_pane"),
    v(15, "black_stained_glass_pane"),
];
pub const LEAVES2_VARIANTS: &[VariantEntry] = &[v(0, "acacia_leaves"), v(1, "dark_oak_leaves")];
pub const LOG2_VARIANTS: &[VariantEntry] = &[v(0, "acacia_log"), v(1, "dark_oak_log")];
pub const PRISMARINE_VARIANTS: &[VariantEntry] = &[
    v(0, "prismarine"),
    v(1, "prismarine_bricks"),
    v(2, "dark_prismarine"),
];
pub const CARPET_VARIANTS: &[VariantEntry] = &[
    v(0, "white_carpet"),
    v(1, "orange_carpet"),
    v(2, "magenta_carpet"),
    v(3, "light_blue_carpet"),
    v(4, "yellow_carpet"),
    v(5, "lime_carpet"),
    v(6, "pink_carpet"),
    v(7, "gray_carpet"),
    v(8, "silver_carpet"),
    v(9, "cyan_carpet"),
    v(10, "purple_carpet"),
    v(11, "blue_carpet"),
    v(12, "brown_carpet"),
    v(13, "green_carpet"),
    v(14, "red_carpet"),
    v(15, "black_carpet"),
];
pub const DOUBLE_PLANT_VARIANTS: &[VariantEntry] = &[
    v(0, "sunflower"),
    v(1, "syringa"),
    v(2, "double_grass"),
    v(3, "double_fern"),
    v(4, "double_rose"),
    v(5, "paeonia"),
];
pub const RED_SANDSTONE_VARIANTS: &[VariantEntry] = &[
    v(0, "red_sandstone"),
    v(1, "chiseled_red_sandstone"),
    v(2, "smooth_red_sandstone"),
];
pub const DOUBLE_STONE_SLAB2_VARIANTS: &[VariantEntry] = &[v(0, "red_sandstone_double_slab")];
pub const STONE_SLAB2_VARIANTS: &[VariantEntry] = &[v(0, "red_sandstone_slab")];

// === BLOCKS table ===
pub const BLOCKS: [BlockDef; 198] = [
    blk(0, "air", "", None, &[]),                                      // 0
    blk(1, "stone", "tile.stone.stone.name", Some(1), STONE_VARIANTS), // 1
    blk(2, "grass", "tile.grass.name", Some(2), &[]),                  // 2
    blk(3, "dirt", "tile.dirt.default.name", Some(3), DIRT_VARIANTS),  // 3
    blk(4, "cobblestone", "tile.stonebrick.name", Some(4), &[]),       // 4
    blk(5, "planks", "tile.wood.oak.name", Some(5), PLANKS_VARIANTS),  // 5
    blk(
        6,
        "sapling",
        "tile.sapling.oak.name",
        Some(6),
        SAPLING_VARIANTS,
    ), // 6
    blk(7, "bedrock", "tile.bedrock.name", Some(7), &[]),              // 7
    blk(8, "flowing_water", "tile.water.name", None, &[]),             // 8
    blk(9, "water", "tile.water.name", None, &[]),                     // 9
    blk(10, "flowing_lava", "tile.lava.name", None, &[]),              // 10
    blk(11, "lava", "tile.lava.name", None, &[]),                      // 11
    blk(
        12,
        "sand",
        "tile.sand.default.name",
        Some(12),
        SAND_VARIANTS,
    ), // 12
    blk(13, "gravel", "tile.gravel.name", Some(13), &[]),              // 13
    blk(14, "gold_ore", "tile.oreGold.name", Some(14), &[]),           // 14
    blk(15, "iron_ore", "tile.oreIron.name", Some(15), &[]),           // 15
    blk(16, "coal_ore", "tile.oreCoal.name", Some(16), &[]),           // 16
    blk(17, "log", "tile.log.oak.name", Some(17), LOG_VARIANTS),       // 17
    blk(
        18,
        "leaves",
        "tile.leaves.oak.name",
        Some(18),
        LEAVES_VARIANTS,
    ), // 18
    blk(
        19,
        "sponge",
        "tile.sponge.dry.name",
        Some(19),
        SPONGE_VARIANTS,
    ), // 19
    blk(20, "glass", "tile.glass.name", Some(20), &[]),                // 20
    blk(21, "lapis_ore", "tile.oreLapis.name", Some(21), &[]),         // 21
    blk(22, "lapis_block", "tile.blockLapis.name", Some(22), &[]),     // 22
    blk(23, "dispenser", "tile.dispenser.name", Some(23), &[]),        // 23
    blk(
        24,
        "sandstone",
        "tile.sandStone.default.name",
        Some(24),
        SANDSTONE_VARIANTS,
    ), // 24
    blk(25, "noteblock", "tile.musicBlock.name", Some(25), &[]),       // 25
    blk(26, "bed", "tile.bed.name", Some(355), &[]),                   // 26
    blk(27, "golden_rail", "tile.goldenRail.name", Some(27), &[]),     // 27
    blk(28, "detector_rail", "tile.detectorRail.name", Some(28), &[]), // 28
    blk(
        29,
        "sticky_piston",
        "tile.pistonStickyBase.name",
        Some(29),
        &[],
    ), // 29
    blk(30, "web", "tile.web.name", Some(30), &[]),                    // 30
    blk(
        31,
        "tallgrass",
        "tile.tallgrass.shrub.name",
        Some(31),
        TALLGRASS_VARIANTS,
    ), // 31
    blk(32, "deadbush", "tile.deadbush.name", Some(32), &[]),          // 32
    blk(33, "piston", "tile.pistonBase.name", Some(33), &[]),          // 33
    blk(34, "piston_head", "tile.pistonBase.name", None, &[]),         // 34
    blk(35, "wool", "tile.cloth.white.name", Some(35), WOOL_VARIANTS), // 35
    blk(36, "piston_extension", "", None, &[]),                        // 36
    blk(
        37,
        "yellow_flower",
        "tile.flower1.dandelion.name",
        Some(37),
        &[],
    ), // 37
    blk(
        38,
        "red_flower",
        "tile.flower2.poppy.name",
        Some(38),
        RED_FLOWER_VARIANTS,
    ), // 38
    blk(39, "brown_mushroom", "tile.mushroom.name", Some(39), &[]),    // 39
    blk(40, "red_mushroom", "tile.mushroom.name", Some(40), &[]),      // 40
    blk(41, "gold_block", "tile.blockGold.name", Some(41), &[]),       // 41
    blk(42, "iron_block", "tile.blockIron.name", Some(42), &[]),       // 42
    blk(
        43,
        "double_stone_slab",
        "tile.stoneSlab.stone.name",
        None,
        DOUBLE_STONE_SLAB_VARIANTS,
    ), // 43
    blk(
        44,
        "stone_slab",
        "tile.stoneSlab.stone.name",
        Some(44),
        STONE_SLAB_VARIANTS,
    ), // 44
    blk(45, "brick_block", "tile.brick.name", Some(45), &[]),          // 45
    blk(46, "tnt", "tile.tnt.name", Some(46), &[]),                    // 46
    blk(47, "bookshelf", "tile.bookshelf.name", Some(47), &[]),        // 47
    blk(
        48,
        "mossy_cobblestone",
        "tile.stoneMoss.name",
        Some(48),
        &[],
    ), // 48
    blk(49, "obsidian", "tile.obsidian.name", Some(49), &[]),          // 49
    blk(50, "torch", "tile.torch.name", Some(50), &[]),                // 50
    blk(51, "fire", "tile.fire.name", None, &[]),                      // 51
    blk(52, "mob_spawner", "tile.mobSpawner.name", Some(52), &[]),     // 52
    blk(53, "oak_stairs", "tile.stairsWood.name", Some(53), &[]),      // 53
    blk(54, "chest", "tile.chest.name", Some(54), &[]),                // 54
    blk(55, "redstone_wire", "tile.redstoneDust.name", None, &[]),     // 55
    blk(56, "diamond_ore", "tile.oreDiamond.name", Some(56), &[]),     // 56
    blk(57, "diamond_block", "tile.blockDiamond.name", Some(57), &[]), // 57
    blk(58, "crafting_table", "tile.workbench.name", Some(58), &[]),   // 58
    blk(59, "wheat", "tile.crops.name", None, &[]),                    // 59
    blk(60, "farmland", "tile.farmland.name", Some(60), &[]),          // 60
    blk(61, "furnace", "tile.furnace.name", Some(61), &[]),            // 61
    blk(62, "lit_furnace", "tile.furnace.name", Some(62), &[]),        // 62
    blk(63, "standing_sign", "tile.sign.name", Some(323), &[]),        // 63
    blk(64, "wooden_door", "item.doorOak.name", Some(324), &[]),       // 64
    blk(65, "ladder", "tile.ladder.name", Some(65), &[]),              // 65
    blk(66, "rail", "tile.rail.name", Some(66), &[]),                  // 66
    blk(67, "stone_stairs", "tile.stairsStone.name", Some(67), &[]),   // 67
    blk(68, "wall_sign", "tile.sign.name", None, &[]),                 // 68
    blk(69, "lever", "tile.lever.name", Some(69), &[]),                // 69
    blk(
        70,
        "stone_pressure_plate",
        "tile.pressurePlateStone.name",
        Some(70),
        &[],
    ), // 70
    blk(71, "iron_door", "tile.doorIron.name", Some(330), &[]),        // 71
    blk(
        72,
        "wooden_pressure_plate",
        "tile.pressurePlateWood.name",
        Some(72),
        &[],
    ), // 72
    blk(73, "redstone_ore", "tile.oreRedstone.name", Some(73), &[]),   // 73
    blk(74, "lit_redstone_ore", "tile.oreRedstone.name", None, &[]),   // 74
    blk(75, "unlit_redstone_torch", "tile.notGate.name", None, &[]),   // 75
    blk(76, "redstone_torch", "tile.notGate.name", Some(76), &[]),     // 76
    blk(77, "stone_button", "tile.button.name", Some(77), &[]),        // 77
    blk(78, "snow_layer", "tile.snow.name", Some(78), &[]),            // 78
    blk(79, "ice", "tile.ice.name", Some(79), &[]),                    // 79
    blk(80, "snow", "tile.snow.name", Some(80), &[]),                  // 80
    blk(81, "cactus", "tile.cactus.name", Some(81), &[]),              // 81
    blk(82, "clay", "tile.clay.name", Some(82), &[]),                  // 82
    blk(83, "reeds", "tile.reeds.name", Some(338), &[]),               // 83
    blk(84, "jukebox", "tile.jukebox.name", Some(84), &[]),            // 84
    blk(85, "fence", "tile.fence.name", Some(85), &[]),                // 85
    blk(86, "pumpkin", "tile.pumpkin.name", Some(86), &[]),            // 86
    blk(87, "netherrack", "tile.hellrock.name", Some(87), &[]),        // 87
    blk(88, "soul_sand", "tile.hellsand.name", Some(88), &[]),         // 88
    blk(89, "glowstone", "tile.lightgem.name", Some(89), &[]),         // 89
    blk(90, "portal", "tile.portal.name", None, &[]),                  // 90
    blk(91, "lit_pumpkin", "tile.litpumpkin.name", Some(91), &[]),     // 91
    blk(92, "cake", "tile.cake.name", Some(354), &[]),                 // 92
    blk(93, "unpowered_repeater", "item.diode.name", Some(356), &[]),  // 93
    blk(94, "powered_repeater", "item.diode.name", None, &[]),         // 94
    blk(
        95,
        "stained_glass",
        "tile.stainedGlass.white.name",
        Some(95),
        STAINED_GLASS_VARIANTS,
    ), // 95
    blk(96, "trapdoor", "tile.trapdoor.name", Some(96), &[]),          // 96
    blk(
        97,
        "monster_egg",
        "tile.monsterStoneEgg.stone.name",
        Some(97),
        MONSTER_EGG_VARIANTS,
    ), // 97
    blk(
        98,
        "stonebrick",
        "tile.stonebricksmooth.default.name",
        Some(98),
        STONEBRICK_VARIANTS,
    ), // 98
    blk(
        99,
        "brown_mushroom_block",
        "tile.mushroom.name",
        Some(99),
        &[],
    ), // 99
    blk(
        100,
        "red_mushroom_block",
        "tile.mushroom.name",
        Some(100),
        &[],
    ), // 100
    blk(101, "iron_bars", "tile.fenceIron.name", Some(101), &[]),      // 101
    blk(102, "glass_pane", "tile.thinGlass.name", Some(102), &[]),     // 102
    blk(103, "melon_block", "tile.melon.name", Some(103), &[]),        // 103
    blk(104, "pumpkin_stem", "tile.pumpkinStem.name", None, &[]),      // 104
    blk(105, "melon_stem", "tile.pumpkinStem.name", None, &[]),        // 105
    blk(106, "vine", "tile.vine.name", Some(106), &[]),                // 106
    blk(107, "fence_gate", "tile.fenceGate.name", Some(107), &[]),     // 107
    blk(108, "brick_stairs", "tile.stairsBrick.name", Some(108), &[]), // 108
    blk(
        109,
        "stone_brick_stairs",
        "tile.stairsStoneBrickSmooth.name",
        Some(109),
        &[],
    ), // 109
    blk(110, "mycelium", "tile.mycel.name", Some(110), &[]),           // 110
    blk(111, "waterlily", "tile.waterlily.name", Some(111), &[]),      // 111
    blk(112, "nether_brick", "tile.netherBrick.name", Some(112), &[]), // 112
    blk(
        113,
        "nether_brick_fence",
        "tile.netherFence.name",
        Some(113),
        &[],
    ), // 113
    blk(
        114,
        "nether_brick_stairs",
        "tile.stairsNetherBrick.name",
        Some(114),
        &[],
    ), // 114
    blk(115, "nether_wart", "tile.netherStalk.name", None, &[]),       // 115
    blk(
        116,
        "enchanting_table",
        "tile.enchantmentTable.name",
        Some(116),
        &[],
    ), // 116
    blk(
        117,
        "brewing_stand",
        "item.brewingStand.name",
        Some(379),
        &[],
    ), // 117
    blk(118, "cauldron", "tile.cauldron.name", Some(380), &[]),        // 118
    blk(119, "end_portal", "", None, &[]),                             // 119
    blk(
        120,
        "end_portal_frame",
        "tile.endPortalFrame.name",
        Some(120),
        &[],
    ), // 120
    blk(121, "end_stone", "tile.whiteStone.name", Some(121), &[]),     // 121
    blk(122, "dragon_egg", "tile.dragonEgg.name", Some(122), &[]),     // 122
    blk(
        123,
        "redstone_lamp",
        "tile.redstoneLight.name",
        Some(123),
        &[],
    ), // 123
    blk(
        124,
        "lit_redstone_lamp",
        "tile.redstoneLight.name",
        None,
        &[],
    ), // 124
    blk(
        125,
        "double_wooden_slab",
        "tile.woodSlab.oak.name",
        None,
        DOUBLE_WOODEN_SLAB_VARIANTS,
    ), // 125
    blk(
        126,
        "wooden_slab",
        "tile.woodSlab.oak.name",
        Some(126),
        WOODEN_SLAB_VARIANTS,
    ), // 126
    blk(127, "cocoa", "tile.cocoa.name", None, &[]),                   // 127
    blk(
        128,
        "sandstone_stairs",
        "tile.stairsSandStone.name",
        Some(128),
        &[],
    ), // 128
    blk(129, "emerald_ore", "tile.oreEmerald.name", Some(129), &[]),   // 129
    blk(130, "ender_chest", "tile.enderChest.name", Some(130), &[]),   // 130
    blk(
        131,
        "tripwire_hook",
        "tile.tripWireSource.name",
        Some(131),
        &[],
    ), // 131
    blk(132, "tripwire", "tile.tripWire.name", None, &[]),             // 132
    blk(
        133,
        "emerald_block",
        "tile.blockEmerald.name",
        Some(133),
        &[],
    ), // 133
    blk(
        134,
        "spruce_stairs",
        "tile.stairsWoodSpruce.name",
        Some(134),
        &[],
    ), // 134
    blk(
        135,
        "birch_stairs",
        "tile.stairsWoodBirch.name",
        Some(135),
        &[],
    ), // 135
    blk(
        136,
        "jungle_stairs",
        "tile.stairsWoodJungle.name",
        Some(136),
        &[],
    ), // 136
    blk(
        137,
        "command_block",
        "tile.commandBlock.name",
        Some(137),
        &[],
    ), // 137
    blk(138, "beacon", "tile.beacon.name", Some(138), &[]),            // 138
    blk(
        139,
        "cobblestone_wall",
        "tile.cobbleWall.normal.name",
        Some(139),
        COBBLESTONE_WALL_VARIANTS,
    ), // 139
    blk(140, "flower_pot", "item.flowerPot.name", Some(390), &[]),     // 140
    blk(141, "carrots", "tile.carrots.name", None, &[]),               // 141
    blk(142, "potatoes", "tile.potatoes.name", None, &[]),             // 142
    blk(143, "wooden_button", "tile.button.name", Some(143), &[]),     // 143
    blk(144, "skull", "item.skull.skeleton.name", Some(397), &[]),     // 144
    blk(145, "anvil", "tile.anvil.intact.name", Some(145), &[]),       // 145
    blk(146, "trapped_chest", "tile.chestTrap.name", Some(146), &[]),  // 146
    blk(
        147,
        "light_weighted_pressure_plate",
        "tile.weightedPlate_light.name",
        Some(147),
        &[],
    ), // 147
    blk(
        148,
        "heavy_weighted_pressure_plate",
        "tile.weightedPlate_heavy.name",
        Some(148),
        &[],
    ), // 148
    blk(
        149,
        "unpowered_comparator",
        "item.comparator.name",
        Some(404),
        &[],
    ), // 149
    blk(150, "powered_comparator", "item.comparator.name", None, &[]), // 150
    blk(
        151,
        "daylight_detector",
        "tile.daylightDetector.name",
        Some(151),
        &[],
    ), // 151
    blk(
        152,
        "redstone_block",
        "tile.blockRedstone.name",
        Some(152),
        &[],
    ), // 152
    blk(153, "quartz_ore", "tile.netherquartz.name", Some(153), &[]),  // 153
    blk(154, "hopper", "tile.hopper.name", Some(154), &[]),            // 154
    blk(
        155,
        "quartz_block",
        "tile.quartzBlock.default.name",
        Some(155),
        QUARTZ_BLOCK_VARIANTS,
    ), // 155
    blk(
        156,
        "quartz_stairs",
        "tile.stairsQuartz.name",
        Some(156),
        &[],
    ), // 156
    blk(
        157,
        "activator_rail",
        "tile.activatorRail.name",
        Some(157),
        &[],
    ), // 157
    blk(158, "dropper", "tile.dropper.name", Some(158), &[]),          // 158
    blk(
        159,
        "stained_hardened_clay",
        "tile.clayHardenedStained.white.name",
        Some(159),
        STAINED_HARDENED_CLAY_VARIANTS,
    ), // 159
    blk(
        160,
        "stained_glass_pane",
        "tile.thinStainedGlass.white.name",
        Some(160),
        STAINED_GLASS_PANE_VARIANTS,
    ), // 160
    blk(
        161,
        "leaves2",
        "tile.leaves.acacia.name",
        Some(161),
        LEAVES2_VARIANTS,
    ), // 161
    blk(
        162,
        "log2",
        "tile.log.acacia.name",
        Some(162),
        LOG2_VARIANTS,
    ), // 162
    blk(
        163,
        "acacia_stairs",
        "tile.stairsWoodAcacia.name",
        Some(163),
        &[],
    ), // 163
    blk(
        164,
        "dark_oak_stairs",
        "tile.stairsWoodDarkOak.name",
        Some(164),
        &[],
    ), // 164
    blk(165, "slime", "tile.slime.name", Some(165), &[]),              // 165
    blk(166, "barrier", "tile.barrier.name", Some(166), &[]),          // 166
    blk(
        167,
        "iron_trapdoor",
        "tile.ironTrapdoor.name",
        Some(167),
        &[],
    ), // 167
    blk(
        168,
        "prismarine",
        "tile.prismarine.rough.name",
        Some(168),
        PRISMARINE_VARIANTS,
    ), // 168
    blk(169, "sea_lantern", "tile.seaLantern.name", Some(169), &[]),   // 169
    blk(170, "hay_block", "tile.hayBlock.name", Some(170), &[]),       // 170
    blk(
        171,
        "carpet",
        "tile.woolCarpet.white.name",
        Some(171),
        CARPET_VARIANTS,
    ), // 171
    blk(
        172,
        "hardened_clay",
        "tile.clayHardened.name",
        Some(172),
        &[],
    ), // 172
    blk(173, "coal_block", "tile.blockCoal.name", Some(173), &[]),     // 173
    blk(174, "packed_ice", "tile.icePacked.name", Some(174), &[]),     // 174
    blk(
        175,
        "double_plant",
        "tile.doublePlant.sunflower.name",
        Some(175),
        DOUBLE_PLANT_VARIANTS,
    ), // 175
    blk(
        176,
        "standing_banner",
        "item.banner.white.name",
        Some(425),
        &[],
    ), // 176
    blk(177, "wall_banner", "item.banner.white.name", None, &[]),      // 177
    blk(
        178,
        "daylight_detector_inverted",
        "tile.daylightDetector.name",
        None,
        &[],
    ), // 178
    blk(
        179,
        "red_sandstone",
        "tile.redSandStone.default.name",
        Some(179),
        RED_SANDSTONE_VARIANTS,
    ), // 179
    blk(
        180,
        "red_sandstone_stairs",
        "tile.stairsRedSandStone.name",
        Some(180),
        &[],
    ), // 180
    blk(
        181,
        "double_stone_slab2",
        "tile.stoneSlab2.red_sandstone.name",
        None,
        DOUBLE_STONE_SLAB2_VARIANTS,
    ), // 181
    blk(
        182,
        "stone_slab2",
        "tile.stoneSlab2.red_sandstone.name",
        Some(182),
        STONE_SLAB2_VARIANTS,
    ), // 182
    blk(
        183,
        "spruce_fence_gate",
        "tile.spruceFenceGate.name",
        Some(183),
        &[],
    ), // 183
    blk(
        184,
        "birch_fence_gate",
        "tile.birchFenceGate.name",
        Some(184),
        &[],
    ), // 184
    blk(
        185,
        "jungle_fence_gate",
        "tile.jungleFenceGate.name",
        Some(185),
        &[],
    ), // 185
    blk(
        186,
        "dark_oak_fence_gate",
        "tile.darkOakFenceGate.name",
        Some(186),
        &[],
    ), // 186
    blk(
        187,
        "acacia_fence_gate",
        "tile.acaciaFenceGate.name",
        Some(187),
        &[],
    ), // 187
    blk(188, "spruce_fence", "tile.spruceFence.name", Some(188), &[]), // 188
    blk(189, "birch_fence", "tile.birchFence.name", Some(189), &[]),   // 189
    blk(190, "jungle_fence", "tile.jungleFence.name", Some(190), &[]), // 190
    blk(
        191,
        "dark_oak_fence",
        "tile.darkOakFence.name",
        Some(191),
        &[],
    ), // 191
    blk(192, "acacia_fence", "tile.acaciaFence.name", Some(192), &[]), // 192
    blk(193, "spruce_door", "item.doorSpruce.name", Some(427), &[]),   // 193
    blk(194, "birch_door", "item.doorBirch.name", Some(428), &[]),     // 194
    blk(195, "jungle_door", "item.doorJungle.name", Some(429), &[]),   // 195
    blk(196, "acacia_door", "item.doorAcacia.name", Some(430), &[]),   // 196
    blk(
        197,
        "dark_oak_door",
        "item.doorDarkOak.name",
        Some(431),
        &[],
    ), // 197
];

// ============================================================================
// Block properties: hardness / blast / harvest / drops / flags
// for all 198 IDs `0..=197`, parallel to [`BLOCKS`] (indexed by block ID).
//
// This is a *parallel* table, not extra fields on `BlockDef` (which lives
// in `lib.rs` and is frozen): `BLOCK_PROPERTIES[id]` describes the same
// block as `BLOCKS[id]`. The breaking/drops logic consumes both.
//
// ## Breaking-time contract for `BLOCK_PROPERTIES` (formula lives here;
// the code is in `mc189-sim::breaking`)
//
// Vanilla 1.8.9 `PlayerInteractionManager` dig progress, per tick:
//
// ```text
// hardness < 0   -> unbreakable in survival (creative: instant)
// hardness == 0  -> breaks in 1 tick in survival, tool-independent
// otherwise:
//   can_harvest = required_tool == None
//                 || (tool class == required_tool
//                     && tool harvest level >= harvest_level)
//   progress    = strength / (hardness * 30)   if can_harvest
//               = strength / (hardness * 100)  otherwise
//   ticks       = ceil(hardness * (30|100) / strength)
// strength = 1 for hand / wrong tool class; material speed for the
//   *effective* tool class (wood 2, stone 4, iron 6, diamond 8, gold 12)
//   -- efficiency / haste / fatigue / water / airborne modifiers are
//   applied in the breaking logic.
// ```
//
// Pin examples (asserted in tests): stone by hand 150 ticks (7.5 s),
// stone with a wooden pickaxe 23 ticks, dirt by hand 15 ticks,
// obsidian with a diamond pickaxe 188 ticks, obsidian with an iron
// pickaxe (cannot harvest) 834 ticks. A block that cannot be harvested
// still breaks (it just drops nothing, via the drop rules below),
// unless `hardness < 0`.
//
// Harvest levels are vanilla tool tiers: hand 0, wooden 0, stone 1,
// iron 2, diamond 3 (gold tools are speed 12 but harvest level 0 --
// a gold pickaxe harvests stone but not iron ore). `required_tool`
// `None` means *any* tool (incl. hand) receives the normal drop.
// `effective_tool` is the class that gets the speed bonus; it is
// independent of `required_tool` (e.g. dirt: required `None`,
// effective shovel; planks: required `None`, effective axe).
// Sword/shears have no harvest level in vanilla; level is 0 there.
//
// ## Drop contract for `BLOCK_PROPERTIES`
//
// Unless noted: each `DropEntry` in `drops` rolls count uniformly in
// `[min_count, max_count]` with probability `chance_milli` / 1000,
// only when the block is actually harvested (can_harvest, above) --
// plus the per-block exceptions in the table comments below.
// `exclusive = true` entries are mutually-exclusive alternatives
// (only gravel uses this: 10% flint, else gravel).
//
// - `silk_touch_drop = Some(..)`: with Silk Touch the silk entry
//   *replaces* `drops` entirely (stone->stone, grass->grass,
//   ores->ore, glass/ice/stained glass->themselves, ...).
//   For leaves (18, 161) Silk Touch yields leaves via `shears_drop`.
// - `shears_drop = Some(..)`: with shears (and no Silk Touch) this
//   entry replaces `drops` (leaves -> leaves).
// - `fortune_multiplier = true`: Fortune increases the count.
//   Ore entries for coal/diamond/emerald/lapis/redstone/quartz
//   ore and glowstone use vanilla's ore factor: roll the base
//   count in `[min, max]`, then multiply by
//   `max(1, rand.nextInt(fortune + 2))` (i.e. a factor in
//   `1..=fortune + 1` with 1 double-weighted). Iron ore and gold
//   ore are not in that set: each drops exactly one raw item
//   (265 / 266) and Fortune does not multiply either count.
//   Crop/seed entries
//   flagged true (wheat seeds, melon slices, carrots, potatoes,
//   cocoa, nether wart) instead grant a Fortune bonus count;
//   exact bonus shape per crop is left to implement.
// - Meta-dependent counts `min..max` is NOT always a uniform roll:
//   snow layer (78) count is exactly `meta + 1` layers (1..=8);
//   double slabs (43, 125, 181) always drop 2 single slabs.
//   Reeds/cactus drop 1 per broken segment (the world physics owns
//   the cascade). Bed/door blocks drop once for the two-half block.
//   Upper halves (double plant 175) drop nothing. Crop entries are
//   the *mature* values; immature crops drop only seeds (wheat) /
//   nothing or 1 (carrots, potatoes, cocoa, nether wart, stems).
//
// ## Confidence (per-field, honest)
//
// - HIGH: `hardness` for all common blocks (stone 1.5, dirt 0.5,
//   planks/log 2.0, obsidian 50, ores 3.0, glass 0.3, clay 0.6,
//   hardened clay 1.25, ender chest 22.5, ...), harvest tool/level
//   for stone/ore/wood/dirt families, iconic drops above, and the
//   unbreakable set.
// - MEDIUM: `blast_resistance` overall. Iconic values are pinned
//   (stone 6, obsidian 1200, bedrock/command/barrier 18,000,000,
//   TNT/glass-panes 0 / 0.3, fluids 100). Non-iconic values follow
//   vanilla's constructors (often `resistance = 5 * hardness`, the
//   stone family pinned at 6, the wood family at 15, ores at 3,
//   metal blocks at 6); treat unpinned blast values as MEDIUM.
// - LOW (encoded best-known, may be off): dragon egg
//   hardness 9 (122); skull/banner hardness (144/176/177);
//   piston head / portal / end portal hardness -1 (34/90/119);
//   fluids hardness/resistance 100 (8..=11); metal-block harvest
//   levels (22/41/42/133); monster egg hardness 0.6 (97);
//   cauldron/brewing-stand harvest level (117/118); packed ice
//   requiring a pickaxe (174); deadbush stick chance 1/3 (32);
//   tallgrass seeds 50% and shrub/fern dropping nothing (31);
//   pumpkin/melon stem seed chance 50% (104/105); cocoa count
//   1..=3 (127); carrot/potato counts 1..=3 (141/142); web dropping
//   string only with sword/shears (30); vine only with shears (106);
//   tripwire dropping string (132); lit furnace dropping a plain
//   furnace (62); farmland always dropping dirt (60); double plant
//   grass/fern variants dropping nothing (175); melon fortune (103).
// - `flammable` is a boolean simplification: vanilla stores an
//   (encouragement, flammability) pair per block for fire spread,
//   which is NOT encoded here (values not reliably recalled);
//   `true` only means "can catch fire" in vanilla terms.
// - Slab/doubles hardness is meta-dependent in vanilla (per slab
//   material); the single field here is the meta-0 / default-type
//   value (stone slab 2.0, red-sandstone slab 0.8, wood slab 2.0).
//   All other variant families share one hardness across metas.
// - `light_emission` for the end portal frame (120) is
//   meta-dependent (eye inserted or not); encoded 0 (no eye).
//   MEDIUM: end portal 15 (119), beacon 15 (138),
//   brown mushroom 1 (39).
// - `opaque` = vanilla `isOpaqueCube` (full-cube light blocker),
//   not "has a full-cube model" (chests/stairs/ice pack are not
//   opaque cubes in 1.8.9).
// - `obtainable` classifies the *block's item* in the wiki sense:
//   `Survival` = obtainable as an item/block in survival (bucket
//   fluids count: water/lava are survival-obtainable via buckets),
//   `CreativeOnly` = item exists but creative-inventory only
//   (bedrock, spawner, end portal frame, command block, barrier),
//   `Unobtainable` = no item exists at all (air, fire, portals,
//   piston head / moving piston). Technical states that occur in
//   survival play (lit furnace, powered repeater, wall signs,
//   redstone wire, ...) are `Survival`.
// - Name/lang cross-check: existing `BLOCKS` names were already
//   verified against the local 1.8.9 client JAR registration table
//   and `local-assets/.../en_US.lang` (see module header); this
//   section adds no new names, only properties keyed by those IDs.
//   Item IDs in drops are vanilla 1.8.9 item IDs (e.g. flint 318,
//   redstone 331, snowball 332, clay ball 336, sugar cane 338,
//   book 340, glowstone dust 348, lapis dye 351 meta 4, cocoa
//   351 meta 3, melon slice 360, seeds 361/362, wheat 296/295).
// ============================================================================

/// Tool class involved in harvesting a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HarvestTool {
    /// No tool required (hand receives the drop), or no effective tool.
    None,
    /// Pickaxe.
    Pickaxe,
    /// Axe.
    Axe,
    /// Shovel.
    Shovel,
    /// Sword (web/leaves-class speed in vanilla).
    Sword,
    /// Shears.
    Shears,
}

/// Whether a block can be obtained as an item/block, and how.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Obtainable {
    /// Obtainable in survival (mined drop, craft, bucket, placement...).
    Survival,
    /// Item exists, but only via the creative inventory / pick-block.
    CreativeOnly,
    /// No item form exists at all (air, fire, portals, piston heads...).
    Unobtainable,
}

/// How a drop's item metadata is derived from the broken block state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DropMetaRule {
    /// Always metadata 0.
    Zero,
    /// The block's full metadata (consumer masks orientation/state
    /// bits per `VanillaRegistry::block_state_def` fallbacks where
    /// needed, e.g. logs on their side keep their species meta).
    BlockMeta,
    /// Species code: `meta & 3` (logs/leaves axis + decay bits removed).
    SpeciesMask3,
    /// Species code: `meta & 7` (slab half bit / skull facing removed).
    SpeciesMask7,
    /// A fixed metadata value (lapis dye 4, cocoa beans 3).
    Fixed(u8),
    /// Cobblestone wall: item meta is the mossy bit, `(meta >> 1) & 1`
    /// (block meta bit 1 = mossy, bit 0 = facing).
    WallMossy,
    /// Leaves2 (161) saplings: acacia = item 6 meta 4, dark oak = 5,
    /// i.e. `(meta & 1) + 4`.
    Leaves2Sapling,
    /// Anvil (145): item meta is the damage stage, `(meta >> 2) & 3`.
    AnvilDamage,
}

/// One possible drop from a broken block. See the drop contract above.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DropEntry {
    /// Vanilla item ID of the drop.
    pub item: ItemId,
    /// How the drop's metadata is derived from the block state.
    pub meta_rule: DropMetaRule,
    /// Minimum count (inclusive). For snow layers this range is the
    /// layer-count envelope, not a uniform roll (see header).
    pub min_count: u8,
    /// Maximum count (inclusive).
    pub max_count: u8,
    /// Drop probability in per-mille (1000 = always).
    pub chance_milli: u16,
    /// Fortune enchantment increases the count (see header).
    pub fortune_multiplier: bool,
    /// Mutually exclusive alternative within the same drop list
    /// (gravel: flint *or* gravel, never both).
    pub exclusive: bool,
}

/// Per-block gameplay properties (parallel to [`BlockDef`], same index).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockProperties {
    /// Numeric block ID (index into [`BLOCK_PROPERTIES`]).
    pub id: BlockId,
    /// Vanilla hardness x 1000 (`-1000` = unbreakable, vanilla `-1.0`).
    pub hardness_milli: i32,
    /// Vanilla blast resistance x 1000 (bedrock: 18,000,000,000).
    pub blast_resistance_milli: i64,
    /// Tool class required to receive the normal drop (`None` = any).
    pub required_tool: HarvestTool,
    /// Minimum harvest level (tool tier) when a tool is required:
    /// wood/gold 0, stone 1, iron 2, diamond 3. Always 0 for
    /// `None`/`Sword`/`Shears`.
    pub harvest_level: u8,
    /// Tool class receiving the dig-speed bonus (1.0x for others).
    pub effective_tool: HarvestTool,
    /// Normal drops on a harvested break (empty = drops nothing).
    pub drops: &'static [DropEntry],
    /// Drop replacing `drops` when Silk Touch is applied, if any.
    pub silk_touch_drop: Option<DropEntry>,
    /// Drop replacing `drops` when broken with shears, if any
    /// (leaves only; Silk Touch on leaves also yields this entry).
    pub shears_drop: Option<DropEntry>,
    /// Survival / creative-only / unobtainable classification.
    pub obtainable: Obtainable,
    /// Vanilla `isOpaqueCube` (full-cube light blocker).
    pub opaque: bool,
    /// Light emission 0..=15 (meta-dependent cases: see header).
    pub light_emission: u8,
    /// Can this block catch fire (boolean simplification, see header)?
    pub flammable: bool,
}

impl BlockProperties {
    /// Vanilla hardness as a float (`-1.0` if unbreakable).
    #[inline]
    pub const fn hardness(self) -> f32 {
        self.hardness_milli as f32 / 1000.0
    }

    /// Vanilla blast resistance as a float.
    #[inline]
    pub const fn blast_resistance(self) -> f32 {
        self.blast_resistance_milli as f32 / 1000.0
    }

    /// True if the block cannot be broken in survival (`hardness < 0`).
    #[inline]
    pub const fn is_unbreakable(self) -> bool {
        self.hardness_milli < 0
    }
}

const fn d(
    item: u16,
    meta_rule: DropMetaRule,
    min_count: u8,
    max_count: u8,
    chance_milli: u16,
    fortune_multiplier: bool,
) -> DropEntry {
    DropEntry {
        item: ItemId(item),
        meta_rule,
        min_count,
        max_count,
        chance_milli,
        fortune_multiplier,
        exclusive: false,
    }
}

const fn dx(
    item: u16,
    meta_rule: DropMetaRule,
    min_count: u8,
    max_count: u8,
    chance_milli: u16,
    fortune_multiplier: bool,
) -> DropEntry {
    DropEntry {
        item: ItemId(item),
        meta_rule,
        min_count,
        max_count,
        chance_milli,
        fortune_multiplier,
        exclusive: true,
    }
}

#[allow(clippy::too_many_arguments)]
const fn bp(
    id: u8,
    hardness_milli: i32,
    blast_resistance_milli: i64,
    required_tool: HarvestTool,
    harvest_level: u8,
    effective_tool: HarvestTool,
    drops: &'static [DropEntry],
    silk_touch_drop: Option<DropEntry>,
    shears_drop: Option<DropEntry>,
    obtainable: Obtainable,
    opaque: bool,
    light_emission: u8,
    flammable: bool,
) -> BlockProperties {
    BlockProperties {
        id: BlockId(id),
        hardness_milli,
        blast_resistance_milli,
        required_tool,
        harvest_level,
        effective_tool,
        drops,
        silk_touch_drop,
        shears_drop,
        obtainable,
        opaque,
        light_emission,
        flammable,
    }
}

/// All 198 block property rows, indexed by block ID (`0..=197`),
/// parallel to [`BLOCKS`]. See the section header for semantics,
/// the breaking-time contract, and per-field confidence notes.
pub const BLOCK_PROPERTIES: [BlockProperties; 198] = [
    bp(
        0,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[],
        None,
        None,
        Obtainable::Unobtainable,
        false,
        0,
        false,
    ), // 0
    bp(
        1,
        1500,
        6000,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(4, DropMetaRule::Zero, 1, 1, 1000, false)],
        Some(d(1, DropMetaRule::BlockMeta, 1, 1, 1000, false)),
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 1
    bp(
        2,
        600,
        3000,
        HarvestTool::None,
        0,
        HarvestTool::Shovel,
        &[d(3, DropMetaRule::Zero, 1, 1, 1000, false)],
        Some(d(2, DropMetaRule::Zero, 1, 1, 1000, false)),
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 2
    bp(
        3,
        500,
        2500,
        HarvestTool::None,
        0,
        HarvestTool::Shovel,
        &[d(3, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 3
    bp(
        4,
        2000,
        6000,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(4, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 4
    bp(
        5,
        2000,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(5, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        true,
    ), // 5
    bp(
        6,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(6, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 6
    bp(
        7,
        -1000,
        18000000000,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(7, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::CreativeOnly,
        true,
        0,
        false,
    ), // 7
    bp(
        8,
        100000,
        100000,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 8
    bp(
        9,
        100000,
        100000,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 9
    bp(
        10,
        100000,
        100000,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[],
        None,
        None,
        Obtainable::Survival,
        false,
        15,
        false,
    ), // 10
    bp(
        11,
        100000,
        100000,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[],
        None,
        None,
        Obtainable::Survival,
        false,
        15,
        false,
    ), // 11
    bp(
        12,
        500,
        2500,
        HarvestTool::None,
        0,
        HarvestTool::Shovel,
        &[d(12, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 12
    bp(
        13,
        600,
        3000,
        HarvestTool::None,
        0,
        HarvestTool::Shovel,
        &[
            dx(13, DropMetaRule::Zero, 1, 1, 900, false),
            dx(318, DropMetaRule::Zero, 1, 1, 100, false),
        ],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 13
    bp(
        14,
        3000,
        3000,
        HarvestTool::Pickaxe,
        2,
        HarvestTool::Pickaxe,
        &[d(266, DropMetaRule::Zero, 1, 1, 1000, false)],
        Some(d(14, DropMetaRule::Zero, 1, 1, 1000, false)),
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 14
    bp(
        15,
        3000,
        3000,
        HarvestTool::Pickaxe,
        2,
        HarvestTool::Pickaxe,
        &[d(265, DropMetaRule::Zero, 1, 1, 1000, false)],
        Some(d(15, DropMetaRule::Zero, 1, 1, 1000, false)),
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 15
    bp(
        16,
        3000,
        3000,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(263, DropMetaRule::Zero, 1, 1, 1000, true)],
        Some(d(16, DropMetaRule::Zero, 1, 1, 1000, false)),
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 16
    bp(
        17,
        2000,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(17, DropMetaRule::SpeciesMask3, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        true,
    ), // 17
    bp(
        18,
        200,
        200,
        HarvestTool::None,
        0,
        HarvestTool::Shears,
        &[d(6, DropMetaRule::SpeciesMask3, 1, 1, 50, false)],
        None,
        Some(d(18, DropMetaRule::SpeciesMask3, 1, 1, 1000, false)),
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 18
    bp(
        19,
        600,
        500,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(19, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 19
    bp(
        20,
        300,
        300,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[],
        Some(d(20, DropMetaRule::Zero, 1, 1, 1000, false)),
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 20
    bp(
        21,
        3000,
        3000,
        HarvestTool::Pickaxe,
        2,
        HarvestTool::Pickaxe,
        &[d(351, DropMetaRule::Fixed(4), 4, 9, 1000, true)],
        Some(d(21, DropMetaRule::Zero, 1, 1, 1000, false)),
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 21
    bp(
        22,
        3000,
        6000,
        HarvestTool::Pickaxe,
        1,
        HarvestTool::Pickaxe,
        &[d(22, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 22
    bp(
        23,
        3500,
        17500,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(23, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 23
    bp(
        24,
        800,
        800,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(24, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 24
    bp(
        25,
        800,
        4000,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(25, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        true,
    ), // 25
    bp(
        26,
        200,
        1000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(355, DropMetaRule::Zero, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 26
    bp(
        27,
        700,
        3500,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(27, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 27
    bp(
        28,
        700,
        3500,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(28, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 28
    bp(
        29,
        1500,
        7500,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(29, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 29
    bp(
        30,
        4000,
        4000,
        HarvestTool::Sword,
        0,
        HarvestTool::Sword,
        &[d(287, DropMetaRule::Zero, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 30
    bp(
        31,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::Sword,
        &[d(295, DropMetaRule::Zero, 1, 1, 500, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 31
    bp(
        32,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::Sword,
        &[d(280, DropMetaRule::Zero, 1, 1, 333, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 32
    bp(
        33,
        1500,
        7500,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(33, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 33
    bp(
        34,
        -1000,
        -1000,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[],
        None,
        None,
        Obtainable::Unobtainable,
        false,
        0,
        false,
    ), // 34
    bp(
        35,
        800,
        800,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(35, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        true,
    ), // 35
    bp(
        36,
        -1000,
        -1000,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[],
        None,
        None,
        Obtainable::Unobtainable,
        false,
        0,
        false,
    ), // 36
    bp(
        37,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(37, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 37
    bp(
        38,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(38, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 38
    bp(
        39,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(39, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        1,
        true,
    ), // 39
    bp(
        40,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(40, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 40
    bp(
        41,
        3000,
        6000,
        HarvestTool::Pickaxe,
        1,
        HarvestTool::Pickaxe,
        &[d(41, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 41
    bp(
        42,
        5000,
        6000,
        HarvestTool::Pickaxe,
        2,
        HarvestTool::Pickaxe,
        &[d(42, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 42
    bp(
        43,
        2000,
        6000,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(44, DropMetaRule::SpeciesMask7, 2, 2, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 43
    bp(
        44,
        2000,
        6000,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(44, DropMetaRule::SpeciesMask7, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 44
    bp(
        45,
        2000,
        6000,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(45, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 45
    bp(
        46,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(46, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        true,
    ), // 46
    bp(
        47,
        1500,
        7500,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(340, DropMetaRule::Zero, 3, 3, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        true,
    ), // 47
    bp(
        48,
        2000,
        6000,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(48, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 48
    bp(
        49,
        50000,
        1200000,
        HarvestTool::Pickaxe,
        3,
        HarvestTool::Pickaxe,
        &[d(49, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 49
    bp(
        50,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(50, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        14,
        true,
    ), // 50
    bp(
        51,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[],
        None,
        None,
        Obtainable::Unobtainable,
        false,
        15,
        true,
    ), // 51
    bp(
        52,
        5000,
        25000,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[],
        None,
        None,
        Obtainable::CreativeOnly,
        true,
        0,
        false,
    ), // 52
    bp(
        53,
        2000,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(53, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 53
    bp(
        54,
        2500,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(54, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 54
    bp(
        55,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(331, DropMetaRule::Zero, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 55
    bp(
        56,
        3000,
        3000,
        HarvestTool::Pickaxe,
        2,
        HarvestTool::Pickaxe,
        &[d(264, DropMetaRule::Zero, 1, 1, 1000, true)],
        Some(d(56, DropMetaRule::Zero, 1, 1, 1000, false)),
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 56
    bp(
        57,
        5000,
        6000,
        HarvestTool::Pickaxe,
        2,
        HarvestTool::Pickaxe,
        &[d(57, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 57
    bp(
        58,
        2500,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(58, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        true,
    ), // 58
    bp(
        59,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[
            d(296, DropMetaRule::Zero, 1, 1, 1000, false),
            d(295, DropMetaRule::Zero, 1, 3, 1000, true),
        ],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 59
    bp(
        60,
        600,
        3000,
        HarvestTool::None,
        0,
        HarvestTool::Shovel,
        &[d(3, DropMetaRule::Zero, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 60
    bp(
        61,
        3500,
        17500,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(61, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 61
    bp(
        62,
        3500,
        17500,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(61, DropMetaRule::Zero, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        13,
        false,
    ), // 62
    bp(
        63,
        1000,
        5000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(323, DropMetaRule::Zero, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 63
    bp(
        64,
        3000,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(324, DropMetaRule::Zero, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 64
    bp(
        65,
        400,
        2000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(65, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 65
    bp(
        66,
        700,
        3500,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(66, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 66
    bp(
        67,
        2000,
        10000,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(67, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 67
    bp(
        68,
        1000,
        5000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(323, DropMetaRule::Zero, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 68
    bp(
        69,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(69, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 69
    bp(
        70,
        500,
        2500,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(70, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 70
    bp(
        71,
        5000,
        25000,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(330, DropMetaRule::Zero, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 71
    bp(
        72,
        500,
        2500,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(72, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 72
    bp(
        73,
        3000,
        3000,
        HarvestTool::Pickaxe,
        2,
        HarvestTool::Pickaxe,
        &[d(331, DropMetaRule::Zero, 4, 5, 1000, true)],
        Some(d(73, DropMetaRule::Zero, 1, 1, 1000, false)),
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 73
    bp(
        74,
        3000,
        3000,
        HarvestTool::Pickaxe,
        2,
        HarvestTool::Pickaxe,
        &[d(331, DropMetaRule::Zero, 4, 5, 1000, true)],
        Some(d(73, DropMetaRule::Zero, 1, 1, 1000, false)),
        None,
        Obtainable::Survival,
        true,
        9,
        false,
    ), // 74
    bp(
        75,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(76, DropMetaRule::Zero, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 75
    bp(
        76,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(76, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        7,
        false,
    ), // 76
    bp(
        77,
        500,
        2500,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(77, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 77
    bp(
        78,
        200,
        1000,
        HarvestTool::None,
        0,
        HarvestTool::Shovel,
        &[d(332, DropMetaRule::Zero, 1, 8, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 78
    bp(
        79,
        500,
        500,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[],
        Some(d(79, DropMetaRule::Zero, 1, 1, 1000, false)),
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 79
    bp(
        80,
        200,
        1000,
        HarvestTool::None,
        0,
        HarvestTool::Shovel,
        &[d(332, DropMetaRule::Zero, 4, 4, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 80
    bp(
        81,
        400,
        2000,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(81, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 81
    bp(
        82,
        600,
        600,
        HarvestTool::None,
        0,
        HarvestTool::Shovel,
        &[d(336, DropMetaRule::Zero, 4, 4, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 82
    bp(
        83,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(338, DropMetaRule::Zero, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 83
    bp(
        84,
        2000,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(84, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        true,
    ), // 84
    bp(
        85,
        2000,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(85, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 85
    bp(
        86,
        1000,
        5000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(86, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        true,
    ), // 86
    bp(
        87,
        400,
        2000,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(87, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 87
    bp(
        88,
        500,
        500,
        HarvestTool::None,
        0,
        HarvestTool::Shovel,
        &[d(88, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 88
    bp(
        89,
        300,
        300,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(348, DropMetaRule::Zero, 2, 4, 1000, true)],
        Some(d(89, DropMetaRule::Zero, 1, 1, 1000, false)),
        None,
        Obtainable::Survival,
        true,
        15,
        false,
    ), // 89
    bp(
        90,
        -1000,
        18000000000,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[],
        None,
        None,
        Obtainable::Unobtainable,
        false,
        11,
        false,
    ), // 90
    bp(
        91,
        1000,
        5000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(91, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        15,
        true,
    ), // 91
    bp(
        92,
        500,
        2500,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 92
    bp(
        93,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(356, DropMetaRule::Zero, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 93
    bp(
        94,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(356, DropMetaRule::Zero, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 94
    bp(
        95,
        300,
        300,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[],
        Some(d(95, DropMetaRule::BlockMeta, 1, 1, 1000, false)),
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 95
    bp(
        96,
        3000,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(96, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 96
    bp(
        97,
        600,
        600,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(97, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 97
    bp(
        98,
        1500,
        6000,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(98, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 98
    bp(
        99,
        200,
        200,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(99, DropMetaRule::Zero, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        true,
    ), // 99
    bp(
        100,
        200,
        200,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(100, DropMetaRule::Zero, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        true,
    ), // 100
    bp(
        101,
        5000,
        25000,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(101, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 101
    bp(
        102,
        300,
        300,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[],
        Some(d(102, DropMetaRule::Zero, 1, 1, 1000, false)),
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 102
    bp(
        103,
        1000,
        5000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(360, DropMetaRule::Zero, 3, 7, 1000, true)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        true,
    ), // 103
    bp(
        104,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(361, DropMetaRule::Zero, 1, 1, 500, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 104
    bp(
        105,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(362, DropMetaRule::Zero, 1, 1, 500, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 105
    bp(
        106,
        200,
        1000,
        HarvestTool::Shears,
        0,
        HarvestTool::Shears,
        &[d(106, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 106
    bp(
        107,
        2000,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(107, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 107
    bp(
        108,
        2000,
        6000,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(108, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 108
    bp(
        109,
        1500,
        6000,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(109, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 109
    bp(
        110,
        600,
        3000,
        HarvestTool::None,
        0,
        HarvestTool::Shovel,
        &[d(3, DropMetaRule::Zero, 1, 1, 1000, false)],
        Some(d(110, DropMetaRule::Zero, 1, 1, 1000, false)),
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 110
    bp(
        111,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(111, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 111
    bp(
        112,
        2000,
        6000,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(112, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 112
    bp(
        113,
        2000,
        6000,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(113, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 113
    bp(
        114,
        2000,
        6000,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(114, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 114
    bp(
        115,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(372, DropMetaRule::Zero, 2, 4, 1000, true)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 115
    bp(
        116,
        5000,
        17500,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(116, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 116
    bp(
        117,
        500,
        2500,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(379, DropMetaRule::Zero, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 117
    bp(
        118,
        2000,
        10000,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(380, DropMetaRule::Zero, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 118
    bp(
        119,
        -1000,
        18000000000,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[],
        None,
        None,
        Obtainable::Unobtainable,
        false,
        15,
        false,
    ), // 119
    bp(
        120,
        -1000,
        18000000000,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(120, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::CreativeOnly,
        false,
        0,
        false,
    ), // 120
    bp(
        121,
        3000,
        45000,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(121, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 121
    bp(
        122,
        9000,
        45000,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(122, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        1,
        false,
    ), // 122
    bp(
        123,
        300,
        1500,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(123, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 123
    bp(
        124,
        300,
        1500,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(123, DropMetaRule::Zero, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        15,
        false,
    ), // 124
    bp(
        125,
        2000,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(126, DropMetaRule::SpeciesMask7, 2, 2, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        true,
    ), // 125
    bp(
        126,
        2000,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(126, DropMetaRule::SpeciesMask7, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 126
    bp(
        127,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(351, DropMetaRule::Fixed(3), 1, 3, 1000, true)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 127
    bp(
        128,
        800,
        800,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(128, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 128
    bp(
        129,
        3000,
        3000,
        HarvestTool::Pickaxe,
        2,
        HarvestTool::Pickaxe,
        &[d(388, DropMetaRule::Zero, 1, 1, 1000, true)],
        Some(d(129, DropMetaRule::Zero, 1, 1, 1000, false)),
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 129
    bp(
        130,
        22500,
        112500,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(130, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 130
    bp(
        131,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(131, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 131
    bp(
        132,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(287, DropMetaRule::Zero, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 132
    bp(
        133,
        5000,
        6000,
        HarvestTool::Pickaxe,
        2,
        HarvestTool::Pickaxe,
        &[d(133, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 133
    bp(
        134,
        2000,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(134, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 134
    bp(
        135,
        2000,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(135, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 135
    bp(
        136,
        2000,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(136, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 136
    bp(
        137,
        -1000,
        18000000000,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(137, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::CreativeOnly,
        true,
        0,
        false,
    ), // 137
    bp(
        138,
        3000,
        15000,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(138, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        15,
        false,
    ), // 138
    bp(
        139,
        2000,
        6000,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(139, DropMetaRule::WallMossy, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 139
    bp(
        140,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(390, DropMetaRule::Zero, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 140
    bp(
        141,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(391, DropMetaRule::Zero, 1, 3, 1000, true)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 141
    bp(
        142,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(392, DropMetaRule::Zero, 1, 3, 1000, true)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 142
    bp(
        143,
        500,
        2500,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(143, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 143
    bp(
        144,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(397, DropMetaRule::SpeciesMask7, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 144
    bp(
        145,
        5000,
        25000,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(145, DropMetaRule::AnvilDamage, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 145
    bp(
        146,
        2500,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(146, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 146
    bp(
        147,
        500,
        2500,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(147, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 147
    bp(
        148,
        500,
        2500,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(148, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 148
    bp(
        149,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(404, DropMetaRule::Zero, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 149
    bp(
        150,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(404, DropMetaRule::Zero, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 150
    bp(
        151,
        300,
        1500,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(151, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 151
    bp(
        152,
        5000,
        6000,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(152, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 152
    bp(
        153,
        3000,
        3000,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(406, DropMetaRule::Zero, 1, 1, 1000, true)],
        Some(d(153, DropMetaRule::Zero, 1, 1, 1000, false)),
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 153
    bp(
        154,
        3000,
        15000,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(154, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 154
    bp(
        155,
        800,
        800,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(155, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 155
    bp(
        156,
        800,
        800,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(156, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 156
    bp(
        157,
        700,
        3500,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(157, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 157
    bp(
        158,
        3500,
        17500,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(158, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 158
    bp(
        159,
        1250,
        6250,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(159, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 159
    bp(
        160,
        300,
        300,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[],
        Some(d(160, DropMetaRule::BlockMeta, 1, 1, 1000, false)),
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 160
    bp(
        161,
        200,
        200,
        HarvestTool::None,
        0,
        HarvestTool::Shears,
        &[d(6, DropMetaRule::Leaves2Sapling, 1, 1, 50, false)],
        None,
        Some(d(161, DropMetaRule::SpeciesMask3, 1, 1, 1000, false)),
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 161
    bp(
        162,
        2000,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(162, DropMetaRule::SpeciesMask3, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        true,
    ), // 162
    bp(
        163,
        2000,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(163, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 163
    bp(
        164,
        2000,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(164, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 164
    bp(
        165,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(165, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 165
    bp(
        166,
        -1000,
        18000000000,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(166, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::CreativeOnly,
        false,
        0,
        false,
    ), // 166
    bp(
        167,
        5000,
        25000,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(167, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 167
    bp(
        168,
        1500,
        7500,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(168, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 168
    bp(
        169,
        300,
        1500,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(169, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        15,
        false,
    ), // 169
    bp(
        170,
        500,
        2500,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(170, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        true,
    ), // 170
    bp(
        171,
        100,
        100,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(171, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 171
    bp(
        172,
        1250,
        6250,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(172, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 172
    bp(
        173,
        5000,
        6000,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(173, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 173
    bp(
        174,
        500,
        500,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(174, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 174
    bp(
        175,
        0,
        0,
        HarvestTool::None,
        0,
        HarvestTool::None,
        &[d(175, DropMetaRule::SpeciesMask7, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 175
    bp(
        176,
        1000,
        5000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(425, DropMetaRule::Zero, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 176
    bp(
        177,
        1000,
        5000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(425, DropMetaRule::Zero, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 177
    bp(
        178,
        300,
        1500,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(151, DropMetaRule::Zero, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 178
    bp(
        179,
        800,
        800,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(179, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 179
    bp(
        180,
        800,
        800,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(180, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 180
    bp(
        181,
        800,
        800,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(182, DropMetaRule::Zero, 2, 2, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        true,
        0,
        false,
    ), // 181
    bp(
        182,
        800,
        800,
        HarvestTool::Pickaxe,
        0,
        HarvestTool::Pickaxe,
        &[d(182, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        false,
    ), // 182
    bp(
        183,
        2000,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(183, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 183
    bp(
        184,
        2000,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(184, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 184
    bp(
        185,
        2000,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(185, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 185
    bp(
        186,
        2000,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(186, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 186
    bp(
        187,
        2000,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(187, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 187
    bp(
        188,
        2000,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(188, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 188
    bp(
        189,
        2000,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(189, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 189
    bp(
        190,
        2000,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(190, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 190
    bp(
        191,
        2000,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(191, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 191
    bp(
        192,
        2000,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(192, DropMetaRule::BlockMeta, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 192
    bp(
        193,
        3000,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(427, DropMetaRule::Zero, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 193
    bp(
        194,
        3000,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(428, DropMetaRule::Zero, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 194
    bp(
        195,
        3000,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(429, DropMetaRule::Zero, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 195
    bp(
        196,
        3000,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(430, DropMetaRule::Zero, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 196
    bp(
        197,
        3000,
        15000,
        HarvestTool::None,
        0,
        HarvestTool::Axe,
        &[d(431, DropMetaRule::Zero, 1, 1, 1000, false)],
        None,
        None,
        Obtainable::Survival,
        false,
        0,
        true,
    ), // 197
];

/// Block properties by numeric ID. `None` for IDs > 197
/// (unknown/modded IDs are preserved raw by callers, never matched),
/// mirroring `VanillaRegistry::block`.
#[inline]
pub const fn properties(id: BlockId) -> Option<&'static BlockProperties> {
    if (id.get() as usize) < BLOCK_PROPERTIES.len() {
        Some(&BLOCK_PROPERTIES[id.get() as usize])
    } else {
        None
    }
}

#[cfg(test)]
mod property_tests {
    use super::*;
    use mc189_core::ItemId;

    fn props(id: u8) -> &'static BlockProperties {
        properties(BlockId::new(id)).expect("vanilla id")
    }

    #[test]
    fn coverage_198_indexed_by_block_id() {
        assert_eq!(BLOCK_PROPERTIES.len(), 198);
        assert_eq!(BLOCK_COUNT, 198);
        for (i, p) in BLOCK_PROPERTIES.iter().enumerate() {
            assert_eq!(p.id, BlockId::new(i as u8), "index {i}");
            assert_eq!(properties(p.id), Some(p), "lookup {}", p.id.get());
            // Parallel-table invariant with lib.rs BLOCKS.
            assert_eq!(BLOCKS[i].id, p.id, "BLOCKS parallel at {i}");
        }
        assert_eq!(properties(BlockId::new(198)), None);
        assert_eq!(properties(BlockId::new(255)), None);
        // Air is fully inert.
        let air = props(0);
        assert_eq!(air.hardness_milli, 0);
        assert!(air.drops.is_empty());
        assert_eq!(air.obtainable, Obtainable::Unobtainable);
    }

    #[test]
    fn spot_hardness_and_blast_pins() {
        // (id, hardness_milli, blast_milli) -- iconic vanilla values.
        let pins: &[(u8, i32, i64)] = &[
            (1, 1500, 6000),            // stone 1.5 / 6
            (4, 2000, 6000),            // cobblestone 2.0 / 6
            (2, 600, 3000),             // grass block 0.6 / 3
            (3, 500, 2500),             // dirt 0.5 / 2.5
            (5, 2000, 15000),           // planks 2.0 / 15
            (49, 50000, 1200000),       // obsidian 50 / 1200
            (7, -1000, 18_000_000_000), // bedrock -1 / 18,000,000
            (46, 0, 0),                 // TNT 0 / 0
            (20, 300, 300),             // glass 0.3 / 0.3
            (56, 3000, 3000),           // diamond ore 3.0 / 3
            (82, 600, 600),             // clay 0.6 (blast LOW)
            (130, 22500, 112500),       // ender chest 22.5 / 112.5
            (172, 1250, 6250),          // hardened clay 1.25 / 6.25
        ];
        for &(id, hard, blast) in pins {
            let p = props(id);
            assert_eq!(p.hardness_milli, hard, "hardness id {id}");
            assert_eq!(p.blast_resistance_milli, blast, "blast id {id}");
        }
        // Float accessors agree with the milli storage.
        assert_eq!(props(1).hardness(), 1.5);
        assert_eq!(props(49).blast_resistance(), 1200.0);
        assert_eq!(props(49).hardness(), 50.0);
        assert!(props(7).is_unbreakable());
        assert!(!props(1).is_unbreakable());
    }

    #[test]
    fn harvest_tool_and_level_pins() {
        // (id, required, level, effective)
        let pins: &[(u8, HarvestTool, u8, HarvestTool)] = &[
            (1, HarvestTool::Pickaxe, 0, HarvestTool::Pickaxe), // stone
            (16, HarvestTool::Pickaxe, 0, HarvestTool::Pickaxe), // coal: wooden pick ok
            (15, HarvestTool::Pickaxe, 2, HarvestTool::Pickaxe), // iron ore: iron+
            (56, HarvestTool::Pickaxe, 2, HarvestTool::Pickaxe), // diamond ore: iron+
            (73, HarvestTool::Pickaxe, 2, HarvestTool::Pickaxe), // redstone ore: iron+
            (153, HarvestTool::Pickaxe, 0, HarvestTool::Pickaxe), // quartz ore: wooden ok
            (49, HarvestTool::Pickaxe, 3, HarvestTool::Pickaxe), // obsidian: diamond only
            (3, HarvestTool::None, 0, HarvestTool::Shovel),     // dirt
            (2, HarvestTool::None, 0, HarvestTool::Shovel),     // grass block
            (5, HarvestTool::None, 0, HarvestTool::Axe),        // planks
            (17, HarvestTool::None, 0, HarvestTool::Axe),       // log
            (18, HarvestTool::None, 0, HarvestTool::Shears),    // leaves
            (30, HarvestTool::Sword, 0, HarvestTool::Sword),    // web
            (106, HarvestTool::Shears, 0, HarvestTool::Shears), // vine
        ];
        for &(id, req, lvl, eff) in pins {
            let p = props(id);
            assert_eq!(p.required_tool, req, "required id {id}");
            assert_eq!(p.harvest_level, lvl, "level id {id}");
            assert_eq!(p.effective_tool, eff, "effective id {id}");
        }
    }

    #[test]
    fn iconic_drop_rules() {
        // Stone -> cobblestone; silk -> the stone itself (same meta).
        let stone = props(1);
        assert_eq!(stone.drops.len(), 1);
        assert_eq!(stone.drops[0].item, ItemId::new(4));
        assert_eq!(stone.silk_touch_drop.unwrap().item, ItemId::new(1));
        assert_eq!(
            stone.silk_touch_drop.unwrap().meta_rule,
            DropMetaRule::BlockMeta
        );

        // Grass block -> dirt; silk -> grass.
        let grass = props(2);
        assert_eq!(grass.drops[0].item, ItemId::new(3));
        assert_eq!(grass.silk_touch_drop.unwrap().item, ItemId::new(2));

        // Diamond ore -> diamond (fortune), silk -> ore.
        let dore = props(56);
        assert_eq!(dore.drops[0].item, ItemId::new(264));
        assert!(dore.drops[0].fortune_multiplier);
        assert_eq!(dore.silk_touch_drop.unwrap().item, ItemId::new(56));

        // Coal ore -> coal (fortune); iron and gold ore drop exactly
        // one raw item each and Fortune does not multiply them.
        assert_eq!(props(16).drops[0].item, ItemId::new(263));
        assert!(props(16).drops[0].fortune_multiplier);
        assert_eq!(props(15).drops[0].item, ItemId::new(265));
        assert!(!props(15).drops[0].fortune_multiplier);
        assert_eq!(props(15).drops[0].max_count, 1);
        assert_eq!(props(14).drops[0].item, ItemId::new(266));
        assert!(!props(14).drops[0].fortune_multiplier);
        assert_eq!(props(14).drops[0].max_count, 1);

        // Lapis ore -> 4..=9 lapis (item 351 meta 4), fortune.
        let lapis = props(21);
        assert_eq!(lapis.drops[0].item, ItemId::new(351));
        assert_eq!(lapis.drops[0].meta_rule, DropMetaRule::Fixed(4));
        assert_eq!((lapis.drops[0].min_count, lapis.drops[0].max_count), (4, 9));

        // Redstone ore -> 4..=5 redstone dust 331.
        let rore = props(73);
        assert_eq!(rore.drops[0].item, ItemId::new(331));
        assert_eq!((rore.drops[0].min_count, rore.drops[0].max_count), (4, 5));

        // Gravel: exclusive 90% gravel / 10% flint (318).
        let gravel = props(13);
        assert_eq!(gravel.drops.len(), 2);
        assert!(gravel.drops.iter().all(|e| e.exclusive));
        assert_eq!(gravel.drops[0].item, ItemId::new(13));
        assert_eq!(gravel.drops[0].chance_milli, 900);
        assert_eq!(gravel.drops[1].item, ItemId::new(318));
        assert_eq!(gravel.drops[1].chance_milli, 100);

        // Clay -> 4 clay balls (336).
        let clay = props(82);
        assert_eq!(clay.drops[0].item, ItemId::new(336));
        assert_eq!((clay.drops[0].min_count, clay.drops[0].max_count), (4, 4));

        // Glass / ice: nothing normally, themselves with silk touch.
        for id in [20u8, 79] {
            let p = props(id);
            assert!(p.drops.is_empty(), "id {id} drops nothing unsilked");
            assert_eq!(
                p.silk_touch_drop.unwrap().item,
                ItemId::new(u16::from(id)),
                "id {id} silk drop"
            );
        }

        // Leaves: 5% sapling (50 per-mille), shears -> leaves.
        let leaves = props(18);
        assert_eq!(leaves.drops[0].item, ItemId::new(6));
        assert_eq!(leaves.drops[0].chance_milli, 50);
        assert_eq!(leaves.shears_drop.unwrap().item, ItemId::new(18));

        // Bookshelf -> 3 books (340); spawner -> nothing, ever.
        assert_eq!(props(47).drops[0].item, ItemId::new(340));
        assert_eq!(props(47).drops[0].max_count, 3);
        assert!(props(52).drops.is_empty() && props(52).silk_touch_drop.is_none());

        // Door plank specials: wooden door drops item 324.
        assert_eq!(props(64).drops[0].item, ItemId::new(324));
        assert_eq!(props(197).drops[0].item, ItemId::new(431));
    }

    #[test]
    fn obtainable_and_unbreakable_classification() {
        for id in [7u8, 52, 120, 137, 166] {
            assert_eq!(
                props(id).obtainable,
                Obtainable::CreativeOnly,
                "creative-only id {id}"
            );
        }
        for id in [0u8, 34, 36, 51, 90, 119] {
            assert_eq!(
                props(id).obtainable,
                Obtainable::Unobtainable,
                "unobtainable id {id}"
            );
        }
        assert_eq!(props(1).obtainable, Obtainable::Survival);
        // Fluids are survival-obtainable via buckets (documented).
        assert_eq!(props(9).obtainable, Obtainable::Survival);
        assert_eq!(props(11).obtainable, Obtainable::Survival);

        // Exactly the technical/unbreakable set has hardness < 0.
        let unbreakable: Vec<u8> = BLOCK_PROPERTIES
            .iter()
            .filter(|p| p.is_unbreakable())
            .map(|p| p.id.get())
            .collect();
        assert_eq!(unbreakable, vec![7, 34, 36, 90, 119, 120, 137, 166]);
        // Barrier is 166 in 1.8.9 (verified against BLOCKS names).
        assert_eq!(BLOCKS[166].name, "barrier");
        assert_eq!(BLOCKS[90].name, "portal");
        assert_eq!(BLOCKS[51].name, "fire");
    }

    #[test]
    fn drop_and_field_invariants() {
        for p in BLOCK_PROPERTIES.iter() {
            assert!(p.harvest_level <= 3, "level id {}", p.id.get());
            assert!(p.light_emission <= 15, "light id {}", p.id.get());
            let check = |e: &DropEntry| {
                assert!(
                    (1..=1000).contains(&e.chance_milli),
                    "chance id {} item {}",
                    p.id.get(),
                    e.item.get()
                );
                assert!(
                    e.min_count >= 1 && e.min_count <= e.max_count,
                    "count id {} item {}",
                    p.id.get(),
                    e.item.get()
                );
            };
            for e in p.drops {
                check(e);
            }
            if let Some(e) = &p.silk_touch_drop {
                check(e);
                assert_eq!(e.chance_milli, 1000, "silk id {}", p.id.get());
            }
            if let Some(e) = &p.shears_drop {
                check(e);
            }
            // Unbreakable blocks never drop in survival play; their
            // creative drops (bedrock/barrier/...) are still recorded.
            if p.is_unbreakable() {
                assert_eq!(
                    p.obtainable,
                    if p.id.get() == 7
                        || p.id.get() == 120
                        || p.id.get() == 137
                        || p.id.get() == 166
                    {
                        Obtainable::CreativeOnly
                    } else {
                        Obtainable::Unobtainable
                    },
                    "unbreakable obtainable id {}",
                    p.id.get()
                );
            }
        }
    }

    #[test]
    fn light_opacity_flammable_pins() {
        let torch = props(50);
        assert_eq!(torch.light_emission, 14);
        assert!(!torch.opaque && torch.flammable);
        let glow = props(89);
        assert_eq!(glow.light_emission, 15);
        assert!(glow.opaque);
        let lit_ore = props(74);
        assert_eq!(lit_ore.light_emission, 9);
        assert_eq!(props(76).light_emission, 7); // lit redstone torch
        assert_eq!(props(75).light_emission, 0); // unlit redstone torch
        assert_eq!(props(62).light_emission, 13); // lit furnace
        assert_eq!(props(91).light_emission, 15); // lit pumpkin
        assert_eq!(props(11).light_emission, 15); // lava
        assert!(!props(18).opaque); // leaves are not opaque cubes
        assert!(props(1).opaque && !props(1).flammable);
        assert!(props(5).flammable && props(35).flammable);
        assert!(!props(49).flammable);
    }

    #[test]
    fn breaking_time_formula_contract_examples() {
        // Recompute ticks with the documented contract formula:
        // ticks = ceil(hardness * (30 if harvestable else 100) / strength)
        fn ticks(hardness_milli: i32, harvestable: bool, strength: f32) -> u32 {
            let h = hardness_milli as f32 / 1000.0;
            let div = if harvestable { 30.0 } else { 100.0 };
            (h * div / strength).ceil() as u32
        }
        // Stone (1.5) by hand: cannot harvest, strength 1 -> 150t / 7.5s.
        assert_eq!(ticks(props(1).hardness_milli, false, 1.0), 150);
        // Stone with wooden pickaxe: harvestable, strength 2 -> 23t.
        assert_eq!(ticks(props(1).hardness_milli, true, 2.0), 23);
        // Dirt by hand: harvestable (required None) -> 15t.
        assert_eq!(ticks(props(3).hardness_milli, true, 1.0), 15);
        // Obsidian: diamond pick (8, harvestable) 188t; iron pick (6, not) 834t.
        assert_eq!(ticks(props(49).hardness_milli, true, 8.0), 188);
        assert_eq!(ticks(props(49).hardness_milli, false, 6.0), 834);
    }
}
