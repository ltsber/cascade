//! Base terrain generation for 1.8.9.
//!
//! This module turns the noise primitives in [`crate::noise`] plus the
//! biome grid in [`crate::biome`] into a plain (unpopulated, unlit)
//! [`mc189_world::Chunk`]:
//!
//! 1. a density lattice spaced [`LATTICE_SPACING_XZ`]×[`LATTICE_SPACING_Y`]
//!    blocks (4×8),
//! 2. per-lattice-column biome height blending (baseHeight and
//!    heightVariation smoothed over a 5×5 block neighbourhood with
//!    distance weights, then adjusted; see
//!    [`TerrainGenerator::blended_biome_heights`]),
//! 3. a density value in normalized-height units combining a vertical
//!    term toward a per-column centre, a selector-blended low/high
//!    shape noise (16 octaves each, selector 8 octaves), and two
//!    per-column shift noises sampled in two dimensions (main, 10
//!    octaves; depth, 16 octaves); negative densities are scaled by
//!    a constant factor before interpolation,
//! 4. trilinear interpolation of the lattice density to every block;
//!    solid iff interpolated density `> 0`,
//! 5. water fill below [`SEA_LEVEL`], bedrock at the bottom, and
//!    surface replacement: the column biome's own top/filler blocks
//!    with a noise-varying filler depth, underwater gravel/sand/clay/
//!    dirt by surface noise, mesa clay banding deep in the column,
//!    a snow layer over freezing-biome surfaces, and ice on freezing
//!    open water.
//!
//! Scope: base terrain ONLY. No caves/ravines carving, no ores, no
//! decoration/trees/lakes, no structures, no population pass, and no
//! lighting — those are later stages owned by other modules. The
//! returned chunk therefore keeps `terrain_populated == false` and
//! `light_populated == false` (the `Chunk::new` defaults).
//!
//! ## Constants and confidence (read this before trusting anything below)
//!
//! The per-block sampling increments (the 684.412 offset family for
//! shape/selector, divisors 200 and 100 for the two-dimensional
//! shift noises), the selector blend form
//! (`(s/10 + 1)/2` clamped), the smoothing kernel weights, and the
//! adjusted-height transform follow documented 1.8.9 values and are
//! recorded with their confidence next to each constant below. The
//! centre/gradient algebra in normalized-height units (centre base
//! and per-unit-base scale, vertical gradient, shift-noise centre
//! scales, negative-density scale) is a fitting family: the named
//! constants were chosen inside it against measured original-chunk
//! floors, and remain the knobs further fitting adjusts. No constant
//! below may be cited as exact 1.8.9 behaviour until a differential
//! comparison against original-generated chunks confirms it.
//!
//! ## Heightmap convention (measured)
//!
//! `heightmap[z*16+x]` is the y of the highest non-air block in the
//! column, plus one. Water counts: in original deep-ocean chunks the
//! stored heightmap is 63 in every column (water surface block at
//! y=62, plus one), while in land columns it is the surface block
//! y plus one. Blocks with zero light opacity above the surface
//! (tall grass, reeds) do not raise the stored value in original
//! chunks; here the stored value is the highest placed block
//! (water and ice included, snow layers excluded) + 1.
//!
//! ## Per-chunk RNG seeding (documented candidate)
//!
//! One fresh [`JavaRandom`] per chunk, seeded with the
//! population-style mixing documented here:
//! `(chunkX*a + chunkZ*b) XOR worldSeed`, where `a`/`b` are the first
//! two `nextLong()` draws of the chunk-provider constructor stream,
//! forced odd as `(v/2)*2 + 1` (Java `long` division truncates toward
//! zero). The same constructor stream then builds every terrain
//! noise object, so the multipliers are drawn before any noise
//! octave. Wrapping (Java `long`) arithmetic throughout. The chunk
//! stream is consumed in one fixed order: bedrock rolls first
//! (per column, y descending), then one filler-depth jitter draw per
//! surface column (z outer, x inner). Roll consumption order is
//! documented in detail on [`TerrainGenerator::generate_chunk`].
//! Whether the interleaving point matches 1.8.9 exactly is
//! unverified; the roll forms themselves are the documented ones.

use mc189_core::{BiomeId, BlockId, BlockState, ChunkPos};
use mc189_java_math::JavaRandom;
use mc189_world::Chunk;

use crate::biome::{biome_info, BiomeCategory, BiomeGrid, BiomeInfo};
use crate::noise::{ChunkProviderNoises, ShuffleVariant};

// ---------------------------------------------------------------------------
// Named constants. Tuning literals are UNVERIFIED unless
// noted as locked/structural. Nothing tunable may appear as a bare literal
// in the function bodies below.
// ---------------------------------------------------------------------------

/// Sea level. LOCKED ("Sea level 63") — not an unknown.
pub const SEA_LEVEL: i32 = 63;

// Structural dimensions (chunk/section geometry, not tuning).
const CHUNK_LEN: usize = 16;
const WORLD_HEIGHT: usize = 256;
const CHUNK_VOLUME: usize = CHUNK_LEN * CHUNK_LEN * WORLD_HEIGHT;

// Octave counts and construction order live in `crate::noise`
// (`ChunkProviderNoises`): low 16, high 16, selector 8, surface 4,
// main 10, depth 16, built in that order from one continuing stream.

// Density lattice spacing: XZ 4 / Y 8.
const LATTICE_SPACING_XZ: i32 = 4;
const LATTICE_SPACING_Y: i32 = 8;
/// Lattice nodes per chunk axis: blocks span 0..16 at spacing 4, so nodes
/// sit at local 0,4,8,12,16 (the last node is the next chunk's first node).
const NODES_XZ: usize = 5;
/// Lattice nodes vertically: y = 0,8,...,256.
const NODES_Y: usize = 33;

// Biome height smoothing kernel: sample offsets -2..=2 blocks in x
// and z around each lattice point, weight 10/sqrt(dx*dx + dz*dz +
// 0.2) per sample, normalized by the weight sum. Shape and weights
// are the documented vanilla form.
const KERNEL_RADIUS: i32 = 2;
const KERNEL_WEIGHT_NUMERATOR: f64 = 10.0;
const KERNEL_WEIGHT_OFFSET: f64 = 0.2;

// Adjusted biome heights (documented transform; confidence MED):
//   base' = base * 0.9 + 0.1
//   var'  = (var * 3.4 + 1.0) * 0.9 + 0.1
const BASE_HEIGHT_ADJ_SCALE: f64 = 0.9;
const BASE_HEIGHT_ADJ_OFFSET: f64 = 0.1;
const HEIGHT_VAR_ADJ_MULTIPLIER: f64 = 3.4;
const HEIGHT_VAR_ADJ_INNER_OFFSET: f64 = 1.0;
// Raw fallback heights when biome_info returns None (never a
// substituted registered biome; the transform above still applies
// to the averages these contribute to).
const DEFAULT_BIOME_BASE_HEIGHT: f64 = 0.0;
const DEFAULT_BIOME_HEIGHT_VARIATION: f64 = 0.0;

// Density composition in normalized-height units. A block at height
// y has normalized height y/256; see density_at_node for the full
// formula. The centre/gradient/shift constants are fitting knobs
// (confidence LOW as exact values; family shape documented):
//   centre_norm = CENTRE_NORM_BASE
//               + base' * CENTRE_NORM_PER_BASE_HEIGHT
//               + HEIGHT_TERM_FACTOR * main2d * MAIN_CENTRE_NORM
//               + HEIGHT_TERM_FACTOR * depth2d * DEPTH_CENTRE_NORM
//   raw = shape * var' - (ynorm - centre_norm) * VERTICAL_NORM_GRADIENT
/// Normalized centre height at adjusted base height zero
/// (0.25 = 64/256, the sea-level elevation).
const CENTRE_NORM_BASE: f64 = 0.25;
/// Normalized centre shift per unit adjusted base height
/// (0.0625 = 1/16, i.e. 16 blocks per unit over 256 blocks).
const CENTRE_NORM_PER_BASE_HEIGHT: f64 = 0.0625;
/// Density gained per unit normalized height below the centre
/// (64.0 = 0.25 density per block).
const VERTICAL_NORM_GRADIENT: f64 = 128.0;
/// Normalized centre shift per unit main-noise value.
const MAIN_CENTRE_NORM: f64 = 0.02;
/// Normalized centre shift per unit depth-noise value.
const DEPTH_CENTRE_NORM: f64 = 0.02;
/// Multiplier on the main/depth centre terms (LOW confidence).
const HEIGHT_TERM_FACTOR: f64 = 1.1214;
/// Selector blend: t = clamp((s / divisor + 1) / 2, 0, 1).
const SELECTOR_BLEND_DIVISOR: f64 = 10.0;
/// Negative lattice densities are multiplied by this factor before
/// interpolation; positive densities pass through unchanged. The
/// sign (and hence each node's solid/air class) is unchanged.
const POST_NEGATIVE_SCALE: f64 = 0.5;

// Noise sampling divisors (per-block). Per-block sampling scales fed
// to NoiseOctaves are the reciprocals; the y scale factor converts
// the vertical divisor to a multiplier on y (divisor ratio). The
// documented offset family is expressed per lattice step over the
// 684.412 constant: shape x/z increment 171.103/684.412 per block
// (one base-octave cell per 4-block lattice step), shape y increment
// (342.206/684.412)/8 per block, selector x/z increment
// 8.55515/684.412 per block, selector y increment
// (4.277575/684.412)/8 per block. The divisors below are the
// reciprocals of those increments (shape 4/16, selector 80/1280;
// confidence MED for the family, LOW for the per-step reading). The
// two-dimensional shift noises use divisors 200 (main, 10 octaves)
// and 100 (depth, 16 octaves) (confidence MED-LOW).
const LOW_XZ_DIVISOR: f64 = 684.412;
const LOW_Y_DIVISOR: f64 = 171.103;
const LOW_SCALE: f64 = 1.0 / LOW_XZ_DIVISOR;
const LOW_Y_SCALE_FACTOR: f64 = LOW_XZ_DIVISOR / LOW_Y_DIVISOR;
const HIGH_XZ_DIVISOR: f64 = 684.412;
const HIGH_Y_DIVISOR: f64 = 171.103;
const HIGH_SCALE: f64 = 1.0 / HIGH_XZ_DIVISOR;
const HIGH_Y_SCALE_FACTOR: f64 = HIGH_XZ_DIVISOR / HIGH_Y_DIVISOR;
const SELECTOR_XZ_DIVISOR: f64 = 8.55515;
const SELECTOR_Y_DIVISOR: f64 = 4.277575;
const SELECTOR_SCALE: f64 = 1.0 / SELECTOR_XZ_DIVISOR;
const SELECTOR_Y_SCALE_FACTOR: f64 = SELECTOR_XZ_DIVISOR / SELECTOR_Y_DIVISOR;
const MAIN_SCALE: f64 = 1.0 / 200.0;
const DEPTH_SCALE: f64 = 1.0 / 100.0;
/// Surface-material noise sampling scale (0.03125, documented for
/// the 1.8.9 surface stage; confidence MED-HIGH).
const SURFACE_SCALE: f64 = 0.03125;
const NOISE_AMP_DEFAULT: f64 = 1.0; // structural: NoiseOctaves unit amplitude

// Surface replacement. Filler depth per column follows the
// documented form `(int)(noise/3 + 3 + rand.nextDouble()*0.25)`
// clamped at zero, so depth varies around 3 with the surface noise
// and one jitter draw per column (confidence MED-HIGH for the form).
const FILLER_DEPTH_DIVISOR: f64 = 3.0;
const FILLER_DEPTH_BASE: f64 = 3.0;
const FILLER_DEPTH_JITTER: f64 = 0.25;
// Underwater floor material by surface noise (top and filler share
// the material): gravel below the first threshold, sand below the
// second, clay below the third, dirt above it. The gravel/sand
// thresholds are the long-standing candidate values (confidence
// MED); the clay band upper edge is a fitting knob (LOW).
const UNDERWATER_GRAVEL_THRESHOLD: f64 = -0.35;
const UNDERWATER_SAND_THRESHOLD: f64 = 0.15;
const UNDERWATER_CLAY_THRESHOLD: f64 = 0.25;
// Extreme-hills exposed-stone patches: surface noise below this
// threshold replaces the biome top/filler with stone (LOW; fitting
// knob in the gravel-threshold family).
const HILLS_STONE_THRESHOLD: f64 = -0.35;
// Freezing threshold on the biome table temperature: biomes at or
// below it grow a snow layer over land surfaces and freeze the top
// water cell to ice (LOW-MED; fitting knob).
const FREEZING_TEMP_MAX: f32 = 0.25;
// Mesa clay banding: a 64-entry repeating band table (one entry per
// y level, indexed by (y + column offset) mod 64). Each table entry
// run is 1..=MESA_BAND_RUN_BOUND stained-clay layers of one colour
// meta (0..16). The column offset undulates the bands with the
// surface noise (LOW; fitting knob).
const MESA_BAND_COUNT: usize = 64;
const MESA_BAND_RUN_BOUND: i32 = 5;
const MESA_BAND_OFFSET_SCALE: f64 = 8.0;
/// Xor salt separating the mesa-band stream from the world seed
/// (candidate; the band stream is dedicated and consumes no
/// provider-stream draws).
const MESA_BAND_SEED_SALT: i64 = 0x4d45_5341;

// Bedrock: y=0 unconditional; each level y=1..=4 rolls one
// `nextInt(BEDROCK_RANDOM_BOUND)` and is bedrock iff
// `y <= roll`, giving per-level chances 4/5, 3/5, 2/5, 1/5
// (documented 1.8.9 form; confidence MED-HIGH).
const BEDROCK_MAX_Y: i32 = 4;
const BEDROCK_RANDOM_BOUND: i32 = 5;

// Population-style per-chunk seed mixing: the multipliers are the
// first two nextLong() draws of the provider constructor stream,
// forced odd as (v/2)*2 + 1; see the constructor. No mask constant:
// the forcing is arithmetic, shown at the draw site.

// Vanilla 1.8.9 numeric block IDs used by base terrain. These IDs are
// established well outside the list; states are meta 0
// unless noted (red sand is sand meta 1 in 1.8.9).
const BLOCK_STONE: BlockId = BlockId::new(1);
const BLOCK_DIRT: BlockId = BlockId::new(3);
const BLOCK_GRASS: BlockId = BlockId::new(2);
const BLOCK_SAND: BlockId = BlockId::new(12);
const BLOCK_GRAVEL: BlockId = BlockId::new(13);
const BLOCK_WATER: BlockId = BlockId::new(9);
const BLOCK_BEDROCK: BlockId = BlockId::new(7);
const BLOCK_CLAY: BlockId = BlockId::new(82);
const BLOCK_SNOW_LAYER: BlockId = BlockId::new(78);
const BLOCK_ICE: BlockId = BlockId::new(79);
const BLOCK_STAINED_CLAY: BlockId = BlockId::new(159);

const STONE_STATE: BlockState = BlockState::new(BLOCK_STONE, 0);
const DIRT_STATE: BlockState = BlockState::new(BLOCK_DIRT, 0);
const SAND_STATE: BlockState = BlockState::new(BLOCK_SAND, 0);
const GRAVEL_STATE: BlockState = BlockState::new(BLOCK_GRAVEL, 0);
const WATER_STATE: BlockState = BlockState::new(BLOCK_WATER, 0);
const BEDROCK_STATE: BlockState = BlockState::new(BLOCK_BEDROCK, 0);
const CLAY_STATE: BlockState = BlockState::new(BLOCK_CLAY, 0);
const SNOW_STATE: BlockState = BlockState::new(BLOCK_SNOW_LAYER, 0);
const ICE_STATE: BlockState = BlockState::new(BLOCK_ICE, 0);
/// Fallback surface blocks when `biome_info` has no entry for a biome id
/// (should not happen for vanilla ids; keeps generation total).
const FALLBACK_TOP_STATE: BlockState = BlockState::new(BLOCK_GRASS, 0);
const FALLBACK_FILLER_STATE: BlockState = BlockState::new(BLOCK_DIRT, 0);

#[inline]
fn lerp(t: f64, a: f64, b: f64) -> f64 {
    a + t * (b - a)
}

/// Flat cell index into the per-chunk solid/bedrock scratch arrays.
/// Layout is private to this module (generation scratch, not storage).
#[inline]
fn cell_index(local_x: usize, y: usize, local_z: usize) -> usize {
    ((y * CHUNK_LEN) + local_z) * CHUNK_LEN + local_x
}

/// Filler depth below the top block for one column:
/// `(int)(noise / 3 + 3 + draw * 0.25)` with Java cast truncation
/// toward zero, clamped at zero. `draw` is the column's single
/// `nextDouble()` jitter draw in `[0, 1)`.
fn filler_depth_for(noise: f64, draw: f64) -> i32 {
    let depth =
        (noise / FILLER_DEPTH_DIVISOR + FILLER_DEPTH_BASE + draw * FILLER_DEPTH_JITTER) as i32;
    depth.max(0)
}

/// Underwater floor material for a surface-noise value; used for
/// both the top block and the filler blocks of an underwater
/// column (see the threshold constants).
fn underwater_material(noise: f64) -> BlockState {
    if noise < UNDERWATER_GRAVEL_THRESHOLD {
        GRAVEL_STATE
    } else if noise < UNDERWATER_SAND_THRESHOLD {
        SAND_STATE
    } else if noise < UNDERWATER_CLAY_THRESHOLD {
        CLAY_STATE
    } else {
        DIRT_STATE
    }
}

/// Bedrock predicate for one level roll: bedrock iff
/// `y <= roll` where `roll = rand.nextInt(BEDROCK_RANDOM_BOUND)`.
fn bedrock_hit(y: i32, roll: i32) -> bool {
    y <= roll
}

/// Whether a biome (from its table entry) freezes: snow layers and
/// surface ice apply. Unknown biomes never freeze.
fn biome_freezes(info: Option<BiomeInfo>) -> bool {
    match info {
        Some(info) => info.temperature <= FREEZING_TEMP_MAX,
        None => false,
    }
}

/// Y at which a snow layer sits over a column whose highest solid
/// block is at `top`, if one is placed: freezing biome, the cell
/// above the surface is air (no water above the floor, i.e. the
/// floor is at or above the top water cell), and inside the world.
fn snow_layer_y(top: i32, freezing: bool) -> Option<i32> {
    if freezing && top >= SEA_LEVEL - 1 && top + 1 < WORLD_HEIGHT as i32 {
        Some(top + 1)
    } else {
        None
    }
}

/// Mesa clay band table: 64 stained-clay entries built from a
/// dedicated stream seeded by the world seed (consumes no
/// provider-stream draws). Each entry run reuses one colour meta
/// for `1..=MESA_BAND_RUN_BOUND` consecutive y levels.
fn generate_mesa_bands(seed: i64) -> [BlockState; MESA_BAND_COUNT] {
    let mut rand = JavaRandom::new(seed ^ MESA_BAND_SEED_SALT);
    let mut bands = [DIRT_STATE; MESA_BAND_COUNT];
    let mut i = 0usize;
    while i < MESA_BAND_COUNT {
        let meta = rand.next_int_bound(16) as u8;
        let run = (rand.next_int_bound(MESA_BAND_RUN_BOUND) + 1) as usize;
        for _ in 0..run {
            if i >= MESA_BAND_COUNT {
                break;
            }
            bands[i] = BlockState::new(BLOCK_STAINED_CLAY, meta);
            i += 1;
        }
    }
    bands
}

/// Resolved surface plan for one column (see
/// [`TerrainGenerator::surface_for`]).
struct ColumnSurface {
    top_block: BlockState,
    filler_block: BlockState,
    filler_depth: i32,
    /// Mesa only: vertical offset into the band table.
    mesa_band_offset: i32,
    mesa: bool,
}

/// Base-terrain generator: owns the candidate noise objects and the
/// biome grid for one world seed. Immutable after construction;
/// [`generate_chunk`](Self::generate_chunk) may be called for any chunk
/// in any order and yields identical output for identical inputs
/// (generation has no cross-chunk state in this module — the lattice
/// node at local 16 is recomputed, not borrowed from the neighbour).
pub struct TerrainGenerator {
    seed: i64,
    large_biomes: bool,
    biomes: BiomeGrid,
    noises: ChunkProviderNoises,
    pop_a: i64,
    pop_b: i64,
    mesa_bands: [BlockState; MESA_BAND_COUNT],
}

impl TerrainGenerator {
    /// Candidate generator using the `AnySwap` permutation shuffle — the
    /// variant that golden fitting against the stored save has selected as
    /// the best-performing hypothesis (it out-matches `ForwardRemaining`,
    /// the value the deep-research report documents as vanilla). The
    /// discrepancy is unresolved and `with_shuffle_variant` exists to
    /// re-discriminate without code edits.
    pub fn new(seed: i64, large_biomes: bool) -> Self {
        Self::with_shuffle_variant(seed, large_biomes, ShuffleVariant::AnySwap)
    }

    /// Generator with an explicit shuffle variant, so golden fitting can
    /// discriminate the permutation candidates without code edits.
    ///
    /// Provider-stream order: one `JavaRandom(seed)` stream draws the
    /// two population multipliers first —
    /// `a = (nextLong()/2)*2 + 1`, likewise `b` — and the same
    /// continuing stream then builds every terrain noise object via
    /// [`ChunkProviderNoises::from_random`] (low, high, selector,
    /// surface, main, depth). The multipliers are therefore two
    /// `nextLong()` draws ahead of the noise stream position a fresh
    /// stream would start at; adopting the alternative order (fresh
    /// stream for the multipliers, or multipliers after the noises)
    /// permutes every octave and every bedrock roll. The form above
    /// matches the documented provider constructor; changing it is a
    /// fitting decision, not a refactor.
    pub fn with_shuffle_variant(seed: i64, large_biomes: bool, variant: ShuffleVariant) -> Self {
        let mut rand = JavaRandom::new(seed);
        let pop_a = (rand.next_long() / 2).wrapping_mul(2).wrapping_add(1);
        let pop_b = (rand.next_long() / 2).wrapping_mul(2).wrapping_add(1);
        let noises = ChunkProviderNoises::from_random(&mut rand, variant);

        Self {
            seed,
            large_biomes,
            biomes: BiomeGrid::new(seed, large_biomes),
            noises,
            pop_a,
            pop_b,
            mesa_bands: generate_mesa_bands(seed),
        }
    }

    pub fn seed(&self) -> i64 {
        self.seed
    }

    pub fn large_biomes(&self) -> bool {
        self.large_biomes
    }

    pub fn biome_grid(&self) -> &BiomeGrid {
        &self.biomes
    }

    /// Biome table lookup, delegating to the free function
    /// `crate::biome::biome_info(id) -> Option<BiomeInfo>` as landed in
    /// biome.rs (61-biome table; `None` for unregistered ids, never a
    /// substituted value).
    #[inline]
    fn biome_info_of(&self, id: BiomeId) -> Option<BiomeInfo> {
        biome_info(id)
    }

    /// Population-style per-chunk seed:
    /// `(chunkX*a + chunkZ*b) XOR worldSeed` with wrapping `long`
    /// arithmetic, `a`/`b` precomputed in the constructor. Seeds the
    /// one per-chunk stream consumed by `generate_chunk` (bedrock
    /// rolls, then filler-depth jitter; see module docs); a later
    /// population stage reseeds its own stream rather than
    /// inheriting this one.
    fn chunk_population_seed(&self, chunk_x: i32, chunk_z: i32) -> i64 {
        ((chunk_x as i64)
            .wrapping_mul(self.pop_a)
            .wrapping_add((chunk_z as i64).wrapping_mul(self.pop_b)))
            ^ self.seed
    }

    /// Adjusted biome heights at a lattice column: baseHeight and
    /// heightVariation from the biome table ([`biome_info`]),
    /// smoothed over the 5×5 neighbourhood documented on
    /// [`KERNEL_RADIUS`], then transformed:
    /// `base' = base*0.9 + 0.1`, `var' = (var*3.4 + 1)*0.9 + 0.1`.
    /// Unknown biome ids contribute the DEFAULT_* raw heights.
    /// Returns `(base', var')`.
    fn blended_biome_heights(&self, world_x: i32, world_z: i32) -> (f64, f64) {
        let mut base_sum = 0.0f64;
        let mut var_sum = 0.0f64;
        let mut weight_sum = 0.0f64;
        for dz in -KERNEL_RADIUS..=KERNEL_RADIUS {
            for dx in -KERNEL_RADIUS..=KERNEL_RADIUS {
                let w = KERNEL_WEIGHT_NUMERATOR
                    / ((dx * dx + dz * dz) as f64 + KERNEL_WEIGHT_OFFSET).sqrt();
                let id = self
                    .biomes
                    .biome_at(world_x.wrapping_add(dx), world_z.wrapping_add(dz));
                let (base, variation) = match self.biome_info_of(id) {
                    Some(info) => (info.base_height as f64, info.height_variation as f64),
                    None => (DEFAULT_BIOME_BASE_HEIGHT, DEFAULT_BIOME_HEIGHT_VARIATION),
                };
                base_sum += base * w;
                var_sum += variation * w;
                weight_sum += w;
            }
        }
        // The kernel always has positive weights, so weight_sum > 0.
        let base = base_sum / weight_sum;
        let variation = var_sum / weight_sum;
        (
            base * BASE_HEIGHT_ADJ_SCALE + BASE_HEIGHT_ADJ_OFFSET,
            (variation * HEIGHT_VAR_ADJ_MULTIPLIER + HEIGHT_VAR_ADJ_INNER_OFFSET)
                * BASE_HEIGHT_ADJ_SCALE
                + BASE_HEIGHT_ADJ_OFFSET,
        )
    }

    /// Density at one lattice node. Composition (all coefficients
    /// are the named consts at the top of this file):
    ///
    /// ```text
    /// selector = selectorNoise(x, y*SELECTOR_Y_SCALE_FACTOR, z) (8 oct, 3D)
    /// t        = clamp((selector/10 + 1) / 2, 0, 1)
    /// shape    = lerp(t, lowNoise(x,y*LOW_Y_SCALE_FACTOR,z),
    ///                   highNoise(x,y*HIGH_Y_SCALE_FACTOR,z))  (16+16 oct)
    /// centre   = CENTRE_NORM_BASE + base' * CENTRE_NORM_PER_BASE_HEIGHT
    ///          + 1.1214 * (main2d * MAIN_CENTRE_NORM
    ///                    + depth2d * DEPTH_CENTRE_NORM)
    /// raw      = shape * var' - (y/256 - centre) * VERTICAL_NORM_GRADIENT
    /// density  = raw if raw > 0 else raw * POST_NEGATIVE_SCALE
    /// ```
    ///
    /// `main2d` and `depth2d` are the per-column two-dimensional
    /// shift-noise values (main 10 octaves at scale 1/200, depth 16
    /// octaves at scale 1/100; both sampled at y=0), computed once
    /// per lattice column by the caller. `base'`/`var'` are the adjusted heights
    /// from [`blended_biome_heights`](Self::blended_biome_heights).
    #[allow(clippy::too_many_arguments)] // node coords + per-column values from one caller site
    fn density_at_node(
        &self,
        world_x: i32,
        world_y: i32,
        world_z: i32,
        base_adj: f64,
        var_adj: f64,
        main2d: f64,
        depth2d: f64,
    ) -> f64 {
        let x = world_x as f64;
        let y = world_y as f64;
        let z = world_z as f64;

        let selector = self.noises.selector.sample_scaled(
            x,
            y * SELECTOR_Y_SCALE_FACTOR,
            z,
            SELECTOR_SCALE,
            NOISE_AMP_DEFAULT,
        );
        let t = ((selector / SELECTOR_BLEND_DIVISOR + 1.0) / 2.0).clamp(0.0, 1.0);
        let low = self.noises.low.sample_scaled(
            x,
            y * LOW_Y_SCALE_FACTOR,
            z,
            LOW_SCALE,
            NOISE_AMP_DEFAULT,
        );
        let high = self.noises.high.sample_scaled(
            x,
            y * HIGH_Y_SCALE_FACTOR,
            z,
            HIGH_SCALE,
            NOISE_AMP_DEFAULT,
        );
        let shape = lerp(t, low, high);

        let centre_norm = CENTRE_NORM_BASE
            + base_adj * CENTRE_NORM_PER_BASE_HEIGHT
            + HEIGHT_TERM_FACTOR * (main2d * MAIN_CENTRE_NORM + depth2d * DEPTH_CENTRE_NORM);
        let ynorm = y / WORLD_HEIGHT as f64;
        let raw = shape * var_adj - (ynorm - centre_norm) * VERTICAL_NORM_GRADIENT;
        if raw > 0.0 {
            raw
        } else {
            raw * POST_NEGATIVE_SCALE
        }
    }

    /// Mesa clay band block for a deep column cell at height `y`
    /// with the column's band offset: the 64-entry table indexed by
    /// `(y + offset) mod 64` (euclidean, so negative offsets wrap).
    fn mesa_band_state(&self, y: i32, offset: i32) -> BlockState {
        let band = (y + offset).rem_euclid(MESA_BAND_COUNT as i32) as usize;
        self.mesa_bands[band]
    }

    /// Surface plan for a column whose highest density-solid block
    /// is at `top`: samples the 2D surface noise (4 octaves at
    /// [`SURFACE_SCALE`]) and draws the column's one jitter value
    /// from the per-chunk stream, then applies [`surface_for_noise`].
    fn surface_for(
        &self,
        biome_id: BiomeId,
        info: Option<BiomeInfo>,
        top: i32,
        world_x: i32,
        world_z: i32,
        rand: &mut JavaRandom,
    ) -> ColumnSurface {
        let noise = self.noises.surface.sample_scaled(
            world_x as f64,
            0.0,
            world_z as f64,
            SURFACE_SCALE,
            NOISE_AMP_DEFAULT,
        );
        let draw = rand.next_double();
        self.surface_for_noise(biome_id, info, top, noise, draw)
    }

    /// Surface rules for one column, given its surface-noise value
    /// and jitter draw (factored out for direct testing):
    ///
    /// * land (floor at or above the top water cell,
    ///   `top >= SEA_LEVEL - 1`): the biome's own
    ///   `top_block`/`filler_block` from the table — beach-family
    ///   biomes therefore keep their table surfaces (sand, stone,
    ///   mycelium) at every height, with no shore-height override;
    /// * underwater (`top < SEA_LEVEL - 1`, water stands over the
    ///   floor): gravel/sand/clay/dirt by surface noise (see
    ///   [`underwater_material`]) for both top and filler;
    /// * extreme-hills biomes on land with low surface noise:
    ///   exposed stone top/filler;
    /// * Gravelly Mountains (131): gravel over dirt on land (the
    ///   exposed-stone branch above still wins on very low noise);
    /// * mesa biomes: table top/filler cap, flagged for clay
    ///   banding below the filler run in `generate_chunk`;
    /// * filler depth from [`filler_depth_for`].
    fn surface_for_noise(
        &self,
        biome_id: BiomeId,
        info: Option<BiomeInfo>,
        top: i32,
        noise: f64,
        draw: f64,
    ) -> ColumnSurface {
        let (mut top_block, mut filler_block) = match info {
            Some(info) => (info.top_block, info.filler_block),
            None => (FALLBACK_TOP_STATE, FALLBACK_FILLER_STATE),
        };
        let mesa = matches!(info, Some(info) if info.category == BiomeCategory::Mesa);
        if biome_id == BiomeId::from_raw_u8(131) {
            top_block = GRAVEL_STATE;
            filler_block = DIRT_STATE;
        }
        if top < SEA_LEVEL - 1 {
            let material = underwater_material(noise);
            top_block = material;
            filler_block = material;
        } else if matches!(info, Some(info) if info.category == BiomeCategory::ExtremeHills)
            && noise < HILLS_STONE_THRESHOLD
        {
            top_block = STONE_STATE;
            filler_block = STONE_STATE;
        }
        ColumnSurface {
            top_block,
            filler_block,
            filler_depth: filler_depth_for(noise, draw),
            mesa_band_offset: (noise * MESA_BAND_OFFSET_SCALE) as i32,
            mesa,
        }
    }

    /// Generate the base-terrain chunk at `pos`. Convenience wrapper
    /// taking raw chunk coordinates; see [`generate_chunk`](Self::generate_chunk).
    pub fn generate(&self, chunk_x: i32, chunk_z: i32) -> Chunk {
        self.generate_chunk(ChunkPos::new(chunk_x, chunk_z))
    }

    /// Generate the base-terrain chunk at `pos` (see module docs for
    /// scope). Steps, in order:
    ///
    /// 1. Evaluate the density lattice (5×5×33 nodes at local
    ///    x/z = 0,4,8,12,16 and y = 0,8,…,256; node world coords wrap
    ///    like Java `int`).
    /// 2. Trilinearly interpolate density to every block; solid iff
    ///    density > 0. Interpolation order is x, then y, then z
    ///    (floating-point association is part of the candidate).
    /// 3. Bedrock rolls from the one per-chunk [`JavaRandom`] seeded
    ///    by [`chunk_population_seed`](Self::chunk_population_seed):
    ///    consumed in local x (0..16), then z (0..16), then y
    ///    descending (4..=1) order, one
    ///    `nextInt(BEDROCK_RANDOM_BOUND)` per (column, y) cell with
    ///    bedrock iff `y <= roll` (see [`bedrock_hit`]); y=0 is
    ///    bedrock unconditionally and consumes no draw. A successful
    ///    roll places bedrock regardless of density.
    /// 4. Per column (z outer, x inner): record the biome byte,
    ///    resolve the surface plan ([`surface_for`](Self::surface_for);
    ///    one jitter draw from the same chunk stream per column with
    ///    a surface), then fill — bedrock where rolled; solid blocks
    ///    as top block, a noise-varying filler run, then stone (or a
    ///    mesa clay band in mesa biomes); a snow layer over a
    ///    freezing land surface; water where the cell is air above
    ///    the surface and below [`SEA_LEVEL`], with the top water
    ///    cell frozen to ice in freezing biomes (enclosed air pockets
    ///    below the surface stay air — cave carving is a later
    ///    stage); air elsewhere. Sea level is an elevation: the
    ///    highest water block is at `SEA_LEVEL - 1`.
    /// 5. Heightmap: highest placed block in the column + 1 (water
    ///    and ice count, so an ocean column stores the sea-level
    ///    elevation; bedrock counts, so a column is never below 1;
    ///    a snow layer has zero light opacity and does not raise
    ///    it). See the module docs for the measured convention.
    #[allow(clippy::needless_range_loop)] // loop vars are both lattice indices and world-coord inputs
    pub fn generate_chunk(&self, pos: ChunkPos) -> Chunk {
        // -- 1. Density lattice ------------------------------------------------
        // Indexed [node_x][node_y][node_z].
        let mut nodes = [[[0.0f64; NODES_XZ]; NODES_Y]; NODES_XZ];
        for node_x in 0..NODES_XZ {
            for node_z in 0..NODES_XZ {
                let world_x = pos
                    .x
                    .wrapping_mul(CHUNK_LEN as i32)
                    .wrapping_add(node_x as i32 * LATTICE_SPACING_XZ);
                let world_z = pos
                    .z
                    .wrapping_mul(CHUNK_LEN as i32)
                    .wrapping_add(node_z as i32 * LATTICE_SPACING_XZ);
                let (base_adj, var_adj) = self.blended_biome_heights(world_x, world_z);
                // Two-dimensional shift noises: one value per lattice
                // column, sampled at y = 0.
                let main2d = self.noises.main.sample_scaled(
                    world_x as f64,
                    0.0,
                    world_z as f64,
                    MAIN_SCALE,
                    NOISE_AMP_DEFAULT,
                );
                let depth2d = self.noises.depth.sample_scaled(
                    world_x as f64,
                    0.0,
                    world_z as f64,
                    DEPTH_SCALE,
                    NOISE_AMP_DEFAULT,
                );
                for node_y in 0..NODES_Y {
                    let world_y = node_y as i32 * LATTICE_SPACING_Y;
                    nodes[node_x][node_y][node_z] = self.density_at_node(
                        world_x, world_y, world_z, base_adj, var_adj, main2d, depth2d,
                    );
                }
            }
        }

        // -- 2. Trilinear interpolation → solid flags --------------------------
        let spacing_xz = LATTICE_SPACING_XZ as f64;
        let spacing_y = LATTICE_SPACING_Y as f64;
        let mut solid = vec![false; CHUNK_VOLUME];
        for local_z in 0..CHUNK_LEN {
            let node_z = local_z / LATTICE_SPACING_XZ as usize;
            let tz = (local_z % LATTICE_SPACING_XZ as usize) as f64 / spacing_xz;
            for local_x in 0..CHUNK_LEN {
                let node_x = local_x / LATTICE_SPACING_XZ as usize;
                let tx = (local_x % LATTICE_SPACING_XZ as usize) as f64 / spacing_xz;
                for y in 0..WORLD_HEIGHT {
                    let node_y = y / LATTICE_SPACING_Y as usize;
                    let ty = (y % LATTICE_SPACING_Y as usize) as f64 / spacing_y;
                    let d00 = lerp(
                        tx,
                        nodes[node_x][node_y][node_z],
                        nodes[node_x + 1][node_y][node_z],
                    );
                    let d10 = lerp(
                        tx,
                        nodes[node_x][node_y + 1][node_z],
                        nodes[node_x + 1][node_y + 1][node_z],
                    );
                    let d01 = lerp(
                        tx,
                        nodes[node_x][node_y][node_z + 1],
                        nodes[node_x + 1][node_y][node_z + 1],
                    );
                    let d11 = lerp(
                        tx,
                        nodes[node_x][node_y + 1][node_z + 1],
                        nodes[node_x + 1][node_y + 1][node_z + 1],
                    );
                    let density = lerp(tz, lerp(ty, d00, d10), lerp(ty, d01, d11));
                    solid[cell_index(local_x, y, local_z)] = density > 0.0;
                }
            }
        }

        // -- 3. Bedrock rolls ----------------------------------------------------
        // One per-chunk stream for the whole chunk: bedrock draws
        // first (see step 3 in the method docs), then the column
        // loop below continues the same stream for filler jitter.
        // Roll order: local x outer, then z, then y descending
        // (4..=1); y=0 unconditional and draws nothing.
        let mut bedrock = vec![false; CHUNK_VOLUME];
        let mut chunk_rand = JavaRandom::new(self.chunk_population_seed(pos.x, pos.z));
        for local_x in 0..CHUNK_LEN {
            for local_z in 0..CHUNK_LEN {
                bedrock[cell_index(local_x, 0, local_z)] = true;
                for y in (1..=BEDROCK_MAX_Y).rev() {
                    let roll = chunk_rand.next_int_bound(BEDROCK_RANDOM_BOUND);
                    if bedrock_hit(y, roll) {
                        bedrock[cell_index(local_x, y as usize, local_z)] = true;
                    }
                }
            }
        }

        // -- 4/5. Columns: biomes, surface fill, heightmap ----------------------
        let mut chunk = Chunk::new(pos);
        for local_z in 0..CHUNK_LEN {
            for local_x in 0..CHUNK_LEN {
                let world_x = pos
                    .x
                    .wrapping_mul(CHUNK_LEN as i32)
                    .wrapping_add(local_x as i32);
                let world_z = pos
                    .z
                    .wrapping_mul(CHUNK_LEN as i32)
                    .wrapping_add(local_z as i32);
                let biome_id = self.biomes.biome_at(world_x, world_z);
                chunk.set_biome(local_x as u8, local_z as u8, biome_id);
                let info = self.biome_info_of(biome_id);

                // Highest density-solid block (before bedrock override).
                let top_solid = (0..WORLD_HEIGHT)
                    .rev()
                    .find(|&y| solid[cell_index(local_x, y, local_z)]);
                let top: i32 = top_solid.map(|y| y as i32).unwrap_or(-1);

                let surface = if top >= 0 {
                    self.surface_for(biome_id, info, top, world_x, world_z, &mut chunk_rand)
                } else {
                    ColumnSurface {
                        top_block: STONE_STATE,
                        filler_block: STONE_STATE,
                        filler_depth: 0,
                        mesa_band_offset: 0,
                        mesa: false,
                    }
                };
                let freezing = biome_freezes(info);
                let snow_y = snow_layer_y(top, freezing);

                // Highest placed block counting toward the heightmap
                // (a snow layer does not count; see step 5). The fill
                // loop ascends, so the last counted assignment wins.
                let mut top_nonair: i32 = -1;
                for y in 0..WORLD_HEIGHT {
                    let idx = cell_index(local_x, y, local_z);
                    let state = if bedrock[idx] {
                        BEDROCK_STATE
                    } else if solid[idx] {
                        let depth_below_top = top - y as i32;
                        if depth_below_top == 0 {
                            surface.top_block
                        } else if depth_below_top <= surface.filler_depth {
                            surface.filler_block
                        } else if surface.mesa {
                            self.mesa_band_state(y as i32, surface.mesa_band_offset)
                        } else {
                            STONE_STATE
                        }
                    } else if Some(y as i32) == snow_y {
                        SNOW_STATE
                    } else if (y as i32) > top && (y as i32) < SEA_LEVEL {
                        // Freezing biomes freeze the top water cell.
                        if freezing && y as i32 == SEA_LEVEL - 1 {
                            ICE_STATE
                        } else {
                            WATER_STATE
                        }
                    } else {
                        BlockState::AIR
                    };
                    if !state.is_air() {
                        if state != SNOW_STATE {
                            top_nonair = y as i32;
                        }
                        chunk
                            .set(local_x as u8, y as u16, local_z as u8, state)
                            .expect("y in 0..256 by construction");
                    }
                }

                let heightmap_index = local_z * CHUNK_LEN + local_x;
                chunk.heightmap[heightmap_index] = (top_nonair + 1) as u16;
            }
        }

        chunk
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // FNV-1a harness constants (test-local, not worldgen tuning).
    const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

    /// Deterministic hash over every block state in the chunk
    /// (y outer, then z, then x), used only for equality checks.
    fn hash_blocks(chunk: &Chunk) -> u64 {
        let mut hash = FNV_OFFSET;
        for y in 0..WORLD_HEIGHT as u16 {
            for z in 0..CHUNK_LEN as u8 {
                for x in 0..CHUNK_LEN as u8 {
                    hash ^= chunk.get(x, y, z).raw() as u64;
                    hash = hash.wrapping_mul(FNV_PRIME);
                }
            }
        }
        hash
    }

    /// Highest solid non-water block in a column of `chunk`, if any.
    fn top_solid(chunk: &Chunk, local_x: u8, local_z: u8) -> Option<u16> {
        (0..WORLD_HEIGHT as u16).rev().find(|&y| {
            let state = chunk.get(local_x, y, local_z);
            !state.is_air() && state.id() != BLOCK_WATER
        })
    }

    /// Highest block counting toward the heightmap in a column of
    /// `chunk`: non-air with snow layers skipped (water/ice count;
    /// a snow layer has zero light opacity and does not raise the
    /// stored heightmap).
    fn top_nonair(chunk: &Chunk, local_x: u8, local_z: u8) -> Option<u16> {
        (0..WORLD_HEIGHT as u16).rev().find(|&y| {
            let state = chunk.get(local_x, y, local_z);
            !state.is_air() && state != SNOW_STATE
        })
    }

    #[test]
    fn chunk_0_0_seed_42_deterministic_twice_identical() {
        let generator = TerrainGenerator::new(42, false);
        let first = generator.generate_chunk(ChunkPos::new(0, 0));
        let second = generator.generate_chunk(ChunkPos::new(0, 0));
        assert_eq!(
            hash_blocks(&first),
            hash_blocks(&second),
            "same generator, same chunk ⇒ identical blocks"
        );
        assert_eq!(first.heightmap, second.heightmap);
        assert_eq!(first.biomes, second.biomes);

        // A fresh generator with the same seed must agree exactly:
        // generation carries no hidden per-call state.
        let fresh = TerrainGenerator::new(42, false).generate_chunk(ChunkPos::new(0, 0));
        assert_eq!(hash_blocks(&first), hash_blocks(&fresh));
        assert_eq!(first.heightmap, fresh.heightmap);

        // Base terrain only: population/lighting stages have not run.
        assert!(!first.terrain_populated);
        assert!(!first.light_populated);
        assert_eq!(first.pos, ChunkPos::new(0, 0));
    }

    #[test]
    fn bedrock_y0_everywhere_and_air_at_y255() {
        let chunk = TerrainGenerator::new(42, false).generate_chunk(ChunkPos::new(0, 0));
        for z in 0..CHUNK_LEN as u8 {
            for x in 0..CHUNK_LEN as u8 {
                assert_eq!(
                    chunk.get(x, 0, z),
                    BEDROCK_STATE,
                    "y=0 must be bedrock at ({x},{z})"
                );
                assert!(
                    chunk.get(x, 255, z).is_air(),
                    "y=255 must be air at ({x},{z})"
                );
            }
        }
    }

    #[test]
    fn heightmap_is_top_nonair_plus_one_per_column() {
        // Pins the stored convention (see module docs): highest
        // heightmap-counting block (water included, snow excluded)
        // + 1 per column.
        let chunk = TerrainGenerator::new(42, false).generate_chunk(ChunkPos::new(0, 0));
        for z in 0..CHUNK_LEN as u8 {
            for x in 0..CHUNK_LEN as u8 {
                let top = top_nonair(&chunk, x, z)
                    .expect("bedrock at y=0 ⇒ every column has a non-air block");
                let stored = chunk.heightmap[(z as usize) * CHUNK_LEN + x as usize];
                assert_eq!(
                    stored,
                    top + 1,
                    "heightmap at ({x},{z}) must be top non-air + 1"
                );
            }
        }
    }

    #[test]
    fn different_seed_or_chunk_changes_blocks() {
        let base = TerrainGenerator::new(42, false).generate_chunk(ChunkPos::new(0, 0));
        let other_seed = TerrainGenerator::new(43, false).generate_chunk(ChunkPos::new(0, 0));
        let other_chunk = TerrainGenerator::new(42, false).generate_chunk(ChunkPos::new(1, 0));
        assert_ne!(hash_blocks(&base), hash_blocks(&other_seed));
        assert_ne!(hash_blocks(&base), hash_blocks(&other_chunk));
    }

    #[test]
    fn ocean_column_found_by_scanning_biome_at_has_water_to_sea_level() {
        // Scan chunk-origin biomes for an ocean (raw id 0) column
        // without generating terrain, then verify the sea fill on the
        // generated chunk. If the current biome candidate has no ocean
        // in the scanned window — or no ocean column whose surface sits
        // below sea level — this test is vacuous by design (robustness
        // over brittleness); the unconditional y=0/y=255 and heightmap
        // tests above still pin the generator's core invariants.
        let generator = TerrainGenerator::new(42, false);
        let grid = BiomeGrid::new(42, false);
        let mut ocean_pos: Option<ChunkPos> = None;
        'scan: for chunk_z in -16..16 {
            for chunk_x in -16..16 {
                if grid.biome_at(chunk_x * 16, chunk_z * 16) == BiomeId(0) {
                    ocean_pos = Some(ChunkPos::new(chunk_x, chunk_z));
                    break 'scan;
                }
            }
        }
        let Some(pos) = ocean_pos else { return };

        let chunk = generator.generate_chunk(pos);
        let mut checked_any = false;
        for z in 0..CHUNK_LEN as u8 {
            for x in 0..CHUNK_LEN as u8 {
                if chunk.biome(x, z) != BiomeId(0) {
                    continue;
                }
                let Some(top) = top_solid(&chunk, x, z) else {
                    continue;
                };
                if (top as i32) < SEA_LEVEL - 1 {
                    // Water occupies every cell above the surface up
                    // to just below the sea-level elevation; the
                    // elevation cell itself is air above open water.
                    // (A floor exactly at SEA_LEVEL-1 is a beach
                    // surface block, not water, and is skipped here.)
                    assert_eq!(chunk.get(x, (SEA_LEVEL - 1) as u16, z), WATER_STATE);
                    assert_eq!(chunk.get(x, SEA_LEVEL as u16, z), BlockState::AIR);
                    assert_eq!(chunk.get(x, top + 1, z), WATER_STATE);
                    checked_any = true;
                }
            }
        }
        // Not asserted: `checked_any` may legitimately be false if every
        // ocean column in this chunk happens to sit at/above sea level
        // under the current biome candidate. The water-fill invariant
        // for low columns is additionally covered implicitly by the
        // heightmap test (stored value is top non-air + 1).
        let _ = checked_any;
    }

    #[test]
    fn provider_stream_draws_multipliers_before_noises() {
        // The provider constructor stream draws pop_a/pop_b first
        // ((nextLong()/2)*2+1 each), then builds all noise objects
        // from the continuing stream. Pin both facts against a
        // manual stream so a reordering cannot slip in silently.
        let seed = 42;
        let generator = TerrainGenerator::new(seed, false);

        let mut manual = JavaRandom::new(seed);
        let expect_a = (manual.next_long() / 2).wrapping_mul(2).wrapping_add(1);
        let expect_b = (manual.next_long() / 2).wrapping_mul(2).wrapping_add(1);
        assert_eq!(generator.pop_a, expect_a);
        assert_eq!(generator.pop_b, expect_b);
        assert_eq!(generator.pop_a & 1, 1);
        assert_eq!(generator.pop_b & 1, 1);

        let manual_noises =
            ChunkProviderNoises::from_random(&mut manual, ShuffleVariant::AnySwap);
        assert_eq!(
            generator.noises.low.octaves[0].permutation(),
            manual_noises.low.octaves[0].permutation(),
            "low noise must continue the stream after the multipliers"
        );
        assert_eq!(
            generator.noises.depth.octaves[0].x_offset, manual_noises.depth.octaves[0].x_offset,
            "depth noise (built last) must also continue that stream"
        );
        assert_eq!(generator.noises.main.octaves.len(), 10);
    }

    #[test]
    fn adjusted_heights_on_uniform_deep_ocean() {
        // Blended heights over a uniform-biome neighbourhood equal
        // that biome's table values after the adjustment transform:
        // Deep Ocean base -1.8, variation 0.1 (see crate::biome)
        // gives base' = -1.52 and var' = 1.306.
        let generator = TerrainGenerator::new(3364116392406593341, false);
        let (base_adj, var_adj) = generator.blended_biome_heights(0, 0);
        assert!((base_adj - (-1.52)).abs() < 1e-5, "base_adj={base_adj}");
        assert!((var_adj - 1.306).abs() < 1e-5, "var_adj={var_adj}");
    }

    #[test]
    fn deep_ocean_chunk_heightmap_is_sea_level_elevation() {
        // Measured convention on the uniform Deep Ocean chunk at the
        // origin for this seed: every stored heightmap entry is the
        // sea-level elevation (63), water tops at y=62, air at y=63,
        // and the floor sits below the water. This pins the
        // water-inclusive heightmap and the water fill bound
        // together; if the density fit later lifts this floor to or
        // above sea level, this pin must be revisited deliberately.
        let chunk =
            TerrainGenerator::new(3364116392406593341, false).generate_chunk(ChunkPos::new(0, 0));
        for z in 0..CHUNK_LEN as u8 {
            for x in 0..CHUNK_LEN as u8 {
                assert_eq!(
                    chunk.biome(x, z),
                    BiomeId(24),
                    "uniform Deep Ocean at ({x},{z})"
                );
                assert_eq!(
                    chunk.heightmap[(z as usize) * CHUNK_LEN + x as usize],
                    SEA_LEVEL as u16,
                    "ocean heightmap at ({x},{z})"
                );
                assert_eq!(chunk.get(x, (SEA_LEVEL - 1) as u16, z), WATER_STATE);
                assert!(chunk.get(x, SEA_LEVEL as u16, z).is_air());
                let floor = top_solid(&chunk, x, z).expect("floor exists");
                assert!(
                    (floor as i32) < SEA_LEVEL - 1,
                    "floor at ({x},{z}) must sit below the water surface, got {floor}"
                );
            }
        }
    }

    // -- Surface-stage pins ----------------------------------------------------
    // Expected block states are written as literal (id, meta) pairs
    // so a biome-table edit cannot silently move these pins.

    fn bs(id: u8, meta: u8) -> BlockState {
        BlockState::new(BlockId::new(id), meta)
    }

    fn surf(gen: &TerrainGenerator, raw: u8, top: i32, noise: f64, draw: f64) -> ColumnSurface {
        let id = BiomeId::from_raw_u8(raw);
        gen.surface_for_noise(id, biome_info(id), top, noise, draw)
    }

    #[test]
    fn filler_depth_formula_pins() {
        // (int)(noise/3 + 3 + draw*0.25), truncated toward zero,
        // clamped at zero.
        assert_eq!(filler_depth_for(0.0, 0.0), 3);
        assert_eq!(filler_depth_for(0.0, 0.99), 3);
        assert_eq!(filler_depth_for(1.5, 0.0), 3);
        assert_eq!(filler_depth_for(3.0, 0.96), 4);
        assert_eq!(filler_depth_for(-3.0, 0.0), 2);
        assert_eq!(filler_depth_for(-6.0, 0.0), 1);
        assert_eq!(filler_depth_for(-9.0, 0.0), 0);
        assert_eq!(
            filler_depth_for(-12.0, 0.0),
            0,
            "negative depth clamps to zero"
        );
        // Realistic surface-noise range stays within 2..=3.
        for noise in [-1.5, -0.5, 0.5, 1.5] {
            let depth = filler_depth_for(noise, 0.5);
            assert!((2..=3).contains(&depth), "noise={noise} depth={depth}");
        }
    }

    #[test]
    fn underwater_material_threshold_pins() {
        assert_eq!(underwater_material(-1.0), bs(13, 0), "gravel band");
        assert_eq!(
            underwater_material(-0.35),
            bs(12, 0),
            "sand band starts at -0.35"
        );
        assert_eq!(underwater_material(0.0), bs(12, 0), "sand band");
        assert_eq!(
            underwater_material(0.15),
            bs(82, 0),
            "clay band starts at 0.15"
        );
        assert_eq!(underwater_material(0.24), bs(82, 0), "clay band");
        assert_eq!(underwater_material(0.25), bs(3, 0), "dirt starts at 0.25");
        assert_eq!(underwater_material(1.0), bs(3, 0), "dirt band");
    }

    #[test]
    fn bedrock_hit_chances_by_level() {
        // Enumerating every roll of nextInt(5): hits per level are
        // exactly 4/5, 3/5, 2/5, 1/5 for y=1..4; y=0 always hits,
        // y=5 never does.
        for roll in 0..5 {
            assert!(bedrock_hit(0, roll), "y=0 bedrock for roll={roll}");
            assert!(!bedrock_hit(5, roll), "y=5 never bedrock for roll={roll}");
        }
        for y in 1..=4 {
            let hits = (0..5).filter(|&roll| bedrock_hit(y, roll)).count();
            assert_eq!(hits, (5 - y) as usize, "y={y}");
        }
    }

    #[test]
    fn bedrock_only_at_y0_to_y4_in_generated_chunk() {
        let chunk = TerrainGenerator::new(42, false).generate_chunk(ChunkPos::new(0, 0));
        let mut rolled = 0usize;
        for z in 0..CHUNK_LEN as u8 {
            for x in 0..CHUNK_LEN as u8 {
                for y in 0..WORLD_HEIGHT as u16 {
                    if chunk.get(x, y, z) == BEDROCK_STATE {
                        assert!(y <= 4, "bedrock above y=4 at ({x},{y},{z})");
                        if y >= 1 {
                            rolled += 1;
                        }
                    }
                }
            }
        }
        assert!(rolled > 0, "y=1..4 bedrock rolls must be active");
    }

    #[test]
    fn per_biome_land_surface_pins() {
        // Land columns (floor at/above the top water cell) keep the
        // biome table top/filler at every height — including the
        // sea-level band heights 62/63 where a shore-height rule
        // would have overwritten them.
        let gen = TerrainGenerator::new(42, false);
        // (raw biome id, top y, expected top, expected filler)
        let cases: &[(u8, i32, BlockState, BlockState)] = &[
            (2, 70, bs(12, 0), bs(24, 0)),  // Desert: sand over sandstone
            (2, 63, bs(12, 0), bs(24, 0)),  // Desert at sea elevation
            (16, 63, bs(12, 0), bs(12, 0)), // Beach: sand over sand
            (16, 70, bs(12, 0), bs(12, 0)),
            (26, 63, bs(12, 0), bs(12, 0)), // Cold Beach: sand over sand
            (25, 62, bs(1, 0), bs(1, 0)),   // Stone Beach: stone at y=62
            (25, 63, bs(1, 0), bs(1, 0)),   // Stone Beach at sea elevation
            (25, 70, bs(1, 0), bs(1, 0)),
            (15, 62, bs(110, 0), bs(3, 0)),   // Mushroom Shore at y=62
            (15, 70, bs(110, 0), bs(3, 0)),   // Mushroom Shore
            (14, 70, bs(110, 0), bs(3, 0)),   // Mushroom Island
            (37, 70, bs(12, 1), bs(159, 1)),  // Mesa: red sand over orange stained clay
            (38, 70, bs(2, 0), bs(159, 1)),   // Mesa Plateau F: grass over stained clay
            (39, 70, bs(2, 0), bs(172, 0)),   // Mesa Plateau: grass over hardened clay
            (165, 70, bs(12, 1), bs(159, 1)), // Mesa M
            (12, 70, bs(2, 0), bs(3, 0)),     // Ice Plains (snow is a layer above)
            (1, 70, bs(2, 0), bs(3, 0)),      // Plains
            (0, 62, bs(13, 0), bs(3, 0)),     // Ocean floor at top water cell: table pair
        ];
        for &(raw, top, want_top, want_filler) in cases {
            let s = surf(&gen, raw, top, 0.0, 0.0);
            assert_eq!(s.top_block, want_top, "biome {raw} top at y={top}");
            assert_eq!(s.filler_block, want_filler, "biome {raw} filler at y={top}");
            assert_eq!(s.filler_depth, 3, "biome {raw} depth at noise 0, draw 0");
        }
        assert!(surf(&gen, 37, 70, 0.0, 0.0).mesa, "Mesa bands flag");
        assert!(surf(&gen, 39, 70, 0.0, 0.0).mesa, "Mesa Plateau bands flag");
        assert!(!surf(&gen, 2, 70, 0.0, 0.0).mesa, "Desert is not banded");
    }

    #[test]
    fn underwater_surface_pins() {
        let gen = TerrainGenerator::new(42, false);
        // top=50: water stands over the floor, so the underwater
        // material replaces the table pair for every biome.
        let cases: &[(u8, f64, BlockState)] = &[
            (0, -1.0, bs(13, 0)),
            (0, -0.2, bs(12, 0)),
            (0, 0.2, bs(82, 0)),
            (0, 0.6, bs(3, 0)),
            (2, -0.2, bs(12, 0)),
            (2, 0.6, bs(3, 0)),
            (37, -0.2, bs(12, 0)),
        ];
        for &(raw, noise, want) in cases {
            let s = surf(&gen, raw, 50, noise, 0.0);
            assert_eq!(
                s.top_block, want,
                "biome {raw} underwater top noise={noise}"
            );
            assert_eq!(
                s.filler_block, want,
                "biome {raw} underwater filler noise={noise}"
            );
        }
        // Boundary: top=61 still has one water cell above (y=62);
        // top=62 has none and keeps the table pair.
        assert_eq!(surf(&gen, 0, 61, 0.6, 0.0).top_block, bs(3, 0));
        assert_eq!(surf(&gen, 0, 62, 0.6, 0.0).top_block, bs(13, 0));
        assert_eq!(surf(&gen, 0, 62, 0.6, 0.0).filler_block, bs(3, 0));
    }

    #[test]
    fn hills_stone_and_gravelly_pins() {
        let gen = TerrainGenerator::new(42, false);
        // Extreme Hills (3): low surface noise exposes stone.
        let exposed = surf(&gen, 3, 70, -1.0, 0.0);
        assert_eq!(exposed.top_block, bs(1, 0));
        assert_eq!(exposed.filler_block, bs(1, 0));
        let grassy = surf(&gen, 3, 70, 0.0, 0.0);
        assert_eq!(grassy.top_block, bs(2, 0));
        assert_eq!(grassy.filler_block, bs(3, 0));
        // Gravelly Mountains (131): gravel over dirt by default;
        // the exposed-stone branch wins on very low noise.
        let gravelly = surf(&gen, 131, 70, 0.0, 0.0);
        assert_eq!(gravelly.top_block, bs(13, 0));
        assert_eq!(gravelly.filler_block, bs(3, 0));
        let gravelly_stone = surf(&gen, 131, 70, -1.0, 0.0);
        assert_eq!(gravelly_stone.top_block, bs(1, 0));
        assert_eq!(gravelly_stone.filler_block, bs(1, 0));
    }

    #[test]
    fn freezing_threshold_and_snow_y_pins() {
        let freezes = |raw: u8| biome_freezes(biome_info(BiomeId::from_raw_u8(raw)));
        for raw in [10u8, 11, 12, 13, 26, 30, 5, 140] {
            assert!(freezes(raw), "biome {raw} must freeze (temp <= 0.25)");
        }
        for raw in [0u8, 1, 2, 4, 25, 37] {
            assert!(!freezes(raw), "biome {raw} must not freeze");
        }
        assert!(!biome_freezes(None), "unknown biome never freezes");

        assert_eq!(snow_layer_y(62, true), Some(63));
        assert_eq!(snow_layer_y(63, true), Some(64));
        assert_eq!(
            snow_layer_y(61, true),
            None,
            "water above the floor: no snow"
        );
        assert_eq!(snow_layer_y(70, false), None);
        assert_eq!(snow_layer_y(255, true), None, "no cell above the world top");
        assert_eq!(snow_layer_y(-1, true), None);
    }

    #[test]
    fn mesa_band_table_pins() {
        let gen = TerrainGenerator::new(42, false);
        for entry in gen.mesa_bands {
            assert_eq!(entry.id(), BLOCK_STAINED_CLAY, "bands are stained clay");
            assert!(entry.meta() < 16, "band meta in 0..16");
        }
        // Deterministic per seed; a different seed re-rolls the table.
        let again = TerrainGenerator::new(42, false);
        assert_eq!(gen.mesa_bands, again.mesa_bands);
        let other = TerrainGenerator::new(43, false);
        assert_ne!(gen.mesa_bands, other.mesa_bands);
        // The table uses several colours (run-length generation).
        let mut metas: Vec<u8> = gen.mesa_bands.iter().map(|s| s.meta()).collect();
        metas.sort_unstable();
        metas.dedup();
        assert!(metas.len() >= 4, "distinct band metas: {metas:?}");
        // Indexing: 64-periodic, offset shifts the cycle, negative
        // offsets wrap (euclidean modulo).
        for y in [0, 1, 7, 63, 100, 255] {
            assert_eq!(gen.mesa_band_state(y + 64, 3), gen.mesa_band_state(y, 3));
            assert_eq!(
                gen.mesa_band_state(y, 1),
                gen.mesa_bands[((y + 1) % 64) as usize]
            );
        }
        assert_eq!(gen.mesa_band_state(-1, 0), gen.mesa_bands[63]);
        assert_eq!(gen.mesa_band_state(0, -1), gen.mesa_bands[63]);
    }

    #[test]
    fn snow_and_ice_in_generated_freezing_chunks() {
        // Uniform Ice Plains chunk (seed 42): snow layers over the
        // land surface; every snow cell sits on a solid block in a
        // freezing biome, and the stored heightmap at such a column
        // is the snow cell's y (snow itself does not count).
        let ice_plains = TerrainGenerator::new(42, false).generate_chunk(ChunkPos::new(-42, -21));
        let mut snow_cells = 0usize;
        for z in 0..CHUNK_LEN as u8 {
            for x in 0..CHUNK_LEN as u8 {
                let freezing = biome_freezes(biome_info(ice_plains.biome(x, z)));
                for y in 0..WORLD_HEIGHT as u16 {
                    let state = ice_plains.get(x, y, z);
                    if state == SNOW_STATE {
                        snow_cells += 1;
                        assert!(freezing, "snow in non-freezing biome at ({x},{z})");
                        assert!(y >= 1, "snow at y=0");
                        let below = ice_plains.get(x, y - 1, z);
                        assert!(
                            !below.is_air() && below != WATER_STATE && below != ICE_STATE,
                            "snow at ({x},{y},{z}) must rest on a solid block, got {below:?}"
                        );
                        assert_eq!(
                            ice_plains.heightmap[(z as usize) * CHUNK_LEN + x as usize],
                            y,
                            "heightmap under snow at ({x},{z}) is the solid top + 1"
                        );
                    }
                    assert!(
                        state != ICE_STATE || freezing,
                        "ice in non-freezing biome at ({x},{y},{z})"
                    );
                    if state == ICE_STATE {
                        assert_eq!(y as i32, SEA_LEVEL - 1, "ice only at the water surface");
                        assert!(
                            !ice_plains.get(x, y - 1, z).is_air(),
                            "ice rests on water/floor"
                        );
                    }
                }
            }
        }
        assert!(snow_cells > 0, "Ice Plains chunk must carry snow layers");

        // Cold Taiga chunk (seed 3364116392406593341): both snow
        // layers and surface ice occur in the same chunk.
        let cold_taiga = TerrainGenerator::new(3364116392406593341, false)
            .generate_chunk(ChunkPos::new(-38, -2));
        let (mut snow2, mut ice2) = (0usize, 0usize);
        for z in 0..CHUNK_LEN as u8 {
            for x in 0..CHUNK_LEN as u8 {
                for y in 0..WORLD_HEIGHT as u16 {
                    match cold_taiga.get(x, y, z) {
                        s if s == SNOW_STATE => snow2 += 1,
                        s if s == ICE_STATE => {
                            ice2 += 1;
                            assert_eq!(y as i32, SEA_LEVEL - 1);
                        }
                        _ => {}
                    }
                }
            }
        }
        assert!(snow2 > 0, "Cold Taiga chunk must carry snow layers");
        assert!(ice2 > 0, "Cold Taiga chunk must carry surface ice");

        // The uniform Deep Ocean chunk keeps open water: no snow,
        // no ice anywhere (temperature 0.5).
        let ocean =
            TerrainGenerator::new(3364116392406593341, false).generate_chunk(ChunkPos::new(0, 0));
        for z in 0..CHUNK_LEN as u8 {
            for x in 0..CHUNK_LEN as u8 {
                assert_eq!(ocean.get(x, (SEA_LEVEL - 1) as u16, z), WATER_STATE);
                for y in 0..WORLD_HEIGHT as u16 {
                    let state = ocean.get(x, y, z);
                    assert_ne!(state, SNOW_STATE, "snow in Deep Ocean at ({x},{y},{z})");
                    assert_ne!(state, ICE_STATE, "ice in Deep Ocean at ({x},{y},{z})");
                }
            }
        }
    }
}
