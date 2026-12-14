//! GenLayer-style biome grid for 1.8.9 (candidate structure, UNVERIFIED constants).
//!
//! Structure follows WORLDGEN.md §3: a discrete integer zoom pipeline over
//! biome IDs (continent/island seed -> fuzzy/normal zooms -> snow + hills/
//! mutant variants -> shore/deep-ocean -> river carve -> final). This is
//! deliberately NOT the (wrong) 16384 climate lattice and NOT
//! temperature-based biome selection; temperature/rainfall only drive the
//! river-vs-frozen-river choice here (and surface/decoration elsewhere).
//!
//! HONESTY BOX — what is verified vs not:
//! * The 61-biome ID set, village set {Plains 1, Desert 2, Savanna 35},
//!   and the corrected 23..39 naming follow RESEARCH.md "Agent 11".
//! * Every numeric pipeline constant below is a named `SEQ_*` candidate.
//!   The per-cell hash formula (world seed mixed with cell coords, then
//!   `JavaRandom`) is **UNVERIFIED P0** (WORLDGEN.md P0 #4: exact GenLayer
//!   sequence, fuzzy-vs-normal zooms, river hash, island cell size, and
//!   negative-coord hashing are all unresolved). Constants must be
//!   golden-fit against fresh original-generated chunks, never trusted.
//! * `temperature`/`rainfall` are wiki/source-memory values (MEDIUM
//!   confidence; e.g. Jungle T=0.95 per Agent 11, gai's 1.2 was wrong).
//!   `base_height`/`height_variation` are MEDIUM: WORLDGEN.md P0 #6 lists
//!   them as unknown and the Agent 10 numeric table is not reproduced in
//!   this repo's docs, so hills/mutant values use documented per-category
//!   defaults where no sourced value was available. Table values are
//!   marked MED in the table comment below.
//! * `top_block`/`filler_block` are the vanilla constructor top/filler
//!   blockstates (MEDIUM). Surface-generation overlays (snow layer on
//!   ice plains, gravel/sand/clay patches in ocean/river beds, red-sand
//!   bands under mesa plateaus, stone exposure in extreme hills) are
//!   terrain-gen behaviour, not these fields.

use mc189_core::{BiomeId, BlockId, BlockState};
use mc189_java_math::JavaRandom;

// ---------------------------------------------------------------------------
// UNVERIFIED P0 pipeline constants (SEQ_*). Golden-fit before trusting any.
// ---------------------------------------------------------------------------

/// Continent (island-layer) cell size in blocks, normal biomes. Agent 10
/// order-of-magnitude candidate is 256; UNVERIFIED P0.
const SEQ_CONTINENT_CELL_NORMAL: i32 = 256;
/// Continent cell for large biomes (candidate x4 linear). UNVERIFIED P0.
const SEQ_CONTINENT_CELL_LARGE_FACTOR: i32 = 4;
/// Total x2 zooms: 256 / 2^8 = 1 block (normal), 1024 / 2^10 = 1 (large).
const SEQ_ZOOM_COUNT_NORMAL: usize = 8;
const SEQ_ZOOM_COUNT_LARGE: usize = 10;
/// Zooms applied (coarse -> fine) before the snow/hills variant scale.
const SEQ_ZOOMS_BEFORE_VARIANT: usize = 4;
/// Continent cells that start as ocean, percent (candidate). UNVERIFIED.
const SEQ_CONTINENT_OCEAN_PCT: i32 = 28;
/// Ocean -> FrozenOcean at the snow-variant scale, percent. UNVERIFIED.
const SEQ_FROZEN_OCEAN_PCT: i32 = 20;
/// Plains -> IcePlains at the snow-variant scale, percent. UNVERIFIED.
const SEQ_ICE_PLAINS_FROM_PLAINS_PCT: i32 = 12;
/// Forest -> ColdTaiga at the snow-variant scale, percent. UNVERIFIED.
const SEQ_COLD_TAIGA_FROM_FOREST_PCT: i32 = 6;
/// Hills/variant transformation chance at the variant scale, percent.
const SEQ_HILLS_PCT: i32 = 18;
/// Mutant (+128) transformation chance after hills, percent. UNVERIFIED.
const SEQ_MUTANT_PCT: i32 = 4;
/// Shore lookahead in blocks (cardinal neighbours). UNVERIFIED P0.
const SEQ_SHORE_DISTANCE: i32 = 6;
/// Deep-ocean lookahead in blocks: ocean with no land this far is deep.
const SEQ_DEEP_OCEAN_DISTANCE: i32 = 24;
/// River centre-line deviation tolerance in blocks (river width ~7).
const SEQ_RIVER_HALF_WIDTH: i32 = 3;
/// River grid-cell activation probability, percent, per orientation.
const SEQ_RIVER_ACTIVE_PCT: i32 = 40;
/// Temperature at/below which a river cell is FrozenRiver (vanilla snow
/// threshold candidate 0.05). UNVERIFIED.
const SEQ_FROZEN_RIVER_TEMP_MAX: f32 = 0.05;

// Hash-mixing constants for the per-cell seeded JavaRandom. The whole
// formula is UNVERIFIED P0; these exist so golden fitting has single knobs.
const SEQ_SALT_MULTIPLIER: i64 = -7_046_029_254_386_353_131; // 0x9E3779B97F4A7C15 bits
const SEQ_CELL_X_MULTIPLIER: i64 = -4_417_276_706_812_531_889; // 0xC2B2AE3D27D4EB4F bits
const SEQ_CELL_Z_MULTIPLIER: i64 = 0x1656_67B1_9E37_79F9;
const SEQ_HASH_FINALIZER_MULTIPLIER: i64 = 0x2545_F491_4F6C_DD1D;
const SEQ_SALT_CONTINENT: i64 = 0x1001;
const SEQ_SALT_ZOOM_BASE: i64 = 0x2000;
const SEQ_SALT_ZOOM_STEP: i64 = 0x0101;
const SEQ_SALT_SNOW_VARIANT: i64 = 0x3001;
const SEQ_SALT_HILLS_VARIANT: i64 = 0x4001;
const SEQ_SALT_MUTANT_VARIANT: i64 = 0x5001;
const SEQ_SALT_RIVER_V_ACTIVE: i64 = 0x6001;
const SEQ_SALT_RIVER_H_ACTIVE: i64 = 0x6002;
const SEQ_SALT_RIVER_V_OFFSET: i64 = 0x6003;
const SEQ_SALT_RIVER_H_OFFSET: i64 = 0x6004;

/// Mixing formula candidate (UNVERIFIED P0): wrapping seed + per-layer
/// salt + cell coordinates, xor-shift/multiply finalised, then fed to
/// `java.util.Random` exactly. Deliberately uses wrapping arithmetic so
/// negative coordinates mix without panicking; correctness against
/// Mojang's `GenLayer` seeding is not claimed.
fn cell_seed(seed: i64, salt: i64, cx: i32, cz: i32) -> i64 {
    let mut h = seed
        .wrapping_add(salt.wrapping_mul(SEQ_SALT_MULTIPLIER))
        .wrapping_add((cx as i64).wrapping_mul(SEQ_CELL_X_MULTIPLIER))
        .wrapping_add((cz as i64).wrapping_mul(SEQ_CELL_Z_MULTIPLIER));
    h ^= h >> 33;
    h = h.wrapping_mul(SEQ_HASH_FINALIZER_MULTIPLIER);
    h ^= h >> 29;
    h
}

fn cell_random(seed: i64, salt: i64, cx: i32, cz: i32) -> JavaRandom {
    JavaRandom::new(cell_seed(seed, salt, cx, cz))
}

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
// GenLayer-style pipeline (point query over (x, z) -> logical biome ID).
// Internal IDs are logical u16 values 0..=167 (mutants are parent+128);
// the public surface converts via `BiomeId::from_raw_u8`, which preserves
// the signed-byte storage (129 is stored as -127 in real saves).
// ---------------------------------------------------------------------------

fn is_ocean_family(b: u16) -> bool {
    matches!(b, 0 | 10 | 24)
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

/// Continent/island layer: one seeded pick per continent cell
/// (candidate weighted land list + ocean fraction; UNVERIFIED P0).
fn continent_biome(seed: i64, cx: i32, cz: i32) -> u16 {
    // (biome, weight) candidate land distribution.
    const LAND_WEIGHTS: [(u16, i32); 13] = [
        (1, 18), // Plains
        (4, 16), // Forest
        (2, 10), // Desert
        (5, 12), // Taiga
        (3, 8),  // Extreme Hills
        (6, 6),  // Swamp
        (21, 8), // Jungle
        (35, 8), // Savanna
        (37, 4), // Mesa
        (12, 6), // Ice Plains
        (27, 6), // Birch Forest
        (30, 6), // Cold Taiga
        (14, 2), // Mushroom Island (rare)
    ];
    let mut rng = cell_random(seed, SEQ_SALT_CONTINENT, cx, cz);
    if rng.next_int_bound(100) < SEQ_CONTINENT_OCEAN_PCT {
        return 0; // Ocean
    }
    let total: i32 = LAND_WEIGHTS.iter().map(|(_, w)| *w).sum();
    let mut pick = rng.next_int_bound(total);
    for (biome, weight) in LAND_WEIGHTS {
        if pick < weight {
            return biome;
        }
        pick -= weight;
    }
    1 // unreachable given the weights sum to the bound; Plains fallback
}

/// Snow-variant layer at the variant scale (candidate): some ocean
/// becomes FrozenOcean, some plains become IcePlains, rare forest
/// becomes ColdTaiga. UNVERIFIED sequence/probabilities (P0 #4).
fn snow_variant(seed: i64, biome: u16, cx: i32, cz: i32) -> u16 {
    let mut rng = cell_random(seed, SEQ_SALT_SNOW_VARIANT, cx, cz);
    let roll = rng.next_int_bound(100);
    match biome {
        0 if roll < SEQ_FROZEN_OCEAN_PCT => 10,
        1 if roll < SEQ_ICE_PLAINS_FROM_PLAINS_PCT => 12,
        4 if roll < SEQ_COLD_TAIGA_FROM_FOREST_PCT => 30,
        _ => biome,
    }
}

/// Hills/variant layer at the variant scale (candidate): with
/// `SEQ_HILLS_PCT` chance a biome becomes its hills/plateau/edge form,
/// including the transitional forms Extreme Hills Edge (20), Jungle
/// Edge (23), Roofed Forest (29 from Forest), Mega Taiga (32 from
/// Taiga), Extreme Hills+ (34 from Extreme Hills) and Mesa Plateau
/// (39 from Mesa). UNVERIFIED (P0 #4/#6).
fn hills_variant(seed: i64, biome: u16, cx: i32, cz: i32) -> u16 {
    let mut rng = cell_random(seed, SEQ_SALT_HILLS_VARIANT, cx, cz);
    if rng.next_int_bound(100) >= SEQ_HILLS_PCT {
        return biome;
    }
    match biome {
        2 => 17,
        4 => {
            if rng.next_int_bound(5) == 0 {
                29
            } else {
                18
            }
        }
        5 => {
            if rng.next_int_bound(6) == 0 {
                32
            } else {
                19
            }
        }
        3 => {
            if rng.next_int_bound(2) == 0 {
                20
            } else {
                34
            }
        }
        12 => 13,
        21 => {
            if rng.next_int_bound(4) == 0 {
                23
            } else {
                22
            }
        }
        27 => 28,
        30 => 31,
        32 => 33,
        35 => 36,
        37 => {
            if rng.next_int_bound(2) == 0 {
                38
            } else {
                39
            }
        }
        _ => biome,
    }
}

/// Mutant layer (candidate): small chance to encode parent+128 where a
/// mutant is registered (Ice Spikes 140 via Ice Plains is the notable
/// case). Layer-space +128 encoding becomes the negative stored byte
/// only at the `BiomeId` conversion. UNVERIFIED (P0 #4).
fn mutant_variant(seed: i64, biome: u16, cx: i32, cz: i32) -> u16 {
    let mut rng = cell_random(seed, SEQ_SALT_MUTANT_VARIANT, cx, cz);
    if rng.next_int_bound(100) >= SEQ_MUTANT_PCT {
        return biome;
    }
    mutant_of(biome).unwrap_or(biome)
}

/// Shore target for a land biome next to ocean (candidate mapping):
/// Mushroom Island -> its shore, extreme/snow forms -> Stone/Cold
/// Beach, everything else -> Beach.
fn shore_for(b: u16) -> u16 {
    match b {
        14 => 15,
        16 | 25 | 26 => b,
        3 | 13 | 20 | 34 | 131 | 140 | 162 => 25,
        12 | 30 | 31 | 158 => 26,
        // ColdTaigaM (158) handled above; remaining snow mutants fall
        // through the generic cold check via the arms below.
        _ => 16,
    }
}

/// A seeded biome grid. `large` selects large biomes (continent cells
/// x4 linear, more zoom levels to reach 1 block; candidate scaling,
/// UNVERIFIED P0 — vanilla adjusts the zoom count, exact form golden-fit).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BiomeGrid {
    pub seed: i64,
    pub large: bool,
}

impl BiomeGrid {
    pub const fn new(seed: i64, large: bool) -> Self {
        Self { seed, large }
    }

    fn continent_cell(&self) -> i32 {
        if self.large {
            SEQ_CONTINENT_CELL_NORMAL * SEQ_CONTINENT_CELL_LARGE_FACTOR
        } else {
            SEQ_CONTINENT_CELL_NORMAL
        }
    }

    fn zoom_count(&self) -> usize {
        if self.large {
            SEQ_ZOOM_COUNT_LARGE
        } else {
            SEQ_ZOOM_COUNT_NORMAL
        }
    }

    /// One zoom step (fine -> coarse for the descending point query):
    /// parent = floor-div by 2 (correct for negative coords), then
    /// inherit the parent cell with candidate probability (normal zoom
    /// 3/4, fuzzy zoom 1/2) or step to a neighbouring parent cell.
    /// Vanilla zoom chooses among the 4 cells around a crossing; the
    /// exact neighbour set/probabilities are UNVERIFIED P0.
    fn zoom_parent(seed: i64, salt: i64, fuzzy: bool, x: i32, z: i32) -> (i32, i32) {
        let px = x.div_euclid(2);
        let pz = z.div_euclid(2);
        let mut rng = cell_random(seed, salt, x, z);
        let inherit = if fuzzy {
            rng.next_int_bound(2) == 0
        } else {
            rng.next_int_bound(4) != 0
        };
        if inherit {
            return (px, pz);
        }
        match rng.next_int_bound(3) {
            0 => (px.wrapping_add(1), pz),
            1 => (px, pz.wrapping_add(1)),
            _ => (px.wrapping_add(1), pz.wrapping_add(1)),
        }
    }

    /// Base pipeline (continent -> zooms -> snow/hills/mutant variants),
    /// evaluated as a descending ancestor walk: each zoom level keeps a
    /// single parent cell, so a point query is O(zoom depth) and the
    /// variant-scale cell is captured on the way down.
    fn base_biome_at(&self, x: i32, z: i32) -> u16 {
        let total = self.zoom_count();
        let mut cx = x;
        let mut cz = z;
        let (mut vx, mut vz) = (x, z);
        for idx in (0..total).rev() {
            // Fuzzy zooms candidate positions: first and third-from-last
            // (normal: indices 0 and 5 of 0..8). UNVERIFIED P0.
            let fuzzy = idx == 0 || idx + 3 == total;
            let salt =
                SEQ_SALT_ZOOM_BASE.wrapping_add((idx as i64).wrapping_mul(SEQ_SALT_ZOOM_STEP));
            let (px, pz) = Self::zoom_parent(self.seed, salt, fuzzy, cx, cz);
            cx = px;
            cz = pz;
            if idx == SEQ_ZOOMS_BEFORE_VARIANT {
                vx = cx;
                vz = cz;
            }
        }
        let continent = continent_biome(self.seed, cx, cz);
        let snowed = snow_variant(self.seed, continent, vx, vz);
        let hilled = hills_variant(self.seed, snowed, vx, vz);
        mutant_variant(self.seed, hilled, vx, vz)
    }

    fn neighbor_base(&self, x: i32, z: i32, dx: i32, dz: i32) -> u16 {
        self.base_biome_at(x.wrapping_add(dx), z.wrapping_add(dz))
    }

    /// Shore + deep-ocean refinement (candidate point-query form of the
    /// vanilla shore/deep-ocean layers): land within `SEQ_SHORE_DISTANCE`
    /// blocks (cardinal) of ocean becomes beach-family; ocean with no
    /// land within `SEQ_DEEP_OCEAN_DISTANCE` becomes Deep Ocean.
    fn shore_deep_layer(&self, x: i32, z: i32, base: u16) -> u16 {
        let d = SEQ_SHORE_DISTANCE;
        if is_ocean_family(base) {
            if base == 0 {
                let far = SEQ_DEEP_OCEAN_DISTANCE;
                let land_near = [(far, 0), (-far, 0), (0, far), (0, -far)]
                    .into_iter()
                    .any(|(dx, dz)| !is_ocean_family(self.neighbor_base(x, z, dx, dz)));
                if !land_near {
                    return 24;
                }
            }
            return base;
        }
        let ocean_near = [(d, 0), (-d, 0), (0, d), (0, -d)]
            .into_iter()
            .any(|(dx, dz)| is_ocean_family(self.neighbor_base(x, z, dx, dz)));
        if ocean_near {
            shore_for(base)
        } else {
            base
        }
    }

    fn river_offset(seed: i64, salt: i64, band: i32, spacing: i32) -> i32 {
        let mut rng = cell_random(seed, salt, 0, band);
        spacing / 4 + rng.next_int_bound(spacing / 2)
    }

    fn river_active(seed: i64, salt: i64, gx: i32, gz: i32) -> bool {
        cell_random(seed, salt, gx, gz).next_int_bound(100) < SEQ_RIVER_ACTIVE_PCT
    }

    /// River carve candidate: segmented axis-aligned lines on a coarse
    /// grid (spacing = continent cell). Vertical segments run within a
    /// z-band at an x offset seeded by the band; horizontal likewise.
    /// This approximates the vanilla RiverInit + zoom + RiverMix chain
    /// as a point query; exact river hash/shape is UNVERIFIED P0.
    fn is_river_point(&self, x: i32, z: i32) -> bool {
        let spacing = self.continent_cell();
        let gx = x.div_euclid(spacing);
        let gz = z.div_euclid(spacing);
        let lx = x.rem_euclid(spacing);
        let lz = z.rem_euclid(spacing);
        let vertical = Self::river_active(self.seed, SEQ_SALT_RIVER_V_ACTIVE, gx, gz)
            && (lx - Self::river_offset(self.seed, SEQ_SALT_RIVER_V_OFFSET, gz, spacing)).abs()
                <= SEQ_RIVER_HALF_WIDTH;
        let horizontal = Self::river_active(self.seed, SEQ_SALT_RIVER_H_ACTIVE, gx, gz)
            && (lz - Self::river_offset(self.seed, SEQ_SALT_RIVER_H_OFFSET, gx, spacing)).abs()
                <= SEQ_RIVER_HALF_WIDTH;
        vertical || horizontal
    }

    /// River mix: river cells take River (7), or Frozen River (11) when
    /// the underlying biome temperature is at/below the snow threshold.
    /// Ocean-family and mushroom biomes are not carved (candidate rule).
    fn river_layer(&self, x: i32, z: i32, post: u16) -> u16 {
        if is_ocean_family(post) || matches!(post, 14 | 15) {
            return post;
        }
        if !self.is_river_point(x, z) {
            return post;
        }
        let temp = biome_info(BiomeId::from_raw_u8(post as u8))
            .map(|i| i.temperature)
            .unwrap_or(0.5);
        if temp <= SEQ_FROZEN_RIVER_TEMP_MAX {
            11
        } else {
            7
        }
    }

    /// Biome ID at block coordinates `(x, z)` (floor-cell semantics for
    /// negatives via `div_euclid`; never panics, deterministic in
    /// `(seed, large, x, z)`). Always returns a registered biome.
    pub fn biome_at(&self, x: i32, z: i32) -> BiomeId {
        let base = self.base_biome_at(x, z);
        let post = self.shore_deep_layer(x, z, base);
        let logical = self.river_layer(x, z, post);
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
}
