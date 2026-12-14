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
