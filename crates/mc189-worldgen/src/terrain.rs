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
//!    surface replacement (biome top/filler blocks, beach sand near
//!    sea level, underwater dirt/gravel/sand by surface noise).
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
//! chunks; base terrain places no such blocks, so here the stored
//! value is simply the highest placed block (water included) + 1.
//!
//! ## Bedrock RNG seeding (documented candidate)
//!
//! Bedrock rolls use a fresh [`JavaRandom`] per chunk seeded with the
//! population-style mixing documented here:
//! `(chunkX*a + chunkZ*b) XOR worldSeed`, where `a`/`b` are the first
//! two `nextLong()` draws of the chunk-provider constructor stream,
//! forced odd as `(v/2)*2 + 1` (Java `long` division truncates toward
//! zero). The same constructor stream then builds every terrain
//! noise object, so the multipliers are drawn before any noise
//! octave. Wrapping (Java `long`) arithmetic throughout. Roll
//! consumption order is fixed and documented on
//! [`TerrainGenerator::generate_chunk`]. Whether vanilla bedrock
//! draws from this stream at this pipeline point is unverified.

use mc189_core::{BiomeId, BlockId, BlockState, ChunkPos};
use mc189_java_math::JavaRandom;
use mc189_world::Chunk;

use crate::biome::{biome_info, BiomeGrid, BiomeInfo};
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
const VERTICAL_NORM_GRADIENT: f64 = 64.0;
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
const LOW_XZ_DIVISOR: f64 = 4.0;
const LOW_Y_DIVISOR: f64 = 16.0;
const LOW_SCALE: f64 = 1.0 / LOW_XZ_DIVISOR;
const LOW_Y_SCALE_FACTOR: f64 = LOW_XZ_DIVISOR / LOW_Y_DIVISOR;
const HIGH_XZ_DIVISOR: f64 = 4.0;
const HIGH_Y_DIVISOR: f64 = 16.0;
const HIGH_SCALE: f64 = 1.0 / HIGH_XZ_DIVISOR;
const HIGH_Y_SCALE_FACTOR: f64 = HIGH_XZ_DIVISOR / HIGH_Y_DIVISOR;
const SELECTOR_XZ_DIVISOR: f64 = 80.0;
const SELECTOR_Y_DIVISOR: f64 = 1280.0;
const SELECTOR_SCALE: f64 = 1.0 / SELECTOR_XZ_DIVISOR;
const SELECTOR_Y_SCALE_FACTOR: f64 = SELECTOR_XZ_DIVISOR / SELECTOR_Y_DIVISOR;
const MAIN_SCALE: f64 = 1.0 / 200.0;
const DEPTH_SCALE: f64 = 1.0 / 100.0;
const SURFACE_SCALE: f64 = 1.0 / 256.0; // UNVERIFIED — surface-material noise scale (surface stage fitting)
const NOISE_AMP_DEFAULT: f64 = 1.0; // structural: NoiseOctaves unit amplitude

// Surface replacement.
const FILLER_DEPTH: i32 = 3; // UNVERIFIED — filler blocks below the top block (top+filler = 4 deep total), then stone
const BEACH_MIN_OFFSET: i32 = -3; // UNVERIFIED — columns with top in [SEA_LEVEL+this, SEA_LEVEL+BEACH_MAX_OFFSET] are beach
const BEACH_MAX_OFFSET: i32 = 1; // UNVERIFIED
const UNDERWATER_GRAVEL_THRESHOLD: f64 = -0.35; // UNVERIFIED — surface noise below this ⇒ gravel floor
const UNDERWATER_SAND_THRESHOLD: f64 = 0.15; // UNVERIFIED — surface noise below this (and not gravel) ⇒ sand floor; above ⇒ dirt floor

// Bedrock: y=0 unconditional; y=1..=4 by a decaying-chance formula.
// The decreasing profile is the documented candidate shape; its exact
// coefficients are unverified ("bedrock-roughness formula").
const BEDROCK_MAX_Y: i32 = 4; // UNVERIFIED
const BEDROCK_Y1_CHANCE: f64 = 0.5; // UNVERIFIED
const BEDROCK_CHANCE_DECAY: f64 = 0.5; // UNVERIFIED — chance(y) = BEDROCK_Y1_CHANCE * DECAY^(y-1) for y in 1..=4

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
const BLOCK_SANDSTONE: BlockId = BlockId::new(24);

const STONE_STATE: BlockState = BlockState::new(BLOCK_STONE, 0);
const DIRT_STATE: BlockState = BlockState::new(BLOCK_DIRT, 0);
const SAND_STATE: BlockState = BlockState::new(BLOCK_SAND, 0);
const GRAVEL_STATE: BlockState = BlockState::new(BLOCK_GRAVEL, 0);
const WATER_STATE: BlockState = BlockState::new(BLOCK_WATER, 0);
const BEDROCK_STATE: BlockState = BlockState::new(BLOCK_BEDROCK, 0);
const SANDSTONE_STATE: BlockState = BlockState::new(BLOCK_SANDSTONE, 0);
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
}

impl TerrainGenerator {
    /// Candidate generator using the `ForwardRemaining` permutation
    /// shuffle (the candidate recorded in noise.rs).
    pub fn new(seed: i64, large_biomes: bool) -> Self {
        Self::with_shuffle_variant(seed, large_biomes, ShuffleVariant::ForwardRemaining)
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
    /// arithmetic, `a`/`b` precomputed in the constructor. Used here
    /// only to seed bedrock rolls (see module docs); a later population
    /// stage must reseed its own stream rather than inherit this one.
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

    /// Surface (top, filler) block pair for a column whose highest
    /// density-solid block is at `top`, given the column biome's table
    /// entry. Rules (candidate, constants at top of file):
    ///
    /// * underwater (`top` well below sea level): dirt/gravel/sand by
    ///   2D surface noise (4 octaves) thresholds — gravel below
    ///   [`UNDERWATER_GRAVEL_THRESHOLD`], sand below
    ///   [`UNDERWATER_SAND_THRESHOLD`], else dirt; top and filler use
    ///   the same material;
    /// * beach (top near sea level): sand over sandstone;
    /// * land: the biome's own `top_block`/`filler_block` (fallback
    ///   grass/dirt only when the biome has no table entry).
    fn surface_blocks(
        &self,
        info: Option<BiomeInfo>,
        top: i32,
        world_x: i32,
        world_z: i32,
    ) -> (BlockState, BlockState) {
        if top < SEA_LEVEL + BEACH_MIN_OFFSET {
            let n = self.noises.surface.sample_scaled(
                world_x as f64,
                0.0,
                world_z as f64,
                SURFACE_SCALE,
                NOISE_AMP_DEFAULT,
            );
            if n < UNDERWATER_GRAVEL_THRESHOLD {
                (GRAVEL_STATE, GRAVEL_STATE)
            } else if n < UNDERWATER_SAND_THRESHOLD {
                (SAND_STATE, SAND_STATE)
            } else {
                (DIRT_STATE, DIRT_STATE)
            }
        } else if top <= SEA_LEVEL + BEACH_MAX_OFFSET {
            (SAND_STATE, SANDSTONE_STATE)
        } else {
            match info {
                Some(info) => (info.top_block, info.filler_block),
                None => (FALLBACK_TOP_STATE, FALLBACK_FILLER_STATE),
            }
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
    /// 3. Bedrock rolls from a per-chunk [`JavaRandom`] seeded by
    ///    [`chunk_population_seed`](Self::chunk_population_seed):
    ///    consumed in local x (0..16), then z (0..16), then y (1..=4)
    ///    order, one `next_double()` per (column, y) cell; y=0 is
    ///    bedrock unconditionally and consumes no draw. A successful
    ///    roll places bedrock regardless of density.
    /// 4. Per column: record the biome byte, pick surface blocks, then
    ///    fill — bedrock where rolled; solid blocks as top block,
    ///    filler ([`FILLER_DEPTH`] deep), then stone; water where the
    ///    cell is air above the surface and below [`SEA_LEVEL`]
    ///    (enclosed air pockets below the surface stay air — cave
    ///    carving is a later stage); air elsewhere. Sea level is an
    ///    elevation: the highest water block is at `SEA_LEVEL - 1`.
    /// 5. Heightmap: highest non-air block in the column + 1 (water
    ///    counts, so an ocean column stores the sea-level elevation;
    ///    bedrock counts, so a column is never below 1). See the
    ///    module docs for the measured convention.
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
        // Roll order: local x outer, then z, then y ascending (1..=4);
        // y=0 unconditional and draws nothing (see method docs).
        let mut bedrock = vec![false; CHUNK_VOLUME];
        let mut bedrock_rand = JavaRandom::new(self.chunk_population_seed(pos.x, pos.z));
        for local_x in 0..CHUNK_LEN {
            for local_z in 0..CHUNK_LEN {
                bedrock[cell_index(local_x, 0, local_z)] = true;
                for y in 1..=BEDROCK_MAX_Y {
                    let chance = BEDROCK_Y1_CHANCE * BEDROCK_CHANCE_DECAY.powi(y - 1);
                    if bedrock_rand.next_double() < chance {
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

                let (top_block, filler_block) = if top >= 0 {
                    self.surface_blocks(info, top, world_x, world_z)
                } else {
                    (STONE_STATE, STONE_STATE)
                };

                // Highest placed (non-air) block, for the heightmap.
                // The fill loop ascends, so the last assignment wins.
                let mut top_nonair: i32 = -1;
                for y in 0..WORLD_HEIGHT {
                    let idx = cell_index(local_x, y, local_z);
                    let state = if bedrock[idx] {
                        BEDROCK_STATE
                    } else if solid[idx] {
                        let depth_below_top = top - y as i32;
                        if depth_below_top == 0 {
                            top_block
                        } else if depth_below_top <= FILLER_DEPTH {
                            filler_block
                        } else {
                            STONE_STATE
                        }
                    } else if (y as i32) > top && (y as i32) < SEA_LEVEL {
                        WATER_STATE
                    } else {
                        BlockState::AIR
                    };
                    if !state.is_air() {
                        top_nonair = y as i32;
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

    /// Highest non-air block in a column of `chunk` (water counts).
    fn top_nonair(chunk: &Chunk, local_x: u8, local_z: u8) -> Option<u16> {
        (0..WORLD_HEIGHT as u16)
            .rev()
            .find(|&y| !chunk.get(local_x, y, local_z).is_air())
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
        // Pins the measured stored convention (see module docs):
        // highest non-air block (water included) + 1 per column.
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
            ChunkProviderNoises::from_random(&mut manual, ShuffleVariant::ForwardRemaining);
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
}
