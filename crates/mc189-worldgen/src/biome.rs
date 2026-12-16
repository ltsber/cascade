//! GenLayer-style biome grid for 1.8.9.
//!
//! Implements the vanilla 1.8.9 layer graph exactly as constructed
//! by `GenLayer.initializeAllBiomeGenerators` (MCP 1.8.9 decompiled
//! sources): literal per-layer seed arguments transformed by three
//! LCG rounds into base seeds, mixed with the world seed by three
//! further LCG rounds, and per-cell draws through `initChunkSeed`
//! with `nextInt(bound) = (chunkSeed >> 24) % bound`. Layers are
//! evaluated as vanilla `getInts(x, z, w, d)` rectangles. The tip
//! (returned by `biome_at`) is the VoronoiZoom layer, which is the
//! layer stored chunk biome bytes are generated from
//! (`WorldChunkManager.loadBlockGeneratorData`).
//!
//! The 61-biome ID table below is complete (IDs, names, village set
//! {Plains 1, Desert 2, Savanna 35}). `temperature`/`rainfall` are
//! wiki/source-memory values, and `base_height`/`height_variation`
//! carry per-category defaults; those fields are height-fitting
//! data, not part of the layer graph. `top_block`/`filler_block`
//! are the vanilla constructor top/filler blockstates; surface
//! overlays (snow layer, underwater gravel/sand/clay, mesa bands)
//! are terrain generation behaviour, not these fields.

use mc189_core::{BiomeId, BlockId, BlockState};

// ---------------------------------------------------------------------------
// GenLayer constants.
// ---------------------------------------------------------------------------

/// Island-cell size in blocks, normal biomes: the island cell is
/// 1024 RiverMix cells, and a RiverMix cell is 4 blocks (the final
/// VoronoiZoom samples RiverMix at one cell per 4 blocks).
const SEQ_CONTINENT_CELL_NORMAL: i32 = 4096;
/// Large-biome continent cell factor (x4 linear).
const SEQ_CONTINENT_CELL_LARGE_FACTOR: i32 = 4;
/// Zoom layers on the main (RiverMix parent) chain: 10 for normal
/// biomes (2^10 = 1024 RiverMix cells per island cell), 12 for
/// large biomes (2^12 = 4096).
const SEQ_ZOOM_COUNT_NORMAL: usize = 10;
const SEQ_ZOOM_COUNT_LARGE: usize = 12;

/// GenLayer LCG multiplier: `6364136223846793005`.
const GENLAYER_LCG_MULTIPLIER: i64 = 6364136223846793005;
/// GenLayer LCG addend: `1442695040888963407`.
const GENLAYER_LCG_ADDEND: i64 = 1442695040888963407;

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
/// (parent + 128, corrected table).
///
/// Confidence: names village set and mutant set are as sourced as the
/// repo allows; temperature/rainfall MEDIUM (wiki/source memory);
/// base_height/height_variation MEDIUM with per-category defaults
/// (Ocean -1.0/0.1, DeepOcean -1.8/0.1 candidate, River -0.5/0.0,
/// Beach 0.0/0.025, Plains-ish 0.125/0.05, Forest/Taiga/Jungle/Savanna
/// family 0.1/0.1, Hills/Extreme/Plateau 0.45/0.5, Swamp -0.1/0.1,
/// MushroomIsland 0.9/1.0 candidate); golden-fit.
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
    // Hell = Nether (the wiki style name; registered "Hell").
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
    // tables vs 0.3 in source-derived tables);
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
/// unregistered IDs (consumers fall back to Ocean; this
/// function itself never substitutes a value).
pub fn biome_info(id: BiomeId) -> Option<BiomeInfo> {
    let raw = id.to_raw_u8();
    BIOME_TABLE
        .iter()
        .find(|(bid, _)| *bid == raw)
        .map(|(_, info)| *info)
}

/// Village-eligible biomes in 1.8.9 are exactly Plains (1), Desert (2)
/// and Savanna (35) — not hills/plateau/taiga/snow/mutant variants.
/// Mutants such as Sunflower Plains (129) do NOT qualify.
pub const fn is_village_biome(id: BiomeId) -> bool {
    matches!(id.to_raw_u8(), 1 | 2 | 35)
}

// ---------------------------------------------------------------------------
// GenLayer pipeline: the exact 1.8.9 layer graph.
//
// Chain construction follows `GenLayer.initializeAllBiomeGenerators`
// (MCP 1.8.9 decompiled sources): each layer is constructed with a
// literal seed argument, transformed into a base seed by three LCG
// rounds in the GenLayer constructor, then mixed with the world seed
// by three more LCG rounds in `initWorldGenSeed`. Per-cell draws use
// `initChunkSeed(x, z)` (four LCG rounds adding x, z, x, z) and
// `nextInt(bound)` = `(chunkSeed >> 24) % bound` (negative remainder
// adjusted), advancing chunkSeed by one LCG round plus the layer's
// worldGenSeed after every draw. There is no `java.util.Random`
// anywhere in the biome layers.
//
// Order (seed argument in parentheses), normal biomes:
//   Island(1) -> FuzzyZoom(2000) -> AddIsland(1) -> Zoom(2001) ->
//   AddIsland(2) -> AddIsland(50) -> AddIsland(70) ->
//   RemoveTooMuchOcean(2) -> AddSnow(2) -> AddIsland(3) ->
//   Edge COOL_WARM(2) -> Edge HEAT_ICE(2) -> Edge SPECIAL(3) ->
//   Zoom(2002) -> Zoom(2003) -> AddIsland(4) -> AddMushroomIsland(5) ->
//   DeepOcean(4)  [this early DeepOcean writes biome 24]
//   -> Biome(200) [biome IDs born here; SPECIAL tags in bits 8..11
//      select mesa/jungle/mega-taiga variants]
//   -> Zoom magnify(1000, x2) -> BiomeEdge(1000) -> Hills(1000)
//      (second parent: magnify 1000 x2 of RiverInit(100)) ->
//   RareBiome(1001) -> for k in 0..4 { Zoom(1000+k); if k==0
//      AddIsland(3); if k==1 Shore(1000) } -> Smooth(1000) ->
//   RiverMix(100) (second parent: Smooth(1000) over River(1) over
//      magnify(1000, x2) then magnify(1000, x4) of RiverInit(100)) ->
//   VoronoiZoom(10)
// Large biomes run the final zoom loop 6 times instead of 4 (the
// river magnify count stays 4). Stored chunk biome bytes are the
// VoronoiZoom output at block coordinates
// (`WorldChunkManager.loadBlockGeneratorData` -> biomeIndexLayer),
// so `biome_at` evaluates the VoronoiZoom tip. The VoronoiZoom
// samples RiverMix at one cell per 4 blocks and picks, per block,
// the nearest of four jittered cell centres.
// ---------------------------------------------------------------------------

/// Whether a value denotes an oceanic biome: Ocean (0), Frozen Ocean
/// (10) or Deep Ocean (24).
fn is_oceanic(v: i32) -> bool {
    matches!(v, 0 | 10 | 24)
}

/// Underlying biome class for equality tests. Mutant biomes
/// (parent + 128) report their parent biome's class in vanilla.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BiomeClass {
    Ocean,
    Plains,
    Desert,
    Hills,
    Forest,
    Taiga,
    Swamp,
    River,
    Snow,
    Mushroom,
    Beach,
    Jungle,
    StoneBeach,
    Savanna,
    Mesa,
    Hell,
    Sky,
}

fn biome_class(v: i32) -> Option<BiomeClass> {
    Some(match v {
        0 | 10 | 24 => BiomeClass::Ocean,
        1 | 129 => BiomeClass::Plains,
        2 | 17 | 130 => BiomeClass::Desert,
        3 | 20 | 34 | 131 | 162 => BiomeClass::Hills,
        4 | 18 | 27 | 28 | 29 | 132 | 155 | 156 | 157 => BiomeClass::Forest,
        5 | 19 | 30 | 31 | 32 | 33 | 133 | 158 | 160 | 161 => BiomeClass::Taiga,
        6 | 134 => BiomeClass::Swamp,
        7 | 11 => BiomeClass::River,
        12 | 13 | 140 => BiomeClass::Snow,
        14 | 15 => BiomeClass::Mushroom,
        16 | 26 => BiomeClass::Beach,
        21 | 22 | 23 | 149 | 151 => BiomeClass::Jungle,
        25 => BiomeClass::StoneBeach,
        35 | 36 | 163 | 164 => BiomeClass::Savanna,
        37 | 38 | 39 | 165 | 166 | 167 => BiomeClass::Mesa,
        8 => BiomeClass::Hell,
        9 => BiomeClass::Sky,
        _ => return None,
    })
}

fn is_registered(v: i32) -> bool {
    (0..=255).contains(&v) && biome_info(BiomeId::from_raw_u8(v as u8)).is_some()
}

/// Vanilla `biomesEqualOrMesaPlateau(a, b)`: equal IDs, or equal
/// biome class, with the mesa-plateau pair (38, 39) special-cased on
/// the first argument only.
fn equal_or_mesa_plateau(a: i32, b: i32) -> bool {
    if a == b {
        return true;
    }
    if matches!(a, 38 | 39) {
        matches!(b, 38 | 39)
    } else {
        matches!(
            (biome_class(a), biome_class(b)),
            (Some(x), Some(y)) if x == y
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TempCategory {
    Cold,
    Medium,
    Warm,
}

fn temp_category(v: i32) -> Option<TempCategory> {
    if !is_registered(v) {
        return None;
    }
    let t = biome_info(BiomeId::from_raw_u8(v as u8))?.temperature;
    Some(if t < 0.2 {
        TempCategory::Cold
    } else if t < 1.0 {
        TempCategory::Medium
    } else {
        TempCategory::Warm
    })
}

/// Biomes with snow enabled (`setEnableSnow`, inherited by mutants).
fn biome_is_snowy(v: i32) -> bool {
    matches!(v, 10 | 11 | 12 | 13 | 26 | 30 | 31 | 140 | 158)
}

fn biome_is_jungle_class(v: i32) -> bool {
    biome_class(v) == Some(BiomeClass::Jungle)
}

/// Actual `BiomeGenMesa` instances; mutants are a different class.
fn biome_is_mesa_instance(v: i32) -> bool {
    matches!(v, 37..=39)
}

/// One LCG round: `s * (s * MULTIPLIER + ADDEND)`.
fn lcg_round(s: i64) -> i64 {
    s.wrapping_mul(
        s.wrapping_mul(GENLAYER_LCG_MULTIPLIER)
            .wrapping_add(GENLAYER_LCG_ADDEND),
    )
}

/// Constructor seed transform: three rounds of `s = round(s) + arg`.
fn transform_base_seed(arg: i64) -> i64 {
    let mut s = arg;
    for _ in 0..3 {
        s = lcg_round(s).wrapping_add(arg);
    }
    s
}

/// `initWorldGenSeed`: three rounds of `s = round(s) + baseSeed`
/// starting from the world seed.
fn transform_world_seed(seed: i64, base_seed: i64) -> i64 {
    let mut s = seed;
    for _ in 0..3 {
        s = lcg_round(s).wrapping_add(base_seed);
    }
    s
}

/// Per-cell GenLayer random state (`initChunkSeed` / `nextInt`).
struct GenRng {
    chunk_seed: i64,
    world_gen_seed: i64,
}

impl GenRng {
    fn new(world_gen_seed: i64) -> Self {
        Self {
            chunk_seed: 0,
            world_gen_seed,
        }
    }

    fn init_chunk_seed(&mut self, x: i32, z: i32) {
        let mut s = self.world_gen_seed;
        for v in [i64::from(x), i64::from(z), i64::from(x), i64::from(z)] {
            s = lcg_round(s).wrapping_add(v);
        }
        self.chunk_seed = s;
    }

    fn next_int(&mut self, bound: i32) -> i32 {
        let mut i = ((self.chunk_seed >> 24) % i64::from(bound)) as i32;
        if i < 0 {
            i += bound;
        }
        self.chunk_seed = lcg_round(self.chunk_seed).wrapping_add(self.world_gen_seed);
        i
    }

    fn select_random(&mut self, vals: &[i32]) -> i32 {
        vals[self.next_int(vals.len() as i32) as usize]
    }

    /// Vanilla `selectModeOrRandom(a, b, c, d)`: a matching pair
    /// wins without a draw; otherwise a uniform pick of the four.
    /// Two disjoint matching pairs match no branch and also draw.
    fn select_mode_or_random(&mut self, a: i32, b: i32, c: i32, d: i32) -> i32 {
        if b == c && b == d {
            b
        } else if (a == b && a == c)
            || (a == b && a == d)
            || (a == c && a == d)
            || (a == b && c != d)
            || (a == c && b != d)
            || (a == d && b != c)
        {
            a
        } else if (b == c && a != d) || (b == d && a != c) {
            b
        } else if c == d && a != b {
            c
        } else {
            self.select_random(&[a, b, c, d])
        }
    }
}

/// One layer of the GenLayer graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LayerKind {
    Island,
    Zoom { fuzzy: bool },
    AddIsland,
    RemoveTooMuchOcean,
    AddSnow,
    EdgeCoolWarm,
    EdgeHeatIce,
    EdgeSpecial,
    AddMushroomIsland,
    DeepOcean,
    RiverInit,
    Biome,
    BiomeEdge,
    Hills,
    River,
    RareBiome,
    Shore,
    Smooth,
    RiverMix,
    VoronoiZoom,
}

#[derive(Debug, Clone, Copy)]
struct Layer {
    kind: LayerKind,
    /// Literal constructor argument in the vanilla chain.
    #[allow(dead_code)]
    seed_arg: i64,
    #[allow(dead_code)]
    base_seed: i64,
    world_gen_seed: i64,
    parent: Option<usize>,
    /// Second parent: Hills (river-init branch) and RiverMix (river
    /// smooth branch) only.
    second_parent: Option<usize>,
}

fn add_layer(
    layers: &mut Vec<Layer>,
    world_seed: i64,
    kind: LayerKind,
    seed_arg: i64,
    parent: Option<usize>,
    second_parent: Option<usize>,
) -> usize {
    let base_seed = transform_base_seed(seed_arg);
    layers.push(Layer {
        kind,
        seed_arg,
        base_seed,
        world_gen_seed: transform_world_seed(world_seed, base_seed),
        parent,
        second_parent,
    });
    layers.len() - 1
}

fn magnify(
    layers: &mut Vec<Layer>,
    world_seed: i64,
    seed_arg: i64,
    parent: usize,
    count: usize,
) -> usize {
    let mut cur = parent;
    for i in 0..count {
        cur = add_layer(
            layers,
            world_seed,
            LayerKind::Zoom { fuzzy: false },
            seed_arg + i as i64,
            Some(cur),
            None,
        );
    }
    cur
}

/// Build the layer sequence documented at the top of this section.
fn build_chain(world_seed: i64, large: bool) -> Vec<Layer> {
    let mut layers: Vec<Layer> = Vec::new();
    let island = add_layer(&mut layers, world_seed, LayerKind::Island, 1, None, None);
    let fuzzy = add_layer(
        &mut layers,
        world_seed,
        LayerKind::Zoom { fuzzy: true },
        2000,
        Some(island),
        None,
    );
    let a1 = add_layer(
        &mut layers,
        world_seed,
        LayerKind::AddIsland,
        1,
        Some(fuzzy),
        None,
    );
    let z2001 = add_layer(
        &mut layers,
        world_seed,
        LayerKind::Zoom { fuzzy: false },
        2001,
        Some(a1),
        None,
    );
    let a2 = add_layer(
        &mut layers,
        world_seed,
        LayerKind::AddIsland,
        2,
        Some(z2001),
        None,
    );
    let a50 = add_layer(
        &mut layers,
        world_seed,
        LayerKind::AddIsland,
        50,
        Some(a2),
        None,
    );
    let a70 = add_layer(
        &mut layers,
        world_seed,
        LayerKind::AddIsland,
        70,
        Some(a50),
        None,
    );
    let rmto = add_layer(
        &mut layers,
        world_seed,
        LayerKind::RemoveTooMuchOcean,
        2,
        Some(a70),
        None,
    );
    let addsnow = add_layer(
        &mut layers,
        world_seed,
        LayerKind::AddSnow,
        2,
        Some(rmto),
        None,
    );
    let a3 = add_layer(
        &mut layers,
        world_seed,
        LayerKind::AddIsland,
        3,
        Some(addsnow),
        None,
    );
    let ecool = add_layer(
        &mut layers,
        world_seed,
        LayerKind::EdgeCoolWarm,
        2,
        Some(a3),
        None,
    );
    let eheat = add_layer(
        &mut layers,
        world_seed,
        LayerKind::EdgeHeatIce,
        2,
        Some(ecool),
        None,
    );
    let espec = add_layer(
        &mut layers,
        world_seed,
        LayerKind::EdgeSpecial,
        3,
        Some(eheat),
        None,
    );
    let z2002 = add_layer(
        &mut layers,
        world_seed,
        LayerKind::Zoom { fuzzy: false },
        2002,
        Some(espec),
        None,
    );
    let z2003 = add_layer(
        &mut layers,
        world_seed,
        LayerKind::Zoom { fuzzy: false },
        2003,
        Some(z2002),
        None,
    );
    let a4 = add_layer(
        &mut layers,
        world_seed,
        LayerKind::AddIsland,
        4,
        Some(z2003),
        None,
    );
    let mush = add_layer(
        &mut layers,
        world_seed,
        LayerKind::AddMushroomIsland,
        5,
        Some(a4),
        None,
    );
    let deep = add_layer(
        &mut layers,
        world_seed,
        LayerKind::DeepOcean,
        4,
        Some(mush),
        None,
    );
    let river_init = add_layer(
        &mut layers,
        world_seed,
        LayerKind::RiverInit,
        100,
        Some(deep),
        None,
    );
    let biome = add_layer(
        &mut layers,
        world_seed,
        LayerKind::Biome,
        200,
        Some(deep),
        None,
    );
    let biome_mag = magnify(&mut layers, world_seed, 1000, biome, 2);
    let biome_edge = add_layer(
        &mut layers,
        world_seed,
        LayerKind::BiomeEdge,
        1000,
        Some(biome_mag),
        None,
    );
    let hills_river_start = layers.len();
    let hills_river = magnify(&mut layers, world_seed, 1000, river_init, 2);
    // Seed initialisation follows the parent link from the RiverMix
    // chains and from the Voronoi tip. Hills keeps this branch in its
    // second-parent link, outside that traversal, so the two zoom
    // layers above the shared RiverInit layer are never initialised
    // and keep a zero worldGenSeed. RiverInit itself is reached
    // through the river branch below.
    for layer in &mut layers[hills_river_start..] {
        layer.world_gen_seed = 0;
    }
    let hills = add_layer(
        &mut layers,
        world_seed,
        LayerKind::Hills,
        1000,
        Some(biome_edge),
        Some(hills_river),
    );
    let river_mag2 = magnify(&mut layers, world_seed, 1000, river_init, 2);
    let river_mag = magnify(&mut layers, world_seed, 1000, river_mag2, 4);
    let river = add_layer(
        &mut layers,
        world_seed,
        LayerKind::River,
        1,
        Some(river_mag),
        None,
    );
    let river_smooth = add_layer(
        &mut layers,
        world_seed,
        LayerKind::Smooth,
        1000,
        Some(river),
        None,
    );
    let rare = add_layer(
        &mut layers,
        world_seed,
        LayerKind::RareBiome,
        1001,
        Some(hills),
        None,
    );
    let loop_count: i64 = if large { 6 } else { 4 };
    let mut cur = rare;
    for k in 0..loop_count {
        cur = add_layer(
            &mut layers,
            world_seed,
            LayerKind::Zoom { fuzzy: false },
            1000 + k,
            Some(cur),
            None,
        );
        if k == 0 {
            cur = add_layer(
                &mut layers,
                world_seed,
                LayerKind::AddIsland,
                3,
                Some(cur),
                None,
            );
        }
        if k == 1 || loop_count == 1 {
            cur = add_layer(
                &mut layers,
                world_seed,
                LayerKind::Shore,
                1000,
                Some(cur),
                None,
            );
        }
    }
    let main_smooth = add_layer(
        &mut layers,
        world_seed,
        LayerKind::Smooth,
        1000,
        Some(cur),
        None,
    );
    let river_mix = add_layer(
        &mut layers,
        world_seed,
        LayerKind::RiverMix,
        100,
        Some(main_smooth),
        Some(river_smooth),
    );
    add_layer(
        &mut layers,
        world_seed,
        LayerKind::VoronoiZoom,
        10,
        Some(river_mix),
        None,
    );
    layers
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

/// Truncating i64 -> i32 cast (wrapping modulo 2^32) for cell
/// coordinates that step past the i32 edge through halo expansion.
fn wrap_coord(v: i64) -> i32 {
    v as i32
}

/// The layer graph for one world seed. Built on demand per
/// `BiomeGrid::biome_at` call; the graph is ~35 layers.
struct LayerGraph {
    layers: Vec<Layer>,
}

impl LayerGraph {
    fn new(world_seed: i64, large: bool) -> Self {
        Self {
            layers: build_chain(world_seed, large),
        }
    }

    fn final_layer(&self) -> usize {
        self.layers.len() - 1
    }

    fn rng(&self, idx: usize) -> GenRng {
        GenRng::new(self.layers[idx].world_gen_seed)
    }

    /// Evaluate a rectangle of layer values, vanilla
    /// `getInts(x, z, w, d)` shape. Neighbour layers pull a 1-cell
    /// halo from their parent; zooms pull the covering parent
    /// rectangle. Coordinates wrap at the i32 edges like Java ints.
    fn get_ints(&self, idx: usize, x: i32, z: i32, w: i32, d: i32) -> Vec<i32> {
        let wu = usize::try_from(w.max(0)).unwrap_or(0);
        let du = usize::try_from(d.max(0)).unwrap_or(0);
        let mut out = vec![0i32; wu * du];
        if wu == 0 || du == 0 {
            return out;
        }
        let layer = self.layers[idx];
        let (x64, z64) = (i64::from(x), i64::from(z));
        match layer.kind {
            LayerKind::Island => {
                let mut rng = self.rng(idx);
                for zi in 0..du {
                    for xi in 0..wu {
                        let cx = wrap_coord(x64 + xi as i64);
                        let cz = wrap_coord(z64 + zi as i64);
                        rng.init_chunk_seed(cx, cz);
                        out[zi * wu + xi] = if rng.next_int(10) == 0 { 1 } else { 0 };
                    }
                }
                // Origin force-land: the cell covering (0, 0) in
                // this rectangle is land.
                if i64::from(x) > -(w as i64)
                    && i64::from(x) <= 0
                    && i64::from(z) > -(d as i64)
                    && i64::from(z) <= 0
                {
                    let fx = (-i64::from(x)) as usize;
                    let fz = (-i64::from(z)) as usize;
                    out[fz * wu + fx] = 1;
                }
            }
            LayerKind::Zoom { fuzzy } => {
                let parent = layer.parent.expect("zoom layer has a parent");
                let (px, pz) = (x >> 1, z >> 1);
                let (pw, ph) = ((w >> 1) + 2, (d >> 1) + 2);
                let pvals = self.get_ints(parent, px, pz, pw, ph);
                let grid = ParentGrid {
                    values: &pvals,
                    width: pw as usize,
                    origin_x: i64::from(px),
                    origin_z: i64::from(pz),
                };
                let i1 = ((pw - 1) * 2) as usize;
                let j1 = ((ph - 1) * 2) as usize;
                let mut mid = vec![0i32; i1 * j1];
                let mut rng = self.rng(idx);
                for k1 in 0..(ph - 1) {
                    let gz = i64::from(pz) + i64::from(k1);
                    let mut j2v = grid.at(i64::from(px), gz);
                    let mut k2v = grid.at(i64::from(px), gz + 1);
                    for i2 in 0..(pw - 1) {
                        let gx = i64::from(px) + i64::from(i2);
                        rng.init_chunk_seed(
                            wrap_coord((i64::from(i2) + i64::from(px)) << 1),
                            wrap_coord((i64::from(k1) + i64::from(pz)) << 1),
                        );
                        let l2v = grid.at(gx + 1, gz);
                        let i3v = grid.at(gx + 1, gz + 1);
                        let base = ((k1 * 2) as usize) * i1 + (i2 * 2) as usize;
                        mid[base] = j2v;
                        let south = rng.select_random(&[j2v, k2v]);
                        mid[base + i1] = south;
                        let east = rng.select_random(&[j2v, l2v]);
                        mid[base + 1] = east;
                        mid[base + 1 + i1] = if fuzzy {
                            rng.select_random(&[j2v, l2v, k2v, i3v])
                        } else {
                            rng.select_mode_or_random(j2v, l2v, k2v, i3v)
                        };
                        j2v = l2v;
                        k2v = i3v;
                    }
                }
                let off_x = x.rem_euclid(2) as usize;
                let off_z = z.rem_euclid(2) as usize;
                for zi in 0..du {
                    let src = (zi + off_z) * i1 + off_x;
                    out[zi * wu..(zi + 1) * wu].copy_from_slice(&mid[src..src + wu]);
                }
            }
            LayerKind::VoronoiZoom => {
                let parent = layer.parent.expect("voronoi layer has a parent");
                let ax = x.wrapping_sub(2);
                let az = z.wrapping_sub(2);
                let (px, pz) = (ax >> 2, az >> 2);
                let (pw, ph) = ((w >> 2) + 2, (d >> 2) + 2);
                let pvals = self.get_ints(parent, px, pz, pw, ph);
                let grid = ParentGrid {
                    values: &pvals,
                    width: pw as usize,
                    origin_x: i64::from(px),
                    origin_z: i64::from(pz),
                };
                let i1 = ((pw - 1) << 2) as usize;
                let j1 = ((ph - 1) << 2) as usize;
                let mut mid = vec![0i32; i1 * j1];
                let mut rng = self.rng(idx);
                for k1 in 0..(ph - 1) {
                    let gz = i64::from(pz) + i64::from(k1);
                    let mut i2v = grid.at(i64::from(px), gz);
                    let mut j2v = grid.at(i64::from(px), gz + 1);
                    for l1 in 0..(pw - 1) {
                        let gx = i64::from(px) + i64::from(l1);
                        let jitter = |rng: &mut GenRng, cx: i64, cz: i64| -> (f64, f64) {
                            rng.init_chunk_seed(wrap_coord(cx), wrap_coord(cz));
                            (
                                (f64::from(rng.next_int(1024)) / 1024.0 - 0.5) * 3.6,
                                (f64::from(rng.next_int(1024)) / 1024.0 - 0.5) * 3.6,
                            )
                        };
                        let (d1, d2) = jitter(&mut rng, gx << 2, gz << 2);
                        let (mut d3, d4) = jitter(&mut rng, (gx + 1) << 2, gz << 2);
                        d3 += 4.0;
                        let (d5, mut d6) = jitter(&mut rng, gx << 2, (gz + 1) << 2);
                        d6 += 4.0;
                        let (mut d7, mut d8) = jitter(&mut rng, (gx + 1) << 2, (gz + 1) << 2);
                        d7 += 4.0;
                        d8 += 4.0;
                        let k2v = grid.at(gx + 1, gz) & 255;
                        let l2v = grid.at(gx + 1, gz + 1) & 255;
                        for zi4 in 0..4i32 {
                            let row_base = ((k1 * 4 + zi4) as usize) * i1 + (l1 * 4) as usize;
                            for xi4 in 0..4i32 {
                                let dz = f64::from(zi4);
                                let dx = f64::from(xi4);
                                let d9 = (dz - d2) * (dz - d2) + (dx - d1) * (dx - d1);
                                let d10 = (dz - d4) * (dz - d4) + (dx - d3) * (dx - d3);
                                let d11 = (dz - d6) * (dz - d6) + (dx - d5) * (dx - d5);
                                let d12 = (dz - d8) * (dz - d8) + (dx - d7) * (dx - d7);
                                let v = if d9 < d10 && d9 < d11 && d9 < d12 {
                                    i2v
                                } else if d10 < d9 && d10 < d11 && d10 < d12 {
                                    k2v
                                } else if d11 < d9 && d11 < d10 && d11 < d12 {
                                    j2v
                                } else {
                                    l2v
                                };
                                mid[row_base + xi4 as usize] = v;
                            }
                        }
                        i2v = k2v;
                        j2v = l2v;
                    }
                }
                let off_x = ax.rem_euclid(4) as usize;
                let off_z = az.rem_euclid(4) as usize;
                for zi in 0..du {
                    let src = (zi + off_z) * i1 + off_x;
                    out[zi * wu..(zi + 1) * wu].copy_from_slice(&mid[src..src + wu]);
                }
            }
            LayerKind::AddIsland
            | LayerKind::RemoveTooMuchOcean
            | LayerKind::AddSnow
            | LayerKind::EdgeCoolWarm
            | LayerKind::EdgeHeatIce
            | LayerKind::AddMushroomIsland
            | LayerKind::DeepOcean
            | LayerKind::BiomeEdge
            | LayerKind::RareBiome
            | LayerKind::Shore
            | LayerKind::River
            | LayerKind::Smooth => {
                let parent = layer.parent.expect("neighbour layer has a parent");
                let (hw, hd) = (w.wrapping_add(2), d.wrapping_add(2));
                let hvals = self.get_ints(parent, x.wrapping_sub(1), z.wrapping_sub(1), hw, hd);
                let grid = ParentGrid {
                    values: &hvals,
                    width: hw as usize,
                    origin_x: x64 - 1,
                    origin_z: z64 - 1,
                };
                let mut rng = self.rng(idx);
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
                                let nw = grid.at(cx - 1, cz - 1);
                                let ne = grid.at(cx + 1, cz - 1);
                                let sw = grid.at(cx - 1, cz + 1);
                                let se = grid.at(cx + 1, cz + 1);
                                rng.init_chunk_seed(wrap_coord(cx), wrap_coord(cz));
                                if centre != 0 || (nw == 0 && ne == 0 && sw == 0 && se == 0) {
                                    if centre > 0 && (nw == 0 || ne == 0 || sw == 0 || se == 0) {
                                        if rng.next_int(5) == 0 {
                                            if centre == 4 {
                                                4
                                            } else {
                                                0
                                            }
                                        } else {
                                            centre
                                        }
                                    } else {
                                        centre
                                    }
                                } else {
                                    add_island_ocean_cell(nw, ne, sw, se, &mut rng)
                                }
                            }
                            LayerKind::RemoveTooMuchOcean => {
                                rng.init_chunk_seed(wrap_coord(cx), wrap_coord(cz));
                                if centre == 0
                                    && n == 0
                                    && e == 0
                                    && west == 0
                                    && s == 0
                                    && rng.next_int(2) == 0
                                {
                                    1
                                } else {
                                    centre
                                }
                            }
                            LayerKind::AddSnow => {
                                if centre == 0 {
                                    0
                                } else {
                                    rng.init_chunk_seed(wrap_coord(cx), wrap_coord(cz));
                                    let l1 = rng.next_int(6);
                                    if l1 == 0 {
                                        4
                                    } else if l1 <= 1 {
                                        3
                                    } else {
                                        1
                                    }
                                }
                            }
                            LayerKind::EdgeCoolWarm => {
                                let mut v = centre;
                                if v == 1
                                    && (n == 3
                                        || e == 3
                                        || west == 3
                                        || s == 3
                                        || n == 4
                                        || e == 4
                                        || west == 4
                                        || s == 4)
                                {
                                    v = 2;
                                }
                                v
                            }
                            LayerKind::EdgeHeatIce => {
                                let mut v = centre;
                                if v == 4
                                    && (n == 1
                                        || e == 1
                                        || west == 1
                                        || s == 1
                                        || n == 2
                                        || e == 2
                                        || west == 2
                                        || s == 2)
                                {
                                    v = 3;
                                }
                                v
                            }
                            LayerKind::AddMushroomIsland => {
                                rng.init_chunk_seed(wrap_coord(cx), wrap_coord(cz));
                                let nw = grid.at(cx - 1, cz - 1);
                                let ne = grid.at(cx + 1, cz - 1);
                                let sw = grid.at(cx - 1, cz + 1);
                                let se = grid.at(cx + 1, cz + 1);
                                if centre == 0
                                    && nw == 0
                                    && ne == 0
                                    && sw == 0
                                    && se == 0
                                    && rng.next_int(100) == 0
                                {
                                    14
                                } else {
                                    centre
                                }
                            }
                            LayerKind::DeepOcean => {
                                let zeros = [n, e, west, s].iter().filter(|&&v| v == 0).count();
                                if centre == 0 && zeros > 3 {
                                    24
                                } else {
                                    centre
                                }
                            }
                            LayerKind::BiomeEdge => biome_edge_cell(&grid, cx, cz, centre),
                            LayerKind::RareBiome => {
                                rng.init_chunk_seed(wrap_coord(cx), wrap_coord(cz));
                                if rng.next_int(57) == 0 && centre == 1 {
                                    129
                                } else {
                                    centre
                                }
                            }
                            LayerKind::Shore => shore_cell(&grid, cx, cz, centre),
                            LayerKind::River => {
                                let f = |v: i32| if v >= 2 { 2 + (v & 1) } else { v };
                                let (kw, ke, kn, ks, kc) = (f(west), f(e), f(n), f(s), f(centre));
                                if kc == kw && kc == kn && kc == ke && kc == ks {
                                    -1
                                } else {
                                    7
                                }
                            }
                            LayerKind::Smooth => {
                                let mut v = centre;
                                if west == e && n == s {
                                    rng.init_chunk_seed(wrap_coord(cx), wrap_coord(cz));
                                    v = if rng.next_int(2) == 0 { west } else { n };
                                } else {
                                    if west == e {
                                        v = west;
                                    }
                                    if n == s {
                                        v = n;
                                    }
                                }
                                v
                            }
                            _ => centre,
                        };
                    }
                }
            }
            LayerKind::Hills => {
                let parent = layer.parent.expect("hills has a main parent");
                let river_parent = layer.second_parent.expect("hills has a river parent");
                let (hw, hd) = (w.wrapping_add(2), d.wrapping_add(2));
                let hvals = self.get_ints(parent, x.wrapping_sub(1), z.wrapping_sub(1), hw, hd);
                let grid = ParentGrid {
                    values: &hvals,
                    width: hw as usize,
                    origin_x: x64 - 1,
                    origin_z: z64 - 1,
                };
                let rvals =
                    self.get_ints(river_parent, x.wrapping_sub(1), z.wrapping_sub(1), hw, hd);
                let rgrid = ParentGrid {
                    values: &rvals,
                    width: hw as usize,
                    origin_x: x64 - 1,
                    origin_z: z64 - 1,
                };
                let mut rng = self.rng(idx);
                for zi in 0..du {
                    for xi in 0..wu {
                        let cx = x64 + xi as i64;
                        let cz = z64 + zi as i64;
                        rng.init_chunk_seed(wrap_coord(cx), wrap_coord(cz));
                        out[zi * wu + xi] =
                            hills_cell(&grid, cx, cz, grid.at(cx, cz), rgrid.at(cx, cz), &mut rng);
                    }
                }
            }
            LayerKind::EdgeSpecial => {
                let parent = layer.parent.expect("edge layer has a parent");
                let pvals = self.get_ints(parent, x, z, w, d);
                let mut rng = self.rng(idx);
                for zi in 0..du {
                    for xi in 0..wu {
                        let cx = wrap_coord(x64 + xi as i64);
                        let cz = wrap_coord(z64 + zi as i64);
                        rng.init_chunk_seed(cx, cz);
                        let mut k = pvals[zi * wu + xi];
                        if k != 0 && rng.next_int(13) == 0 {
                            k |= ((1 + rng.next_int(15)) << 8) & 3840;
                        }
                        out[zi * wu + xi] = k;
                    }
                }
            }
            LayerKind::RiverInit => {
                let parent = layer.parent.expect("river init has a parent");
                let pvals = self.get_ints(parent, x, z, w, d);
                let mut rng = self.rng(idx);
                for zi in 0..du {
                    for xi in 0..wu {
                        let cx = wrap_coord(x64 + xi as i64);
                        let cz = wrap_coord(z64 + zi as i64);
                        rng.init_chunk_seed(cx, cz);
                        out[zi * wu + xi] = if pvals[zi * wu + xi] > 0 {
                            rng.next_int(299999) + 2
                        } else {
                            0
                        };
                    }
                }
            }
            LayerKind::Biome => {
                let parent = layer.parent.expect("biome layer has a parent");
                let pvals = self.get_ints(parent, x, z, w, d);
                let mut rng = self.rng(idx);
                for zi in 0..du {
                    for xi in 0..wu {
                        let cx = wrap_coord(x64 + xi as i64);
                        let cz = wrap_coord(z64 + zi as i64);
                        rng.init_chunk_seed(cx, cz);
                        let raw = pvals[zi * wu + xi];
                        let tag = (raw & 3840) >> 8;
                        let k = raw & -3841;
                        out[zi * wu + xi] = biome_cell(k, tag, &mut rng);
                    }
                }
            }
            LayerKind::RiverMix => {
                let main_parent = layer.parent.expect("river mix has a main parent");
                let river_parent = layer.second_parent.expect("river mix has a river parent");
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

/// AddIsland ocean-centre branch: sequential diagonal draws with a
/// bound that increments only on nonzero diagonals, then a final
/// `nextInt(3)` pick roll.
fn add_island_ocean_cell(nw: i32, ne: i32, sw: i32, se: i32, rng: &mut GenRng) -> i32 {
    let mut bound = 1i32;
    let mut pick = 1i32;
    if nw != 0 {
        if rng.next_int(bound) == 0 {
            pick = nw;
        }
        bound += 1;
    }
    if ne != 0 {
        if rng.next_int(bound) == 0 {
            pick = ne;
        }
        bound += 1;
    }
    if sw != 0 {
        if rng.next_int(bound) == 0 {
            pick = sw;
        }
        bound += 1;
    }
    if se != 0 && rng.next_int(bound) == 0 {
        pick = se;
    }
    if rng.next_int(3) == 0 {
        pick
    } else if pick == 4 {
        4
    } else {
        0
    }
}

/// BiomeTerrain cell (`GenLayerBiome`): group tables by flag value.
fn biome_cell(k: i32, tag: i32, rng: &mut GenRng) -> i32 {
    const WARM: [i32; 6] = [2, 2, 2, 35, 35, 1];
    const TEMPERATE: [i32; 6] = [4, 29, 3, 1, 27, 6];
    const COLD_GROUP: [i32; 4] = [4, 3, 5, 1];
    const ICE_GROUP: [i32; 4] = [12, 12, 12, 30];
    if is_oceanic(k) || k == 14 {
        k
    } else if k == 1 {
        if tag > 0 {
            if rng.next_int(3) == 0 {
                39
            } else {
                38
            }
        } else {
            WARM[rng.next_int(6) as usize]
        }
    } else if k == 2 {
        if tag > 0 {
            21
        } else {
            TEMPERATE[rng.next_int(6) as usize]
        }
    } else if k == 3 {
        if tag > 0 {
            32
        } else {
            COLD_GROUP[rng.next_int(4) as usize]
        }
    } else if k == 4 {
        ICE_GROUP[rng.next_int(4) as usize]
    } else {
        14
    }
}

fn can_be_neighbors(a: i32, b: i32) -> bool {
    if equal_or_mesa_plateau(a, b) {
        return true;
    }
    match (temp_category(a), temp_category(b)) {
        (Some(x), Some(y)) => x == y || x == TempCategory::Medium || y == TempCategory::Medium,
        _ => false,
    }
}

fn biome_edge_cell(grid: &ParentGrid<'_>, cx: i64, cz: i64, centre: i32) -> i32 {
    let neighbours = [
        grid.at(cx, cz - 1),
        grid.at(cx + 1, cz),
        grid.at(cx - 1, cz),
        grid.at(cx, cz + 1),
    ];
    // replaceBiomeEdgeIfNecessary(centre, Extreme Hills -> Edge)
    if equal_or_mesa_plateau(centre, 3) {
        let ok = neighbours.iter().all(|&v| can_be_neighbors(v, 3));
        return if ok { centre } else { 20 };
    }
    // replaceBiomeEdge for Mesa Plateau F / Mesa Plateau / Mega Taiga
    for (target, repl) in [(38, 37), (39, 37), (32, 5)] {
        if centre == target {
            let ok = neighbours.iter().all(|&v| equal_or_mesa_plateau(v, target));
            return if ok { centre } else { repl };
        }
    }
    if centre == 2 {
        // Desert next to Ice Plains -> Extreme Hills+
        if neighbours.contains(&12) {
            34
        } else {
            centre
        }
    } else if centre == 6 {
        if neighbours.iter().any(|&v| matches!(v, 2 | 30 | 12)) {
            1
        } else if neighbours.contains(&21) {
            23
        } else {
            centre
        }
    } else {
        centre
    }
}

fn hills_cell(
    grid: &ParentGrid<'_>,
    cx: i64,
    cz: i64,
    centre: i32,
    river_val: i32,
    rng: &mut GenRng,
) -> i32 {
    let flag = (river_val.wrapping_sub(2)) % 29 == 0;
    if centre != 0 && river_val >= 2 && (river_val.wrapping_sub(2)) % 29 == 1 && centre < 128 {
        return if is_registered(centre + 128) {
            centre + 128
        } else {
            centre
        };
    }
    if rng.next_int(3) != 0 && !flag {
        return centre;
    }
    let mut i1 = centre;
    if centre == 2 {
        i1 = 17;
    } else if centre == 4 {
        i1 = 18;
    } else if centre == 27 {
        i1 = 28;
    } else if centre == 29 {
        i1 = 1;
    } else if centre == 5 {
        i1 = 19;
    } else if centre == 32 {
        i1 = 33;
    } else if centre == 30 {
        i1 = 31;
    } else if centre == 1 {
        i1 = if rng.next_int(3) == 0 { 18 } else { 4 };
    } else if centre == 12 {
        i1 = 13;
    } else if centre == 21 {
        i1 = 22;
    } else if centre == 0 {
        i1 = 24;
    } else if centre == 3 {
        i1 = 34;
    } else if centre == 35 {
        i1 = 36;
    } else if equal_or_mesa_plateau(centre, 38) {
        i1 = 37;
    } else if centre == 24 && rng.next_int(3) == 0 {
        i1 = if rng.next_int(2) == 0 { 1 } else { 4 };
    }
    if flag && i1 != centre {
        if is_registered(i1 + 128) {
            i1 += 128;
        } else {
            i1 = centre;
        }
    }
    if i1 == centre {
        return centre;
    }
    let neighbours = [
        grid.at(cx, cz - 1),
        grid.at(cx + 1, cz),
        grid.at(cx - 1, cz),
        grid.at(cx, cz + 1),
    ];
    let count = neighbours
        .iter()
        .filter(|&&v| equal_or_mesa_plateau(v, centre))
        .count();
    if count >= 3 {
        i1
    } else {
        centre
    }
}

fn shore_ignored_centre(k: i32) -> bool {
    matches!(k, 0 | 24 | 7 | 6)
}

fn shore_cell(grid: &ParentGrid<'_>, cx: i64, cz: i64, centre: i32) -> i32 {
    let neighbours = [
        grid.at(cx, cz - 1),
        grid.at(cx + 1, cz),
        grid.at(cx - 1, cz),
        grid.at(cx, cz + 1),
    ];
    let any_oceanic = neighbours.iter().any(|&v| is_oceanic(v));
    let beach_helper = |target: i32| -> i32 {
        if is_oceanic(centre) {
            centre
        } else if any_oceanic {
            target
        } else {
            centre
        }
    };
    if centre == 14 {
        if neighbours.contains(&0) {
            15
        } else {
            centre
        }
    } else if biome_is_jungle_class(centre) {
        let acceptable =
            |v: i32| biome_is_jungle_class(v) || matches!(v, 23 | 21 | 22 | 4 | 5) || is_oceanic(v);
        if neighbours.iter().all(|&v| acceptable(v)) {
            if any_oceanic {
                16
            } else {
                centre
            }
        } else {
            23
        }
    } else if !matches!(centre, 3 | 34 | 20) {
        if biome_is_snowy(centre) {
            beach_helper(26)
        } else if !matches!(centre, 37 | 38) {
            if !shore_ignored_centre(centre) {
                if any_oceanic {
                    16
                } else {
                    centre
                }
            } else {
                centre
            }
        } else if !any_oceanic {
            if neighbours.iter().all(|&v| biome_is_mesa_instance(v)) {
                centre
            } else {
                2
            }
        } else {
            centre
        }
    } else {
        beach_helper(25)
    }
}

fn river_mix_cell(main: i32, river: i32) -> i32 {
    if main != 0 && main != 24 {
        if river == 7 {
            if main == 12 {
                11
            } else if main != 14 && main != 15 {
                7
            } else {
                15
            }
        } else {
            main
        }
    } else {
        main
    }
}

/// Count Zoom layers on the parent chain ending at `tip` (following
/// `parent` pointers). Used by tests for the zoom accounting.
#[allow(dead_code)]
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

/// A seeded biome grid. `large` selects large biomes (the final
/// zoom loop runs 6 times instead of 4; candidate scaling follows
/// the vanilla chain construction). Public shape:
/// `BiomeGrid::new(seed, large)` + `biome_at(x, z) -> BiomeId`.
type BiomeBlockCache =
    std::sync::Mutex<std::collections::HashMap<(i32, i32), Box<[u8; 256]>>>;

pub struct BiomeGrid {
    pub seed: i64,
    pub large: bool,
    graph: std::sync::OnceLock<LayerGraph>,
    cache: BiomeBlockCache,
}

impl std::fmt::Debug for BiomeGrid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BiomeGrid")
            .field("seed", &self.seed)
            .field("large", &self.large)
            .finish_non_exhaustive()
    }
}

impl Clone for BiomeGrid {
    fn clone(&self) -> Self {
        Self {
            seed: self.seed,
            large: self.large,
            graph: std::sync::OnceLock::new(),
            cache: std::sync::Mutex::new(std::collections::HashMap::new()),
        }
    }
}

impl BiomeGrid {
    pub fn new(seed: i64, large: bool) -> Self {
        Self {
            seed,
            large,
            graph: std::sync::OnceLock::new(),
            cache: std::sync::Mutex::new(std::collections::HashMap::new()),
        }
    }

    #[allow(dead_code)]
    fn continent_cell(&self) -> i32 {
        if self.large {
            SEQ_CONTINENT_CELL_NORMAL * SEQ_CONTINENT_CELL_LARGE_FACTOR
        } else {
            SEQ_CONTINENT_CELL_NORMAL
        }
    }

    #[allow(dead_code)]
    fn zoom_count(&self) -> usize {
        if self.large {
            SEQ_ZOOM_COUNT_LARGE
        } else {
            SEQ_ZOOM_COUNT_NORMAL
        }
    }

    /// Biome ID at block coordinates `(x, z)`: the VoronoiZoom tip
    /// of the layer graph evaluated as a 1x1 rectangle. Never
    /// panics; deterministic in `(seed, large, x, z)`.
    pub fn biome_at(&self, x: i32, z: i32) -> BiomeId {
        // 16x16 biome-block cache (vanilla BiomeCache shape): the
        // layer graph is built once and each block evaluated once,
        // instead of rebuilding ~35 layers per cell. Values are
        // pointwise identical to per-cell evaluation.
        let bx = x.div_euclid(16);
        let bz = z.div_euclid(16);
        let lx = x.rem_euclid(16) as usize;
        let lz = z.rem_euclid(16) as usize;
        {
            let cache = self.cache.lock().expect("biome cache lock");
            if let Some(block) = cache.get(&(bx, bz)) {
                return BiomeId::from_raw_u8(block[lz * 16 + lx]);
            }
        }
        let graph = self
            .graph
            .get_or_init(|| LayerGraph::new(self.seed, self.large));
        let values = graph.get_ints(graph.final_layer(), bx * 16, bz * 16, 16, 16);
        let mut block = Box::new([0u8; 256]);
        for (i, v) in values.iter().enumerate() {
            block[i] = (*v).clamp(0, 255) as u8;
        }
        let result = BiomeId::from_raw_u8(block[lz * 16 + lx]);
        let mut cache = self.cache.lock().expect("biome cache lock");
        if cache.len() > 4096 {
            cache.clear();
        }
        cache.insert((bx, bz), block);
        result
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

    #[test]
    fn spawn_seed_is_deep_ocean_majority() {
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
    fn spawn_chunk_is_uniform_deep_ocean() {
        // Reference chunk (0, 0) at this seed is uniform Deep Ocean.
        let g = BiomeGrid::new(3364116392406593341, false);
        for z in 0..16 {
            for x in 0..16 {
                assert_eq!(g.biome_at(x, z), bid(24), "spawn chunk cell ({x},{z})");
            }
        }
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
    fn layer_chain_exact_sequence_and_zoom_counts() {
        use LayerKind::*;
        let expected_normal: Vec<(LayerKind, i64)> = vec![
            (Island, 1),
            (Zoom { fuzzy: true }, 2000),
            (AddIsland, 1),
            (Zoom { fuzzy: false }, 2001),
            (AddIsland, 2),
            (AddIsland, 50),
            (AddIsland, 70),
            (RemoveTooMuchOcean, 2),
            (AddSnow, 2),
            (AddIsland, 3),
            (EdgeCoolWarm, 2),
            (EdgeHeatIce, 2),
            (EdgeSpecial, 3),
            (Zoom { fuzzy: false }, 2002),
            (Zoom { fuzzy: false }, 2003),
            (AddIsland, 4),
            (AddMushroomIsland, 5),
            (DeepOcean, 4),
            (RiverInit, 100),
            (Biome, 200),
            (Zoom { fuzzy: false }, 1000),
            (Zoom { fuzzy: false }, 1001),
            (BiomeEdge, 1000),
            (Zoom { fuzzy: false }, 1000),
            (Zoom { fuzzy: false }, 1001),
            (Hills, 1000),
            (Zoom { fuzzy: false }, 1000),
            (Zoom { fuzzy: false }, 1001),
            (Zoom { fuzzy: false }, 1000),
            (Zoom { fuzzy: false }, 1001),
            (Zoom { fuzzy: false }, 1002),
            (Zoom { fuzzy: false }, 1003),
            (River, 1),
            (Smooth, 1000),
            (RareBiome, 1001),
            (Zoom { fuzzy: false }, 1000),
            (AddIsland, 3),
            (Zoom { fuzzy: false }, 1001),
            (Shore, 1000),
            (Zoom { fuzzy: false }, 1002),
            (Zoom { fuzzy: false }, 1003),
            (Smooth, 1000),
            (RiverMix, 100),
            (VoronoiZoom, 10),
        ];
        for large in [false, true] {
            let graph = LayerGraph::new(42, large);
            let got: Vec<(LayerKind, i64)> =
                graph.layers.iter().map(|l| (l.kind, l.seed_arg)).collect();
            if large {
                assert_eq!(got.len(), expected_normal.len() + 2, "large layer count");
                assert_eq!(&got[..41], &expected_normal[..41], "large prefix");
                assert_eq!(got[41], (Zoom { fuzzy: false }, 1004));
                assert_eq!(got[42], (Zoom { fuzzy: false }, 1005));
                assert_eq!(&got[43..], &expected_normal[41..], "large suffix");
            } else {
                assert_eq!(got, expected_normal, "normal chain");
            }
            assert_eq!(
                graph.layers[graph.final_layer()].kind,
                LayerKind::VoronoiZoom
            );
            let river_mix = graph
                .layers
                .iter()
                .position(|l| l.kind == LayerKind::RiverMix)
                .expect("river mix layer");
            assert_eq!(
                count_parent_chain_zooms(&graph, river_mix),
                if large { 12 } else { 10 },
                "main-chain zooms large={large}"
            );
            let grid = BiomeGrid::new(42, large);
            assert_eq!(grid.zoom_count(), if large { 12 } else { 10 });
            assert_eq!(grid.continent_cell(), if large { 16384 } else { 4096 });
        }
    }

    #[test]
    fn hills_river_zoom_layers_keep_zero_world_gen_seed() {
        let graph = LayerGraph::new(3364116392406593341, false);
        let hills = graph
            .layers
            .iter()
            .position(|l| l.kind == LayerKind::Hills)
            .expect("hills layer");
        let mut cur = graph.layers[hills]
            .second_parent
            .expect("hills river parent");
        let mut zooms = 0usize;
        while matches!(graph.layers[cur].kind, LayerKind::Zoom { .. }) {
            assert_eq!(
                graph.layers[cur].world_gen_seed, 0,
                "hills river zoom layer {cur} must stay uninitialised"
            );
            zooms += 1;
            cur = graph.layers[cur].parent.expect("zoom parent");
        }
        assert_eq!(zooms, 2, "two magnified zooms feed Hills");
        assert_eq!(graph.layers[cur].kind, LayerKind::RiverInit);
        assert_ne!(
            graph.layers[cur].world_gen_seed, 0,
            "shared RiverInit is initialised through the river branch"
        );
    }

    #[test]
    fn pre_biome_layers_carry_masked_flags_only() {
        let graph = LayerGraph::new(42, false);
        let bt = graph
            .layers
            .iter()
            .position(|l| l.kind == LayerKind::Biome)
            .expect("biome layer");
        let bt_parent = graph.layers[bt].parent.expect("biome parent");
        let flags = graph.get_ints(bt_parent, -2, -2, 5, 5);
        assert!(
            flags
                .iter()
                .all(|&v| matches!(v & -3841, 0 | 1 | 2 | 3 | 4 | 14 | 24)),
            "pre-biome masked values are flags/ocean/mushroom/deep: {flags:?}"
        );
        let born = graph.get_ints(bt, -2, -2, 5, 5);
        assert!(
            born.iter()
                .all(|&v| biome_info(BiomeId::from_raw_u8(v as u8)).is_some()),
            "biome layer output is registered ids: {born:?}"
        );
    }

    #[test]
    fn genlayer_rng_deterministic_draw_free_pairs_and_bounds() {
        assert_eq!(GENLAYER_LCG_MULTIPLIER, 6364136223846793005);
        assert_eq!(GENLAYER_LCG_ADDEND, 1442695040888963407);
        let draw5 = |x: i32, z: i32| -> Vec<i32> {
            let mut rng = GenRng::new(12345);
            rng.init_chunk_seed(x, z);
            (0..5).map(|_| rng.next_int(1000)).collect()
        };
        assert_eq!(draw5(5, -3), draw5(5, -3), "same cell, same stream");
        assert_ne!(draw5(5, -3), draw5(6, -3), "neighbouring cell differs");
        assert_ne!(draw5(5, -3), draw5(5, -2), "neighbouring cell differs");

        // A matching pair in selectModeOrRandom consumes no draw.
        let mut rng = GenRng::new(99);
        rng.init_chunk_seed(3, 4);
        let before = rng.chunk_seed;
        assert_eq!(rng.select_mode_or_random(9, 9, 9, 4), 9);
        assert_eq!(rng.chunk_seed, before, "pair mode is draw-free");
        let picked = rng.select_mode_or_random(1, 2, 3, 4);
        assert!(matches!(picked, 1..=4));
        assert_ne!(rng.chunk_seed, before, "random mode draws once");

        // Two disjoint matching pairs match no mode branch and draw.
        rng.init_chunk_seed(3, 4);
        let before = rng.chunk_seed;
        let picked = rng.select_mode_or_random(24, 24, 4, 4);
        assert!(matches!(picked, 24 | 4));
        assert_ne!(rng.chunk_seed, before, "double-pair mode draws once");
        rng.init_chunk_seed(3, 4);
        let before = rng.chunk_seed;
        let picked = rng.select_mode_or_random(9, 4, 4, 9);
        assert!(matches!(picked, 9 | 4));
        assert_ne!(rng.chunk_seed, before, "double-pair mode draws once");

        let mut rng = GenRng::new(-7);
        rng.init_chunk_seed(1, 2);
        for bound in [1, 2, 3, 4, 5, 6, 10, 57, 100, 1024, 299999] {
            for _ in 0..16 {
                let v = rng.next_int(bound);
                assert!((0..bound).contains(&v), "bound {bound}: {v}");
            }
        }
        // Seed transforms are three-round and argument-sensitive.
        assert_ne!(transform_base_seed(1), transform_base_seed(2));
        assert_eq!(transform_base_seed(2000), transform_base_seed(2000));
    }

    #[test]
    fn biome_cell_group_rules() {
        let mut rng = GenRng::new(4660);
        rng.init_chunk_seed(7, -2);
        assert_eq!(biome_cell(0, 0, &mut rng), 0);
        assert_eq!(biome_cell(24, 0, &mut rng), 24);
        assert_eq!(biome_cell(14, 3, &mut rng), 14);
        assert_eq!(biome_cell(2, 1, &mut rng), 21, "tagged temperate -> Jungle");
        assert_eq!(biome_cell(3, 1, &mut rng), 32, "tagged cold -> Mega Taiga");
        assert!(
            matches!(biome_cell(4, 0, &mut rng), 12 | 30),
            "ice group flag 4"
        );
        assert!(
            matches!(biome_cell(1, 1, &mut rng), 38 | 39),
            "tagged warm -> Mesa Plateau forms"
        );
        assert!(
            matches!(biome_cell(1, 0, &mut rng), 1 | 2 | 35),
            "warm group flag 1"
        );
        assert!(
            matches!(biome_cell(3, 0, &mut rng), 1 | 3 | 4 | 5),
            "cold group flag 3"
        );
    }

    #[test]
    fn river_mix_and_shore_cell_rules() {
        // RiverMix: only Ice Plains freezes; mushroom centre ->
        // Mushroom Shore; Ocean/Deep Ocean excluded.
        assert_eq!(river_mix_cell(1, 7), 7);
        assert_eq!(river_mix_cell(12, 7), 11);
        assert_eq!(
            river_mix_cell(30, 7),
            7,
            "Cold Taiga stays River in vanilla"
        );
        assert_eq!(river_mix_cell(10, 7), 7, "Frozen Ocean is not excluded");
        assert_eq!(river_mix_cell(0, 7), 0);
        assert_eq!(river_mix_cell(24, 7), 24);
        assert_eq!(river_mix_cell(14, 7), 15);
        assert_eq!(river_mix_cell(15, 7), 15);
        assert_eq!(river_mix_cell(4, -1), 4);
        assert_eq!(river_mix_cell(4, 0), 4);

        // Shore on a 3x3 grid (centre (1,1)); east cell is position
        // (2,1).
        let mut vals = [4i32; 9];
        let grid = ParentGrid {
            values: &vals,
            width: 3,
            origin_x: 0,
            origin_z: 0,
        };
        assert_eq!(
            shore_cell(&grid, 1, 1, 4),
            4,
            "no ocean neighbour: unchanged"
        );
        vals[7] = 4;
        vals[5] = 0;
        let grid = ParentGrid {
            values: &vals,
            width: 3,
            origin_x: 0,
            origin_z: 0,
        };
        assert_eq!(shore_cell(&grid, 1, 1, 1), 16, "Plains -> Beach");
        assert_eq!(
            shore_cell(&grid, 1, 1, 3),
            25,
            "Extreme Hills -> Stone Beach"
        );
        assert_eq!(shore_cell(&grid, 1, 1, 14), 15, "Mushroom -> Shore");
        assert_eq!(shore_cell(&grid, 1, 1, 12), 26, "Ice Plains -> Cold Beach");
        assert_eq!(shore_cell(&grid, 1, 1, 0), 0, "ocean stays ocean");
    }

    #[test]
    fn hills_river_value_branches() {
        let vals = [1i32; 9];
        let grid = ParentGrid {
            values: &vals,
            width: 3,
            origin_x: 0,
            origin_z: 0,
        };
        let mut rng = GenRng::new(777);
        rng.init_chunk_seed(1, 1);
        // (3 - 2) % 29 == 1: mutant branch, Plains -> Sunflower Plains.
        assert_eq!(hills_cell(&grid, 1, 1, 1, 3, &mut rng), 129);
        // (2 - 2) % 29 == 0: hills flag set; Desert -> Desert Hills,
        // whose mutant (145) is unregistered, so centre is kept.
        rng.init_chunk_seed(1, 1);
        assert_eq!(hills_cell(&grid, 1, 1, 2, 2, &mut rng), 2);
    }

    #[test]
    fn equality_classes_follow_vanilla() {
        assert!(equal_or_mesa_plateau(37, 39), "mesa plateau pair");
        assert!(equal_or_mesa_plateau(39, 38), "mesa plateau pair");
        assert!(equal_or_mesa_plateau(1, 129), "mutant shares parent class");
        assert!(equal_or_mesa_plateau(4, 29), "forest class");
        assert!(equal_or_mesa_plateau(0, 24), "ocean class");
        assert!(!equal_or_mesa_plateau(38, 37), "asymmetric mesa rule");
        assert!(!equal_or_mesa_plateau(1, 4));
        assert!(biome_is_snowy(158) && biome_is_snowy(13) && !biome_is_snowy(30 - 1));
    }
}
