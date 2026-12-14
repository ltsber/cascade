//! Populate-stage decoration for one `mc189_world::Chunk` (candidate).
//!
//! Scope: ore blobs, trees, and flora only. Lakes, dungeons, and structures
//! belong to other populate stages and are not generated here. Stage order
//! inside this module is fixed — ores (incl. dirt/gravel blobs, gated
//! emerald), then trees, then flora, matching the candidate populate order
//! `minables/ores -> decorations` (RESEARCH.md Agent 41, order M).
//!
//! RNG contract: there is no seeding in this file. The caller owns the
//! population RNG stream (`JavaRandom`, already seeded per-chunk by the
//! caller) and passes `&mut` in; every draw below consumes from that one
//! stream in the documented per-feature order. Any extra/missing draw
//! desyncs the rest of the chunk (WORLDGEN.md), so draw *order* is part of
//! the contract and is spelled out per function. Fully deterministic given
//! the incoming stream state.
//!
//! Chunk-local simplification (divergence, flagged): vanilla populate
//! writes in world coordinates and tree canopies can spill into neighbour
//! chunks. This module only ever writes chunk-local cells `0..16 x 0..256 x
//! 0..16`; candidates landing outside are skipped (their RNG draws are
//! still consumed, in order). A multi-chunk caller must later route writes
//! through a world writer to get border-crossing canopies back.
//!
//! Surface height is found by scanning blocks top-down, not from
//! `Chunk::heightmap` (a caller at populate time may hold a stale
//! heightmap; the scan is self-consistent with the blocks actually
//! present). Vanilla uses its heightmap — candidate divergence, flagged.
//!
//! Confidence tags: H/M/L follow RESEARCH.md usage. **No constant here is
//! golden-verified**; counts marked L are candidates to be fitted against
//! fresh 1.8.9 chunks (WORLDGEN.md P0 #7/#8, P1 decorator counts).
//!
//! Integration note: this file is not compiled into the crate until
//! central adds `pub mod decorate;` to `lib.rs` and a `mc189-world`
//! dependency to this crate's `Cargo.toml` (`mc189-core` and
//! `mc189-java-math` are used as-is).

use mc189_core::{BiomeId, BlockId, BlockState};
use mc189_java_math::JavaRandom;
use mc189_world::Chunk;

// ---------------------------------------------------------------------------
// Block IDs/states (1.8.9 numeric IDs, 4-bit meta in BlockState)
// ---------------------------------------------------------------------------

const fn bs(id: u8, meta: u8) -> BlockState {
    BlockState::new(BlockId::new(id), meta)
}

pub const AIR_ID: u8 = 0;
/// Stone, **all** metas are stone-family in 1.8.9: meta 0 = stone,
/// 1 = granite, 2 = polished granite, 3 = diorite, 4 = polished diorite,
/// 5 = andesite, 6 = polished andesite [M]. (A meta list of only "1-3"
/// would miss diorite/andesite variants.) Ore blobs replace this family.
pub const STONE_ID: u8 = 1;
pub const GRASS_BLOCK_ID: u8 = 2;
/// Dirt metas: 0 = dirt, 1 = coarse dirt, 2 = podzol [M]. Podzol is dirt
/// meta 2, not its own ID (cf. `biome.rs` PODZOL = bs(3,2)).
pub const DIRT_ID: u8 = 3;
pub const WATER_ID: u8 = 9;
pub const FLOWING_WATER_ID: u8 = 8;
pub const SAND_ID: u8 = 12; // meta 1 = red sand
pub const GRAVEL_ID: u8 = 13;
pub const COAL_ORE_ID: u8 = 16;
pub const LOG_ID: u8 = 17; // metas: 0 oak, 1 spruce, 2 birch, 3 jungle
pub const LEAVES_ID: u8 = 18; // metas: 0 oak, 1 spruce, 2 birch, 3 jungle
pub const LAPIS_ORE_ID: u8 = 21;
pub const GOLD_ORE_ID: u8 = 14;
pub const IRON_ORE_ID: u8 = 15;
pub const RED_FLOWER_ID: u8 = 38; // meta 0 poppy, 1 blue orchid, ...
pub const YELLOW_FLOWER_ID: u8 = 37; // dandelion
pub const BROWN_MUSHROOM_ID: u8 = 39;
pub const RED_MUSHROOM_ID: u8 = 40;
pub const DIAMOND_ORE_ID: u8 = 56;
pub const REDSTONE_ORE_ID: u8 = 73;
pub const CACTUS_ID: u8 = 81;
pub const REEDS_ID: u8 = 83; // sugar cane
pub const PUMPKIN_ID: u8 = 86;
pub const MYCELIUM_ID: u8 = 110;
pub const LILY_PAD_ID: u8 = 111;
pub const EMERALD_ORE_ID: u8 = 129;
pub const TALLGRASS_ID: u8 = 31; // meta 1 tall grass, 2 fern
pub const DEAD_BUSH_ID: u8 = 32;
/// Acacia/dark-oak wood (1.8 blocks): 161 leaves (meta 0 acacia,
/// 1 dark oak), 162 acacia log, 163 dark oak log [M].
pub const LEAVES2_ID: u8 = 161;
pub const ACACIA_LOG_ID: u8 = 162;
pub const DARK_OAK_LOG_ID: u8 = 163;

#[allow(dead_code)] // used by tests (ore predicates match on IDs, not this const)
const STONE: BlockState = bs(STONE_ID, 0);
const DIRT: BlockState = bs(DIRT_ID, 0);
const GRAVEL: BlockState = bs(GRAVEL_ID, 0);
const COAL_ORE: BlockState = bs(COAL_ORE_ID, 0);
const IRON_ORE: BlockState = bs(IRON_ORE_ID, 0);
const GOLD_ORE: BlockState = bs(GOLD_ORE_ID, 0);
const REDSTONE_ORE: BlockState = bs(REDSTONE_ORE_ID, 0);
const DIAMOND_ORE: BlockState = bs(DIAMOND_ORE_ID, 0);
const LAPIS_ORE: BlockState = bs(LAPIS_ORE_ID, 0);
const EMERALD_ORE: BlockState = bs(EMERALD_ORE_ID, 0);
const TALL_GRASS: BlockState = bs(TALLGRASS_ID, 1);
const FERN: BlockState = bs(TALLGRASS_ID, 2);
const DEAD_BUSH: BlockState = bs(DEAD_BUSH_ID, 0);
const POPPY: BlockState = bs(RED_FLOWER_ID, 0);
const BLUE_ORCHID: BlockState = bs(RED_FLOWER_ID, 1);
const DANDELION: BlockState = bs(YELLOW_FLOWER_ID, 0);
const BROWN_MUSHROOM: BlockState = bs(BROWN_MUSHROOM_ID, 0);
const RED_MUSHROOM: BlockState = bs(RED_MUSHROOM_ID, 0);
const CACTUS: BlockState = bs(CACTUS_ID, 0);
const REEDS: BlockState = bs(REEDS_ID, 0);
const PUMPKIN: BlockState = bs(PUMPKIN_ID, 0);
const LILY_PAD: BlockState = bs(LILY_PAD_ID, 0);

#[inline]
fn id_of(s: BlockState) -> u8 {
    s.id().get()
}

/// Stone family: block ID 1 with any meta (see `STONE_ID` doc). This is
/// the **only** family regular ore blobs replace — dirt is untouched by
/// ores (pinned by test). Dirt/gravel blobs use the wider predicate
/// stone|dirt|gravel in [`is_blob_replaceable`].
pub fn is_stone_family(s: BlockState) -> bool {
    id_of(s) == STONE_ID
}

/// Wide predicate used only by dirt/gravel blobs.
fn is_blob_replaceable(s: BlockState) -> bool {
    matches!(id_of(s), STONE_ID | DIRT_ID | GRAVEL_ID)
}

/// Tree/flora ground set per task candidate: grass block, dirt (any meta,
/// incl. podzol meta 2 and coarse dirt), mycelium, sand (any meta, incl.
/// red sand). [L — unified set; vanilla per-generator ground rules differ
/// in detail, golden-fit P1.]
pub fn is_tree_ground(s: BlockState) -> bool {
    matches!(id_of(s), GRASS_BLOCK_ID | DIRT_ID | MYCELIUM_ID | SAND_ID)
}

fn is_grassland_ground(s: BlockState) -> bool {
    matches!(id_of(s), GRASS_BLOCK_ID | DIRT_ID | MYCELIUM_ID)
}

fn is_mushroom_ground(s: BlockState) -> bool {
    is_stone_family(s) || matches!(id_of(s), DIRT_ID | MYCELIUM_ID)
}

fn is_dead_bush_ground(s: BlockState) -> bool {
    matches!(id_of(s), SAND_ID | DIRT_ID | GRASS_BLOCK_ID)
}

fn is_water(s: BlockState) -> bool {
    matches!(id_of(s), WATER_ID | FLOWING_WATER_ID)
}

// ---------------------------------------------------------------------------
// Ore table (Agent 41 table H, RESEARCH.md). "attempts / vein size / Y" —
// Y is the center-Y bound: center y = nextInt(max_y) (+ min 0), except
// lapis (triangular) and emerald (below). Placed blob candidates are NOT
// hard-clipped to y < max_y: max_y bounds only the vein center, and the
// blob walk may overshoot it (see `place_blob`).
// ---------------------------------------------------------------------------

pub const DIRT_ATTEMPTS: i32 = 20; // M (Agent 41)
pub const DIRT_VEIN_SIZE: i32 = 32; // M candidate
pub const DIRT_CENTER_Y_SPREAD: i32 = 256; // M candidate: center y = nextInt(256)
pub const GRAVEL_ATTEMPTS: i32 = 10; // M candidate
pub const GRAVEL_VEIN_SIZE: i32 = 32; // M candidate
pub const GRAVEL_CENTER_Y_SPREAD: i32 = 256; // M candidate

pub const COAL_ATTEMPTS: i32 = 20; // H
pub const COAL_VEIN_SIZE: i32 = 17; // H
pub const COAL_MAX_Y: i32 = 128; // H

pub const IRON_ATTEMPTS: i32 = 20; // H
pub const IRON_VEIN_SIZE: i32 = 9; // H
pub const IRON_MAX_Y: i32 = 64; // H

/// Gold: 2 attempts in 1.8.9. The mesa/plateau gold bonus is 1.10+ and is
/// deliberately ABSENT here [H].
pub const GOLD_ATTEMPTS: i32 = 2; // H
pub const GOLD_VEIN_SIZE: i32 = 9; // H
pub const GOLD_MAX_Y: i32 = 32; // H

pub const REDSTONE_ATTEMPTS: i32 = 8; // H
pub const REDSTONE_VEIN_SIZE: i32 = 8; // H
pub const REDSTONE_MAX_Y: i32 = 16; // H

pub const DIAMOND_ATTEMPTS: i32 = 1; // H
pub const DIAMOND_VEIN_SIZE: i32 = 8; // H
pub const DIAMOND_MAX_Y: i32 = 16; // H

pub const LAPIS_ATTEMPTS: i32 = 1; // H
pub const LAPIS_VEIN_SIZE: i32 = 7; // H
/// Lapis center Y candidate [L, roll composition UNVERIFIED]:
/// `center_y = LAPIS_CENTER_Y + (nextInt(SPREAD) - nextInt(SPREAD))`,
/// i.e. triangular peak at 16, range 1..=31 for spread 16.
pub const LAPIS_CENTER_Y: i32 = 16; // L
pub const LAPIS_TRIANGULAR_SPREAD: i32 = 16; // L

/// Emerald [formula L]: attempts = `3 + nextInt(6)` (3..=8), vein size 1,
/// `center_y = 4 + nextInt(28)` (4..=31), only when the chunk-center biome
/// is extreme-hills family (see [`EXTREME_HILLS_BIOMES`]). All UNVERIFIED.
pub const EMERALD_BASE_ATTEMPTS: i32 = 3; // L
pub const EMERALD_ATTEMPT_SPREAD: i32 = 6; // L
pub const EMERALD_VEIN_SIZE: i32 = 1; // L
pub const EMERALD_MIN_Y: i32 = 4; // L
pub const EMERALD_Y_SPREAD: i32 = 28; // L

// ---------------------------------------------------------------------------
// Biome helpers (IDs per `biome.rs` BIOME_TABLE / Agent 11 corrected table)
// ---------------------------------------------------------------------------

/// Extreme-hills family raw IDs: 3 Extreme Hills, 20 Extreme Hills Edge,
/// 34 Extreme Hills+, 131 Gravelly Mountains (Extreme Hills M),
/// 162 Extreme Hills+ M. Task set was {3, 34, 131, 162...}; 20 (Edge) is
/// the `...` member, included as candidate [L — vanilla's exact emerald
/// check may be only {3, 34}; golden-fit decides].
pub const EXTREME_HILLS_BIOMES: [u8; 5] = [3, 20, 34, 131, 162];

pub fn is_extreme_hills_biome(biome: BiomeId) -> bool {
    EXTREME_HILLS_BIOMES.contains(&biome.to_raw_u8())
}

/// Chunk-center biome: local (8, 8) (vanilla samples the biome at the
/// chunk-center world column).
pub fn center_biome(chunk: &Chunk) -> BiomeId {
    chunk.biome(8, 8)
}

fn is_swamp_biome(biome: BiomeId) -> bool {
    matches!(biome.to_raw_u8(), 6 | 134)
}

/// Plains family raw IDs: 1 Plains, 129 Plains M (mutant).
fn is_plains_biome(biome: BiomeId) -> bool {
    matches!(biome.to_raw_u8(), 1 | 129)
}

/// Lily pads: swamp/river, warm — frozen river (11) excluded [L].
fn is_lily_pad_biome(biome: BiomeId) -> bool {
    matches!(biome.to_raw_u8(), 6 | 7 | 134)
}

// ---------------------------------------------------------------------------
// Tree counts per biome (Agent 41: mostly L; default 10 candidate,
// jungle ~50, savanna ~1, disabled biomes sentinel 0)
// ---------------------------------------------------------------------------

pub const DEFAULT_TREES_PER_CHUNK: i32 = 10; // L candidate
pub const JUNGLE_TREES_PER_CHUNK: i32 = 50; // L
pub const JUNGLE_EDGE_TREES_PER_CHUNK: i32 = 10; // L
pub const SAVANNA_TREES_PER_CHUNK: i32 = 1; // L
pub const MEGA_TAIGA_TREES_PER_CHUNK: i32 = 20; // L
pub const SWAMP_TREES_PER_CHUNK: i32 = 10; // L (default candidate)
/// Sentinel for tree-less biomes (ocean/river/desert/beach/extreme-hills/
/// snow/mesa/mushroom/nether/end, and unregistered IDs which fall back to
/// Ocean per Agent 11). Loop runs zero times and consumes no draws.
/// Plains (1 | 129) also return this 0 sentinel from [`trees_per_chunk`],
/// but NOT because trees are disabled there — see
/// [`PLAINS_TREE_CHANCE_BOUND`]: plains use a separate single chance roll
/// in [`decorate_trees`], so the sentinel only means "zero loop attempts".
pub const TREES_DISABLED: i32 = 0; // L

/// Plains solitary-oak chance-roll bound [UNVERIFIED candidate]: in plains
/// biomes (raw 1 | 129) [`decorate_trees`] consumes exactly one
/// `nextInt(PLAINS_TREE_CHANCE_BOUND)` roll and, iff it is 0, makes one
/// small-oak attempt. The trees-per-chunk table count is ignored there.
pub const PLAINS_TREE_CHANCE_BOUND: i32 = 10;

/// Candidate `treesPerChunk` for a biome [L]. Mutants (raw >= 129) inherit
/// their parent's count. Plains (1 | 129) return the 0 sentinel
/// ([`TREES_DISABLED`]) as a special-roll marker, NOT "disabled": vanilla
/// plains grow occasional solitary oaks via a separate chance roll, which
/// [`decorate_trees`] models with [`PLAINS_TREE_CHANCE_BOUND`] instead of
/// this table (the table value is ignored for plains).
pub fn trees_per_chunk(biome: BiomeId) -> i32 {
    match biome.to_raw_u8() {
        // Forest family (incl. birch/roofed/flower mutants).
        4 | 18 | 27 | 28 | 29 | 132 | 155 | 156 | 157 => DEFAULT_TREES_PER_CHUNK,
        // Taiga family.
        5 | 19 | 30 | 31 | 133 | 158 => DEFAULT_TREES_PER_CHUNK,
        6 | 134 => SWAMP_TREES_PER_CHUNK,
        32 | 33 | 160 | 161 => MEGA_TAIGA_TREES_PER_CHUNK,
        21 | 22 | 149 => JUNGLE_TREES_PER_CHUNK,
        23 | 151 => JUNGLE_EDGE_TREES_PER_CHUNK,
        35 | 36 | 163 | 164 => SAVANNA_TREES_PER_CHUNK,
        // Plains: special-roll biome (see doc) — 0 loop attempts, but
        // decorate_trees still rolls PLAINS_TREE_CHANCE_BOUND once.
        1 | 129 => TREES_DISABLED,
        _ => TREES_DISABLED,
    }
}

// ---------------------------------------------------------------------------
// Flora/decorator attempt parameters
// ---------------------------------------------------------------------------

/// Base decorator *field* values [M per Agent 41]. Attempt counts in
/// [`DecorateParams`] are derived from these by candidate multipliers [L]
/// (RESEARCH.md: fields M x multipliers L).
pub const DECORATOR_DEFAULT_FLOWERS: i32 = 2; // M field
pub const DECORATOR_DEFAULT_GRASS: i32 = 1; // M field
pub const DECORATOR_DEFAULT_MUSHROOMS: i32 = 1; // M field
pub const DECORATOR_DEFAULT_REEDS: i32 = 10; // M field
pub const DECORATOR_DEFAULT_LILYPADS: i32 = 10; // M field
pub const DECORATOR_DEFAULT_DEAD_BUSH: i32 = 0; // M field candidate
pub const DECORATOR_DEFAULT_PUMPKINS: i32 = 1; // L field candidate
/// Tall-grass attempts = grass field x this [L].
pub const GRASS_ATTEMPT_MULTIPLIER: i32 = 10;
/// Flower attempts = flowers field x this [L].
pub const FLOWER_ATTEMPT_MULTIPLIER: i32 = 1;
/// Pumpkin attempts are additionally gated: per attempt, after the x/z
/// draws, `nextInt(PUMPKIN_ROLL_BOUND) == 0` must pass [L, "rare patch"].
pub const PUMPKIN_ROLL_BOUND: i32 = 16;
/// Blue-orchid roll inside swamp flower placement [L]: on a successful
/// swamp flower spot, `nextInt(BLUE_ORCHID_ROLL_BOUND) == 0` => blue orchid
/// (swamp only; nowhere else).
pub const BLUE_ORCHID_ROLL_BOUND: i32 = 10;
/// Fern roll: in fern-friendly biomes, `nextInt(FERN_ROLL_BOUND) == 0`
/// => fern instead of tall grass [L].
pub const FERN_ROLL_BOUND: i32 = 3;

/// Per-chunk flora/tree attempt counts (not placements — attempts may fail
/// ground/air checks). `trees_per_chunk` is the field the caller contract
/// hands to [`decorate_trees`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecorateParams {
    pub trees_per_chunk: i32,
    pub flowers: i32,
    pub grass: i32,
    pub mushrooms: i32,
    pub dead_bush: i32,
    pub cactus: i32,
    pub reeds: i32,
    pub lilypads: i32,
    pub pumpkins: i32,
}

impl DecorateParams {
    /// Candidate params for a biome [L]: base decorator fields times the
    /// multipliers above, with a small override table. Overrides are
    /// attempts, all L.
    pub fn for_biome(biome: BiomeId) -> Self {
        let mut p = Self {
            trees_per_chunk: trees_per_chunk(biome),
            flowers: DECORATOR_DEFAULT_FLOWERS * FLOWER_ATTEMPT_MULTIPLIER,
            grass: DECORATOR_DEFAULT_GRASS * GRASS_ATTEMPT_MULTIPLIER,
            mushrooms: DECORATOR_DEFAULT_MUSHROOMS,
            dead_bush: DECORATOR_DEFAULT_DEAD_BUSH,
            cactus: 0,
            reeds: DECORATOR_DEFAULT_REEDS,
            lilypads: 0,
            pumpkins: DECORATOR_DEFAULT_PUMPKINS,
        };
        match biome.to_raw_u8() {
            2 | 17 | 130 | 37 | 38 | 39 | 165 | 166 | 167 => {
                // Desert/mesa family [L]
                p.grass = 0;
                p.flowers = 0;
                p.dead_bush = 2;
                p.cactus = 10;
                p.reeds = 0;
                p.pumpkins = 0;
            }
            16 | 25 | 26 => {
                // Beach family [L]
                p.grass = 0;
                p.flowers = 0;
                p.dead_bush = 3;
                p.reeds = 0;
                p.pumpkins = 0;
            }
            6 | 134 => {
                // Swamp [L]
                p.flowers = 4;
                p.grass = 3 * GRASS_ATTEMPT_MULTIPLIER;
                p.lilypads = DECORATOR_DEFAULT_LILYPADS;
            }
            7 => {
                // River [L]
                p.lilypads = DECORATOR_DEFAULT_LILYPADS;
            }
            14 | 15 => {
                // Mushroom island [L]
                p.grass = 0;
                p.flowers = 0;
                p.mushrooms = 10;
            }
            132 => {
                // Flower forest [L]
                p.flowers = 20;
            }
            21 | 22 | 23 | 149 | 151 => {
                // Jungle family [L]
                p.grass = 25;
            }
            35 | 36 | 163 | 164 => {
                // Savanna [L]
                p.dead_bush = 1;
                p.cactus = 1;
                p.reeds = 0;
            }
            12 | 13 | 140 => {
                // Snow family [L]
                p.grass = 0;
                p.flowers = 0;
                p.dead_bush = 3;
                p.reeds = 0;
                p.pumpkins = 0;
            }
            _ => {}
        }
        p
    }
}

impl Default for DecorateParams {
    /// Base (no-biome) candidate params.
    fn default() -> Self {
        Self {
            trees_per_chunk: DEFAULT_TREES_PER_CHUNK,
            flowers: DECORATOR_DEFAULT_FLOWERS * FLOWER_ATTEMPT_MULTIPLIER,
            grass: DECORATOR_DEFAULT_GRASS * GRASS_ATTEMPT_MULTIPLIER,
            mushrooms: DECORATOR_DEFAULT_MUSHROOMS,
            dead_bush: DECORATOR_DEFAULT_DEAD_BUSH,
            cactus: 0,
            reeds: DECORATOR_DEFAULT_REEDS,
            lilypads: 0,
            pumpkins: DECORATOR_DEFAULT_PUMPKINS,
        }
    }
}

// ---------------------------------------------------------------------------
// Chunk-local access helpers
// ---------------------------------------------------------------------------

#[inline]
fn in_chunk(x: i32, z: i32) -> bool {
    (0..16).contains(&x) && (0..16).contains(&z)
}

fn get_local(chunk: &Chunk, x: i32, y: i32, z: i32) -> Option<BlockState> {
    if !in_chunk(x, z) || !(0..256).contains(&y) {
        return None;
    }
    Some(chunk.get(x as u8, y as u16, z as u8))
}

fn set_local(chunk: &mut Chunk, x: i32, y: i32, z: i32, state: BlockState) -> bool {
    if get_local(chunk, x, y, z).is_none() {
        return false;
    }
    // y/x/z proven in range above; Chunk::set can only fail on y>=256.
    chunk.set(x as u8, y as u16, z as u8, state).is_ok()
}

/// Topmost non-air, non-water block in a column (scan, see module doc).
/// Returns the y of that block itself (the ground block).
fn surface_y(chunk: &Chunk, x: i32, z: i32) -> Option<i32> {
    if !in_chunk(x, z) {
        return None;
    }
    for y in (0..256).rev() {
        let s = chunk.get(x as u8, y as u16, z as u8);
        if !s.is_air() && !is_water(s) {
            return Some(y);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Ore blobs
// ---------------------------------------------------------------------------

/// Triangular offset candidate [UNVERIFIED blob walk]:
/// `nextInt(size) - nextInt(size)`, range `-(size-1)..=(size-1)`, peaked
/// at 0. Two draws per call even for size 1 (bound-1 draws consume the
/// underlying stream like Java `nextInt(1)` does).
pub fn triangular_offset(rand: &mut JavaRandom, size: i32) -> i32 {
    debug_assert!(size >= 1);
    if size <= 1 {
        // Still consume exactly two bound-1 draws, as the formula states.
        let a = rand.next_int_bound(1);
        let b = rand.next_int_bound(1);
        return a - b;
    }
    rand.next_int_bound(size) - rand.next_int_bound(size)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BlobReplace {
    /// Regular ores: stone family only (dirt untouched).
    StoneOnly,
    /// Dirt/gravel blobs: stone | dirt | gravel.
    StoneDirtGravel,
}

/// Place one blob: `size` candidates, each
/// `center + (tri(size), tri(size), tri(size))` with per-candidate draw
/// order dx, dy, dz (documented stream contract). A candidate is written
/// only if it is inside this chunk and the current block matches the
/// replace predicate. There is NO placed-Y hard clip: callers bound only
/// the vein *center* Y (which may then be below the chunk), so blob
/// candidates may overshoot the center bound by up to `size - 1` in Y.
/// Draws are consumed for every candidate regardless of placement.
/// Returns the number of blocks placed.
#[allow(clippy::too_many_arguments)] // blob center+size+state+mode; internal helper
fn place_blob(
    chunk: &mut Chunk,
    rand: &mut JavaRandom,
    center_x: i32,
    center_y: i32,
    center_z: i32,
    size: i32,
    state: BlockState,
    mode: BlobReplace,
) -> usize {
    let mut placed = 0usize;
    for _ in 0..size.max(0) {
        let dx = triangular_offset(rand, size);
        let dy = triangular_offset(rand, size);
        let dz = triangular_offset(rand, size);
        let (x, y, z) = (center_x + dx, center_y + dy, center_z + dz);
        let Some(cur) = get_local(chunk, x, y, z) else {
            continue;
        };
        let ok = match mode {
            BlobReplace::StoneOnly => is_stone_family(cur),
            BlobReplace::StoneDirtGravel => is_blob_replaceable(cur),
        };
        if ok && set_local(chunk, x, y, z, state) {
            placed += 1;
        }
    }
    placed
}

/// Place a single stone-only ore blob at an explicit center (candidate
/// blob walk, see [`triangular_offset`]). Public for tests/callers that
/// place veins themselves. Returns blocks placed.
pub fn place_ore_blob(
    chunk: &mut Chunk,
    rand: &mut JavaRandom,
    center_x: i32,
    center_y: i32,
    center_z: i32,
    size: i32,
    ore: BlockState,
) -> usize {
    place_blob(
        chunk,
        rand,
        center_x,
        center_y,
        center_z,
        size,
        ore,
        BlobReplace::StoneOnly,
    )
}

#[allow(clippy::too_many_arguments)] // attempts+size+center bounds+state+mode; internal helper
fn generate_veins(
    chunk: &mut Chunk,
    rand: &mut JavaRandom,
    attempts: i32,
    vein_size: i32,
    center_y_base: i32,
    center_y_spread: i32,
    state: BlockState,
    mode: BlobReplace,
) {
    for _ in 0..attempts.max(0) {
        // Draw order per attempt: x (nextInt(16)), y, z (nextInt(16)).
        let cx = rand.next_int_bound(16);
        let cy = center_y_base + rand.next_int_bound(center_y_spread);
        let cz = rand.next_int_bound(16);
        place_blob(chunk, rand, cx, cy, cz, vein_size, state, mode);
    }
}

/// Generate `attempts` stone-only veins with center
/// `y = min_y + nextInt(max_y_exclusive - min_y)`. `max_y_exclusive`
/// bounds only the center; placed candidates are NOT hard-clipped to it
/// and may overshoot by up to `vein_size - 1` in Y (see [`place_blob`]).
/// Draw order per attempt: x, y, z, then blob candidates dx/dy/dz each.
pub fn generate_ore_veins(
    chunk: &mut Chunk,
    rand: &mut JavaRandom,
    attempts: i32,
    vein_size: i32,
    min_y: i32,
    max_y_exclusive: i32,
    ore: BlockState,
) {
    debug_assert!(max_y_exclusive > min_y);
    generate_veins(
        chunk,
        rand,
        attempts,
        vein_size,
        min_y,
        max_y_exclusive - min_y,
        ore,
        BlobReplace::StoneOnly,
    );
}

/// Lapis center-Y candidate [L]: `16 + (nextInt(16) - nextInt(16))`.
/// Two draws. Range 1..=31.
pub fn lapis_center_y(rand: &mut JavaRandom) -> i32 {
    LAPIS_CENTER_Y
        + (rand.next_int_bound(LAPIS_TRIANGULAR_SPREAD)
            - rand.next_int_bound(LAPIS_TRIANGULAR_SPREAD))
}

/// Emerald attempt-count draw [L]: `3 + nextInt(6)`. One draw. Only call
/// (and only draw) when the extreme-hills gate passes — gated-out chunks
/// consume no emerald draws (stream-order candidate, flagged).
pub fn emerald_attempt_count(rand: &mut JavaRandom) -> i32 {
    EMERALD_BASE_ATTEMPTS + rand.next_int_bound(EMERALD_ATTEMPT_SPREAD)
}

/// All ore-stage features, in fixed order: dirt blobs, gravel blobs,
/// coal, iron, gold (no mesa bonus), redstone, diamond, lapis, emerald
/// (extreme-hills gated). Center-Y draws per attempt: x, y, z except
/// lapis: x, triangular-y (2 draws), z; emerald: attempt-count draw once
/// (only if gated in), then per attempt x, y, z.
pub fn decorate_ores(chunk: &mut Chunk, rand: &mut JavaRandom) {
    // Regular ores: *_MAX_Y bounds only the vein center Y; placed blob
    // candidates are not hard-clipped to it (see `place_blob`).
    generate_veins(
        chunk,
        rand,
        DIRT_ATTEMPTS,
        DIRT_VEIN_SIZE,
        0,
        DIRT_CENTER_Y_SPREAD,
        DIRT,
        BlobReplace::StoneDirtGravel,
    );
    generate_veins(
        chunk,
        rand,
        GRAVEL_ATTEMPTS,
        GRAVEL_VEIN_SIZE,
        0,
        GRAVEL_CENTER_Y_SPREAD,
        GRAVEL,
        BlobReplace::StoneDirtGravel,
    );
    generate_veins(
        chunk,
        rand,
        COAL_ATTEMPTS,
        COAL_VEIN_SIZE,
        0,
        COAL_MAX_Y,
        COAL_ORE,
        BlobReplace::StoneOnly,
    );
    generate_veins(
        chunk,
        rand,
        IRON_ATTEMPTS,
        IRON_VEIN_SIZE,
        0,
        IRON_MAX_Y,
        IRON_ORE,
        BlobReplace::StoneOnly,
    );
    generate_veins(
        chunk,
        rand,
        GOLD_ATTEMPTS,
        GOLD_VEIN_SIZE,
        0,
        GOLD_MAX_Y,
        GOLD_ORE,
        BlobReplace::StoneOnly,
    );
    generate_veins(
        chunk,
        rand,
        REDSTONE_ATTEMPTS,
        REDSTONE_VEIN_SIZE,
        0,
        REDSTONE_MAX_Y,
        REDSTONE_ORE,
        BlobReplace::StoneOnly,
    );
    generate_veins(
        chunk,
        rand,
        DIAMOND_ATTEMPTS,
        DIAMOND_VEIN_SIZE,
        0,
        DIAMOND_MAX_Y,
        DIAMOND_ORE,
        BlobReplace::StoneOnly,
    );
    // Lapis: special triangular center-Y loop [L].
    for _ in 0..LAPIS_ATTEMPTS.max(0) {
        let cx = rand.next_int_bound(16);
        let cy = lapis_center_y(rand);
        let cz = rand.next_int_bound(16);
        place_blob(
            chunk,
            rand,
            cx,
            cy,
            cz,
            LAPIS_VEIN_SIZE,
            LAPIS_ORE,
            BlobReplace::StoneOnly,
        );
    }
    // Emerald: gated on chunk-center biome before any emerald draw [L].
    if is_extreme_hills_biome(center_biome(chunk)) {
        let attempts = emerald_attempt_count(rand);
        for _ in 0..attempts.max(0) {
            let cx = rand.next_int_bound(16);
            let cy = EMERALD_MIN_Y + rand.next_int_bound(EMERALD_Y_SPREAD);
            let cz = rand.next_int_bound(16);
            place_blob(
                chunk,
                rand,
                cx,
                cy,
                cz,
                EMERALD_VEIN_SIZE,
                EMERALD_ORE,
                BlobReplace::StoneOnly,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Trees (simplified generator shapes per Agent 41 table; shapes M,
// exact leaf patterns L — candidate simplifications, golden-fit P1)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeKind {
    SmallOak,
    Birch,
    Spruce,
    Acacia,
    DarkOak,
    JungleSmall,
    /// 2x2 mega jungle (trunk 10..=29 per Agent 41 [M] range).
    JungleMega,
}

pub const OAK_TRUNK_MIN: i32 = 4; // trunk 4..=6 [M: oak 4-6]
pub const OAK_TRUNK_SPREAD: i32 = 3;
pub const BIRCH_TRUNK_MIN: i32 = 5; // trunk 5..=7 [M]
pub const BIRCH_TRUNK_SPREAD: i32 = 3;
pub const SPRUCE_TRUNK_MIN: i32 = 6; // trunk 6..=9 [L]
pub const SPRUCE_TRUNK_SPREAD: i32 = 4;
pub const DARK_OAK_TRUNK_MIN: i32 = 5; // 2x2 trunk 5..=7 [L]
pub const DARK_OAK_TRUNK_SPREAD: i32 = 3;
pub const JUNGLE_SMALL_TRUNK_MIN: i32 = 4; // [L]
pub const JUNGLE_SMALL_TRUNK_SPREAD: i32 = 6;
pub const JUNGLE_MEGA_TRUNK_MIN: i32 = 10; // 10..=29 [M range]
pub const JUNGLE_MEGA_TRUNK_SPREAD: i32 = 20;
/// Mega-jungle selection roll [L]: `nextInt(5) == 0` => mega (only draw
/// in tree-kind selection, and only for jungle-family biomes).
pub const JUNGLE_MEGA_ROLL_BOUND: i32 = 5;
/// Acacia lean steps = `1 + nextInt(ACACIA_LEAN_SPREAD)` [L].
pub const ACACIA_LEAN_SPREAD: i32 = 2;

fn wood_states(kind: TreeKind) -> (BlockState, BlockState) {
    match kind {
        TreeKind::SmallOak => (bs(LOG_ID, 0), bs(LEAVES_ID, 0)),
        TreeKind::Spruce => (bs(LOG_ID, 1), bs(LEAVES_ID, 1)),
        TreeKind::Birch => (bs(LOG_ID, 2), bs(LEAVES_ID, 2)),
        TreeKind::JungleSmall | TreeKind::JungleMega => (bs(LOG_ID, 3), bs(LEAVES_ID, 3)),
        TreeKind::Acacia => (bs(ACACIA_LOG_ID, 0), bs(LEAVES2_ID, 0)),
        TreeKind::DarkOak => (bs(DARK_OAK_LOG_ID, 0), bs(LEAVES2_ID, 1)),
    }
}

/// Tree-kind selection by center biome [L]. Consumes a draw only for
/// jungle-family biomes (mega roll); all other kinds are draw-free.
pub fn tree_kind_for_biome(biome: BiomeId, rand: &mut JavaRandom) -> TreeKind {
    match biome.to_raw_u8() {
        21 | 22 | 149 => {
            if rand.next_int_bound(JUNGLE_MEGA_ROLL_BOUND) == 0 {
                TreeKind::JungleMega
            } else {
                TreeKind::JungleSmall
            }
        }
        23 | 151 => TreeKind::JungleSmall,
        35 | 36 | 163 | 164 => TreeKind::Acacia,
        29 | 157 => TreeKind::DarkOak,
        27 | 28 | 155 | 156 => TreeKind::Birch,
        5 | 19 | 30 | 31 | 32 | 33 | 133 | 158 | 160 | 161 => TreeKind::Spruce,
        _ => TreeKind::SmallOak,
    }
}

fn set_if_air(chunk: &mut Chunk, x: i32, y: i32, z: i32, state: BlockState) -> bool {
    match get_local(chunk, x, y, z) {
        Some(s) if s.is_air() => set_local(chunk, x, y, z, state),
        _ => false,
    }
}

/// Square leaf layer centered (cx,cz) at y, radius `r` (side 2r+1);
/// corners skipped when `skip_corners`. Leaves only into air.
fn leaf_layer(
    chunk: &mut Chunk,
    cx: i32,
    cz: i32,
    y: i32,
    r: i32,
    leaf: BlockState,
    skip_corners: bool,
) {
    for dx in -r..=r {
        for dz in -r..=r {
            if skip_corners && dx.abs() == r && dz.abs() == r && r > 0 {
                continue;
            }
            set_if_air(chunk, cx + dx, y, cz + dz, leaf);
        }
    }
}

/// Rectangular leaf layer x0..=x1, z0..=z1 at y; rect corners skipped
/// when `skip_corners`. Leaves only into air.
#[allow(clippy::too_many_arguments)] // rect bounds+y+leaf+flag; internal helper
fn leaf_rect(
    chunk: &mut Chunk,
    x0: i32,
    x1: i32,
    z0: i32,
    z1: i32,
    y: i32,
    leaf: BlockState,
    skip_corners: bool,
) {
    for x in x0..=x1 {
        for z in z0..=z1 {
            if skip_corners && (x == x0 || x == x1) && (z == z0 || z == z1) && x1 > x0 && z1 > z0 {
                continue;
            }
            set_if_air(chunk, x, y, z, leaf);
        }
    }
}

/// Plus-shaped leaf layer (center + 4 neighbours) at y, into air only.
fn leaf_plus(chunk: &mut Chunk, cx: i32, cz: i32, y: i32, leaf: BlockState) {
    for (dx, dz) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
        set_if_air(chunk, cx + dx, y, cz + dz, leaf);
    }
}

fn is_air_or_leaves(s: BlockState) -> bool {
    s.is_air() || matches!(id_of(s), LEAVES_ID | LEAVES2_ID)
}

/// Every cell in column (x,z), y_lo..=y_hi inclusive, must be in-chunk
/// and air-or-leaves.
fn column_is_clear(chunk: &Chunk, x: i32, z: i32, y_lo: i32, y_hi: i32) -> bool {
    if !in_chunk(x, z) {
        return false;
    }
    (y_lo..=y_hi).all(|y| match get_local(chunk, x, y, z) {
        Some(s) => is_air_or_leaves(s),
        None => false,
    })
}

/// Ground check at (x, ground_y, z): in-chunk and [`is_tree_ground`].
fn ground_ok(chunk: &Chunk, x: i32, ground_y: i32, z: i32) -> bool {
    match get_local(chunk, x, ground_y, z) {
        Some(s) => is_tree_ground(s),
        None => false,
    }
}

/// Grow one tree with its base on the ground block at `(x, ground_y, z)`
/// (trunk starts at `ground_y + 1`). Returns false without writing if the
/// ground check, chunk fit (2x2 kinds), or column clearance fails.
/// Draw order: fit/ground checks first (no draws), then the trunk-height
/// draw — except acacia, whose path needs its direction/lean draws before
/// clearance can be checked (documented per-generator below). Leaves are
/// written only into air; trunk blocks overwrite air/leaves. Canopy cells
/// outside this chunk are clipped (module-doc simplification).
pub fn grow_tree(
    chunk: &mut Chunk,
    rand: &mut JavaRandom,
    kind: TreeKind,
    x: i32,
    ground_y: i32,
    z: i32,
) -> bool {
    match kind {
        TreeKind::SmallOak => grow_oak_like(chunk, rand, kind, x, ground_y, z),
        TreeKind::Birch => grow_oak_like(chunk, rand, kind, x, ground_y, z),
        TreeKind::JungleSmall => grow_oak_like(chunk, rand, kind, x, ground_y, z),
        TreeKind::Spruce => grow_spruce(chunk, rand, x, ground_y, z),
        TreeKind::Acacia => grow_acacia(chunk, rand, x, ground_y, z),
        TreeKind::DarkOak => grow_dark_oak(chunk, rand, x, ground_y, z),
        TreeKind::JungleMega => grow_jungle_mega(chunk, rand, x, ground_y, z),
    }
}

fn trunk_height(rand: &mut JavaRandom, min: i32, spread: i32) -> i32 {
    min + rand.next_int_bound(spread)
}

/// Oak/birch/jungle-small shared simplified shape [L]: two radius-2 leaf
/// layers (corners skipped), one radius-1 layer (corners skipped for oak/
/// jungle, full for birch), plus layer(s) on top. Jungle-small differs
/// only in height range and log/leaf metas here (no vine/branch detail).
fn grow_oak_like(
    chunk: &mut Chunk,
    rand: &mut JavaRandom,
    kind: TreeKind,
    x: i32,
    ground_y: i32,
    z: i32,
) -> bool {
    if !ground_ok(chunk, x, ground_y, z) {
        return false;
    }
    let (min, spread) = match kind {
        TreeKind::Birch => (BIRCH_TRUNK_MIN, BIRCH_TRUNK_SPREAD),
        TreeKind::JungleSmall => (JUNGLE_SMALL_TRUNK_MIN, JUNGLE_SMALL_TRUNK_SPREAD),
        _ => (OAK_TRUNK_MIN, OAK_TRUNK_SPREAD),
    };
    let height = trunk_height(rand, min, spread);
    let top = ground_y + height;
    if !column_is_clear(chunk, x, z, ground_y + 1, top + 1) {
        return false;
    }
    let (log, leaf) = wood_states(kind);
    leaf_layer(chunk, x, z, top - 2, 2, leaf, true);
    leaf_layer(chunk, x, z, top - 1, 2, leaf, true);
    if kind == TreeKind::Birch {
        leaf_layer(chunk, x, z, top, 1, leaf, false);
    } else {
        leaf_layer(chunk, x, z, top, 1, leaf, true);
    }
    leaf_plus(chunk, x, z, top + 1, leaf);
    for y in (ground_y + 1)..=top {
        set_local(chunk, x, y, z, log);
    }
    true
}

/// Spruce cone [L]: radius-2 layers near the canopy base narrowing to
/// radius 1, plus layer on top.
fn grow_spruce(chunk: &mut Chunk, rand: &mut JavaRandom, x: i32, ground_y: i32, z: i32) -> bool {
    if !ground_ok(chunk, x, ground_y, z) {
        return false;
    }
    let height = trunk_height(rand, SPRUCE_TRUNK_MIN, SPRUCE_TRUNK_SPREAD);
    let top = ground_y + height;
    if !column_is_clear(chunk, x, z, ground_y + 1, top + 1) {
        return false;
    }
    let (log, leaf) = wood_states(TreeKind::Spruce);
    for y in (ground_y + 2)..=(top - 1) {
        let r = if y <= ground_y + 3 { 2 } else { 1 };
        leaf_layer(chunk, x, z, y, r, leaf, r == 2);
    }
    leaf_plus(chunk, x, z, top, leaf);
    for y in (ground_y + 1)..=top {
        set_local(chunk, x, y, z, log);
    }
    true
}

/// Acacia [L simplified]: trunk rises 2, then leans `1 + nextInt(2)` steps
/// in a random cardinal direction (draw order: direction `nextInt(4)`,
/// then lean `nextInt(ACACIA_LEAN_SPREAD)` — drawn before clearance, the
/// documented exception), ending in flat leaf pads: a radius-2 layer at
/// the top point, a radius-1 layer above it, and a radius-1 pad offset
/// back toward the trunk base at the top y.
fn grow_acacia(chunk: &mut Chunk, rand: &mut JavaRandom, x: i32, ground_y: i32, z: i32) -> bool {
    if !ground_ok(chunk, x, ground_y, z) {
        return false;
    }
    let dir = rand.next_int_bound(4);
    let (dx, dz) = match dir {
        0 => (1, 0),
        1 => (-1, 0),
        2 => (0, 1),
        _ => (0, -1),
    };
    let lean = 1 + rand.next_int_bound(ACACIA_LEAN_SPREAD);
    let mut points: Vec<(i32, i32, i32)> = vec![(x, ground_y + 1, z), (x, ground_y + 2, z)];
    let (mut cx, mut cz) = (x, z);
    for i in 0..lean {
        cx += dx;
        cz += dz;
        points.push((cx, ground_y + 3 + i, cz));
    }
    let Some(&(tx, ty, tz)) = points.last() else {
        return false;
    };
    let clear = points.iter().all(
        |&(px, py, pz)| matches!(get_local(chunk, px, py, pz), Some(s) if is_air_or_leaves(s)),
    ) && matches!(get_local(chunk, tx, ty + 1, tz), Some(s) if is_air_or_leaves(s));
    if !clear {
        return false;
    }
    let (log, leaf) = wood_states(TreeKind::Acacia);
    leaf_layer(chunk, tx, tz, ty, 2, leaf, true);
    leaf_layer(chunk, tx, tz, ty + 1, 1, leaf, false);
    leaf_layer(chunk, tx - dx, tz - dz, ty, 1, leaf, false);
    for &(px, py, pz) in &points {
        set_local(chunk, px, py, pz, log);
    }
    true
}

/// 2x2 fit + ground + column clearance shared by dark oak / mega jungle.
/// `top` is the top trunk y. No draws.
fn two_by_two_clear(chunk: &Chunk, x: i32, ground_y: i32, z: i32, top: i32) -> bool {
    if x + 1 > 15 || z + 1 > 15 {
        return false;
    }
    for (cx, cz) in [(x, z), (x + 1, z), (x, z + 1), (x + 1, z + 1)] {
        if !ground_ok(chunk, cx, ground_y, cz) {
            return false;
        }
        if !column_is_clear(chunk, cx, cz, ground_y + 1, top + 1) {
            return false;
        }
    }
    true
}

fn set_two_by_two_trunk(
    chunk: &mut Chunk,
    x: i32,
    ground_y: i32,
    z: i32,
    top: i32,
    log: BlockState,
) {
    for (cx, cz) in [(x, z), (x + 1, z), (x, z + 1), (x + 1, z + 1)] {
        for y in (ground_y + 1)..=top {
            set_local(chunk, cx, y, cz, log);
        }
    }
}

/// Dark oak [L simplified]: 2x2 trunk, two footprint layers
/// (x-1..=x+2, corners skipped) below the top, one such layer at the top,
/// and the 2x2 block above.
fn grow_dark_oak(chunk: &mut Chunk, rand: &mut JavaRandom, x: i32, ground_y: i32, z: i32) -> bool {
    if x + 1 > 15 || z + 1 > 15 {
        return false;
    }
    if !ground_ok(chunk, x, ground_y, z) {
        return false;
    }
    let height = trunk_height(rand, DARK_OAK_TRUNK_MIN, DARK_OAK_TRUNK_SPREAD);
    let top = ground_y + height;
    if !two_by_two_clear(chunk, x, ground_y, z, top) {
        return false;
    }
    let (log, leaf) = wood_states(TreeKind::DarkOak);
    for y in [top - 2, top - 1, top] {
        leaf_rect(chunk, x - 1, x + 2, z - 1, z + 2, y, leaf, true);
    }
    leaf_rect(chunk, x, x + 1, z, z + 1, top + 1, leaf, false);
    set_two_by_two_trunk(chunk, x, ground_y, z, top, log);
    true
}

/// Mega jungle [L simplified]: 2x2 trunk (10..=29), wider lower canopy
/// rects (x-2..=x+3, corners skipped) narrowing upward, 2x2 cap above.
fn grow_jungle_mega(
    chunk: &mut Chunk,
    rand: &mut JavaRandom,
    x: i32,
    ground_y: i32,
    z: i32,
) -> bool {
    if x + 1 > 15 || z + 1 > 15 {
        return false;
    }
    if !ground_ok(chunk, x, ground_y, z) {
        return false;
    }
    let height = trunk_height(rand, JUNGLE_MEGA_TRUNK_MIN, JUNGLE_MEGA_TRUNK_SPREAD);
    let top = ground_y + height;
    if !two_by_two_clear(chunk, x, ground_y, z, top) {
        return false;
    }
    let (log, leaf) = wood_states(TreeKind::JungleMega);
    leaf_rect(chunk, x - 2, x + 3, z - 2, z + 3, top - 3, leaf, true);
    leaf_rect(chunk, x - 2, x + 3, z - 2, z + 3, top - 2, leaf, true);
    leaf_rect(chunk, x - 1, x + 2, z - 1, z + 2, top - 1, leaf, true);
    leaf_rect(chunk, x - 1, x + 2, z - 1, z + 2, top, leaf, true);
    leaf_rect(chunk, x, x + 1, z, z + 1, top + 1, leaf, false);
    set_two_by_two_trunk(chunk, x, ground_y, z, top, log);
    true
}

/// Tree attempts for one chunk. `trees_per_chunk` is passed by the caller
/// (see [`trees_per_chunk`] for the per-biome candidate table).
///
/// Plains exception: the chunk-center biome is sampled BEFORE any
/// `trees_per_chunk <= 0` early return. For plains (raw 1 | 129) the
/// `trees_per_chunk` parameter is IGNORED (the table returns the 0
/// sentinel there, meaning special-roll — not disabled): exactly one
/// chance roll `nextInt(PLAINS_TREE_CHANCE_BOUND)` is consumed, and iff
/// it is 0, one small-oak attempt is made (x/z draws, surface scan with
/// no draws, ground check, [`grow_tree`] `SmallOak`). A failed roll
/// consumes no further draws. On a failed roll (or failed attempt) the
/// function returns after that single branch.
///
/// Non-plains: `trees_per_chunk <= 0` runs zero attempts and consumes
/// no draws. Per attempt draw order: x `nextInt(16)`, z `nextInt(16)`,
/// then (only on a ground-ok spot) the tree-kind selection draw (jungle
/// biomes only), then the generator's own draws (see [`grow_tree`]).
pub fn decorate_trees(chunk: &mut Chunk, rand: &mut JavaRandom, trees_per_chunk: i32) {
    let biome = center_biome(chunk);
    if is_plains_biome(biome) {
        if rand.next_int_bound(PLAINS_TREE_CHANCE_BOUND) == 0 {
            let x = rand.next_int_bound(16);
            let z = rand.next_int_bound(16);
            let Some(gy) = surface_y(chunk, x, z) else {
                return;
            };
            if !ground_ok(chunk, x, gy, z) {
                return;
            }
            grow_tree(chunk, rand, TreeKind::SmallOak, x, gy, z);
        }
        return;
    }
    if trees_per_chunk <= 0 {
        return;
    }
    for _ in 0..trees_per_chunk {
        let x = rand.next_int_bound(16);
        let z = rand.next_int_bound(16);
        let Some(gy) = surface_y(chunk, x, z) else {
            continue;
        };
        if !ground_ok(chunk, x, gy, z) {
            continue;
        }
        let kind = tree_kind_for_biome(biome, rand);
        grow_tree(chunk, rand, kind, x, gy, z);
    }
}

// ---------------------------------------------------------------------------
// Flora (simplified placements [L]; ground/air rules per feature below.
// Common draw order per attempt: x nextInt(16), z nextInt(16), surface
// scan (no draws), ground/air checks (no draws), then the feature's type
// roll (only on a successful spot) — documented stream candidate.)
// ---------------------------------------------------------------------------

fn is_fern_biome(biome: BiomeId) -> bool {
    // Taiga/jungle families [L].
    matches!(
        biome.to_raw_u8(),
        5 | 19 | 21 | 22 | 23 | 30 | 31 | 32 | 33 | 133 | 149 | 151 | 158 | 160 | 161
    )
}

fn spot(
    chunk: &Chunk,
    rand: &mut JavaRandom,
    ground: fn(BlockState) -> bool,
) -> Option<(i32, i32, i32)> {
    let x = rand.next_int_bound(16);
    let z = rand.next_int_bound(16);
    let gy = surface_y(chunk, x, z)?;
    let g = get_local(chunk, x, gy, z)?;
    if !ground(g) {
        return None;
    }
    // Air above the ground block is required for plant features.
    match get_local(chunk, x, gy + 1, z) {
        Some(s) if s.is_air() => Some((x, gy, z)),
        _ => None,
    }
}

/// Flora features in fixed order: tall grass/fern, flowers, mushrooms,
/// dead bush, cactus, reeds, pumpkins, lily pads. Attempt counts come
/// from `params` (see [`DecorateParams::for_biome`]). Type-roll draws
/// happen only on successful ground+air spots, after the x/z draws:
/// grass (fern biomes only, `nextInt(FERN_ROLL_BOUND)`), flowers
/// (`nextInt(2)`, plus swamp-only orchid roll), mushrooms (`nextInt(2)`),
/// pumpkin gate (`nextInt(PUMPKIN_ROLL_BOUND)`). Cactus/reeds/lily pads
/// have no type roll. All placements are single blocks [L simplification
/// — vanilla heights/patches differ].
pub fn decorate_flora(chunk: &mut Chunk, rand: &mut JavaRandom, params: &DecorateParams) {
    let biome = center_biome(chunk);

    // Tall grass / fern on grassland ground.
    for _ in 0..params.grass.max(0) {
        if let Some((x, gy, z)) = spot(chunk, rand, is_grassland_ground) {
            let tall = if is_fern_biome(biome) && rand.next_int_bound(FERN_ROLL_BOUND) == 0 {
                FERN
            } else {
                TALL_GRASS
            };
            set_local(chunk, x, gy + 1, z, tall);
        }
    }

    // Flowers: poppy/dandelion; blue orchid swamp-only [L].
    for _ in 0..params.flowers.max(0) {
        if let Some((x, gy, z)) = spot(chunk, rand, is_grassland_ground) {
            let mut flower = if rand.next_int_bound(2) == 0 {
                POPPY
            } else {
                DANDELION
            };
            if is_swamp_biome(biome) && rand.next_int_bound(BLUE_ORCHID_ROLL_BOUND) == 0 {
                flower = BLUE_ORCHID;
            }
            set_local(chunk, x, gy + 1, z, flower);
        }
    }

    // Small mushrooms on stone/dirt/mycelium ground.
    for _ in 0..params.mushrooms.max(0) {
        if let Some((x, gy, z)) = spot(chunk, rand, is_mushroom_ground) {
            let m = if rand.next_int_bound(2) == 0 {
                BROWN_MUSHROOM
            } else {
                RED_MUSHROOM
            };
            set_local(chunk, x, gy + 1, z, m);
        }
    }

    // Dead bush on sand/dirt/grass.
    for _ in 0..params.dead_bush.max(0) {
        if let Some((x, gy, z)) = spot(chunk, rand, is_dead_bush_ground) {
            set_local(chunk, x, gy + 1, z, DEAD_BUSH);
        }
    }

    // Cactus on sand (single block [L]).
    for _ in 0..params.cactus.max(0) {
        if let Some((x, gy, z)) = spot(chunk, rand, |s| id_of(s) == SAND_ID) {
            set_local(chunk, x, gy + 1, z, CACTUS);
        }
    }

    // Reeds: ground-like block with air above AND a water neighbour at
    // the cane's own y (adjacent-water rule). Single block [L].
    for _ in 0..params.reeds.max(0) {
        let x = rand.next_int_bound(16);
        let z = rand.next_int_bound(16);
        let Some(gy) = surface_y(chunk, x, z) else {
            continue;
        };
        let Some(g) = get_local(chunk, x, gy, z) else {
            continue;
        };
        if !is_dead_bush_ground(g) {
            continue;
        }
        let y = gy + 1;
        if !matches!(get_local(chunk, x, y, z), Some(s) if s.is_air()) {
            continue;
        }
        let adjacent_water = [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .iter()
            .any(|&(dx, dz)| matches!(get_local(chunk, x + dx, y, z + dz), Some(s) if is_water(s)));
        if adjacent_water {
            set_local(chunk, x, y, z, REEDS);
        }
    }

    // Pumpkins (rare gate roll after x/z, on a grass/dirt spot).
    for _ in 0..params.pumpkins.max(0) {
        if let Some((x, gy, z)) = spot(chunk, rand, |s| {
            matches!(id_of(s), GRASS_BLOCK_ID | DIRT_ID)
        }) {
            if rand.next_int_bound(PUMPKIN_ROLL_BOUND) == 0 {
                set_local(chunk, x, gy + 1, z, PUMPKIN);
            }
        }
    }

    // Lily pads on water surface, swamp/river warm only. The biome gate
    // is checked before any lily draws (stream candidate [L]).
    if is_lily_pad_biome(biome) {
        for _ in 0..params.lilypads.max(0) {
            let x = rand.next_int_bound(16);
            let z = rand.next_int_bound(16);
            // Topmost water cell with air above it.
            for y in (0..256).rev() {
                let s = chunk.get(x as u8, y as u16, z as u8);
                if is_water(s) {
                    if matches!(get_local(chunk, x, y + 1, z), Some(a) if a.is_air()) {
                        set_local(chunk, x, y, z, LILY_PAD);
                    }
                    break;
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Entry points
// ---------------------------------------------------------------------------

/// Full decorate pass with explicit params: ores, then trees
/// (`params.trees_per_chunk` attempts), then flora. No draws are consumed
/// between stages beyond each stage's own documented draws.
pub fn decorate_chunk_with_params(
    chunk: &mut Chunk,
    rand: &mut JavaRandom,
    params: &DecorateParams,
) {
    decorate_ores(chunk, rand);
    decorate_trees(chunk, rand, params.trees_per_chunk);
    decorate_flora(chunk, rand, params);
}

/// Full decorate pass using candidate per-biome params derived from the
/// chunk-center biome ([`DecorateParams::for_biome`], which itself uses
/// [`trees_per_chunk`]). Caller-seeded `rand` stream order is the
/// caller's contract — see module doc.
pub fn decorate_chunk(chunk: &mut Chunk, rand: &mut JavaRandom) {
    let params = DecorateParams::for_biome(center_biome(chunk));
    decorate_chunk_with_params(chunk, rand, &params);
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc189_core::ChunkPos;

    fn chunk_with_biome(raw: u8) -> Chunk {
        let mut c = Chunk::new(ChunkPos::new(0, 0));
        for x in 0..16u8 {
            for z in 0..16u8 {
                c.set_biome(x, z, BiomeId::from_raw_u8(raw));
            }
        }
        c
    }

    fn fill(chunk: &mut Chunk, state: BlockState, y_max: u16) {
        for x in 0..16u8 {
            for z in 0..16u8 {
                for y in 0..y_max {
                    chunk.set(x, y, z, state).unwrap();
                }
            }
        }
    }

    fn stone_chunk(raw_biome: u8, y_max: u16) -> Chunk {
        let mut c = chunk_with_biome(raw_biome);
        fill(&mut c, STONE, y_max);
        c
    }

    fn count_id(chunk: &Chunk, id: u8) -> usize {
        let mut n = 0;
        for x in 0..16u8 {
            for z in 0..16u8 {
                for y in 0..256u16 {
                    if chunk.get(x, y, z).id().get() == id {
                        n += 1;
                    }
                }
            }
        }
        n
    }

    fn count_state(chunk: &Chunk, state: BlockState) -> usize {
        let mut n = 0;
        for x in 0..16u8 {
            for z in 0..16u8 {
                for y in 0..256u16 {
                    if chunk.get(x, y, z) == state {
                        n += 1;
                    }
                }
            }
        }
        n
    }

    /// Required: ore blob only replaces stone family; pre-placed dirt is
    /// untouched even where blob candidates land on it.
    #[test]
    fn ore_blob_only_replaces_stone_family() {
        let mut chunk = stone_chunk(1, 128);
        // Dirt cube straddling the blob center.
        for x in 7..=10u8 {
            for z in 7..=10u8 {
                for y in 60..=63u16 {
                    chunk.set(x, y, z, DIRT).unwrap();
                }
            }
        }
        let mut rand = JavaRandom::new(12345);
        let placed = place_ore_blob(&mut chunk, &mut rand, 8, 61, 8, 17, COAL_ORE);
        assert!(placed > 0, "seed 12345 must place some coal on stone");
        assert!(count_id(&chunk, COAL_ORE_ID) > 0);
        for x in 7..=10u8 {
            for z in 7..=10u8 {
                for y in 60..=63u16 {
                    assert_eq!(
                        chunk.get(x, y, z),
                        DIRT,
                        "dirt at ({x},{y},{z}) must survive ore blob"
                    );
                }
            }
        }
    }

    /// Required: diamond generation in a stone chunk stays within the
    /// center-Y bound plus blob-walk overshoot. There is no placed-Y
    /// hard clip: vein centers satisfy y < 16 (`DIAMOND_MAX_Y`) and each
    /// candidate adds a triangular offset of at most `size - 1` = 7, so
    /// every placed diamond must lie in `0..(16 + 7)`.
    #[test]
    fn diamond_blocks_within_center_bound_plus_blob_overshoot() {
        // Seed 4242 (deterministic JavaRandom stream): guarantees >= 1
        // diamond block in this stone chunk. Any seed satisfies the
        // range assertion; the seed only guarantees generation happens.
        let mut chunk = stone_chunk(1, 128);
        let mut rand = JavaRandom::new(4242);
        decorate_ores(&mut chunk, &mut rand);
        let (mut found, mut max_y) = (0usize, 0u16);
        for x in 0..16u8 {
            for z in 0..16u8 {
                for y in 0..256u16 {
                    if chunk.get(x, y, z).id().get() == DIAMOND_ORE_ID {
                        found += 1;
                        max_y = max_y.max(y);
                        assert!(
                            (0..(DIAMOND_MAX_Y + DIAMOND_VEIN_SIZE - 1)).contains(&(y as i32)),
                            "diamond at y={y} outside 0..(16+7) center+overshoot bound"
                        );
                    }
                }
            }
        }
        assert!(found > 0, "seed 4242 must yield diamond ore");
        assert!(
            (max_y as i32) < DIAMOND_MAX_Y + DIAMOND_VEIN_SIZE - 1,
            "diamond at y={max_y} outside 0..(16+7) bound"
        );

        // Determinism: same seed on a fresh identical chunk, same count.
        let mut chunk2 = stone_chunk(1, 128);
        let mut rand2 = JavaRandom::new(4242);
        decorate_ores(&mut chunk2, &mut rand2);
        assert_eq!(count_id(&chunk2, DIAMOND_ORE_ID), found);
    }

    /// Required: an oak grows on grass (trunk + leaves present).
    #[test]
    fn oak_tree_grows_on_grass() {
        let mut chunk = grass_chunk(1);
        let mut rand = JavaRandom::new(7);
        assert!(grow_tree(
            &mut chunk,
            &mut rand,
            TreeKind::SmallOak,
            8,
            63,
            8
        ));
        // Trunk height >= 4 regardless of the height roll.
        for y in 64..=67u16 {
            assert_eq!(
                chunk.get(8, y, 8),
                bs(LOG_ID, 0),
                "oak trunk missing at y={y}"
            );
        }
        assert!(
            count_state(&chunk, bs(LEAVES_ID, 0)) > 0,
            "oak leaves missing"
        );

        // Integration: decorate_trees attempts grow at least one oak here.
        // Forest (raw 4), not plains: plains now take the single
        // chance-roll branch in decorate_trees (see
        // `plains_trees_use_single_chance_roll`), so the loop-attempts
        // path is exercised on a non-plains biome with the same seed.
        let mut chunk2 = grass_chunk(4);
        let mut rand2 = JavaRandom::new(99);
        decorate_trees(&mut chunk2, &mut rand2, 10);
        assert!(
            count_state(&chunk2, bs(LOG_ID, 0)) >= 4,
            "decorate_trees grew no oak trunk"
        );
    }

    /// Plains (1 | 129) ignore `trees_per_chunk` and consume exactly one
    /// `PLAINS_TREE_CHANCE_BOUND` roll: a failed roll places nothing and
    /// consumes no further draws; a successful roll makes one oak
    /// attempt even when `trees_per_chunk` is 0.
    #[test]
    fn plains_trees_use_single_chance_roll() {
        // Failed roll: seed 99's first nextInt(10) is 7 (<= bound-1, != 0).
        let mut chunk = grass_chunk(1);
        let mut rand = JavaRandom::new(99);
        let mut probe = JavaRandom::new(99);
        assert_ne!(
            probe.next_int_bound(PLAINS_TREE_CHANCE_BOUND),
            0,
            "seed 99 precondition: first plains roll must fail"
        );
        decorate_trees(&mut chunk, &mut rand, 10);
        assert_eq!(
            count_id(&chunk, LOG_ID),
            0,
            "failed plains roll must place no tree (trees_per_chunk ignored)"
        );
        assert_eq!(
            rand.raw_seed(),
            probe.raw_seed(),
            "failed plains roll must consume exactly one draw"
        );

        // Successful roll (searched deterministically): one oak attempt.
        let mut seed_ok = None;
        for cand in 0..1000i64 {
            let mut p = JavaRandom::new(cand);
            if p.next_int_bound(PLAINS_TREE_CHANCE_BOUND) == 0 {
                seed_ok = Some(cand);
                break;
            }
        }
        let seed_ok = seed_ok.expect("a seed with first roll 0 must exist in 0..1000");
        let mut chunk2 = grass_chunk(129);
        let mut rand2 = JavaRandom::new(seed_ok);
        decorate_trees(&mut chunk2, &mut rand2, 0);
        assert!(
            count_state(&chunk2, bs(LOG_ID, 0)) >= 4,
            "successful plains roll (seed {seed_ok}) must grow an oak trunk"
        );
    }

    fn grass_chunk(raw_biome: u8) -> Chunk {
        let mut c = chunk_with_biome(raw_biome);
        for x in 0..16u8 {
            for z in 0..16u8 {
                c.set(x, 62, z, DIRT).unwrap();
                c.set(x, 63, z, bs(GRASS_BLOCK_ID, 0)).unwrap();
            }
        }
        c
    }

    /// Required: emerald gate — non-extreme-hills center biome yields no
    /// emerald ore; the same seed on Extreme Hills yields some.
    #[test]
    fn emerald_gate_blocks_non_extreme_hills() {
        let mut plains = stone_chunk(1, 64);
        let mut rand = JavaRandom::new(2024);
        decorate_ores(&mut plains, &mut rand);
        assert_eq!(
            count_id(&plains, EMERALD_ORE_ID),
            0,
            "emerald must not generate on Plains"
        );

        let mut hills = stone_chunk(3, 64);
        let mut rand2 = JavaRandom::new(2024);
        decorate_ores(&mut hills, &mut rand2);
        assert!(
            count_id(&hills, EMERALD_ORE_ID) > 0,
            "emerald must generate on Extreme Hills (same seed)"
        );
        // Every emerald sits in the candidate band 4..=31 (size-1 blob).
        for x in 0..16u8 {
            for z in 0..16u8 {
                for y in 0..256u16 {
                    if hills.get(x, y, z).id().get() == EMERALD_ORE_ID {
                        assert!((4..=31).contains(&y), "emerald at y={y} out of band");
                    }
                }
            }
        }
    }

    #[test]
    fn trees_per_chunk_candidate_table() {
        let t = |raw: u8| trees_per_chunk(BiomeId::from_raw_u8(raw));
        assert_eq!(t(21), JUNGLE_TREES_PER_CHUNK);
        assert_eq!(t(35), SAVANNA_TREES_PER_CHUNK);
        assert_eq!(t(4), DEFAULT_TREES_PER_CHUNK);
        assert_eq!(t(32), MEGA_TAIGA_TREES_PER_CHUNK);
        assert_eq!(t(0), TREES_DISABLED);
        assert_eq!(t(2), TREES_DISABLED);
        assert_eq!(
            t(99),
            TREES_DISABLED,
            "unregistered id falls back to disabled"
        );
        assert!(is_extreme_hills_biome(BiomeId::from_raw_u8(34)));
        assert!(is_extreme_hills_biome(BiomeId::from_raw_u8(131)));
        assert!(!is_extreme_hills_biome(BiomeId::from_raw_u8(1)));
    }

    #[test]
    fn lapis_center_y_triangular_range() {
        let mut rand = JavaRandom::new(5);
        let (mut lo, mut hi) = (i32::MAX, i32::MIN);
        for _ in 0..500 {
            let y = lapis_center_y(&mut rand);
            lo = lo.min(y);
            hi = hi.max(y);
            assert!((1..=31).contains(&y), "lapis center y={y} out of 1..=31");
        }
        assert!(lo < 16 && hi > 16, "triangular spread must straddle 16");
    }

    #[test]
    fn flora_grass_flowers_cactus_and_reeds_water_rule() {
        // Tall grass + flowers on grassland.
        let mut chunk = grass_chunk(1);
        let params = DecorateParams {
            grass: 80,
            flowers: 80,
            ..DecorateParams::default()
        };
        let mut rand = JavaRandom::new(31);
        decorate_flora(&mut chunk, &mut rand, &params);
        assert!(count_state(&chunk, TALL_GRASS) > 0, "no tall grass placed");
        assert!(
            count_id(&chunk, RED_FLOWER_ID) + count_id(&chunk, YELLOW_FLOWER_ID) > 0,
            "no flowers placed"
        );

        // Cactus on sand, and only on sand.
        let mut sand = chunk_with_biome(2);
        for x in 0..16u8 {
            for z in 0..16u8 {
                sand.set(x, 63, z, bs(SAND_ID, 0)).unwrap();
            }
        }
        let cactus_params = DecorateParams {
            cactus: 80,
            grass: 0,
            flowers: 0,
            mushrooms: 0,
            dead_bush: 0,
            reeds: 0,
            lilypads: 0,
            pumpkins: 0,
            trees_per_chunk: 0,
        };
        let mut rand2 = JavaRandom::new(17);
        decorate_flora(&mut sand, &mut rand2, &cactus_params);
        assert!(count_id(&sand, CACTUS_ID) > 0, "no cactus placed on sand");

        // Reeds require adjacent water at cane level.
        let mut dry = grass_chunk(1);
        let reed_params = DecorateParams {
            reeds: 80,
            grass: 0,
            flowers: 0,
            mushrooms: 0,
            dead_bush: 0,
            cactus: 0,
            lilypads: 0,
            pumpkins: 0,
            trees_per_chunk: 0,
        };
        let mut rand3 = JavaRandom::new(23);
        decorate_flora(&mut dry, &mut rand3, &reed_params);
        assert_eq!(count_id(&dry, REEDS_ID), 0, "reeds without water must fail");

        let mut wet = grass_chunk(1);
        for z in 0..16u8 {
            for x in 0..8u8 {
                wet.set(x, 64, z, bs(WATER_ID, 0)).unwrap();
            }
        }
        let mut rand4 = JavaRandom::new(23);
        decorate_flora(&mut wet, &mut rand4, &reed_params);
        assert!(count_id(&wet, REEDS_ID) > 0, "no reeds placed beside water");
    }

    #[test]
    fn tree_ground_and_clearance_reject_bad_spots() {
        // Stone ground is not a tree ground.
        let mut chunk = stone_chunk(1, 128);
        let mut rand = JavaRandom::new(3);
        assert!(!grow_tree(
            &mut chunk,
            &mut rand,
            TreeKind::SmallOak,
            8,
            127,
            8
        ));
        // Zero tree attempts consume no draws and place nothing.
        let mut chunk2 = grass_chunk(4);
        let mut rand2 = JavaRandom::new(11);
        let before = rand2.raw_seed();
        decorate_trees(&mut chunk2, &mut rand2, 0);
        assert_eq!(rand2.raw_seed(), before);
        assert_eq!(count_id(&chunk2, LOG_ID), 0);
    }
}
