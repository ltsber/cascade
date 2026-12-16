//! Vanilla 1.8.9 item table: air (0), block items (1..=197),
//! items (256..=431) and music discs (2256..=2267), sorted by id.
//!
//! Provenance (behavioural data only, no Mojang code copied):
//! - Block-item rows (id == block id) reuse the block table's
//!   registry name and meta-0 lang key (see `blocks.rs` header);
//!   the set of block-item ids is exactly the `item_form` values
//!   below 198 in that table, cross-checked by test.
//! - Item rows 256..=431: numeric ids follow the vanilla
//!   registration order; every `lang_key` was verified to exist
//!   in the repo's local-assets `en_US.lang`. The missing
//!   ids in 256..=431 are 420 and 426 (no item row: 426 is a
//!   documented registry gap; at 420 the local 1.8.9 assets
//!   carry no lang key, texture or model for any candidate
//!   item — see UNVERIFIED below). 198..=255 also hold no
//!   items. In-repo anchors used for
//!   cross-checking include the furnace fuel/smelt id tables
//!   (`mc189-sim` inventory), horse-armor and rabbit/mutton ids
//!   (survival food table), wheat/seeds ids (animal tempt foods)
//!   and the door/sign/bed item forms in `blocks.rs`.
//! - `max_stack` is the vanilla constructor stack limit: 64 by
//!   default, 16 for signs (323), snowballs (332), boats (333),
//!   eggs (344), ender pearls (368) and banners (425), and 1
//!   for damageable tools/armor/bows, buckets, beds, cakes,
//!   potions, saddles, discs and books.
//! - `has_damage` marks items whose damage value is durability
//!   (tools, hoes, armor, bows, fishing rods, shears, flint and
//!   steel, carrot-on-a-stick). Damage-as-subtype items (coal/
//!   charcoal 263, fish 349, dye 351, potions 373, spawn eggs
//!   383, block metas) carry `has_damage == false`; merging
//!   still requires equal damage in `mc189-sim`.
//! - Music discs share the single `item.record.name` lang key;
//!   the per-disc artist lines are `item.record.<disc>.desc`.
//!
//! UNVERIFIED (flagged, best-supported assignment kept): the
//!   order of rabbit stew (415) vs armor stand (416); plain
//!   carrot at 391 (golden carrot 396 is anchored by the horse
//!   breeding-food table); sugar cane's registry short name
//!   (338, `item.reeds.name` key is verified); bed stack limit
//!   1 and writable-book stack limit 1; minecart family stack
//!   limit 64; banner stack limit 16; id 420 left as a gap:
//!   some secondary listings assign a leather horse armor
//!   there, but the local 1.8.9 assets contain no lang key,
//!   texture or model for it (only iron/golden/diamond horse
//!   armors at 417..=419).

use mc189_core::ItemId;

/// One vanilla item definition (see module docs for provenance).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemDef {
    /// Numeric item ID.
    pub id: ItemId,
    /// 1.8.9 registry short name, e.g. `"iron_shovel"`.
    pub name: &'static str,
    /// `en_US.lang` key, e.g. `"item.shovelIron.name"` — or `""`
    /// if none (air). Block items carry their block's key.
    pub lang_key: &'static str,
    /// Vanilla stack limit (1, 16 or 64).
    pub max_stack: u8,
    /// True when `damage` is durability (tools/armor/bows/...).
    pub has_damage: bool,
}

const fn it(
    id: u16,
    name: &'static str,
    lang_key: &'static str,
    max_stack: u8,
    has_damage: bool,
) -> ItemDef {
    ItemDef {
        id: ItemId(id),
        name,
        lang_key,
        max_stack,
        has_damage,
    }
}

/// All vanilla items, sorted by numeric id (linear search).
pub const ITEMS: &[ItemDef] = &[
    // air
    it(0, "air", "", 64, false),
    // block items
    it(1, "stone", "tile.stone.stone.name", 64, false),
    it(2, "grass", "tile.grass.name", 64, false),
    it(3, "dirt", "tile.dirt.default.name", 64, false),
    it(4, "cobblestone", "tile.stonebrick.name", 64, false),
    it(5, "planks", "tile.wood.oak.name", 64, false),
    it(6, "sapling", "tile.sapling.oak.name", 64, false),
    it(7, "bedrock", "tile.bedrock.name", 64, false),
    it(12, "sand", "tile.sand.default.name", 64, false),
    it(13, "gravel", "tile.gravel.name", 64, false),
    it(14, "gold_ore", "tile.oreGold.name", 64, false),
    it(15, "iron_ore", "tile.oreIron.name", 64, false),
    it(16, "coal_ore", "tile.oreCoal.name", 64, false),
    it(17, "log", "tile.log.oak.name", 64, false),
    it(18, "leaves", "tile.leaves.oak.name", 64, false),
    it(19, "sponge", "tile.sponge.dry.name", 64, false),
    it(20, "glass", "tile.glass.name", 64, false),
    it(21, "lapis_ore", "tile.oreLapis.name", 64, false),
    it(22, "lapis_block", "tile.blockLapis.name", 64, false),
    it(23, "dispenser", "tile.dispenser.name", 64, false),
    it(24, "sandstone", "tile.sandStone.default.name", 64, false),
    it(25, "noteblock", "tile.musicBlock.name", 64, false),
    it(27, "golden_rail", "tile.goldenRail.name", 64, false),
    it(28, "detector_rail", "tile.detectorRail.name", 64, false),
    it(29, "sticky_piston", "tile.pistonStickyBase.name", 64, false),
    it(30, "web", "tile.web.name", 64, false),
    it(31, "tallgrass", "tile.tallgrass.shrub.name", 64, false),
    it(32, "deadbush", "tile.deadbush.name", 64, false),
    it(33, "piston", "tile.pistonBase.name", 64, false),
    it(35, "wool", "tile.cloth.white.name", 64, false),
    it(
        37,
        "yellow_flower",
        "tile.flower1.dandelion.name",
        64,
        false,
    ),
    it(38, "red_flower", "tile.flower2.poppy.name", 64, false),
    it(39, "brown_mushroom", "tile.mushroom.name", 64, false),
    it(40, "red_mushroom", "tile.mushroom.name", 64, false),
    it(41, "gold_block", "tile.blockGold.name", 64, false),
    it(42, "iron_block", "tile.blockIron.name", 64, false),
    it(44, "stone_slab", "tile.stoneSlab.stone.name", 64, false),
    it(45, "brick_block", "tile.brick.name", 64, false),
    it(46, "tnt", "tile.tnt.name", 64, false),
    it(47, "bookshelf", "tile.bookshelf.name", 64, false),
    it(48, "mossy_cobblestone", "tile.stoneMoss.name", 64, false),
    it(49, "obsidian", "tile.obsidian.name", 64, false),
    it(50, "torch", "tile.torch.name", 64, false),
    it(52, "mob_spawner", "tile.mobSpawner.name", 64, false),
    it(53, "oak_stairs", "tile.stairsWood.name", 64, false),
    it(54, "chest", "tile.chest.name", 64, false),
    it(56, "diamond_ore", "tile.oreDiamond.name", 64, false),
    it(57, "diamond_block", "tile.blockDiamond.name", 64, false),
    it(58, "crafting_table", "tile.workbench.name", 64, false),
    it(60, "farmland", "tile.farmland.name", 64, false),
    it(61, "furnace", "tile.furnace.name", 64, false),
    it(62, "lit_furnace", "tile.furnace.name", 64, false),
    it(65, "ladder", "tile.ladder.name", 64, false),
    it(66, "rail", "tile.rail.name", 64, false),
    it(67, "stone_stairs", "tile.stairsStone.name", 64, false),
    it(69, "lever", "tile.lever.name", 64, false),
    it(
        70,
        "stone_pressure_plate",
        "tile.pressurePlateStone.name",
        64,
        false,
    ),
    it(
        72,
        "wooden_pressure_plate",
        "tile.pressurePlateWood.name",
        64,
        false,
    ),
    it(73, "redstone_ore", "tile.oreRedstone.name", 64, false),
    it(76, "redstone_torch", "tile.notGate.name", 64, false),
    it(77, "stone_button", "tile.button.name", 64, false),
    it(78, "snow_layer", "tile.snow.name", 64, false),
    it(79, "ice", "tile.ice.name", 64, false),
    it(80, "snow", "tile.snow.name", 64, false),
    it(81, "cactus", "tile.cactus.name", 64, false),
    it(82, "clay", "tile.clay.name", 64, false),
    it(84, "jukebox", "tile.jukebox.name", 64, false),
    it(85, "fence", "tile.fence.name", 64, false),
    it(86, "pumpkin", "tile.pumpkin.name", 64, false),
    it(87, "netherrack", "tile.hellrock.name", 64, false),
    it(88, "soul_sand", "tile.hellsand.name", 64, false),
    it(89, "glowstone", "tile.lightgem.name", 64, false),
    it(91, "lit_pumpkin", "tile.litpumpkin.name", 64, false),
    it(
        95,
        "stained_glass",
        "tile.stainedGlass.white.name",
        64,
        false,
    ),
    it(96, "trapdoor", "tile.trapdoor.name", 64, false),
    it(
        97,
        "monster_egg",
        "tile.monsterStoneEgg.stone.name",
        64,
        false,
    ),
    it(
        98,
        "stonebrick",
        "tile.stonebricksmooth.default.name",
        64,
        false,
    ),
    it(99, "brown_mushroom_block", "tile.mushroom.name", 64, false),
    it(100, "red_mushroom_block", "tile.mushroom.name", 64, false),
    it(101, "iron_bars", "tile.fenceIron.name", 64, false),
    it(102, "glass_pane", "tile.thinGlass.name", 64, false),
    it(103, "melon_block", "tile.melon.name", 64, false),
    it(106, "vine", "tile.vine.name", 64, false),
    it(107, "fence_gate", "tile.fenceGate.name", 64, false),
    it(108, "brick_stairs", "tile.stairsBrick.name", 64, false),
    it(
        109,
        "stone_brick_stairs",
        "tile.stairsStoneBrickSmooth.name",
        64,
        false,
    ),
    it(110, "mycelium", "tile.mycel.name", 64, false),
    it(111, "waterlily", "tile.waterlily.name", 64, false),
    it(112, "nether_brick", "tile.netherBrick.name", 64, false),
    it(
        113,
        "nether_brick_fence",
        "tile.netherFence.name",
        64,
        false,
    ),
    it(
        114,
        "nether_brick_stairs",
        "tile.stairsNetherBrick.name",
        64,
        false,
    ),
    it(
        116,
        "enchanting_table",
        "tile.enchantmentTable.name",
        64,
        false,
    ),
    it(
        120,
        "end_portal_frame",
        "tile.endPortalFrame.name",
        64,
        false,
    ),
    it(121, "end_stone", "tile.whiteStone.name", 64, false),
    it(122, "dragon_egg", "tile.dragonEgg.name", 64, false),
    it(123, "redstone_lamp", "tile.redstoneLight.name", 64, false),
    it(126, "wooden_slab", "tile.woodSlab.oak.name", 64, false),
    it(
        128,
        "sandstone_stairs",
        "tile.stairsSandStone.name",
        64,
        false,
    ),
    it(129, "emerald_ore", "tile.oreEmerald.name", 64, false),
    it(130, "ender_chest", "tile.enderChest.name", 64, false),
    it(131, "tripwire_hook", "tile.tripWireSource.name", 64, false),
    it(133, "emerald_block", "tile.blockEmerald.name", 64, false),
    it(
        134,
        "spruce_stairs",
        "tile.stairsWoodSpruce.name",
        64,
        false,
    ),
    it(135, "birch_stairs", "tile.stairsWoodBirch.name", 64, false),
    it(
        136,
        "jungle_stairs",
        "tile.stairsWoodJungle.name",
        64,
        false,
    ),
    it(137, "command_block", "tile.commandBlock.name", 64, false),
    it(138, "beacon", "tile.beacon.name", 64, false),
    it(
        139,
        "cobblestone_wall",
        "tile.cobbleWall.normal.name",
        64,
        false,
    ),
    it(143, "wooden_button", "tile.button.name", 64, false),
    it(145, "anvil", "tile.anvil.intact.name", 64, false),
    it(146, "trapped_chest", "tile.chestTrap.name", 64, false),
    it(
        147,
        "light_weighted_pressure_plate",
        "tile.weightedPlate_light.name",
        64,
        false,
    ),
    it(
        148,
        "heavy_weighted_pressure_plate",
        "tile.weightedPlate_heavy.name",
        64,
        false,
    ),
    it(
        151,
        "daylight_detector",
        "tile.daylightDetector.name",
        64,
        false,
    ),
    it(152, "redstone_block", "tile.blockRedstone.name", 64, false),
    it(153, "quartz_ore", "tile.netherquartz.name", 64, false),
    it(154, "hopper", "tile.hopper.name", 64, false),
    it(
        155,
        "quartz_block",
        "tile.quartzBlock.default.name",
        64,
        false,
    ),
    it(156, "quartz_stairs", "tile.stairsQuartz.name", 64, false),
    it(157, "activator_rail", "tile.activatorRail.name", 64, false),
    it(158, "dropper", "tile.dropper.name", 64, false),
    it(
        159,
        "stained_hardened_clay",
        "tile.clayHardenedStained.white.name",
        64,
        false,
    ),
    it(
        160,
        "stained_glass_pane",
        "tile.thinStainedGlass.white.name",
        64,
        false,
    ),
    it(161, "leaves2", "tile.leaves.acacia.name", 64, false),
    it(162, "log2", "tile.log.acacia.name", 64, false),
    it(
        163,
        "acacia_stairs",
        "tile.stairsWoodAcacia.name",
        64,
        false,
    ),
    it(
        164,
        "dark_oak_stairs",
        "tile.stairsWoodDarkOak.name",
        64,
        false,
    ),
    it(165, "slime", "tile.slime.name", 64, false),
    it(166, "barrier", "tile.barrier.name", 64, false),
    it(167, "iron_trapdoor", "tile.ironTrapdoor.name", 64, false),
    it(168, "prismarine", "tile.prismarine.rough.name", 64, false),
    it(169, "sea_lantern", "tile.seaLantern.name", 64, false),
    it(170, "hay_block", "tile.hayBlock.name", 64, false),
    it(171, "carpet", "tile.woolCarpet.white.name", 64, false),
    it(172, "hardened_clay", "tile.clayHardened.name", 64, false),
    it(173, "coal_block", "tile.blockCoal.name", 64, false),
    it(174, "packed_ice", "tile.icePacked.name", 64, false),
    it(
        175,
        "double_plant",
        "tile.doublePlant.sunflower.name",
        64,
        false,
    ),
    it(
        179,
        "red_sandstone",
        "tile.redSandStone.default.name",
        64,
        false,
    ),
    it(
        180,
        "red_sandstone_stairs",
        "tile.stairsRedSandStone.name",
        64,
        false,
    ),
    it(
        182,
        "stone_slab2",
        "tile.stoneSlab2.red_sandstone.name",
        64,
        false,
    ),
    it(
        183,
        "spruce_fence_gate",
        "tile.spruceFenceGate.name",
        64,
        false,
    ),
    it(
        184,
        "birch_fence_gate",
        "tile.birchFenceGate.name",
        64,
        false,
    ),
    it(
        185,
        "jungle_fence_gate",
        "tile.jungleFenceGate.name",
        64,
        false,
    ),
    it(
        186,
        "dark_oak_fence_gate",
        "tile.darkOakFenceGate.name",
        64,
        false,
    ),
    it(
        187,
        "acacia_fence_gate",
        "tile.acaciaFenceGate.name",
        64,
        false,
    ),
    it(188, "spruce_fence", "tile.spruceFence.name", 64, false),
    it(189, "birch_fence", "tile.birchFence.name", 64, false),
    it(190, "jungle_fence", "tile.jungleFence.name", 64, false),
    it(191, "dark_oak_fence", "tile.darkOakFence.name", 64, false),
    it(192, "acacia_fence", "tile.acaciaFence.name", 64, false),
    // items
    it(256, "iron_shovel", "item.shovelIron.name", 1, true),
    it(257, "iron_pickaxe", "item.pickaxeIron.name", 1, true),
    it(258, "iron_axe", "item.hatchetIron.name", 1, true),
    it(259, "flint_and_steel", "item.flintAndSteel.name", 1, true),
    it(260, "apple", "item.apple.name", 64, false),
    it(261, "bow", "item.bow.name", 1, true),
    it(262, "arrow", "item.arrow.name", 64, false),
    it(263, "coal", "item.coal.name", 64, false),
    it(264, "diamond", "item.diamond.name", 64, false),
    it(265, "iron_ingot", "item.ingotIron.name", 64, false),
    it(266, "gold_ingot", "item.ingotGold.name", 64, false),
    it(267, "iron_sword", "item.swordIron.name", 1, true),
    it(268, "wooden_sword", "item.swordWood.name", 1, true),
    it(269, "wooden_shovel", "item.shovelWood.name", 1, true),
    it(270, "wooden_pickaxe", "item.pickaxeWood.name", 1, true),
    it(271, "wooden_axe", "item.hatchetWood.name", 1, true),
    it(272, "stone_sword", "item.swordStone.name", 1, true),
    it(273, "stone_shovel", "item.shovelStone.name", 1, true),
    it(274, "stone_pickaxe", "item.pickaxeStone.name", 1, true),
    it(275, "stone_axe", "item.hatchetStone.name", 1, true),
    it(276, "diamond_sword", "item.swordDiamond.name", 1, true),
    it(277, "diamond_shovel", "item.shovelDiamond.name", 1, true),
    it(278, "diamond_pickaxe", "item.pickaxeDiamond.name", 1, true),
    it(279, "diamond_axe", "item.hatchetDiamond.name", 1, true),
    it(280, "stick", "item.stick.name", 64, false),
    it(281, "bowl", "item.bowl.name", 64, false),
    it(282, "mushroom_stew", "item.mushroomStew.name", 1, false),
    it(283, "golden_sword", "item.swordGold.name", 1, true),
    it(284, "golden_shovel", "item.shovelGold.name", 1, true),
    it(285, "golden_pickaxe", "item.pickaxeGold.name", 1, true),
    it(286, "golden_axe", "item.hatchetGold.name", 1, true),
    it(287, "string", "item.string.name", 64, false),
    it(288, "feather", "item.feather.name", 64, false),
    it(289, "gunpowder", "item.sulphur.name", 64, false),
    it(290, "wooden_hoe", "item.hoeWood.name", 1, true),
    it(291, "stone_hoe", "item.hoeStone.name", 1, true),
    it(292, "iron_hoe", "item.hoeIron.name", 1, true),
    it(293, "diamond_hoe", "item.hoeDiamond.name", 1, true),
    it(294, "golden_hoe", "item.hoeGold.name", 1, true),
    it(295, "wheat_seeds", "item.seeds.name", 64, false),
    it(296, "wheat", "item.wheat.name", 64, false),
    it(297, "bread", "item.bread.name", 64, false),
    it(298, "leather_helmet", "item.helmetCloth.name", 1, true),
    it(
        299,
        "leather_chestplate",
        "item.chestplateCloth.name",
        1,
        true,
    ),
    it(300, "leather_leggings", "item.leggingsCloth.name", 1, true),
    it(301, "leather_boots", "item.bootsCloth.name", 1, true),
    it(302, "chainmail_helmet", "item.helmetChain.name", 1, true),
    it(
        303,
        "chainmail_chestplate",
        "item.chestplateChain.name",
        1,
        true,
    ),
    it(
        304,
        "chainmail_leggings",
        "item.leggingsChain.name",
        1,
        true,
    ),
    it(305, "chainmail_boots", "item.bootsChain.name", 1, true),
    it(306, "iron_helmet", "item.helmetIron.name", 1, true),
    it(307, "iron_chestplate", "item.chestplateIron.name", 1, true),
    it(308, "iron_leggings", "item.leggingsIron.name", 1, true),
    it(309, "iron_boots", "item.bootsIron.name", 1, true),
    it(310, "diamond_helmet", "item.helmetDiamond.name", 1, true),
    it(
        311,
        "diamond_chestplate",
        "item.chestplateDiamond.name",
        1,
        true,
    ),
    it(
        312,
        "diamond_leggings",
        "item.leggingsDiamond.name",
        1,
        true,
    ),
    it(313, "diamond_boots", "item.bootsDiamond.name", 1, true),
    it(314, "golden_helmet", "item.helmetGold.name", 1, true),
    it(
        315,
        "golden_chestplate",
        "item.chestplateGold.name",
        1,
        true,
    ),
    it(316, "golden_leggings", "item.leggingsGold.name", 1, true),
    it(317, "golden_boots", "item.bootsGold.name", 1, true),
    it(318, "flint", "item.flint.name", 64, false),
    it(319, "porkchop", "item.porkchopRaw.name", 64, false),
    it(
        320,
        "cooked_porkchop",
        "item.porkchopCooked.name",
        64,
        false,
    ),
    it(321, "painting", "item.painting.name", 64, false),
    it(322, "golden_apple", "item.appleGold.name", 64, false),
    it(323, "sign", "item.sign.name", 16, false),
    it(324, "wooden_door", "item.doorOak.name", 64, false),
    it(325, "bucket", "item.bucket.name", 1, false),
    it(326, "water_bucket", "item.bucketWater.name", 1, false),
    it(327, "lava_bucket", "item.bucketLava.name", 1, false),
    it(328, "minecart", "item.minecart.name", 64, false),
    it(329, "saddle", "item.saddle.name", 1, false),
    it(330, "iron_door", "item.doorIron.name", 64, false),
    it(331, "redstone", "item.redstone.name", 64, false),
    it(332, "snowball", "item.snowball.name", 16, false),
    it(333, "boat", "item.boat.name", 16, false),
    it(334, "leather", "item.leather.name", 64, false),
    it(335, "milk_bucket", "item.milk.name", 1, false),
    it(336, "brick", "item.brick.name", 64, false),
    it(337, "clay_ball", "item.clay.name", 64, false),
    it(338, "sugar_cane", "item.reeds.name", 64, false),
    it(339, "paper", "item.paper.name", 64, false),
    it(340, "book", "item.book.name", 64, false),
    it(341, "slime_ball", "item.slimeball.name", 64, false),
    it(342, "chest_minecart", "item.minecartChest.name", 64, false),
    it(
        343,
        "furnace_minecart",
        "item.minecartFurnace.name",
        64,
        false,
    ),
    it(344, "egg", "item.egg.name", 16, false),
    it(345, "compass", "item.compass.name", 64, false),
    it(346, "fishing_rod", "item.fishingRod.name", 1, true),
    it(347, "clock", "item.clock.name", 64, false),
    it(348, "glowstone_dust", "item.yellowDust.name", 64, false),
    it(349, "fish", "item.fish.cod.raw.name", 64, false),
    it(350, "cooked_fish", "item.fish.cod.cooked.name", 64, false),
    it(351, "dye", "item.dyePowder.red.name", 64, false),
    it(352, "bone", "item.bone.name", 64, false),
    it(353, "sugar", "item.sugar.name", 64, false),
    it(354, "cake", "item.cake.name", 1, false),
    it(355, "bed", "item.bed.name", 1, false),
    it(356, "repeater", "item.diode.name", 64, false),
    it(357, "cookie", "item.cookie.name", 64, false),
    it(358, "filled_map", "item.map.name", 64, false),
    it(359, "shears", "item.shears.name", 1, true),
    it(360, "melon", "item.melon.name", 64, false),
    it(361, "pumpkin_seeds", "item.seeds_pumpkin.name", 64, false),
    it(362, "melon_seeds", "item.seeds_melon.name", 64, false),
    it(363, "beef", "item.beefRaw.name", 64, false),
    it(364, "cooked_beef", "item.beefCooked.name", 64, false),
    it(365, "chicken", "item.chickenRaw.name", 64, false),
    it(366, "cooked_chicken", "item.chickenCooked.name", 64, false),
    it(367, "rotten_flesh", "item.rottenFlesh.name", 64, false),
    it(368, "ender_pearl", "item.enderPearl.name", 16, false),
    it(369, "blaze_rod", "item.blazeRod.name", 64, false),
    it(370, "ghast_tear", "item.ghastTear.name", 64, false),
    it(371, "gold_nugget", "item.goldNugget.name", 64, false),
    it(372, "nether_wart", "item.netherStalkSeeds.name", 64, false),
    it(373, "potion", "item.potion.name", 1, false),
    it(374, "glass_bottle", "item.glassBottle.name", 64, false),
    it(375, "spider_eye", "item.spiderEye.name", 64, false),
    it(
        376,
        "fermented_spider_eye",
        "item.fermentedSpiderEye.name",
        64,
        false,
    ),
    it(377, "blaze_powder", "item.blazePowder.name", 64, false),
    it(378, "magma_cream", "item.magmaCream.name", 64, false),
    it(379, "brewing_stand", "item.brewingStand.name", 64, false),
    it(380, "cauldron", "item.cauldron.name", 64, false),
    it(381, "eye_of_ender", "item.eyeOfEnder.name", 64, false),
    it(
        382,
        "glistering_melon",
        "item.speckledMelon.name",
        64,
        false,
    ),
    it(383, "spawn_egg", "item.monsterPlacer.name", 64, false),
    it(384, "experience_bottle", "item.expBottle.name", 64, false),
    it(385, "fire_charge", "item.fireball.name", 64, false),
    it(386, "writable_book", "item.writingBook.name", 1, false),
    it(387, "written_book", "item.writtenBook.name", 1, false),
    it(388, "emerald", "item.emerald.name", 64, false),
    it(389, "item_frame", "item.frame.name", 64, false),
    it(390, "flower_pot", "item.flowerPot.name", 64, false),
    it(391, "carrot", "item.carrots.name", 64, false),
    it(392, "potato", "item.potato.name", 64, false),
    it(393, "baked_potato", "item.potatoBaked.name", 64, false),
    it(
        394,
        "poisonous_potato",
        "item.potatoPoisonous.name",
        64,
        false,
    ),
    it(395, "empty_map", "item.emptyMap.name", 64, false),
    it(396, "golden_carrot", "item.carrotGolden.name", 64, false),
    it(397, "skull", "item.skull.skeleton.name", 64, false),
    it(
        398,
        "carrot_on_a_stick",
        "item.carrotOnAStick.name",
        1,
        true,
    ),
    it(399, "nether_star", "item.netherStar.name", 64, false),
    it(400, "pumpkin_pie", "item.pumpkinPie.name", 64, false),
    it(401, "firework_rocket", "item.fireworks.name", 64, false),
    it(402, "firework_star", "item.fireworksCharge.name", 64, false),
    it(403, "enchanted_book", "item.enchantedBook.name", 1, false),
    it(404, "comparator", "item.comparator.name", 64, false),
    it(405, "nether_brick", "item.netherbrick.name", 64, false),
    it(406, "quartz", "item.netherquartz.name", 64, false),
    it(407, "tnt_minecart", "item.minecartTnt.name", 64, false),
    it(
        408,
        "hopper_minecart",
        "item.minecartHopper.name",
        64,
        false,
    ),
    it(
        409,
        "prismarine_shard",
        "item.prismarineShard.name",
        64,
        false,
    ),
    it(
        410,
        "prismarine_crystals",
        "item.prismarineCrystals.name",
        64,
        false,
    ),
    it(411, "rabbit_hide", "item.rabbitHide.name", 64, false),
    it(412, "rabbit_foot", "item.rabbitFoot.name", 64, false),
    it(413, "rabbit", "item.rabbitRaw.name", 64, false),
    it(414, "cooked_rabbit", "item.rabbitCooked.name", 64, false),
    it(415, "rabbit_stew", "item.rabbitStew.name", 1, false),
    it(416, "armor_stand", "item.armorStand.name", 64, false),
    it(
        417,
        "iron_horse_armor",
        "item.horsearmormetal.name",
        1,
        false,
    ),
    it(
        418,
        "golden_horse_armor",
        "item.horsearmorgold.name",
        1,
        false,
    ),
    it(
        419,
        "diamond_horse_armor",
        "item.horsearmordiamond.name",
        1,
        false,
    ),
    it(421, "name_tag", "item.nameTag.name", 64, false),
    it(422, "lead", "item.leash.name", 64, false),
    it(423, "mutton", "item.muttonRaw.name", 64, false),
    it(424, "cooked_mutton", "item.muttonCooked.name", 64, false),
    it(425, "banner", "item.banner.white.name", 16, false),
    it(427, "spruce_door", "item.doorSpruce.name", 64, false),
    it(428, "birch_door", "item.doorBirch.name", 64, false),
    it(429, "jungle_door", "item.doorJungle.name", 64, false),
    it(430, "acacia_door", "item.doorAcacia.name", 64, false),
    it(431, "dark_oak_door", "item.doorDarkOak.name", 64, false),
    // discs
    it(2256, "record_13", "item.record.name", 1, false),
    it(2257, "record_cat", "item.record.name", 1, false),
    it(2258, "record_blocks", "item.record.name", 1, false),
    it(2259, "record_chirp", "item.record.name", 1, false),
    it(2260, "record_far", "item.record.name", 1, false),
    it(2261, "record_mall", "item.record.name", 1, false),
    it(2262, "record_mellohi", "item.record.name", 1, false),
    it(2263, "record_stal", "item.record.name", 1, false),
    it(2264, "record_strad", "item.record.name", 1, false),
    it(2265, "record_ward", "item.record.name", 1, false),
    it(2266, "record_11", "item.record.name", 1, false),
    it(2267, "record_wait", "item.record.name", 1, false),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::VanillaRegistry;
    use std::collections::HashSet;

    fn by_id(id: u16) -> &'static ItemDef {
        VanillaRegistry::item(ItemId::new(id)).unwrap_or_else(|| panic!("item {id} must exist"))
    }

    #[test]
    fn coverage_contiguous_except_documented_gaps() {
        // Sorted, unique ids.
        let mut seen = HashSet::new();
        let mut prev: Option<u16> = None;
        for def in ITEMS {
            assert!(seen.insert(def.id.get()), "dup id {}", def.id.get());
            if let Some(p) = prev {
                assert!(def.id.get() > p, "ids not sorted at {}", def.id.get());
            }
            prev = Some(def.id.get());
        }
        // 0..=431 present except 198..=255 (no items) and 420/426 (gaps),
        // minus block ids with no item form (fluids, technical blocks).
        let item_forms: HashSet<u16> = crate::blocks::BLOCKS
            .iter()
            .filter_map(|b| b.item_form.map(|f| f.get()))
            .collect();
        for id in 0u16..=431 {
            let expected = id == 0
                || (256..=431).contains(&id) && id != 420 && id != 426
                || (1..=197).contains(&id) && item_forms.contains(&id);
            assert_eq!(seen.contains(&id), expected, "coverage mismatch at id {id}");
        }
        // 174 items in 256..=431 (176 slots minus the 420/426 gaps), 12 discs.
        assert_eq!(
            ITEMS
                .iter()
                .filter(|d| (256..=431).contains(&d.id.get()))
                .count(),
            174
        );
        assert_eq!(ITEMS.iter().filter(|d| d.id.get() >= 2256).count(), 12);
        // Every block item_form resolves to a row.
        for f in item_forms {
            assert!(seen.contains(&f), "item_form {f} missing from ITEMS");
        }
    }

    #[test]
    fn spot_pins() {
        let egg = by_id(344);
        assert_eq!(egg.name, "egg");
        assert_eq!(egg.max_stack, 16);
        let sword = by_id(276);
        assert_eq!(sword.name, "diamond_sword");
        assert_eq!(sword.max_stack, 1);
        assert!(sword.has_damage);
        assert_eq!(sword.lang_key, "item.swordDiamond.name");
        let snowball = by_id(332);
        assert_eq!(snowball.name, "snowball");
        assert_eq!(snowball.max_stack, 16);
        let bucket = by_id(325);
        assert_eq!(bucket.name, "bucket");
        assert_eq!(bucket.max_stack, 1);
        assert!(!bucket.has_damage);
        // Neighbouring pins: signs/boats/pearls/banners stack 16; the
        // 426 gap and far ids stay unknown.
        for id in [323u16, 333, 368, 425] {
            assert_eq!(by_id(id).max_stack, 16, "id {id}");
        }
        assert_eq!(VanillaRegistry::item(ItemId::new(426)), None);
        assert_eq!(VanillaRegistry::item(ItemId::new(420)), None);
        assert_eq!(VanillaRegistry::item(ItemId::new(198)), None);
        assert_eq!(VanillaRegistry::item(ItemId::new(432)), None);
        assert_eq!(VanillaRegistry::item(ItemId::new(9999)), None);
    }

    #[test]
    fn names_unique_and_lang_key_shapes() {
        // Unique within each band; one cross-band collision exists by
        // construction (block item 112 is named `nether_brick` in the
        // block table, as is item 405).
        let mut seen = HashSet::new();
        for def in ITEMS.iter().filter(|d| d.id.get() >= 256) {
            assert!(seen.insert(def.name), "dup name {}", def.name);
        }
        let mut seen = HashSet::new();
        for def in ITEMS.iter().filter(|d| d.id.get() < 198) {
            assert!(seen.insert(def.name), "dup name {}", def.name);
            assert!(!def.name.is_empty());
            assert!(
                def.max_stack >= 1 && def.max_stack <= 64,
                "id {}",
                def.id.get()
            );
            if def.id.get() >= 256 {
                assert!(
                    def.lang_key.starts_with("item."),
                    "id {} lang key {:?}",
                    def.id.get(),
                    def.lang_key
                );
            }
        }
        // Block-item rows reuse the block registry name + lang key.
        let stone = by_id(1);
        assert_eq!(stone.name, "stone");
        assert_eq!(stone.lang_key, "tile.stone.stone.name");
        assert_eq!(stone.max_stack, 64);
        // Air row exists for index completeness only.
        let air = by_id(0);
        assert_eq!(air.name, "air");
        assert_eq!(air.lang_key, "");
    }

    #[test]
    fn damage_flags_only_for_durability_items() {
        for def in ITEMS.iter().filter(|d| d.has_damage) {
            assert_eq!(def.max_stack, 1, "damaged id {} must stack 1", def.id.get());
        }
        // Subtype-damage items are not durability items.
        for id in [263u16, 349, 351, 373, 383] {
            assert!(!by_id(id).has_damage, "id {id}");
        }
        // Armor/tools anchors.
        assert!(by_id(310).has_damage); // diamond helmet
        assert!(by_id(293).has_damage); // diamond hoe
        assert!(!by_id(298).has_damage == false);
        assert!(by_id(261).has_damage); // bow
    }

    #[test]
    fn lang_keys_exist_in_local_en_us_lang() {
        // Runtime-read source for display names: the prepared-tree
        // en_US.lang next to this crate. Skipped (not failed) when
        // the asset tree is absent, so bare checkouts still pass.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../local-assets/vanilla-1.8.9/assets/minecraft/lang/en_US.lang");
        let Ok(text) = std::fs::read_to_string(&path) else {
            return;
        };
        let keys: HashSet<&str> = text
            .lines()
            .filter_map(|line| line.split_once('=').map(|(k, _)| k.trim()))
            .collect();
        for def in ITEMS {
            if !def.lang_key.is_empty() {
                assert!(
                    keys.contains(def.lang_key),
                    "id {} lang key {:?} missing from en_US.lang",
                    def.id.get(),
                    def.lang_key
                );
            }
        }
        // Spot display names resolved through the same file.
        let name_of = |key: &str| {
            text.lines().find_map(|l| {
                l.split_once('=')
                    .filter(|(k, _)| k.trim() == key)
                    .map(|(_, v)| v.trim())
            })
        };
        assert_eq!(name_of("item.egg.name"), Some("Egg"));
        assert_eq!(name_of("item.swordDiamond.name"), Some("Diamond Sword"));
        assert_eq!(name_of("item.enderPearl.name"), Some("Ender Pearl"));
    }
}
