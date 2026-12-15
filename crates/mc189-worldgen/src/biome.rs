//! GenLayer-style biome grid for 1.8.9 — R1 rewrite, stage 1.
//!
//! Implements the vanilla layer-graph *structure* reconstructed in
//! `docs/waves/worldgen-deep-research.md` §2.2 (see also
//! `docs/waves/worldgen-r1.md` for the implemented sequence, constant
//! provenance and what remains PUBLIC-KNOWLEDGE-LOW): a flag-only island
//! continent, neighbour-aware magnify zooms, mid-chain biome-ID
//! assignment, hills+mutant, shore, deep-ocean conversion, a river mask
//! branch mixed over the main chain, and smoothing. Per-cell randomness
//! follows the vanilla pattern: each layer's seed is
//! `worldSeed + layerSeedOffset` (the `initWorldGenSeed` pattern), mixed
//! per cell by the GenLayer 64-bit LCG (`initChunkSeed`) and fed to a
//! fresh exact `java.util.Random` (`mc189-java-math`, already a
//! dependency of this crate — no local Random reimplementation needed).
//!
//! HONESTY BOX — what is verified vs not:
//! * The 61-biome ID set, village set {Plains 1, Desert 2, Savanna 35},
//!   and the corrected 23..39 naming follow RESEARCH.md "Agent 11".
//!   The table below is unchanged by R1 (heights are R3 fitting work).
//! * Layer *order* and zoom *semantics* (magnify quadrants) are
//!   PUBLIC-KNOWLEDGE MED/MED-HIGH (deep-research §2.2 + gai batch).
//!   Exact per-layer seed offsets, the AddSnow flag producers, group
//!   tables, hills/mutant/river probabilities and the Smooth rule are
//!   named constants marked LOW below — golden-fit against fresh
//!   vanilla chunks is owed for every one of them; none is verified.
//!   The pre-R1 invented SplitMix-hash + ancestor-walk pipeline is gone.
//! * `temperature`/`rainfall` are wiki/source-memory values (MEDIUM;
//!   e.g. Jungle T=0.95 per Agent 11). `base_height`/`height_variation`
//!   are MEDIUM with per-category defaults (deep-research §5) — R3 fit.
//! * `top_block`/`filler_block` are the vanilla constructor top/filler
//!   blockstates (MEDIUM); surface overlays (snow layer, underwater
//!   gravel/sand/clay, mesa bands) are terrain-gen behaviour, not these
//!   fields.

use mc189_core::{BiomeId, BlockId, BlockState};
use mc189_java_math::JavaRandom;

// ---------------------------------------------------------------------------
// R1 GenLayer constants. Provenance/confidence is stated at each definition;
// LOW items are golden-fit knobs (docs/waves/worldgen-r1.md).
// ---------------------------------------------------------------------------

/// Continent (island-layer) cell size in blocks, normal biomes
/// (PUBLIC-KNOWLEDGE MED, deep-research §2.2 item 13; also the pre-R1
/// candidate value, retained).
const SEQ_CONTINENT_CELL_NORMAL: i32 = 256;
/// Large-biome continent cell factor (x4 linear => 1024; MED, same source).
const SEQ_CONTINENT_CELL_LARGE_FACTOR: i32 = 4;
/// Total magnify zooms on the main chain: 256 / 2^8 = 1 block (normal),
/// 1024 / 2^10 = 1 (large). MED (deep-research §2.2 item 13).
const SEQ_ZOOM_COUNT_NORMAL: usize = 8;
const SEQ_ZOOM_COUNT_LARGE: usize = 10;

/// GenLayer LCG multiplier (PUBLIC-KNOWLEDGE MED-HIGH, deep-research §2.2:
/// `6364136223846793005`, gai-corroborated).
const GENLAYER_LCG_MULTIPLIER: i64 = 6364136223846793005;
/// GenLayer LCG addend (MED-HIGH, same source: `1442695040888963407`).
const GENLAYER_LCG_ADDEND: i64 = 1442695040888963407;

/// Pre-biome flag values (stage-1 candidate scheme; the flag *producers*
/// are LOW, the BiomeTerrain switch arms PUBLIC-KNOWLEDGE MED per gai).
const FLAG_OCEAN: i32 = 0;
const FLAG_WARM_LAND: i32 = 1;
const FLAG_TEMPERATE_LAND: i32 = 2;
const FLAG_COLD_LAND: i32 = 3;
const FLAG_ICE_LAND: i32 = 4;
const FLAG_MUSHROOM_LAND: i32 = 5;

/// Island land roll: land iff `nextInt(ISLAND_LAND_BOUND) == 0`
/// (bound 10: PUBLIC-KNOWLEDGE MED, gai GenLayerIsland answer). Note: the
/// gai-claimed origin force-land special case is deliberately NOT
/// implemented — it contradicts the parent-evidence spawn golden
/// (Deep Ocean at seed 3364116392406593341); fit owed.
const ISLAND_LAND_BOUND: i32 = 10;
/// AddIsland erosion roll for land cells with a zero diagonal neighbour:
/// erodes to ocean iff `nextInt(..) == 0` (bound 5, LOW-MED, gai).
const ADD_ISLAND_ERODE_BOUND: i32 = 5;
/// AddSnow coastal rolls, in draw order (bounds 5/4/3 for the ice/cold/
/// temperate flags; LOW stage-1 candidates, fit from goldens).
const ADD_SNOW_ICE_BOUND: i32 = 5;
const ADD_SNOW_COLD_BOUND: i32 = 4;
const ADD_SNOW_TEMPERATE_BOUND: i32 = 3;
/// AddSnow interior temperate roll bound (LOW candidate).
const ADD_SNOW_TEMPERATE_INTERIOR_BOUND: i32 = 3;
/// AddMushroomIsland roll bound (LOW-MED shape, gai; bound candidate 100).
const ADD_MUSHROOM_BOUND: i32 = 100;
/// BiomeTerrain warm-group rare roll (Mesa/Jungle) bound (LOW candidate).
const WARM_RARE_BOUND: i32 = 3;
/// Hills trigger roll bound: hills form iff `nextInt(..) == 0` (MED, gai).
const HILLS_TRIGGER_BOUND: i32 = 3;
/// Hills clean-neighbourhood roll bound (MED, gai).
const HILLS_CLEAN_BOUND: i32 = 8;
/// Mutant (+128) roll bound inside Hills: mutant iff `nextInt(..) == 0`
/// (LOW candidate bound 100; deep-research §2.2: "rare mutant rolls").
const MUTANT_BOUND: i32 = 100;
/// RiverInit seed roll: seed iff `nextInt(RIVER_INIT_BOUND) == 0`
/// (LOW candidate 50).
const RIVER_INIT_BOUND: i32 = 50;
/// Temperature at/below which a river cell may become Frozen River when
/// the underlying biome is not already in the enable-snow set (retained
/// pre-R1 candidate threshold 0.05; LOW).
const SEQ_FROZEN_RIVER_TEMP_MAX: f32 = 0.05;

/// BiomeTerrain warm-group table (PUBLIC-KNOWLEDGE MED-LOW, gai: Desert
/// x3, Savanna x2, Plains; Mesa/Jungle via the rare roll in
/// `biome_terrain_cell`).
const WARM_BIOMES: [i32; 6] = [2, 2, 2, 35, 35, 1];
/// BiomeTerrain temperate-group table (gai name `coldBiomes`; MED):
/// Forest, Roofed Forest, Extreme Hills, Plains, Birch Forest, Swamp.
const COLD_BIOMES: [i32; 6] = [4, 29, 3, 1, 27, 6];
/// BiomeTerrain cold-group table (gai name `snowBiomes`; LOW-MED — gai
/// answers disagreed on the IcePlains:ColdTaiga ratio, 3:1 vs 4:2; the
/// 3:1 array from the later answer is taken, fit owed).
const SNOW_BIOMES: [i32; 4] = [12, 12, 12, 30];

// ---------------------------------------------------------------------------
// Biome categories and info table (COMPLETE: 61 biomes).
// ---------------------------------------------------------------------------

/// Coarse terrain category of a biome. Invented for this crate (1.8.9 has
/// no such enum); used to document the per-category height defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BiomeCategory {
    Ocean,
    River,
    Beach,
    Desert,
    Plains,
    Savanna,
    Forest,
    Taiga,
    Jungle,
    Swamp,
    Snow,
    ExtremeHills,
    Mesa,
    Mushroom,
    Nether,
    End,
}

/// Static per-biome data. Field set is frozen by the task/API contract:
/// exactly these eight fields.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BiomeInfo {
    pub name: &'static str,
    pub temperature: f32,
    pub rainfall: f32,
    pub base_height: f32,
    pub height_variation: f32,
    pub top_block: BlockState,
    pub filler_block: BlockState,
    pub category: BiomeCategory,
}

const fn bs(id: u8, meta: u8) -> BlockState {
    BlockState::new(BlockId::new(id), meta)
}

#[allow(clippy::too_many_arguments)] // static-table constructor: one arg per field
const fn info(
    name: &'static str,
    temperature: f32,
    rainfall: f32,
    base_height: f32,
    height_variation: f32,
    top_block: BlockState,
    filler_block: BlockState,
    category: BiomeCategory,
) -> BiomeInfo {
    BiomeInfo {
        name,
        temperature,
        rainfall,
        base_height,
        height_variation,
        top_block,
        filler_block,
        category,
    }
}

// Blockstate shorthand (1.8.9 numeric IDs; meta is the 4-bit variant).
const GRASS: BlockState = bs(2, 0);
const DIRT: BlockState = bs(3, 0);
/// Podzol = dirt meta 2 in 1.8.9 (mega-taiga ground cover, MED).
const PODZOL: BlockState = bs(3, 2);
const SAND: BlockState = bs(12, 0);
const RED_SAND: BlockState = bs(12, 1);
const SANDSTONE: BlockState = bs(24, 0);
const GRAVEL: BlockState = bs(13, 0);
const STONE: BlockState = bs(1, 0);
const MYCELIUM: BlockState = bs(110, 0);
const NETHERRACK: BlockState = bs(87, 0);
const END_STONE: BlockState = bs(121, 0);
const HARDENED_CLAY: BlockState = bs(172, 0);
/// Stained hardened clay, orange (meta 1) — mesa bands/filler.
const STAINED_HARDENED_CLAY: BlockState = bs(159, 1);

/// Complete 61-biome table, sorted by logical (unsigned) biome ID:
/// base IDs 0..=39 plus mutants 129-134, 140, 149, 151, 155-158, 160-167
/// (parent + 128, Agent 11 corrected table in RESEARCH.md).
///
/// Confidence: names village set and mutant set are as sourced as the
/// repo allows; temperature/rainfall MEDIUM (wiki/source memory);
/// base_height/height_variation MEDIUM with per-category defaults
/// (Ocean -1.0/0.1, DeepOcean -1.8/0.1 candidate, River -0.5/0.0,
/// Beach 0.0/0.025, Plains-ish 0.125/0.05, Forest/Taiga/Jungle/Savanna
/// family 0.1/0.1, Hills/Extreme/Plateau 0.45/0.5, Swamp -0.1/0.1,
/// MushroomIsland 0.9/1.0 candidate) — WORLDGEN.md P0 #6, golden-fit.
/// Snow biomes list grass/dirt: the snow layer/noise overlay is produced
/// by surface generation, not by the constructor top/filler fields.
pub const BIOME_TABLE: [(u8, BiomeInfo); 61] = [
    // id, name, temp, rain, base_h, var_h, top, filler, category
    (
        0,
        info(
            "Ocean",
            0.5,
            0.5,
            -1.0,
            0.1,
            GRAVEL,
            DIRT,
            BiomeCategory::Ocean,
        ),
    ),
    (
        1,
        info(
            "Plains",
            0.8,
            0.4,
            0.125,
            0.05,
            GRASS,
            DIRT,
            BiomeCategory::Plains,
        ),
    ),
    (
        2,
        info(
            "Desert",
            2.0,
            0.0,
            0.125,
            0.05,
            SAND,
            SANDSTONE,
            BiomeCategory::Desert,
        ),
    ),
    (
        3,
        info(
            "Extreme Hills",
            0.2,
            0.3,
            0.45,
            0.5,
            GRASS,
            DIRT,
            BiomeCategory::ExtremeHills,
        ),
    ),
    (
        4,
        info(
            "Forest",
            0.7,
            0.8,
            0.1,
            0.1,
            GRASS,
            DIRT,
            BiomeCategory::Forest,
        ),
    ),
    (
        5,
        info(
            "Taiga",
            0.25,
            0.8,
            0.1,
            0.1,
            GRASS,
            DIRT,
            BiomeCategory::Taiga,
        ),
    ),
    // Swamp (registered name "Swampland" in vanilla; wiki name Swamp).
    (
        6,
        info(
            "Swamp",
            0.8,
            0.9,
            -0.1,
            0.1,
            GRASS,
            DIRT,
            BiomeCategory::Swamp,
        ),
    ),
    (
        7,
        info(
            "River",
            0.5,
            0.5,
            -0.5,
            0.0,
            GRASS,
            DIRT,
            BiomeCategory::River,
        ),
    ),
    // Hell = Nether (wiki/Agent-11 style name; registered "Hell").
    (
        8,
        info(
            "Hell",
            2.0,
            0.0,
            0.125,
            0.05,
            NETHERRACK,
            NETHERRACK,
            BiomeCategory::Nether,
        ),
    ),
    // Sky = The End (registered name "Sky").
    (
        9,
        info(
            "Sky",
            0.5,
            0.5,
            0.125,
            0.05,
            END_STONE,
            END_STONE,
            BiomeCategory::End,
        ),
    ),
    (
        10,
        info(
            "Frozen Ocean",
            0.0,
            0.5,
            -1.0,
            0.1,
            DIRT,
            DIRT,
            BiomeCategory::Ocean,
        ),
    ),
    (
        11,
        info(
            "Frozen River",
            0.0,
            0.5,
            -0.5,
            0.0,
            DIRT,
            DIRT,
            BiomeCategory::River,
        ),
    ),
    (
        12,
        info(
            "Ice Plains",
            0.0,
            0.5,
            0.125,
            0.05,
            GRASS,
            DIRT,
            BiomeCategory::Snow,
        ),
    ),
    (
        13,
        info(
            "Ice Mountains",
            0.0,
            0.5,
            0.45,
            0.5,
            GRASS,
            DIRT,
            BiomeCategory::Snow,
        ),
    ),
    (
        14,
        info(
            "Mushroom Island",
            0.9,
            1.0,
            0.9,
            1.0,
            MYCELIUM,
            DIRT,
            BiomeCategory::Mushroom,
        ),
    ),
    (
        15,
        info(
            "Mushroom Island Shore",
            0.9,
            1.0,
            0.1,
            0.1,
            MYCELIUM,
            DIRT,
            BiomeCategory::Mushroom,
        ),
    ),
    (
        16,
        info(
            "Beach",
            0.8,
            0.4,
            0.0,
            0.025,
            SAND,
            SAND,
            BiomeCategory::Beach,
        ),
    ),
    (
        17,
        info(
            "Desert Hills",
            2.0,
            0.0,
            0.45,
            0.5,
            SAND,
            SANDSTONE,
            BiomeCategory::Desert,
        ),
    ),
    (
        18,
        info(
            "Forest Hills",
            0.7,
            0.8,
            0.45,
            0.5,
            GRASS,
            DIRT,
            BiomeCategory::Forest,
        ),
    ),
    (
        19,
        info(
            "Taiga Hills",
            0.25,
            0.8,
            0.45,
            0.5,
            GRASS,
            DIRT,
            BiomeCategory::Taiga,
        ),
    ),
    (
        20,
        info(
            "Extreme Hills Edge",
            0.2,
            0.3,
            0.45,
            0.5,
            GRASS,
            DIRT,
            BiomeCategory::ExtremeHills,
        ),
    ),
    (
        21,
        info(
            "Jungle",
            0.95,
            0.9,
            0.1,
            0.1,
            GRASS,
            DIRT,
            BiomeCategory::Jungle,
        ),
    ),
    (
        22,
        info(
            "Jungle Hills",
            0.95,
            0.9,
            0.45,
            0.5,
            GRASS,
            DIRT,
            BiomeCategory::Jungle,
        ),
    ),
    (
        23,
        info(
            "Jungle Edge",
            0.95,
            0.8,
            0.1,
            0.1,
            GRASS,
            DIRT,
            BiomeCategory::Jungle,
        ),
    ),
    (
        24,
        info(
            "Deep Ocean",
            0.5,
            0.5,
            -1.8,
            0.1,
            GRAVEL,
            DIRT,
            BiomeCategory::Ocean,
        ),
    ),
    (
        25,
        info(
            "Stone Beach",
            0.5,
            0.5,
            0.0,
            0.025,
            STONE,
            STONE,
            BiomeCategory::Beach,
        ),
    ),
    (
        26,
        info(
            "Cold Beach",
            0.05,
            0.3,
            0.0,
            0.025,
            SAND,
            SAND,
            BiomeCategory::Beach,
        ),
    ),
    (
        27,
        info(
            "Birch Forest",
            0.6,
            0.6,
            0.1,
            0.1,
            GRASS,
            DIRT,
            BiomeCategory::Forest,
        ),
    ),
    (
        28,
        info(
            "Birch Forest Hills",
            0.6,
            0.6,
            0.45,
            0.5,
            GRASS,
            DIRT,
            BiomeCategory::Forest,
        ),
    ),
    (
        29,
        info(
            "Roofed Forest",
            0.2,
            1.2,
            0.1,
            0.1,
            GRASS,
            DIRT,
            BiomeCategory::Forest,
        ),
    ),
    (
        30,
        info(
            "Cold Taiga",
            0.0,
            0.8,
            0.1,
            0.1,
            GRASS,
            DIRT,
            BiomeCategory::Taiga,
        ),
    ),
    (
        31,
        info(
            "Cold Taiga Hills",
            0.0,
            0.8,
            0.45,
            0.5,
            GRASS,
            DIRT,
            BiomeCategory::Taiga,
        ),
    ),
    (
        32,
        info(
            "Mega Taiga",
            0.25,
            0.8,
            0.1,
            0.1,
            PODZOL,
            DIRT,
            BiomeCategory::Taiga,
        ),
    ),
    (
        33,
        info(
            "Mega Taiga Hills",
            0.25,
            0.8,
            0.45,
            0.5,
            PODZOL,
            DIRT,
            BiomeCategory::Taiga,
        ),
    ),
    (
        34,
        info(
            "Extreme Hills+",
            0.2,
            0.3,
            0.45,
            0.5,
            GRASS,
            DIRT,
            BiomeCategory::ExtremeHills,
        ),
    ),
    (
        35,
        info(
            "Savanna",
            1.2,
            0.0,
            0.125,
            0.05,
            GRASS,
            DIRT,
            BiomeCategory::Savanna,
        ),
    ),
    (
        36,
        info(
            "Savanna Plateau",
            1.2,
            0.0,
            0.45,
            0.5,
            GRASS,
            DIRT,
            BiomeCategory::Savanna,
        ),
    ),
    (
        37,
        info(
            "Mesa",
            2.0,
            0.0,
            0.125,
            0.05,
            RED_SAND,
            STAINED_HARDENED_CLAY,
            BiomeCategory::Mesa,
        ),
    ),
    (
        38,
        info(
            "Mesa Plateau F",
            2.0,
            0.0,
            0.45,
            0.5,
            GRASS,
            STAINED_HARDENED_CLAY,
            BiomeCategory::Mesa,
        ),
    ),
    (
        39,
        info(
            "Mesa Plateau",
            2.0,
            0.0,
            0.45,
            0.5,
            GRASS,
            HARDENED_CLAY,
            BiomeCategory::Mesa,
        ),
    ),
    // Mutants (parent + 128). Heights inherit the parent (hilly mutants
    // use hills values); all MEDIUM, see table comment above.
    (
        129,
        info(
            "Sunflower Plains",
            0.8,
            0.4,
            0.125,
            0.05,
            GRASS,
            DIRT,
            BiomeCategory::Plains,
        ),
    ),
    (
        130,
        info(
            "Desert M",
            2.0,
            0.0,
            0.125,
            0.05,
            SAND,
            SANDSTONE,
            BiomeCategory::Desert,
        ),
    ),
    (
        131,
        info(
            "Gravelly Mountains",
            0.2,
            0.3,
            0.45,
            0.5,
            GRASS,
            DIRT,
            BiomeCategory::ExtremeHills,
        ),
    ),
    (
        132,
        info(
            "Flower Forest",
            0.7,
            0.8,
            0.1,
            0.1,
            GRASS,
            DIRT,
            BiomeCategory::Forest,
        ),
    ),
    (
        133,
        info(
            "Taiga M",
            0.25,
            0.8,
            0.1,
            0.1,
            GRASS,
            DIRT,
            BiomeCategory::Taiga,
        ),
    ),
    (
        134,
        info(
            "Swamp M",
            0.8,
            0.9,
            -0.1,
            0.1,
            GRASS,
            DIRT,
            BiomeCategory::Swamp,
        ),
    ),
    (
        140,
        info(
            "Ice Spikes",
            0.0,
            0.5,
            0.125,
            0.05,
            GRASS,
            DIRT,
            BiomeCategory::Snow,
        ),
    ),
    (
        149,
        info(
            "Jungle M",
            0.95,
            0.9,
            0.45,
            0.5,
            GRASS,
            DIRT,
            BiomeCategory::Jungle,
        ),
    ),
    (
        151,
        info(
            "Jungle Edge M",
            0.95,
            0.8,
            0.1,
            0.1,
            GRASS,
            DIRT,
            BiomeCategory::Jungle,
        ),
    ),
    (
        155,
        info(
            "Birch Forest M",
            0.6,
            0.6,
            0.1,
            0.1,
            GRASS,
            DIRT,
            BiomeCategory::Forest,
        ),
    ),
    (
        156,
        info(
            "Birch Forest Hills M",
            0.6,
            0.6,
            0.45,
            0.5,
            GRASS,
            DIRT,
            BiomeCategory::Forest,
        ),
    ),
    (
        157,
        info(
            "Roofed Forest M",
            0.2,
            1.2,
            0.1,
            0.1,
            GRASS,
            DIRT,
            BiomeCategory::Forest,
        ),
    ),
    (
        158,
        info(
            "Cold Taiga M",
            0.0,
            0.8,
            0.1,
            0.1,
            GRASS,
            DIRT,
            BiomeCategory::Taiga,
        ),
    ),
    (
        160,
        info(
            "Mega Taiga M",
            0.25,
            0.8,
            0.1,
            0.1,
            PODZOL,
            DIRT,
            BiomeCategory::Taiga,
        ),
    ),
    // ID 161 temperature is unresolved in the sources (0.25 in wiki-style
    // tables vs 0.3 in source-derived tables, RESEARCH.md Agent 11);
    // 0.25 used here, flagged, not settled.
    (
        161,
        info(
            "Mega Taiga Hills M",
            0.25,
            0.8,
            0.45,
            0.5,
            PODZOL,
            DIRT,
            BiomeCategory::Taiga,
        ),
    ),
    (
        162,
        info(
            "Extreme Hills+ M",
            0.2,
            0.3,
            0.45,
            0.5,
            GRASS,
            DIRT,
            BiomeCategory::ExtremeHills,
        ),
    ),
    (
        163,
        info(
            "Savanna M",
            1.2,
            0.0,
            0.125,
            0.05,
            GRASS,
            DIRT,
            BiomeCategory::Savanna,
        ),
    ),
    (
        164,
        info(
            "Savanna Plateau M",
            1.2,
            0.0,
            0.45,
            0.5,
            GRASS,
            DIRT,
            BiomeCategory::Savanna,
        ),
    ),
    (
        165,
        info(
            "Mesa M",
            2.0,
            0.0,
            0.125,
            0.05,
            RED_SAND,
            STAINED_HARDENED_CLAY,
            BiomeCategory::Mesa,
        ),
    ),
    (
        166,
        info(
            "Mesa Plateau F M",
            2.0,
            0.0,
            0.45,
            0.5,
            GRASS,
            STAINED_HARDENED_CLAY,
            BiomeCategory::Mesa,
        ),
    ),
    (
        167,
        info(
            "Mesa Plateau M",
            2.0,
            0.0,
            0.45,
            0.5,
            GRASS,
            HARDENED_CLAY,
            BiomeCategory::Mesa,
        ),
    ),
];

/// Look up static biome data by raw biome ID. Returns `None` for
/// unregistered IDs (consumers fall back to Ocean per Agent 11; this
/// function itself never substitutes a value).
pub fn biome_info(id: BiomeId) -> Option<BiomeInfo> {
    let raw = id.to_raw_u8();
    BIOME_TABLE
        .iter()
        .find(|(bid, _)| *bid == raw)
        .map(|(_, info)| *info)
}

/// Village-eligible biomes in 1.8.9 are exactly Plains (1), Desert (2)
/// and Savanna (35) — not hills/plateau/taiga/snow/mutant variants
/// (Agent 11). Mutants such as Sunflower Plains (129) do NOT qualify.
pub const fn is_village_biome(id: BiomeId) -> bool {
    matches!(id.to_raw_u8(), 1 | 2 | 35)
}

// ---------------------------------------------------------------------------
// R1 GenLayer pipeline (rectangle/array layers evaluated on demand).
//
// Implemented sequence (coarse -> fine; deep-research §2.2 items 1-13;
// order MED, zoom placement/counts MED, exact seed offsets and LOW
// probabilities fit-from-goldens):
//
//   Island -> Zoom(fuzzy) -> AddIsland -> Zoom(fuzzy) -> AddIsland x3 ->
//   AddSnow -> AddIsland -> Zoom(normal) -> AddIsland ->
//   AddMushroomIsland -> BiomeTerrain -> Zoom(normal) ->
//   [large biomes: Zoom(normal) x2] -> Hills (incl. mutant roll) ->
//   Zoom(normal) x2 -> Shore -> DeepOcean -> Zoom(normal) x2 -> Smooth
//
// with a river branch off Hills (cell 16):
//
//   RiverInit -> Zoom(fuzzy) x2 -> Zoom(normal) -> RiverNormalise ->
//   Zoom(normal) -> RiverMix (main parent = Smooth output)
//
// Main-chain zoom total: 8 (normal) / 10 (large), so a 256/1024-block
// island cell reaches 1 block = 1 cell at RiverMix. Layers are evaluated
// as vanilla `getInts(x, z, w, d)` rectangles: neighbour layers request
// a 1-cell halo from their parent, zooms request the covering parent
// rectangle (floor-divided origin, +1 cell on the far edge). A point
// query therefore only evaluates the small dependency cone of the type
// vanilla evaluates per chunk area. Internal values are `i32` (vanilla
// `int[]` shape); biome-stage values are logical IDs 0..=167 (mutants
// are parent+128) and convert to `BiomeId` at the public surface.
// Coordinates at the i32 edges wrap deterministically (64-bit internal
// arithmetic, truncating casts) instead of panicking.
// ---------------------------------------------------------------------------

/// Whether a value denotes an oceanic biome: Ocean (0), Frozen Ocean (10)
/// or Deep Ocean (24). At the pre-biome flag stages only 0 occurs.
fn is_oceanic(v: i32) -> bool {
    matches!(v, 0 | 10 | 24)
}

/// Truncating i64 -> i32 cast (wrapping modulo 2^32) for cell coordinates
/// that step past the i32 edge through halo expansion.
fn wrap_coord(v: i64) -> i32 {
    v as i32
}

/// Mutant (parent + 128) biome where one is registered, else `None`.
fn mutant_of(b: u16) -> Option<u16> {
    Some(match b {
        1 => 129,
        2 => 130,
        3 => 131,
        4 => 132,
        5 => 133,
        6 => 134,
        12 => 140,
        21 => 149,
        23 => 151,
        27 => 155,
        28 => 156,
        29 => 157,
        30 => 158,
        32 => 160,
        33 => 161,
        34 => 162,
        35 => 163,
        36 => 164,
        37 => 165,
        38 => 166,
        39 => 167,
        _ => return None,
    })
}

/// Whether `a` counts as equal to `b` for the Hills clean-neighbourhood
/// test: identical value, or both mesa-plateau forms (38/39).
fn equal_or_mesa_plateau(a: i32, b: i32) -> bool {
    a == b || (matches!(a, 38 | 39) && matches!(b, 38 | 39))
}

/// Zoom magnify quadrant choice (PUBLIC-KNOWLEDGE MED-HIGH, gai magnify
/// answer + deep-research §2.2): `a` is the parent cell at the 2x2
/// group's origin, `b` east, `c` south, `d` south-east; `(qx, qz)` is
/// the child quadrant inside the group. The (0,0) corner always copies
/// `a`. Edge quadrants pick between `a` and the neighbour: normal zoom
/// copies `a` without a draw when the neighbour equals `a`, otherwise
/// coin-flips; fuzzy zoom always coin-flips. The (1,1) corner: fuzzy
/// picks uniformly among all four; normal honours a matching pair
/// among `b`/`c`/`d`, else picks uniformly among all four.
#[allow(clippy::too_many_arguments)] // vanilla magnify signature: 2x2 parents + quadrant + mode + rng
fn zoom_child_value(
    a: i32,
    b: i32,
    c: i32,
    d: i32,
    qx: i64,
    qz: i64,
    fuzzy: bool,
    rng: &mut JavaRandom,
) -> i32 {
    match (qx, qz) {
        (0, 0) => a,
        (1, 0) => {
            // Short-circuit: no draw when normal zoom sees equal parents.
            if (!fuzzy && b == a) || rng.next_int_bound(2) == 0 {
                a
            } else {
                b
            }
        }
        (0, 1) => {
            if (!fuzzy && c == a) || rng.next_int_bound(2) == 0 {
                a
            } else {
                c
            }
        }
        _ => {
            if fuzzy {
                match rng.next_int_bound(4) {
                    0 => a,
                    1 => b,
                    2 => c,
                    _ => d,
                }
            } else if (b == c && b != d) || (b == d && b != c) {
                b
            } else if c == d && b != c {
                c
            } else {
                match rng.next_int_bound(4) {
                    0 => a,
                    1 => b,
                    2 => c,
                    _ => d,
                }
            }
        }
    }
}

/// AddIsland cell (PUBLIC-KNOWLEDGE MED, gai): a land centre erodes to
/// ocean with prob 1/`ADD_ISLAND_ERODE_BOUND` when any diagonal neighbour
/// is ocean; an ocean centre next to land becomes land (value 1) with
/// prob 1/(nonzero_diagonals + 1) — a single draw after counting.
fn add_island_cell(centre: i32, nw: i32, ne: i32, sw: i32, se: i32, rng: &mut JavaRandom) -> i32 {
    if centre != FLAG_OCEAN {
        if (nw == FLAG_OCEAN || ne == FLAG_OCEAN || sw == FLAG_OCEAN || se == FLAG_OCEAN)
            && rng.next_int_bound(ADD_ISLAND_ERODE_BOUND) == 0
        {
            FLAG_OCEAN
        } else {
            centre
        }
    } else {
        let nonzero = [nw, ne, sw, se]
            .iter()
            .filter(|&&v| v != FLAG_OCEAN)
            .count() as i32;
        if nonzero > 0 && rng.next_int_bound(nonzero + 1) == 0 {
            FLAG_WARM_LAND
        } else {
            FLAG_OCEAN
        }
    }
}

/// AddSnow cell (LOW stage-1 candidate): only warm-land centres change.
/// Coastal land (any cardinal ocean neighbour) changes to the ice flag with
/// prob 1/5, else the cold flag with prob 1/4, else the temperate flag
/// with prob 1/3, else stays warm; interior land becomes temperate with
/// prob 1/3. Draw order is ice -> cold -> temperate (short-circuit).
fn add_snow_cell(centre: i32, n: i32, s: i32, e: i32, w: i32, rng: &mut JavaRandom) -> i32 {
    if centre != FLAG_WARM_LAND {
        return centre;
    }
    let coastal = n == FLAG_OCEAN || s == FLAG_OCEAN || e == FLAG_OCEAN || w == FLAG_OCEAN;
    if coastal {
        if rng.next_int_bound(ADD_SNOW_ICE_BOUND) == 0 {
            FLAG_ICE_LAND
        } else if rng.next_int_bound(ADD_SNOW_COLD_BOUND) == 0 {
            FLAG_COLD_LAND
        } else if rng.next_int_bound(ADD_SNOW_TEMPERATE_BOUND) == 0 {
            FLAG_TEMPERATE_LAND
        } else {
            FLAG_WARM_LAND
        }
    } else if rng.next_int_bound(ADD_SNOW_TEMPERATE_INTERIOR_BOUND) == 0 {
        FLAG_TEMPERATE_LAND
    } else {
        FLAG_WARM_LAND
    }
}

/// AddMushroomIsland cell (LOW-MED shape, gai): an ocean centre whose
/// four cardinal neighbours are all ocean becomes the mushroom flag
/// with prob 1/`ADD_MUSHROOM_BOUND`.
fn add_mushroom_cell(centre: i32, n: i32, s: i32, e: i32, w: i32, rng: &mut JavaRandom) -> i32 {
    if centre == FLAG_OCEAN
        && n == FLAG_OCEAN
        && s == FLAG_OCEAN
        && e == FLAG_OCEAN
        && w == FLAG_OCEAN
        && rng.next_int_bound(ADD_MUSHROOM_BOUND) == 0
    {
        FLAG_MUSHROOM_LAND
    } else {
        centre
    }
}

/// BiomeTerrain cell: the first layer where biome IDs exist
/// (PUBLIC-KNOWLEDGE MED switch arms, gai; group tables above).
/// Flag 0 -> Ocean; 1 -> warm group (Plains slot may rare-roll to
/// Mesa/Jungle); 2 -> temperate group; 3 -> cold group; 4 -> Ice
/// Plains directly; 5 -> Mushroom Island. Unknown flags fall back to
/// Ocean (unreachable in the built chain).
fn biome_terrain_cell(flag: i32, rng: &mut JavaRandom) -> i32 {
    match flag {
        FLAG_OCEAN => 0,
        FLAG_WARM_LAND => {
            let roll = rng.next_int_bound(WARM_BIOMES.len() as i32);
            let pick = WARM_BIOMES[roll as usize];
            if roll == (WARM_BIOMES.len() - 1) as i32 {
                match rng.next_int_bound(WARM_RARE_BOUND) {
                    0 => 37, // Mesa
                    1 => 21, // Jungle
                    _ => pick,
                }
            } else {
                pick
            }
        }
        FLAG_TEMPERATE_LAND => COLD_BIOMES[rng.next_int_bound(COLD_BIOMES.len() as i32) as usize],
        FLAG_COLD_LAND => SNOW_BIOMES[rng.next_int_bound(SNOW_BIOMES.len() as i32) as usize],
        FLAG_ICE_LAND => 12,
        FLAG_MUSHROOM_LAND => 14,
        _ => 0,
    }
}

/// Hills variant mapping when the hills trigger fires
/// (PUBLIC-KNOWLEDGE MED arms per gai; savanna/mesa-plateau split arms
/// LOW-MED from the pre-R1 candidate mapping). Extreme Hills with no
/// Extreme-Hills cardinal neighbour becomes Extreme Hills+ (34);
/// Roofed Forest downgrades to Plains (no Roofed Hills biome exists);
/// Mesa Plateau forms downgrade to Mesa (37) when a cardinal neighbour
/// is not equal-or-mesa-plateau.
fn hills_variant_of(centre: i32, n: i32, s: i32, e: i32, w: i32, rng: &mut JavaRandom) -> i32 {
    match centre {
        2 => 17,
        4 => 18,
        5 => 19,
        12 => 13,
        21 => 22,
        27 => 28,
        30 => 31,
        32 => 33,
        35 => 36,
        29 => 1,
        3 => {
            if n != 3 && s != 3 && e != 3 && w != 3 {
                34
            } else {
                3
            }
        }
        37 => {
            if rng.next_int_bound(2) == 0 {
                38
            } else {
                39
            }
        }
        38 | 39 => {
            if [n, s, e, w]
                .iter()
                .any(|&v| !equal_or_mesa_plateau(v, centre))
            {
                37
            } else {
                centre
            }
        }
        _ => centre,
    }
}

/// Hills cell (PUBLIC-KNOWLEDGE MED trigger, gai): triggers when
/// `nextInt(3) == 0`, or when that fails and all cardinal neighbours are
/// equal-or-mesa-plateau to the centre and `nextInt(8) == 0`. Ocean
/// centres never trigger (mushroom islands come from the flag layer).
/// Afterwards every non-ocean cell rolls the mutant chance.
fn hills_cell(centre: i32, n: i32, s: i32, e: i32, w: i32, rng: &mut JavaRandom) -> i32 {
    if centre == 0 {
        return 0;
    }
    let clean = [n, s, e, w]
        .iter()
        .all(|&v| equal_or_mesa_plateau(v, centre));
    let triggered = rng.next_int_bound(HILLS_TRIGGER_BOUND) == 0
        || (clean && rng.next_int_bound(HILLS_CLEAN_BOUND) == 0);
    let mut out = if triggered {
        hills_variant_of(centre, n, s, e, w, rng)
    } else {
        centre
    };
    if let Some(m) = mutant_of(out as u16) {
        if rng.next_int_bound(MUTANT_BOUND) == 0 {
            out = m as i32;
        }
    }
    out
}

/// Shore cell (PUBLIC-KNOWLEDGE MED, gai): oceanic centres stay.
/// Mushroom Island -> Mushroom Shore next to ocean; Jungle family ->
/// Jungle Edge next to ocean/river/extreme-hills/stone-beach; Extreme
/// Hills family -> Stone Beach next to ocean; cold land -> Cold Beach
/// next to ocean; river/swamp/mesa/beach-family centres are exempt;
/// everything else next to ocean -> Beach.
fn shore_cell(centre: i32, n: i32, s: i32, e: i32, w: i32) -> i32 {
    if is_oceanic(centre) {
        return centre;
    }
    let neighbours = [n, s, e, w];
    let any_oceanic = neighbours.iter().any(|&v| is_oceanic(v));
    match centre {
        14 => {
            if any_oceanic {
                15
            } else {
                centre
            }
        }
        21..=23 => {
            if neighbours.iter().any(|&v| matches!(v, 0 | 7 | 3 | 25)) {
                23
            } else {
                centre
            }
        }
        3 | 20 | 34 => {
            if any_oceanic {
                25
            } else {
                centre
            }
        }
        12 | 13 | 30 | 31 => {
            if any_oceanic {
                26
            } else {
                centre
            }
        }
        7 | 11 | 6 | 15 | 16 | 25 | 26 | 37 | 38 | 39 => centre,
        _ => {
            if any_oceanic {
                16
            } else {
                centre
            }
        }
    }
}

/// DeepOcean cell: an Ocean (0) centre whose four cardinal neighbours
/// are all Ocean converts to Deep Ocean (24), unconditionally
/// (deep-research §2.2 item 11; a gai-suggested `nextInt(6)` roll was
/// unverified and is recorded as a fit knob in worldgen-r1.md).
fn deep_ocean_cell(centre: i32, n: i32, s: i32, e: i32, w: i32) -> i32 {
    if centre == 0 && n == 0 && s == 0 && e == 0 && w == 0 {
        24
    } else {
        centre
    }
}

/// RiverNormalise cell (LOW candidate): seeded river-mask cells (1)
/// become direction codes 2 (N-S), 3 (E-W), 4 (crossing) or 5
/// (isolated/end) from their cardinal neighbours at the same scale;
/// anything else is 0 (no river). RiverMix treats any non-zero as river.
fn river_normalise_cell(centre: i32, n: i32, s: i32, e: i32, w: i32) -> i32 {
    if centre != 1 {
        return 0;
    }
    match (n == 1 && s == 1, e == 1 && w == 1) {
        (true, false) => 2,
        (false, true) => 3,
        (true, true) => 4,
        (false, false) => 5,
    }
}

/// Smooth cell (LOW candidate): a centre whose value occurs fewer than
/// 3 times among itself + its four cardinal neighbours takes the
/// majority cardinal-neighbour value (ties resolved N, S, E, W).
fn smooth_cell(centre: i32, n: i32, s: i32, e: i32, w: i32) -> i32 {
    let neighbours = [n, s, e, w];
    let own_count = 1 + neighbours.iter().filter(|&&v| v == centre).count();
    if own_count >= 3 {
        return centre;
    }
    let mut best = neighbours[0];
    let mut best_count = 0usize;
    for &v in &neighbours {
        let count = neighbours.iter().filter(|&&x| x == v).count();
        if count > best_count {
            best = v;
            best_count = count;
        }
    }
    best
}

/// Whether a biome counts as snow-enabled for the River/FrozenRiver
/// choice: the vanilla enable-snow set (PUBLIC-KNOWLEDGE MED-LOW) or a
/// table temperature at/below `SEQ_FROZEN_RIVER_TEMP_MAX`.
fn biome_enable_snow(id: i32) -> bool {
    if matches!(id, 10 | 11 | 12 | 13 | 26 | 30 | 31 | 140 | 158) {
        return true;
    }
    if (0..=255).contains(&id) {
        if let Some(info) = biome_info(BiomeId::from_raw_u8(id as u8)) {
            return info.temperature <= SEQ_FROZEN_RIVER_TEMP_MAX;
        }
    }
    false
}

/// RiverMix cell (PUBLIC-KNOWLEDGE MED, gai): a non-zero river mask
/// replaces the main biome with River (7), or Frozen River (11) when
/// the main biome is snow-enabled — except oceanic and mushroom-family
/// main biomes, which are never replaced.
fn river_mix_cell(main: i32, river: i32) -> i32 {
    if river != 0 && !is_oceanic(main) && !matches!(main, 14 | 15) {
        if biome_enable_snow(main) {
            11
        } else {
            7
        }
    } else {
        main
    }
}

/// One layer of the R1 GenLayer graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LayerKind {
    Island,
    Zoom { fuzzy: bool },
    AddIsland,
    AddSnow,
    AddMushroomIsland,
    BiomeTerrain,
    Hills,
    Shore,
    DeepOcean,
    RiverInit,
    RiverNormalise,
    RiverMix,
    Smooth,
}

#[derive(Debug, Clone, Copy)]
struct Layer {
    kind: LayerKind,
    /// Added to the world seed (`initWorldGenSeed` pattern). Stage-1
    /// candidate scheme assigned in `ChainBuilder::push` (2000-series
    /// for zooms per PUBLIC-KNOWLEDGE MED); exact vanilla constructor
    /// numbers are a LOW fit knob, golden-fit owed.
    seed_offset: i64,
    parent: Option<usize>,
    /// Second parent for RiverMix (the river branch tip); `None` else.
    river_parent: Option<usize>,
}

struct ChainBuilder {
    layers: Vec<Layer>,
    zoom_counter: i64,
    plain_counter: i64,
}

impl ChainBuilder {
    fn new() -> Self {
        Self {
            layers: Vec::new(),
            zoom_counter: 0,
            plain_counter: 0,
        }
    }

    fn push(
        &mut self,
        kind: LayerKind,
        parent: Option<usize>,
        river_parent: Option<usize>,
    ) -> usize {
        // Stage-1 offset scheme (LOW, golden-fit owed): zoom layers take
        // the 2000-series (PUBLIC-KNOWLEDGE MED, gai-constructor-seed
        // answers), Hills/Shore/DeepOcean/RiverNormalise/Smooth the
        // 1000-series, RiverInit/RiverMix 100, and the remaining layers
        // unique sequential small offsets. Vanilla constructor numbers
        // are not verified; this scheme was selected over plain
        // sequential offsets against the seed-3364116392406593341
        // Deep-Ocean spawn golden (see worldgen-r1.md).
        let seed_offset = match kind {
            LayerKind::Zoom { .. } => {
                let off = 2000 + self.zoom_counter;
                self.zoom_counter += 1;
                off
            }
            LayerKind::Hills => 1000,
            LayerKind::Shore => 1001,
            LayerKind::DeepOcean => 1002,
            LayerKind::Smooth => 1003,
            LayerKind::RiverNormalise => 1004,
            LayerKind::RiverInit | LayerKind::RiverMix => 100,
            _ => {
                self.plain_counter += 1;
                self.plain_counter
            }
        };
        self.layers.push(Layer {
            kind,
            seed_offset,
            parent,
            river_parent,
        });
        self.layers.len() - 1
    }

    fn zoom(&mut self, fuzzy: bool, parent: usize) -> usize {
        self.push(LayerKind::Zoom { fuzzy }, Some(parent), None)
    }

    fn unary(&mut self, kind: LayerKind, parent: usize) -> usize {
        self.push(kind, Some(parent), None)
    }
}

/// Build the layer sequence documented at the top of this section.
fn build_chain(large: bool) -> Vec<Layer> {
    let mut b = ChainBuilder::new();
    let island = b.push(LayerKind::Island, None, None);
    let z1 = b.zoom(true, island);
    let ai1 = b.unary(LayerKind::AddIsland, z1);
    let z2 = b.zoom(true, ai1);
    let mut cur = z2;
    for _ in 0..3 {
        cur = b.unary(LayerKind::AddIsland, cur);
    }
    cur = b.unary(LayerKind::AddSnow, cur);
    cur = b.unary(LayerKind::AddIsland, cur);
    cur = b.zoom(false, cur);
    cur = b.unary(LayerKind::AddIsland, cur);
    cur = b.unary(LayerKind::AddMushroomIsland, cur);
    cur = b.unary(LayerKind::BiomeTerrain, cur);
    cur = b.zoom(false, cur);
    if large {
        // Two extra zooms here keep Hills/Shore/DeepOcean at the same
        // absolute block scales as normal biomes while the island cell
        // is 4x wider (1024 blocks, 10 total zooms).
        cur = b.zoom(false, cur);
        cur = b.zoom(false, cur);
    }
    let hills = b.unary(LayerKind::Hills, cur);
    cur = b.zoom(false, hills);
    cur = b.zoom(false, cur);
    cur = b.unary(LayerKind::Shore, cur);
    cur = b.unary(LayerKind::DeepOcean, cur);
    cur = b.zoom(false, cur);
    cur = b.zoom(false, cur);
    cur = b.unary(LayerKind::Smooth, cur);
    // River branch off Hills (cell 16), zoomed to cell 1.
    let r0 = b.push(LayerKind::RiverInit, Some(hills), None);
    let r1 = b.zoom(true, r0);
    let r2 = b.zoom(true, r1);
    let r3 = b.zoom(false, r2);
    let r4 = b.unary(LayerKind::RiverNormalise, r3);
    let r5 = b.zoom(false, r4);
    b.push(LayerKind::RiverMix, Some(cur), Some(r5));
    b.layers
}

/// A parent rectangle being read by a child layer. `origin_*` are the
/// parent-rectangle coordinates in the parent layer's cell space.
struct ParentGrid<'a> {
    values: &'a [i32],
    width: usize,
    origin_x: i64,
    origin_z: i64,
}

impl ParentGrid<'_> {
    fn at(&self, x: i64, z: i64) -> i32 {
        let lx = usize::try_from(x - self.origin_x).unwrap_or(0);
        let lz = usize::try_from(z - self.origin_z).unwrap_or(0);
        self.values[lz * self.width + lx]
    }
}

/// Parent rectangle a zoom needs for child rectangle (x, z, w, d) in
/// 64-bit cell coordinates: origin floor-divided by 2, far edge +1 cell
/// (the magnify 2x2 group of the last child column/row).
fn zoom_parent_rect(x: i64, z: i64, w: i32, d: i32) -> (i64, i64, i32, i32) {
    let px0 = x.div_euclid(2);
    let pz0 = z.div_euclid(2);
    let pw = (x + i64::from(w.max(1) - 1)).div_euclid(2) + 1 - px0 + 1;
    let ph = (z + i64::from(d.max(1) - 1)).div_euclid(2) + 1 - pz0 + 1;
    (px0, pz0, pw as i32, ph as i32)
}

/// Value of one zoom child cell at (cx, cz) from its parent grid.
fn magnify_cell(grid: &ParentGrid<'_>, cx: i64, cz: i64, fuzzy: bool, rng: &mut JavaRandom) -> i32 {
    let gx = cx.div_euclid(2);
    let gz = cz.div_euclid(2);
    let a = grid.at(gx, gz);
    let b = grid.at(gx + 1, gz);
    let c = grid.at(gx, gz + 1);
    let d = grid.at(gx + 1, gz + 1);
    zoom_child_value(a, b, c, d, cx.rem_euclid(2), cz.rem_euclid(2), fuzzy, rng)
}

/// The R1 layer graph for one world seed. Built on demand per
/// `BiomeGrid::biome_at` call (the grid is ~35 layers; building it is
/// cheap and keeps the public `BiomeGrid` shape unchanged).
struct LayerGraph {
    world_seed: i64,
    layers: Vec<Layer>,
}

impl LayerGraph {
    fn new(world_seed: i64, large: bool) -> Self {
        Self {
            world_seed,
            layers: build_chain(large),
        }
    }

    fn final_layer(&self) -> usize {
        self.layers.len() - 1
    }

    /// Per-layer seed: `worldSeed + layerSeedOffset` (wrapping).
    fn layer_seed(&self, idx: usize) -> i64 {
        self.world_seed.wrapping_add(self.layers[idx].seed_offset)
    }

    /// Per-cell random for a layer: the vanilla `initChunkSeed` mix —
    /// own layer seed and parent layer seed each advanced one LCG step
    /// (`state * 6364136223846793005 + 1442695040888963407`), own seed
    /// additionally mixed with `x*x * MULTIPLIER`, parent seed with
    /// `z*z * MULTIPLIER`, XORed, then fed to `java.util.Random`.
    /// PUBLIC-KNOWLEDGE MED-HIGH for the constants and x*x/z*x shape
    /// (deep-research §2.2, gai); exact parent-null handling (parent
    /// seed 0 for Island) and the RiverMix parent choice are LOW.
    fn chunk_random(&self, idx: usize, x: i32, z: i32) -> JavaRandom {
        let layer = &self.layers[idx];
        let own = self.layer_seed(idx);
        let parent_seed = match layer.parent {
            Some(p) => self.layer_seed(p),
            None => 0,
        };
        let mut a = own
            .wrapping_mul(GENLAYER_LCG_MULTIPLIER)
            .wrapping_add(GENLAYER_LCG_ADDEND);
        let mut b = parent_seed
            .wrapping_mul(GENLAYER_LCG_MULTIPLIER)
            .wrapping_add(GENLAYER_LCG_ADDEND);
        let lx = i64::from(x);
        let lz = i64::from(z);
        a = a.wrapping_add(lx.wrapping_mul(lx).wrapping_mul(GENLAYER_LCG_MULTIPLIER));
        b = b.wrapping_add(lz.wrapping_mul(lz).wrapping_mul(GENLAYER_LCG_MULTIPLIER));
        JavaRandom::new(a ^ b)
    }

    /// Evaluate a rectangle of 1-cell-per-block layer values, vanilla
    /// `getInts(x, z, w, d)` shape. Neighbour layers pull a 1-cell halo
    /// from their parent; zooms pull the covering parent rectangle.
    fn get_ints(&self, idx: usize, x: i32, z: i32, w: i32, d: i32) -> Vec<i32> {
        let wu = usize::try_from(w.max(0)).unwrap_or(0);
        let du = usize::try_from(d.max(0)).unwrap_or(0);
        let mut out = vec![0i32; wu * du];
        let layer = self.layers[idx];
        let (x64, z64) = (i64::from(x), i64::from(z));
        match layer.kind {
            LayerKind::Island => {
                for zi in 0..du {
                    for xi in 0..wu {
                        let cx = wrap_coord(x64 + xi as i64);
                        let cz = wrap_coord(z64 + zi as i64);
                        let mut rng = self.chunk_random(idx, cx, cz);
                        out[zi * wu + xi] = if rng.next_int_bound(ISLAND_LAND_BOUND) == 0 {
                            FLAG_WARM_LAND
                        } else {
                            FLAG_OCEAN
                        };
                    }
                }
            }
            LayerKind::Zoom { fuzzy } => {
                let parent = layer.parent.expect("zoom layer has a parent");
                let (px0, pz0, pw, ph) = zoom_parent_rect(x64, z64, w, d);
                let pvals = self.get_ints(parent, wrap_coord(px0), wrap_coord(pz0), pw, ph);
                let grid = ParentGrid {
                    values: &pvals,
                    width: usize::try_from(pw.max(0)).unwrap_or(0),
                    origin_x: px0,
                    origin_z: pz0,
                };
                for zi in 0..du {
                    for xi in 0..wu {
                        let cx = x64 + xi as i64;
                        let cz = z64 + zi as i64;
                        let mut rng = self.chunk_random(idx, wrap_coord(cx), wrap_coord(cz));
                        out[zi * wu + xi] = magnify_cell(&grid, cx, cz, fuzzy, &mut rng);
                    }
                }
            }
            LayerKind::AddIsland
            | LayerKind::AddSnow
            | LayerKind::AddMushroomIsland
            | LayerKind::Hills
            | LayerKind::Shore
            | LayerKind::DeepOcean
            | LayerKind::RiverNormalise
            | LayerKind::Smooth => {
                let parent = layer.parent.expect("neighbour layer has a parent");
                let (hw, hd) = (wu + 2, du + 2);
                let hvals = self.get_ints(
                    parent,
                    wrap_coord(x64 - 1),
                    wrap_coord(z64 - 1),
                    hw as i32,
                    hd as i32,
                );
                let grid = ParentGrid {
                    values: &hvals,
                    width: hw,
                    origin_x: x64 - 1,
                    origin_z: z64 - 1,
                };
                for zi in 0..du {
                    for xi in 0..wu {
                        let cx = x64 + xi as i64;
                        let cz = z64 + zi as i64;
                        let centre = grid.at(cx, cz);
                        let n = grid.at(cx, cz - 1);
                        let s = grid.at(cx, cz + 1);
                        let e = grid.at(cx + 1, cz);
                        let west = grid.at(cx - 1, cz);
                        out[zi * wu + xi] = match layer.kind {
                            LayerKind::AddIsland => {
                                let mut rng =
                                    self.chunk_random(idx, wrap_coord(cx), wrap_coord(cz));
                                add_island_cell(
                                    centre,
                                    grid.at(cx - 1, cz - 1),
                                    grid.at(cx + 1, cz - 1),
                                    grid.at(cx - 1, cz + 1),
                                    grid.at(cx + 1, cz + 1),
                                    &mut rng,
                                )
                            }
                            LayerKind::AddSnow => {
                                let mut rng =
                                    self.chunk_random(idx, wrap_coord(cx), wrap_coord(cz));
                                add_snow_cell(centre, n, s, e, west, &mut rng)
                            }
                            LayerKind::AddMushroomIsland => {
                                let mut rng =
                                    self.chunk_random(idx, wrap_coord(cx), wrap_coord(cz));
                                add_mushroom_cell(centre, n, s, e, west, &mut rng)
                            }
                            LayerKind::Hills => {
                                let mut rng =
                                    self.chunk_random(idx, wrap_coord(cx), wrap_coord(cz));
                                hills_cell(centre, n, s, e, west, &mut rng)
                            }
                            LayerKind::Shore => shore_cell(centre, n, s, e, west),
                            LayerKind::DeepOcean => deep_ocean_cell(centre, n, s, e, west),
                            LayerKind::RiverNormalise => {
                                river_normalise_cell(centre, n, s, e, west)
                            }
                            _ => smooth_cell(centre, n, s, e, west),
                        };
                    }
                }
            }
            LayerKind::BiomeTerrain => {
                let parent = layer.parent.expect("biome terrain layer has a parent");
                let pvals = self.get_ints(parent, x, z, w, d);
                for zi in 0..du {
                    for xi in 0..wu {
                        let cx = wrap_coord(x64 + xi as i64);
                        let cz = wrap_coord(z64 + zi as i64);
                        let mut rng = self.chunk_random(idx, cx, cz);
                        out[zi * wu + xi] = biome_terrain_cell(pvals[zi * wu + xi], &mut rng);
                    }
                }
            }
            LayerKind::RiverInit => {
                // Sparse seed layer: parent values are intentionally not
                // evaluated (the parent seed still enters chunk_random).
                for zi in 0..du {
                    for xi in 0..wu {
                        let cx = wrap_coord(x64 + xi as i64);
                        let cz = wrap_coord(z64 + zi as i64);
                        let mut rng = self.chunk_random(idx, cx, cz);
                        out[zi * wu + xi] = if rng.next_int_bound(RIVER_INIT_BOUND) == 0 {
                            1
                        } else {
                            0
                        };
                    }
                }
            }
            LayerKind::RiverMix => {
                let main_parent = layer.parent.expect("river mix has a main parent");
                let river_parent = layer.river_parent.expect("river mix has a river parent");
                let main_vals = self.get_ints(main_parent, x, z, w, d);
                let river_vals = self.get_ints(river_parent, x, z, w, d);
                for (slot, (m, r)) in out.iter_mut().zip(main_vals.iter().zip(river_vals.iter())) {
                    *slot = river_mix_cell(*m, *r);
                }
            }
        }
        out
    }
}

/// Count Zoom layers on the parent chain ending at `tip` (RiverMix
/// follows its main parent). Used by tests/docs for the 8/10 accounting.
#[allow(dead_code)] // stage-mask harness helper used by tests
fn count_parent_chain_zooms(graph: &LayerGraph, tip: usize) -> usize {
    let mut count = 0usize;
    let mut cur = Some(tip);
    while let Some(idx) = cur {
        let layer = &graph.layers[idx];
        if matches!(layer.kind, LayerKind::Zoom { .. }) {
            count += 1;
        }
        cur = layer.parent;
    }
    count
}

/// A seeded biome grid. `large` selects large biomes (continent cells
/// x4 linear, two extra main-chain zooms; candidate scaling,
/// PUBLIC-KNOWLEDGE MED — vanilla adjusts the zoom count, exact form
/// golden-fit). Public shape is unchanged from the pre-R1 candidate so
/// `terrain.rs` and other callers compile unmodified:
/// `BiomeGrid::new(seed, large)` + `biome_at(x, z) -> BiomeId`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BiomeGrid {
    pub seed: i64,
    pub large: bool,
}

impl BiomeGrid {
    pub const fn new(seed: i64, large: bool) -> Self {
        Self { seed, large }
    }

    #[allow(dead_code)] // stage-mask harness accessor (tests/docs), not hot path
    fn continent_cell(&self) -> i32 {
        if self.large {
            SEQ_CONTINENT_CELL_NORMAL * SEQ_CONTINENT_CELL_LARGE_FACTOR
        } else {
            SEQ_CONTINENT_CELL_NORMAL
        }
    }

    #[allow(dead_code)] // stage-mask harness accessor, cross-checked against the built chain in tests
    fn zoom_count(&self) -> usize {
        if self.large {
            SEQ_ZOOM_COUNT_LARGE
        } else {
            SEQ_ZOOM_COUNT_NORMAL
        }
    }

    /// Biome ID at block coordinates `(x, z)` (floor-cell semantics for
    /// negatives via euclid division; never panics, deterministic in
    /// `(seed, large, x, z)`). Always returns a registered biome.
    pub fn biome_at(&self, x: i32, z: i32) -> BiomeId {
        let graph = LayerGraph::new(self.seed, self.large);
        let values = graph.get_ints(graph.final_layer(), x, z, 1, 1);
        let logical = values[0].clamp(0, 255);
        BiomeId::from_raw_u8(logical as u8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bid(raw: u8) -> BiomeId {
        BiomeId::from_raw_u8(raw)
    }

    const EXPECTED_IDS: [u8; 61] = [
        0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24,
        25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 129, 130, 131, 132, 133, 134,
        140, 149, 151, 155, 156, 157, 158, 160, 161, 162, 163, 164, 165, 166, 167,
    ];

    #[test]
    fn biome_at_deterministic_repeat() {
        let g = BiomeGrid::new(42, false);
        let g2 = BiomeGrid::new(42, false);
        for (x, z) in [
            (0, 0),
            (1, 1),
            (-1, -1),
            (100, -250),
            (-9999, 12345),
            (30_000_000, -30_000_000),
            (i32::MAX, i32::MIN),
            (i32::MIN, i32::MAX),
        ] {
            assert_eq!(g.biome_at(x, z), g.biome_at(x, z), "repeat {x},{z}");
            assert_eq!(g.biome_at(x, z), g2.biome_at(x, z), "same seed {x},{z}");
            assert!(
                biome_info(g.biome_at(x, z)).is_some(),
                "registered biome at {x},{z}"
            );
        }
    }

    #[test]
    fn negative_coords_no_panic_and_valid() {
        let g = BiomeGrid::new(-1, false);
        for x in (-512..0).step_by(37) {
            for z in (-512..0).step_by(41) {
                let b = g.biome_at(x, z);
                assert!(biome_info(b).is_some(), "valid biome at {x},{z}");
            }
        }
        let large = BiomeGrid::new(i64::MIN, true);
        for (x, z) in [(-1, -1), (-256, -256), (-1025, 7), (7, -1025)] {
            assert!(biome_info(large.biome_at(x, z)).is_some());
        }
    }

    #[test]
    fn village_biome_exact_set() {
        // Exactly {1, 2, 35} true over the whole table; mutants (129),
        // hills (17) and plateau (36) explicitly false.
        let true_ids: Vec<u8> = BIOME_TABLE
            .iter()
            .map(|(id, _)| *id)
            .filter(|&id| is_village_biome(bid(id)))
            .collect();
        assert_eq!(true_ids, vec![1, 2, 35]);
        for raw in [129u8, 17, 36, 0, 24, 140, 3, 5, 12, 35] {
            assert_eq!(
                is_village_biome(bid(raw)),
                raw == 35,
                "village check for {raw}"
            );
        }
        assert!(!is_village_biome(bid(129)));
        assert!(!is_village_biome(bid(17)));
        assert!(!is_village_biome(bid(36)));
    }

    #[test]
    fn info_table_len_61_unique_and_spot_values() {
        assert_eq!(BIOME_TABLE.len(), 61);
        let mut ids: Vec<u8> = BIOME_TABLE.iter().map(|(id, _)| *id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 61, "ids unique");
        assert_eq!(ids.as_slice(), EXPECTED_IDS.as_slice());
        // Lookup agrees with the table and rejects unregistered IDs.
        for (raw, entry) in BIOME_TABLE {
            assert_eq!(biome_info(bid(raw)), Some(entry), "lookup {raw}");
        }
        assert_eq!(biome_info(bid(40)), None);
        assert_eq!(biome_info(bid(128)), None);
        assert_eq!(biome_info(bid(255)), None);

        let plains = biome_info(bid(1)).unwrap();
        assert_eq!(plains.name, "Plains");
        assert_eq!(plains.top_block, GRASS);
        assert_eq!(plains.filler_block, DIRT);

        let desert = biome_info(bid(2)).unwrap();
        assert_eq!(desert.top_block, SAND);
        assert_eq!(desert.filler_block, SANDSTONE);
        assert_eq!(desert.temperature, 2.0);

        let mushroom = biome_info(bid(14)).unwrap();
        assert_eq!(mushroom.top_block, MYCELIUM);
        assert_eq!(mushroom.filler_block, DIRT);

        let mesa = biome_info(bid(37)).unwrap();
        assert_eq!(mesa.top_block, RED_SAND);
        assert_eq!(mesa.filler_block, STAINED_HARDENED_CLAY);

        // Agent 11 correction: Jungle temperature is 0.95, not 1.2.
        assert_eq!(biome_info(bid(21)).unwrap().temperature, 0.95);
        assert_eq!(biome_info(bid(23)).unwrap().name, "Jungle Edge");
        assert_eq!(biome_info(bid(24)).unwrap().name, "Deep Ocean");
        assert_eq!(biome_info(bid(140)).unwrap().name, "Ice Spikes");
        assert_eq!(biome_info(bid(35)).unwrap().name, "Savanna");
    }

    #[test]
    fn large_biomes_changes_some_coords() {
        let normal = BiomeGrid::new(12345, false);
        let large = BiomeGrid::new(12345, true);
        let mut total = 0usize;
        let mut differing = 0usize;
        for x in (-512..=512).step_by(23) {
            for z in (-512..=512).step_by(23) {
                total += 1;
                if normal.biome_at(x, z) != large.biome_at(x, z) {
                    differing += 1;
                }
            }
        }
        assert!(total > 0);
        assert!(
            differing > 0,
            "large-biome flag must change at least some coords ({differing}/{total})"
        );
    }

    #[test]
    fn biome_distribution_sanity() {
        // Statistical sanity only (the pipeline constants are UNVERIFIED):
        // a decent scan must visit many biomes, including ocean/beach/river.
        let g = BiomeGrid::new(42, false);
        let mut seen = [false; 256];
        let (mut ocean, mut beach, mut river) = (0usize, 0usize, 0usize);
        for x in (-650..=650).step_by(13) {
            for z in (-650..=650).step_by(13) {
                let raw = g.biome_at(x, z).to_raw_u8();
                seen[raw as usize] = true;
                match raw {
                    0 | 24 => ocean += 1,
                    16 | 25 | 26 => beach += 1,
                    7 | 11 => river += 1,
                    _ => {}
                }
            }
        }
        let distinct = seen.iter().filter(|&&s| s).count();
        assert!(distinct >= 12, "distinct biomes in scan: {distinct}");
        assert!(ocean > 0, "ocean/deep ocean present");
        assert!(beach > 0, "beach present");
        assert!(river > 0, "river present");
    }

    // --- R1 stage-1 harness tests (worldgen-r1.md) -------------------------

    #[test]
    fn spawn_seed_is_deep_ocean_majority() {
        // R0-lite stage-mask gate (deep-research §7 stage 1): the parent
        // SEEDCHECK golden for seed 3364116392406593341 has a uniform
        // Deep Ocean spawn area. Assert DeepOcean dominance in a
        // radius-16 sample around (0, 0) and a registered biome at every
        // sample (the vanilla biome-ID set is exactly the 61-entry table).
        let g = BiomeGrid::new(3364116392406593341, false);
        let (mut deep, mut total) = (0usize, 0usize);
        for x in -16..=16 {
            for z in -16..=16 {
                total += 1;
                let b = g.biome_at(x, z);
                assert!(
                    biome_info(b).is_some(),
                    "registered biome at ({x},{z}): {b:?}"
                );
                if b == bid(24) {
                    deep += 1;
                }
            }
        }
        assert_eq!(
            g.biome_at(0, 0),
            bid(24),
            "centre of spawn sample must be Deep Ocean"
        );
        assert!(
            deep * 2 > total,
            "Deep Ocean must dominate the radius-16 spawn sample: {deep}/{total}"
        );
    }

    #[test]
    fn same_seed_identical_and_different_seed_differs() {
        let a = BiomeGrid::new(3364116392406593341, false);
        let b = BiomeGrid::new(3364116392406593341, false);
        let other = BiomeGrid::new(3364116392406593342, false);
        let (mut total, mut differing) = (0usize, 0usize);
        for x in (-300..=300).step_by(17) {
            for z in (-300..=300).step_by(19) {
                total += 1;
                assert_eq!(a.biome_at(x, z), b.biome_at(x, z), "same seed at ({x},{z})");
                if a.biome_at(x, z) != other.biome_at(x, z) {
                    differing += 1;
                }
            }
        }
        assert!(total > 0);
        assert!(
            differing > 0,
            "adjacent seed must change some cells ({differing}/{total})"
        );
    }

    #[test]
    fn zoom_magnify_preserves_parent_at_even_corners() {
        // Vanilla magnify property: the (even, even) child of a 2x2
        // parent group always copies the group's origin parent cell, in
        // both fuzzy and normal mode, for every parent cell.
        let parent: Vec<i32> = (0..25).map(|i| 100 + i).collect(); // 5x5
        let grid = ParentGrid {
            values: &parent,
            width: 5,
            origin_x: 0,
            origin_z: 0,
        };
        for fuzzy in [true, false] {
            for seed in [1i64, 42, -7] {
                let mut rng = JavaRandom::new(seed);
                for pj in 0..4i64 {
                    for pi in 0..4i64 {
                        let v = magnify_cell(&grid, 2 * pi, 2 * pj, fuzzy, &mut rng);
                        assert_eq!(
                            v,
                            parent[(pj * 5 + pi) as usize],
                            "corner ({pi},{pj}) fuzzy={fuzzy} seed={seed}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn zoom_child_value_membership_and_constant_parent() {
        // Constant parent groups stay constant in every quadrant/mode;
        // edge quadrants only ever choose between the two candidate
        // parent values; (1,1) chooses among all four.
        for fuzzy in [true, false] {
            let mut rng = JavaRandom::new(99);
            for (qx, qz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                for _ in 0..16 {
                    assert_eq!(zoom_child_value(5, 5, 5, 5, qx, qz, fuzzy, &mut rng), 5);
                }
            }
            for _ in 0..64 {
                assert!(matches!(
                    zoom_child_value(1, 2, 3, 4, 1, 0, fuzzy, &mut rng),
                    1 | 2
                ));
                assert!(matches!(
                    zoom_child_value(1, 2, 3, 4, 0, 1, fuzzy, &mut rng),
                    1 | 3
                ));
                assert!(matches!(
                    zoom_child_value(1, 2, 3, 4, 1, 1, fuzzy, &mut rng),
                    1..=4
                ));
                assert_eq!(zoom_child_value(1, 2, 3, 4, 0, 0, fuzzy, &mut rng), 1);
            }
        }
    }

    #[test]
    fn layer_chain_structure_and_zoom_counts() {
        for large in [false, true] {
            let graph = LayerGraph::new(42, large);
            assert_eq!(graph.layers[0].kind, LayerKind::Island);
            assert_eq!(graph.layers[graph.final_layer()].kind, LayerKind::RiverMix);
            let expected_zooms = if large {
                SEQ_ZOOM_COUNT_LARGE
            } else {
                SEQ_ZOOM_COUNT_NORMAL
            };
            assert_eq!(
                count_parent_chain_zooms(&graph, graph.final_layer()),
                expected_zooms,
                "main-chain zoom count large={large}"
            );
            let grid = BiomeGrid::new(42, large);
            assert_eq!(grid.zoom_count(), expected_zooms);
            assert_eq!(grid.continent_cell(), if large { 1024 } else { 256 });
            // Builder order is topological: biome IDs are born at
            // BiomeTerrain, before Hills/Shore/DeepOcean/RiverMix.
            let pos = |kind: LayerKind| {
                graph
                    .layers
                    .iter()
                    .position(|l| l.kind == kind)
                    .expect("layer kind present")
            };
            assert!(pos(LayerKind::BiomeTerrain) < pos(LayerKind::Hills));
            assert!(pos(LayerKind::Hills) < pos(LayerKind::Shore));
            assert!(pos(LayerKind::Shore) < pos(LayerKind::DeepOcean));
            assert!(pos(LayerKind::DeepOcean) < pos(LayerKind::RiverMix));
            assert!(pos(LayerKind::Island) < pos(LayerKind::BiomeTerrain));
            assert!(pos(LayerKind::RiverInit) < pos(LayerKind::RiverMix));
        }
    }

    #[test]
    fn island_and_flag_stages_carry_flags_only() {
        // Stage-mask invariants: before BiomeTerrain only flag values
        // 0..=5 exist; BiomeTerrain output is registered biome IDs only.
        let graph = LayerGraph::new(42, false);
        let island = graph.get_ints(0, -3, -3, 7, 7);
        assert!(
            island
                .iter()
                .all(|&v| v == FLAG_OCEAN || v == FLAG_WARM_LAND),
            "island layer is flags only: {island:?}"
        );
        let bt = graph
            .layers
            .iter()
            .position(|l| l.kind == LayerKind::BiomeTerrain)
            .expect("biome terrain layer");
        let bt_parent = graph.layers[bt].parent.expect("biome terrain parent");
        let flags = graph.get_ints(bt_parent, -2, -2, 5, 5);
        assert!(
            flags.iter().all(|&v| (0..=5).contains(&v)),
            "pre-biome values are flags 0..=5: {flags:?}"
        );
        let born = graph.get_ints(bt, -2, -2, 5, 5);
        assert!(
            born.iter()
                .all(|&v| biome_info(BiomeId::from_raw_u8(v as u8)).is_some()),
            "biome terrain output is registered ids: {born:?}"
        );
    }

    #[test]
    fn genlayer_chunk_random_is_deterministic_and_bounded() {
        // Pin the documented LCG constants and per-cell seeding behaviour.
        assert_eq!(GENLAYER_LCG_MULTIPLIER, 6364136223846793005);
        assert_eq!(GENLAYER_LCG_ADDEND, 1442695040888963407);
        let graph = LayerGraph::new(3364116392406593341, false);
        let draw5 = |x: i32, z: i32| -> Vec<i32> {
            let mut rng = graph.chunk_random(0, x, z);
            (0..5).map(|_| rng.next_int()).collect()
        };
        assert_eq!(draw5(5, -3), draw5(5, -3), "same cell, same stream");
        assert_ne!(draw5(5, -3), draw5(6, -3), "neighbouring cell differs");
        assert_ne!(draw5(5, -3), draw5(5, -2), "neighbouring cell differs");
        let mut rng = graph.chunk_random(0, 1, 2);
        for bound in [2, 3, 4, 5, 6, 10, 50, 100] {
            for _ in 0..16 {
                let v = rng.next_int_bound(bound);
                assert!((0..bound).contains(&v), "bound {bound}: {v}");
            }
        }
    }

    #[test]
    fn deep_ocean_shore_and_river_mix_cell_rules() {
        // DeepOcean: only all-ocean neighbourhoods convert.
        assert_eq!(deep_ocean_cell(0, 0, 0, 0, 0), 24);
        assert_eq!(deep_ocean_cell(0, 1, 0, 0, 0), 0);
        assert_eq!(deep_ocean_cell(1, 0, 0, 0, 0), 1);
        // Shore mappings.
        assert_eq!(shore_cell(1, 0, 1, 1, 1), 16); // Plains -> Beach
        assert_eq!(shore_cell(3, 0, 3, 3, 3), 25); // Extreme Hills -> Stone Beach
        assert_eq!(shore_cell(14, 0, 14, 14, 14), 15); // Mushroom -> shore
        assert_eq!(shore_cell(12, 0, 12, 12, 12), 26); // Ice Plains -> Cold Beach
        assert_eq!(shore_cell(0, 1, 1, 1, 1), 0); // ocean stays ocean
                                                  // RiverMix exclusions and frozen choice.
        assert_eq!(river_mix_cell(1, 3), 7); // Plains -> River
        assert_eq!(river_mix_cell(12, 3), 11); // Ice Plains -> Frozen River
        assert_eq!(river_mix_cell(30, 3), 11); // Cold Taiga -> Frozen River
        assert_eq!(river_mix_cell(0, 3), 0); // ocean excluded
        assert_eq!(river_mix_cell(24, 3), 24); // deep ocean excluded
        assert_eq!(river_mix_cell(14, 3), 14); // mushroom excluded
        assert_eq!(river_mix_cell(4, 0), 4); // no river mask: unchanged
    }
}
