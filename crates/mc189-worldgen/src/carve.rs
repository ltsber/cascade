//! Cave and ravine carving over a base [`Chunk`].
//!
//! Algorithm family: per-origin worm tunnels plus ravine cracks, replayed
//! into the 3x3 neighbourhood of the target chunk (PUBLIC-KNOWLEDGE form).
//! There is no noise-field cave stage: the two-dimensional depth/main
//! noises belong to base-terrain density, not to this module.
//!
//! Each origin chunk in the 3x3 neighbourhood (including the target)
//! seeds its own stream from the world seed and the origin coordinates
//! only, so one origin's worms are identical no matter when — or in what
//! order — chunks are generated. Segments outside the target are clipped
//! here and carved again, identically, when the owning chunk is the
//! target of its own call.
//!
//! Provenance labels on constants below:
//! - PUBLIC-KNOWLEDGE: forms/values described for 1.8.9-family generators
//!   in public write-ups summarised in `docs/waves/worldgen-deep-research.md`
//!   section 2.7 / 6 / Appendix A (confidence MED there).
//! - FIT-OWED: a named knob whose exact value or stream position is not
//!   established; golden-chunk fitting decides it. No FIT-OWED constant
//!   may be cited as exact 1.8.9 behaviour.
//!
//! Iteration order (deterministic): origins are visited X-major — `dx`
//! is the outer loop (-1..=1), `dz` the inner loop (-1..=1) — regardless
//! of supply construction order. The supply index for offset `(dx, dz)`
//! is [`neighbor_index`] = `(dz + 1) * 3 + (dx + 1)`; slot 4 (centre) is
//! ignored because the target is always its own origin. A `None`
//! neighbour slot skips that origin for this call; supplying it on a
//! later call replays its worms identically (carving is monotonic, so a
//! deferred origin can be supplied later). Neighbour chunk contents are
//! not read — worms are coordinate-seeded — the slot gates supply only.
//!
//! Protections, in the order evaluated per cell: the y=0 plane, bedrock
//! and liquids are never replaceable; protected-biome surface materials
//! are kept; the top solid layers under surface liquid (ocean/lake
//! floors) are kept;
//! the top solid cell of a land column is kept unless a cave sphere
//! centreline passes through it (entrance shaping). Ravine slices are
//! exempt from the land-top rule because a ravine is an open crack.
//! Low carved cells (y in 1..=10) over a floor become flowing lava
//! instead of air. After all origins, `heightmap` is recomputed from
//! the carved blocks (highest non-air block + 1 per column, water and
//! lava included), so the caller does not need a separate fix-up pass.

use mc189_core::{BiomeId, BlockId, BlockState, ChunkPos};
use mc189_java_math::JavaRandom;
use mc189_world::Chunk;

// ---------------------------------------------------------------------------
// Block ids (1.8.9 numeric ids; structural, not tuning parameters).
// ---------------------------------------------------------------------------

pub const BLOCK_AIR: u8 = 0;
pub const BLOCK_STONE: u8 = 1;
pub const BLOCK_DIRT: u8 = 3;
/// Dirt metadata selecting podzol.
pub const META_PODZOL: u8 = 2;
pub const BLOCK_BEDROCK: u8 = 7;
pub const BLOCK_WATER_FLOWING: u8 = 8;
pub const BLOCK_WATER_STILL: u8 = 9;
pub const BLOCK_LAVA_FLOWING: u8 = 10;
pub const BLOCK_LAVA_STILL: u8 = 11;
pub const BLOCK_SAND: u8 = 12;
pub const BLOCK_MYCELIUM: u8 = 110;
pub const BLOCK_RED_SANDSTONE: u8 = 179;

// Biome ids (raw signed bytes as stored). Protection uses exact matches:
// mutated (+128) and hills/plateau variants are excluded (FIT-OWED:
// whether variant biomes share the parent protection is unfitted).
pub const BIOME_DESERT: BiomeId = BiomeId(2);
pub const BIOME_MUSHROOM_ISLAND: BiomeId = BiomeId(14);
pub const BIOME_MEGA_TAIGA: BiomeId = BiomeId(32);
pub const BIOME_MESA: BiomeId = BiomeId(37);

// ---------------------------------------------------------------------------
// Cave worm parameters.
// PUBLIC-KNOWLEDGE (MED): attempts, skip gate, start forms, existence of
// gaussian drift / sin taper / jitter / shrink / branch / room / stop
// rolls, and the lava band. FIT-OWED: every other numeric value and the
// exact per-step draw order (documented on `add_tunnel`).
// ---------------------------------------------------------------------------

/// Per-origin seed salt XORed into the origin seed. FIT-OWED: 0.
pub const ORIGIN_SEED_SALT: i64 = 0;

/// Cave attempts per origin chunk. PUBLIC-KNOWLEDGE: 15.
pub const CAVE_ATTEMPTS_PER_ORIGIN: i32 = 15;
/// Skip gate: an attempt runs only when `nextInt(bound) == 0`
/// (~15/7 worms per origin). PUBLIC-KNOWLEDGE: nextInt(7).
pub const CAVE_SKIP_BOUND: i32 = 7;
/// Start-Y form: `nextInt(nextInt(bound) + offset)`.
/// PUBLIC-KNOWLEDGE: nextInt(nextInt(120) + 8), inner drawn first.
pub const CAVE_START_Y_INNER_BOUND: i32 = 120;
pub const CAVE_START_Y_OUTER_OFFSET: i32 = 8;
/// Start X/Z inside the origin chunk: `nextInt(bound)`.
/// PUBLIC-KNOWLEDGE: nextInt(16).
pub const CAVE_START_XZ_BOUND: i32 = 16;
/// Worm length in steps: base + nextInt(span). FIT-OWED.
pub const CAVE_WORM_STEPS_BASE: i32 = 20;
pub const CAVE_WORM_STEPS_SPAN: i32 = 20;
/// Distance travelled per worm step, in blocks. FIT-OWED.
pub const CAVE_STEP_LENGTH: f64 = 1.0;
/// Initial worm scale: base + span * nextFloat(). FIT-OWED values;
/// the linear form is PUBLIC-KNOWLEDGE in shape.
pub const CAVE_INITIAL_SCALE_BASE: f64 = 1.0;
pub const CAVE_INITIAL_SCALE_SPAN: f64 = 2.0;
/// Large-worm fork: with probability 1/bound the initial scale is
/// replaced by base + span * f * f (two fresh floats). PUBLIC-KNOWLEDGE
/// (MED) form `1 + 3*float*float` at 1/10; FIT-OWED: replacement (rather
/// than multiplication) and draw position (after the base scale draw).
pub const LARGE_WORM_FORK_BOUND: i32 = 10;
pub const LARGE_WORM_SCALE_BASE: f64 = 1.0;
pub const LARGE_WORM_SCALE_SPAN: f64 = 3.0;
/// Per-step yaw/pitch drift: gaussian * drift. FIT-OWED values.
pub const CAVE_YAW_DRIFT: f64 = 0.2;
pub const CAVE_PITCH_DRIFT: f64 = 0.2;
/// Pitch clamp (radians). FIT-OWED.
pub const CAVE_PITCH_LIMIT: f64 = 0.5;
/// Sphere radius factor along a worm:
/// min + span * sin(pi * progress), times scale, times jitter.
/// FIT-OWED values; the sin-taper form is PUBLIC-KNOWLEDGE in shape.
pub const CAVE_RADIUS_FACTOR_MIN: f64 = 0.6;
pub const CAVE_RADIUS_FACTOR_SPAN: f64 = 0.4;
/// Radius jitter: base + span * nextFloat(). FIT-OWED.
pub const CAVE_RADIUS_JITTER_BASE: f64 = 0.9;
pub const CAVE_RADIUS_JITTER_SPAN: f64 = 0.2;
/// Scale shrink: on `nextInt(bound) == 0`, scale *= factor. FIT-OWED.
pub const SCALE_SHRINK_BOUND: i32 = 10;
pub const SCALE_SHRINK_FACTOR: f64 = 0.75;
/// Early stop: on `nextInt(bound) == 0` the worm breaks. FIT-OWED.
pub const CAVE_STOP_BOUND: i32 = 12;
/// Branching: on `nextInt(bound) == 0` (and depth below cap) a branch
/// worm starts at the current position. FIT-OWED values.
pub const BRANCH_BOUND: i32 = 10;
pub const MAX_BRANCH_DEPTH: i32 = 3;
pub const BRANCH_STEPS_DIVISOR: i32 = 2;
pub const BRANCH_MIN_STEPS: i32 = 4;
/// Branch yaw offset from the parent direction (sign by coin flip).
/// FIT-OWED: ±90 degrees.
pub const BRANCH_YAW_OFFSET: f64 = std::f64::consts::FRAC_PI_2;
/// Room chance per step: on `nextInt(bound) == 0` a larger sphere is
/// carved at the worm position. FIT-OWED values.
pub const ROOM_BOUND: i32 = 12;
pub const ROOM_RADIUS_FACTOR: f64 = 2.5;

/// Carved cells at or below this Y become flowing lava when the cell
/// below is a floor candidate (never air/water).
/// PUBLIC-KNOWLEDGE (MED): y <= 10.
pub const LAVA_FILL_MAX_Y: i32 = 10;

/// Solid layers at the top of a liquid-covered column (ocean/lake/river
/// floor, or a lava pool floor) that carving must not remove. FIT-OWED
/// approximation: depth of the protective slab, in blocks. Deeper cells
/// stay carveable, so enclosed caves under water remain possible while
/// the floor itself cannot be opened to the liquid above it.
pub const OCEAN_FLOOR_PROTECT_DEPTH: i32 = 3;

/// Entrance shaping tolerance, in blocks: the top solid cell of a land
/// column may be carved by a cave sphere only when the sphere centre is
/// within this vertical distance of the cell centre. A tunnel centreline
/// passing below the surface therefore leaves a roof instead of
/// cratering the surface; a centreline that breaks the surface opens an
/// entrance. FIT-OWED (vanilla tunnel mouths are wider/rounder).
pub const ENTRANCE_CENTRE_TOLERANCE: f64 = 1.25;

// ---------------------------------------------------------------------------
// Ravine parameters.
// PUBLIC-KNOWLEDGE (MED): nextInt(50) gate per origin, start X/Z in the
// origin chunk, existence of a centre Y, a long horizontal walk, a
// width-by-Y profile, and an end taper. FIT-OWED: depths, radii,
// drifts, taper minimum, and the draw-free floor undulation.
// ---------------------------------------------------------------------------

/// Ravine gate per origin: generates when `nextInt(bound) == 0`.
/// PUBLIC-KNOWLEDGE: nextInt(50).
pub const RAVINE_CHANCE_BOUND: i32 = 50;
pub const RAVINE_START_XZ_BOUND: i32 = 16;
/// Ravine centre Y: base + nextInt(span). FIT-OWED values.
pub const RAVINE_CENTER_Y_BASE: i32 = 8;
pub const RAVINE_CENTER_Y_SPAN: i32 = 40;
/// Vertical extent of the ravine band. FIT-OWED.
pub const RAVINE_DEPTH: i32 = 40;
pub const RAVINE_LENGTH_STEPS: i32 = 60;
pub const RAVINE_STEP_LENGTH: f64 = 1.0;
/// Horizontal radius at the ravine floor and top (width-by-Y profile:
/// radius grows linearly floor-to-top). FIT-OWED values.
pub const RAVINE_MIN_RADIUS: f64 = 1.0;
pub const RAVINE_MAX_RADIUS: f64 = 5.0;
/// End taper: radius scale = min + (1 - min) * sin(pi * progress).
/// FIT-OWED.
pub const RAVINE_END_TAPER_MIN: f64 = 0.25;
pub const RAVINE_YAW_DRIFT: f64 = 0.05;
/// Draw-free floor undulation amplitude, in blocks: the floor at walk
/// progress `p` is offset by round(amplitude * sin(2*pi*p)). FIT-OWED
/// shaping knob; consumes no random draws.
pub const RAVINE_FLOOR_UNDULATION: f64 = 2.0;

// ---------------------------------------------------------------------------
// Supply indexing (integrator contract).
// ---------------------------------------------------------------------------

/// Supply slot index for neighbour offset `(dx, dz)`, dx/dz in -1..=1:
/// row-major by `dz`. Slots: 0=(-1,-1), 1=(0,-1), 2=(1,-1), 3=(-1,0),
/// 4=(0,0) centre (ignored), 5=(1,0), 6=(-1,1), 7=(0,1), 8=(1,1).
pub const fn neighbor_index(dx: i32, dz: i32) -> usize {
    debug_assert!(dx >= -1 && dx <= 1 && dz >= -1 && dz <= 1);
    ((dz + 1) * 3 + (dx + 1)) as usize
}

/// Centre supply slot; ignored by [`carve_chunk`].
pub const NEIGHBOR_CENTER_INDEX: usize = 4;

// ---------------------------------------------------------------------------
// Per-origin seeding. Form: a, b = first two nextLong() draws from
// Random(worldSeed), forced odd as (v/2)*2+1 (Java truncating division,
// the population-seed family form used by terrain generation);
// originSeed = (originX * a) XOR (originZ * b) XOR worldSeed XOR salt.
// FIT-OWED: XOR-vs-addition and the salt value (0); the odd-forcing form
// is PUBLIC-KNOWLEDGE (MED) for the population-seed family.
// ---------------------------------------------------------------------------

fn origin_seed(world_seed: i64, origin: ChunkPos, mult_a: i64, mult_b: i64) -> i64 {
    (origin.x as i64).wrapping_mul(mult_a)
        ^ (origin.z as i64).wrapping_mul(mult_b)
        ^ world_seed
        ^ ORIGIN_SEED_SALT
}

fn origin_random(world_seed: i64, origin: ChunkPos) -> JavaRandom {
    let mut base = JavaRandom::new(world_seed);
    let mult_a = (base.next_long() / 2).wrapping_mul(2).wrapping_add(1);
    let mult_b = (base.next_long() / 2).wrapping_mul(2).wrapping_add(1);
    JavaRandom::new(origin_seed(world_seed, origin, mult_a, mult_b))
}

// ---------------------------------------------------------------------------
// Surface snapshot (computed once per call from the incoming chunk, so
// protection decisions within a call do not shift as cells are carved).
// ---------------------------------------------------------------------------

fn is_liquid_id(id: u8) -> bool {
    matches!(
        id,
        BLOCK_WATER_FLOWING | BLOCK_WATER_STILL | BLOCK_LAVA_FLOWING | BLOCK_LAVA_STILL
    )
}

/// Per-column surface facts for the target chunk.
///
/// - `ocean_top[z*16+x]`: highest solid (non-air, non-liquid) Y when any
///   liquid sits above it in the incoming chunk, else -1. The top
///   [`OCEAN_FLOOR_PROTECT_DEPTH`] solid layers at/below this Y are
///   protected from carving.
/// - `land_top[z*16+x]`: highest solid Y when no liquid sits above it,
///   else -1. Only this single top cell is entrance-shaped.
struct SurfaceInfo {
    ocean_top: [i32; 256],
    land_top: [i32; 256],
}

impl SurfaceInfo {
    fn compute(chunk: &Chunk) -> Self {
        let mut ocean_top = [-1i32; 256];
        let mut land_top = [-1i32; 256];
        for lz in 0..16u8 {
            for lx in 0..16u8 {
                let idx = (lz as usize) * 16 + lx as usize;
                let mut top_solid: i32 = -1;
                let mut liquid_above_top = false;
                // Scan top-down: any liquid met before the first solid
                // sits above that solid, so the solid is a liquid floor.
                for y in (0..256u16).rev() {
                    let state = chunk.get(lx, y, lz);
                    let id = state.id().get();
                    if is_liquid_id(id) {
                        liquid_above_top = true;
                    } else if !state.is_air() {
                        top_solid = y as i32;
                        break;
                    }
                }
                if top_solid >= 0 && liquid_above_top {
                    ocean_top[idx] = top_solid;
                } else {
                    // No solid at all also lands here (-1): nothing to shape.
                    land_top[idx] = top_solid;
                }
            }
        }
        Self {
            ocean_top,
            land_top,
        }
    }

    fn ocean_top(&self, lx: u8, lz: u8) -> i32 {
        self.ocean_top[(lz as usize) * 16 + lx as usize]
    }

    fn land_top(&self, lx: u8, lz: u8) -> i32 {
        self.land_top[(lz as usize) * 16 + lx as usize]
    }
}

// ---------------------------------------------------------------------------
// Replaceability / surface protection.
// ---------------------------------------------------------------------------

fn is_surface_material(state: BlockState) -> bool {
    let id = state.id().get();
    id == BLOCK_SAND
        || id == BLOCK_RED_SANDSTONE
        || id == BLOCK_MYCELIUM
        || (id == BLOCK_DIRT && state.meta() == META_PODZOL)
}

fn is_protected_biome(biome: BiomeId) -> bool {
    matches!(
        biome,
        BIOME_DESERT | BIOME_MUSHROOM_ISLAND | BIOME_MEGA_TAIGA | BIOME_MESA
    )
}

/// Protected-biome surface rule: in a protected biome a cell is kept
/// when the cell itself is a surface material (sand, red sandstone,
/// mycelium, podzol) or the cell directly below it is one. Whether the
/// cell, the cell below, or both are consulted is FIT-OWED.
fn is_protected_surface(chunk: &Chunk, lx: u8, y: i32, lz: u8, state: BlockState) -> bool {
    if y <= 0 || !is_protected_biome(chunk.biome(lx, lz)) {
        return false;
    }
    if is_surface_material(state) {
        return true;
    }
    is_surface_material(chunk.get(lx, (y - 1) as u16, lz))
}

/// Ocean/lake floor slab: cells in `(ocean_top - depth, ocean_top]`
/// are kept so carving cannot open the floor under standing liquid.
fn is_ocean_floor_protected(surface: &SurfaceInfo, lx: u8, y: i32, lz: u8) -> bool {
    let top = surface.ocean_top(lx, lz);
    top >= 0 && y <= top && y > top - OCEAN_FLOOR_PROTECT_DEPTH
}

/// A cell may be carved when it is not in the y=0 plane, not air, not
/// bedrock, not a liquid, not a protected surface cell, and not in an
/// ocean-floor slab. The land-top entrance rule needs the carving
/// centre, so it lives in [`carve_cell`], not here.
fn is_replaceable(chunk: &Chunk, lx: u8, y: i32, lz: u8, surface: &SurfaceInfo) -> bool {
    if y <= 0 {
        return false;
    }
    let state = chunk.get(lx, y as u16, lz);
    let id = state.id().get();
    if state.is_air() || id == BLOCK_BEDROCK {
        return false;
    }
    if is_liquid_id(id) {
        return false;
    }
    if is_ocean_floor_protected(surface, lx, y, lz) {
        return false;
    }
    !is_protected_surface(chunk, lx, y, lz, state)
}

fn is_floor_candidate(state: BlockState) -> bool {
    let id = state.id().get();
    !state.is_air() && id != BLOCK_WATER_FLOWING && id != BLOCK_WATER_STILL
}

/// Carve one target-local cell. `centre_y` is the carving sphere centre
/// for caves, or `None` for ravine slices (ravines cut the surface by
/// design). Land-top entrance shaping: the top solid cell of a land
/// column is kept unless a cave centre passes within
/// [`ENTRANCE_CENTRE_TOLERANCE`] of the cell centre.
///
/// Low-Y rule: y in 1..=LAVA_FILL_MAX_Y with a floor candidate below
/// becomes flowing lava; otherwise air. `y == 0` is never carved (it is
/// bedrock in generated terrain, and the lava rule excludes it).
fn carve_cell(
    chunk: &mut Chunk,
    lx: i32,
    y: i32,
    lz: i32,
    centre_y: Option<f64>,
    surface: &SurfaceInfo,
) {
    if !(0..16).contains(&lx) || !(0..16).contains(&lz) || !(0..256).contains(&y) {
        return;
    }
    let (lxu, lzu) = (lx as u8, lz as u8);
    if let Some(cy) = centre_y {
        if y == surface.land_top(lxu, lzu)
            && (y as f64 + 0.5 - cy).abs() > ENTRANCE_CENTRE_TOLERANCE
        {
            return;
        }
    }
    if !is_replaceable(chunk, lxu, y, lzu, surface) {
        return;
    }
    let lava_fill =
        y > 0 && y <= LAVA_FILL_MAX_Y && is_floor_candidate(chunk.get(lxu, (y - 1) as u16, lzu));
    let next = if lava_fill {
        BlockState::new(BlockId(BLOCK_LAVA_FLOWING), 0)
    } else {
        BlockState::AIR
    };
    let _ = chunk.set(lxu, y as u16, lzu, next);
}

/// Carve a sphere of `radius` around a world-space centre, clipped to
/// the target chunk. Cell distance uses cell centres (block + 0.5);
/// FIT-OWED convention (an ellipsoid test on block coordinates with
/// its own rounding is the alternative form goldens discriminate).
/// Loop order is x, z, then y ascending innermost, so within a column
/// the cell below is decided first (matters for the low-Y lava fill).
fn carve_sphere(chunk: &mut Chunk, center: (f64, f64, f64), radius: f64, surface: &SurfaceInfo) {
    if !radius.is_finite() || radius <= 0.0 {
        return;
    }
    let (cx, cy, cz) = center;
    let base_x = chunk.pos.x as i64 * 16;
    let base_z = chunk.pos.z as i64 * 16;
    let x0 = (cx - radius).floor() as i64;
    let x1 = (cx + radius).floor() as i64;
    let y0 = (cy - radius).floor() as i64;
    let y1 = (cy + radius).floor() as i64;
    let z0 = (cz - radius).floor() as i64;
    let z1 = (cz + radius).floor() as i64;
    for wx in x0..=x1 {
        let dx = wx as f64 + 0.5 - cx;
        for wz in z0..=z1 {
            let dz = wz as f64 + 0.5 - cz;
            for wy in y0..=y1 {
                let dy = wy as f64 + 0.5 - cy;
                if dx * dx + dy * dy + dz * dz <= radius * radius {
                    carve_cell(
                        chunk,
                        (wx - base_x) as i32,
                        wy as i32,
                        (wz - base_z) as i32,
                        Some(cy),
                        surface,
                    );
                }
            }
        }
    }
}

/// Recompute `heightmap[z*16+x]` as highest non-air block + 1 per
/// column (air-only column: 0). Liquids count, matching the base
/// terrain convention; zero-opacity detail blocks are placed by later
/// stages, which own their heightmap updates.
fn recompute_heightmap(chunk: &mut Chunk) {
    for lz in 0..16u8 {
        for lx in 0..16u8 {
            let top = (0..256u16).rev().find(|&y| !chunk.get(lx, y, lz).is_air());
            chunk.heightmap[(lz as usize) * 16 + lx as usize] = top.map(|y| y + 1).unwrap_or(0);
        }
    }
}

// ---------------------------------------------------------------------------
// Cave worm. Per-step draw order (fixed; FIT-OWED sequence):
//   1 radius jitter (nextFloat) + sphere carve
//   2 move; yaw drift (nextGaussian); pitch drift (nextGaussian) + clamp
//   3 scale-shrink roll (nextInt)
//   4 branch roll (nextInt; recursion draws its own stream when it fires,
//     including one nextBoolean for the branch side)
//   5 room roll (nextInt; radius jitter nextFloat when it fires)
//   6 stop roll (nextInt)
// Per-attempt draw order (before the first step): skip roll, start-Y
// inner+outer, start X, start Z, yaw float, pitch float, base scale
// float, steps int, large-worm fork roll (nextInt) with two floats
// when it fires.
// ---------------------------------------------------------------------------

/// Initial scale draw, including the large-worm fork replacement.
fn draw_initial_scale(rand: &mut JavaRandom) -> f64 {
    let base = CAVE_INITIAL_SCALE_BASE + CAVE_INITIAL_SCALE_SPAN * rand.next_float() as f64;
    if rand.next_int_bound(LARGE_WORM_FORK_BOUND) == 0 {
        let f1 = rand.next_float() as f64;
        let f2 = rand.next_float() as f64;
        LARGE_WORM_SCALE_BASE + LARGE_WORM_SCALE_SPAN * f1 * f2
    } else {
        base
    }
}

#[allow(clippy::too_many_arguments)] // internal recursion helper; params are the worm state
fn add_tunnel(
    chunk: &mut Chunk,
    rand: &mut JavaRandom,
    start: (f64, f64, f64),
    mut yaw: f64,
    mut pitch: f64,
    mut scale: f64,
    steps: i32,
    branch_depth: i32,
    surface: &SurfaceInfo,
) {
    let mut pos = start;
    let steps = steps.max(0);
    for i in 0..steps {
        let progress = if steps > 1 {
            i as f64 / (steps - 1) as f64
        } else {
            0.0
        };
        let taper = (progress * std::f64::consts::PI).sin();
        let jitter = CAVE_RADIUS_JITTER_BASE + CAVE_RADIUS_JITTER_SPAN * rand.next_float() as f64;
        let radius = scale * (CAVE_RADIUS_FACTOR_MIN + CAVE_RADIUS_FACTOR_SPAN * taper) * jitter;
        carve_sphere(chunk, pos, radius, surface);

        let cp = pitch.cos();
        pos.0 += yaw.cos() * cp * CAVE_STEP_LENGTH;
        pos.1 += pitch.sin() * CAVE_STEP_LENGTH;
        pos.2 += yaw.sin() * cp * CAVE_STEP_LENGTH;

        yaw += rand.next_gaussian() * CAVE_YAW_DRIFT;
        pitch = (pitch + rand.next_gaussian() * CAVE_PITCH_DRIFT)
            .clamp(-CAVE_PITCH_LIMIT, CAVE_PITCH_LIMIT);

        if rand.next_int_bound(SCALE_SHRINK_BOUND) == 0 {
            scale *= SCALE_SHRINK_FACTOR;
        }

        if rand.next_int_bound(BRANCH_BOUND) == 0 && branch_depth < MAX_BRANCH_DEPTH {
            let remaining = steps - i - 1;
            let branch_steps = (remaining / BRANCH_STEPS_DIVISOR).max(BRANCH_MIN_STEPS);
            let side = if rand.next_boolean() {
                BRANCH_YAW_OFFSET
            } else {
                -BRANCH_YAW_OFFSET
            };
            add_tunnel(
                chunk,
                rand,
                pos,
                yaw + side,
                pitch,
                scale,
                branch_steps,
                branch_depth + 1,
                surface,
            );
        }

        if rand.next_int_bound(ROOM_BOUND) == 0 {
            let room_jitter =
                CAVE_RADIUS_JITTER_BASE + CAVE_RADIUS_JITTER_SPAN * rand.next_float() as f64;
            carve_sphere(
                chunk,
                pos,
                scale * ROOM_RADIUS_FACTOR * room_jitter,
                surface,
            );
        }

        if rand.next_int_bound(CAVE_STOP_BOUND) == 0 {
            break;
        }
    }
}

fn carve_caves_for_origin(
    chunk: &mut Chunk,
    rand: &mut JavaRandom,
    origin: ChunkPos,
    surface: &SurfaceInfo,
) {
    for _ in 0..CAVE_ATTEMPTS_PER_ORIGIN {
        if rand.next_int_bound(CAVE_SKIP_BOUND) != 0 {
            continue;
        }
        // Start-Y form: nextInt(nextInt(120) + 8), inner drawn first.
        let start_y_bound =
            rand.next_int_bound(CAVE_START_Y_INNER_BOUND) + CAVE_START_Y_OUTER_OFFSET;
        let start_y = rand.next_int_bound(start_y_bound);
        let start_x = origin.x as i64 * 16 + rand.next_int_bound(CAVE_START_XZ_BOUND) as i64;
        let start_z = origin.z as i64 * 16 + rand.next_int_bound(CAVE_START_XZ_BOUND) as i64;
        let yaw = rand.next_float() as f64 * std::f64::consts::TAU;
        let pitch = (rand.next_float() as f64 - 0.5) * CAVE_PITCH_LIMIT;
        let scale = draw_initial_scale(rand);
        let steps = CAVE_WORM_STEPS_BASE + rand.next_int_bound(CAVE_WORM_STEPS_SPAN);
        add_tunnel(
            chunk,
            rand,
            (start_x as f64, start_y as f64, start_z as f64),
            yaw,
            pitch,
            scale,
            steps,
            0,
            surface,
        );
    }
}

// ---------------------------------------------------------------------------
// Ravine: one gated attempt per origin. Horizontal centreline walk; each
// step carves a vertical slice whose horizontal radius follows the
// width-by-Y profile (narrow at the floor, widest at the top) scaled by
// an end taper. The floor undulates smoothly with walk progress
// (draw-free). Ravine slices pass no sphere centre, so the land-top
// entrance rule does not seal them; the ocean-floor slab and bedrock /
// liquid rules still apply.
// Draw order: chance roll, start X, start Z, centre Y, yaw float, then
// one yaw gaussian per step (after that step's slice).
// ---------------------------------------------------------------------------

fn ravine_radius_at(frac_depth: f64, taper: f64) -> f64 {
    let t = frac_depth.clamp(0.0, 1.0);
    (RAVINE_MIN_RADIUS + (RAVINE_MAX_RADIUS - RAVINE_MIN_RADIUS) * t) * taper
}

/// Floor Y at walk progress `p`: base floor plus a smooth sinusoid
/// offset, clamped to Y >= 1. Consumes no draws.
fn ravine_floor_at(base_floor: i32, progress: f64) -> i32 {
    let offset = (RAVINE_FLOOR_UNDULATION * (progress * std::f64::consts::TAU).sin()).round();
    (base_floor as f64 + offset).max(1.0) as i32
}

fn carve_ravine_slice(
    chunk: &mut Chunk,
    center: (f64, f64),
    floor_y: i32,
    top_y: i32,
    taper: f64,
    surface: &SurfaceInfo,
) {
    let base_x = chunk.pos.x as i64 * 16;
    let base_z = chunk.pos.z as i64 * 16;
    let max_r = ravine_radius_at(1.0, taper);
    let x0 = (center.0 - max_r).floor() as i64;
    let x1 = (center.0 + max_r).floor() as i64;
    let z0 = (center.1 - max_r).floor() as i64;
    let z1 = (center.1 + max_r).floor() as i64;
    let depth = (top_y - floor_y).max(1) as f64;
    for wx in x0..=x1 {
        let dx = wx as f64 + 0.5 - center.0;
        for wz in z0..=z1 {
            let dz = wz as f64 + 0.5 - center.1;
            for wy in floor_y..=top_y {
                let r = ravine_radius_at((wy - floor_y) as f64 / depth, taper);
                if dx * dx + dz * dz <= r * r {
                    carve_cell(
                        chunk,
                        (wx - base_x) as i32,
                        wy,
                        (wz - base_z) as i32,
                        None,
                        surface,
                    );
                }
            }
        }
    }
}

fn carve_ravine_for_origin(
    chunk: &mut Chunk,
    rand: &mut JavaRandom,
    origin: ChunkPos,
    surface: &SurfaceInfo,
) {
    if rand.next_int_bound(RAVINE_CHANCE_BOUND) != 0 {
        return;
    }
    let start_x = origin.x as i64 * 16 + rand.next_int_bound(RAVINE_START_XZ_BOUND) as i64;
    let start_z = origin.z as i64 * 16 + rand.next_int_bound(RAVINE_START_XZ_BOUND) as i64;
    let center_y = RAVINE_CENTER_Y_BASE + rand.next_int_bound(RAVINE_CENTER_Y_SPAN);
    let base_floor = (center_y - RAVINE_DEPTH / 2).max(1);
    let mut yaw = rand.next_float() as f64 * std::f64::consts::TAU;
    let mut pos = (start_x as f64, start_z as f64);
    for i in 0..RAVINE_LENGTH_STEPS {
        let progress = i as f64 / (RAVINE_LENGTH_STEPS - 1) as f64;
        let taper = RAVINE_END_TAPER_MIN
            + (1.0 - RAVINE_END_TAPER_MIN) * (progress * std::f64::consts::PI).sin();
        let floor_y = ravine_floor_at(base_floor, progress);
        let top_y = (floor_y + RAVINE_DEPTH).min(255);
        carve_ravine_slice(chunk, pos, floor_y, top_y, taper, surface);
        pos.0 += yaw.cos() * RAVINE_STEP_LENGTH;
        pos.1 += yaw.sin() * RAVINE_STEP_LENGTH;
        yaw += rand.next_gaussian() * RAVINE_YAW_DRIFT;
    }
}

// ---------------------------------------------------------------------------
// Entry point.
// ---------------------------------------------------------------------------

/// Carve caves and ravines into `chunk` (base terrain already filled,
/// biome bytes already set; run after base generation, before any
/// populate stage).
///
/// Supply contract: `neighbor_base[neighbor_index(dx, dz)]` holds the
/// base chunk at offset `(dx, dz)` from `chunk.pos` for dx, dz in
/// -1..=1. The centre slot (4) is ignored — the target is always its
/// own origin, so the slice may hold anything there (holding the
/// target itself is impossible while it is borrowed mutably). A `None`
/// slot skips that origin for this call only; a final integrated call
/// must supply `Some` in all eight neighbour slots, because the result
/// then depends only on `seed` and `chunk.pos`, never on load order or
/// mutable RNG state — every origin stream is derived from those two.
/// Only the target chunk is mutated, and its `heightmap` is recomputed
/// at the end; worm segments outside it are clipped (the owning chunk
/// replays the identical stream when it is carved).
pub fn carve_chunk(chunk: &mut Chunk, seed: i64, neighbor_base: &[Option<&Chunk>; 9]) {
    let surface = SurfaceInfo::compute(chunk);
    // X-major: dx outer, dz inner (documented in the module header).
    for dx in -1..=1i32 {
        for dz in -1..=1i32 {
            let origin = ChunkPos::new(chunk.pos.x.wrapping_add(dx), chunk.pos.z.wrapping_add(dz));
            let idx = neighbor_index(dx, dz);
            if dx != 0 || dz != 0 {
                match &neighbor_base[idx] {
                    Some(supplied) => debug_assert_eq!(supplied.pos, origin),
                    None => continue,
                }
            }
            let mut rand = origin_random(seed, origin);
            carve_caves_for_origin(chunk, &mut rand, origin, &surface);
            carve_ravine_for_origin(chunk, &mut rand, origin, &surface);
        }
    }
    recompute_heightmap(chunk);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stone_state() -> BlockState {
        BlockState::new(BlockId(BLOCK_STONE), 0)
    }
    fn bedrock_state() -> BlockState {
        BlockState::new(BlockId(BLOCK_BEDROCK), 0)
    }

    /// Fully stone chunk (bedrock floor at y=0) up to `top_y`.
    fn solid_chunk(pos: ChunkPos, top_y: u16) -> Chunk {
        let mut c = Chunk::new(pos);
        for y in 0..top_y {
            for z in 0..16u8 {
                for x in 0..16u8 {
                    let s = if y == 0 {
                        bedrock_state()
                    } else {
                        stone_state()
                    };
                    c.set(x, y, z, s).unwrap();
                }
            }
        }
        c
    }

    /// Solid stone to `floor_top`, still water above it up to y=63.
    fn ocean_floor_chunk(pos: ChunkPos, floor_top: u16) -> Chunk {
        let mut c = solid_chunk(pos, floor_top);
        let water = BlockState::new(BlockId(BLOCK_WATER_STILL), 0);
        for y in floor_top..63u16 {
            for z in 0..16u8 {
                for x in 0..16u8 {
                    c.set(x, y, z, water).unwrap();
                }
            }
        }
        c
    }

    fn count_id(c: &Chunk, id: u8, top_y: u16) -> usize {
        let mut n = 0;
        for y in 0..top_y {
            for z in 0..16u8 {
                for x in 0..16u8 {
                    if c.get(x, y, z).id().get() == id {
                        n += 1;
                    }
                }
            }
        }
        n
    }

    fn count_id_in_band(c: &Chunk, id: u8, y0: u16, y1: u16) -> usize {
        let mut n = 0;
        for y in y0..y1 {
            for z in 0..16u8 {
                for x in 0..16u8 {
                    if c.get(x, y, z).id().get() == id {
                        n += 1;
                    }
                }
            }
        }
        n
    }

    /// Carved cells (air or low-Y lava) strictly below `surface_y`.
    fn carved_below(c: &Chunk, surface_y: u16) -> usize {
        count_id_in_band(c, BLOCK_AIR, 1, surface_y)
            + count_id_in_band(c, BLOCK_LAVA_FLOWING, 1, surface_y)
    }

    /// Neighbour refs keyed by coordinate (supply order must not matter).
    fn refs_by_coord(stored: &[Chunk], target: ChunkPos) -> [Option<&Chunk>; 9] {
        let mut out: [Option<&Chunk>; 9] = [None; 9];
        for dz in (0..=2i32).rev() {
            for dx in (0..=2i32).rev() {
                let want = ChunkPos::new(target.x + dx - 1, target.z + dz - 1);
                out[(dz * 3 + dx) as usize] = stored.iter().find(|c| c.pos == want);
            }
        }
        out
    }

    fn nine_stone_neighbors(target: ChunkPos, top_y: u16) -> Vec<Chunk> {
        let mut v = Vec::with_capacity(9);
        for dz in -1..=1 {
            for dx in -1..=1 {
                v.push(solid_chunk(
                    ChunkPos::new(target.x + dx, target.z + dz),
                    top_y,
                ));
            }
        }
        v
    }

    #[test]
    fn neighbor_index_slots_are_exact() {
        assert_eq!(neighbor_index(-1, -1), 0);
        assert_eq!(neighbor_index(0, -1), 1);
        assert_eq!(neighbor_index(1, -1), 2);
        assert_eq!(neighbor_index(-1, 0), 3);
        assert_eq!(neighbor_index(0, 0), NEIGHBOR_CENTER_INDEX);
        assert_eq!(neighbor_index(1, 0), 5);
        assert_eq!(neighbor_index(-1, 1), 6);
        assert_eq!(neighbor_index(0, 1), 7);
        assert_eq!(neighbor_index(1, 1), 8);
    }

    #[test]
    fn deterministic_same_seed_and_chunk_twice() {
        let pos = ChunkPos::new(3, -2);
        let stored = nine_stone_neighbors(pos, 160);
        let refs = refs_by_coord(&stored, pos);
        let mut a = solid_chunk(pos, 160);
        let mut b = solid_chunk(pos, 160);
        carve_chunk(&mut a, 42, &refs);
        carve_chunk(&mut b, 42, &refs);
        assert_eq!(a, b, "same seed+chunk must carve identically");
        // Non-vacuous: something was actually carved.
        assert!(
            count_id(&a, BLOCK_STONE, 160) < count_id(&solid_chunk(pos, 160), BLOCK_STONE, 160),
            "carve must remove stone in this setup"
        );
    }

    #[test]
    fn supply_construction_order_does_not_matter() {
        let pos = ChunkPos::new(-4, 5);
        let stored = nine_stone_neighbors(pos, 128);
        let forward = refs_by_coord(&stored, pos);
        // Same slots, filled in the opposite traversal order.
        let mut backward: [Option<&Chunk>; 9] = [None; 9];
        for dz in -1..=1i32 {
            for dx in -1..=1i32 {
                let want = ChunkPos::new(pos.x + dx, pos.z + dz);
                backward[neighbor_index(dx, dz)] = stored.iter().find(|c| c.pos == want);
            }
        }
        assert_eq!(forward, backward);
        let mut a = solid_chunk(pos, 128);
        let mut b = solid_chunk(pos, 128);
        carve_chunk(&mut a, 7, &forward);
        carve_chunk(&mut b, 7, &backward);
        assert_eq!(a, b, "supply construction order must not change the result");
    }

    #[test]
    fn deferred_origin_replay_converges() {
        // Carving with self only, then again with full supply, must equal
        // one full-supply call: a late-supplied origin replays identically.
        let pos = ChunkPos::new(2, 2);
        let stored = nine_stone_neighbors(pos, 128);
        let refs = refs_by_coord(&stored, pos);
        let nobody: [Option<&Chunk>; 9] = [None; 9];
        let mut once = solid_chunk(pos, 128);
        carve_chunk(&mut once, 99, &refs);
        let mut twice = solid_chunk(pos, 128);
        carve_chunk(&mut twice, 99, &nobody);
        carve_chunk(&mut twice, 99, &refs);
        assert_eq!(
            once, twice,
            "deferred supply must converge to the full result"
        );
    }

    #[test]
    fn bedrock_y0_untouched() {
        let pos = ChunkPos::new(0, 0);
        let stored = nine_stone_neighbors(pos, 160);
        let refs = refs_by_coord(&stored, pos);
        let mut c = solid_chunk(pos, 160);
        c.set(5, 40, 5, bedrock_state()).unwrap();
        c.set(0, 128, 15, bedrock_state()).unwrap();
        carve_chunk(&mut c, 42, &refs);
        for z in 0..16u8 {
            for x in 0..16u8 {
                assert_eq!(
                    c.get(x, 0, z),
                    bedrock_state(),
                    "bedrock floor carved at ({x},0,{z})"
                );
            }
        }
        assert_eq!(c.get(5, 40, 5), bedrock_state());
        assert_eq!(c.get(0, 128, 15), bedrock_state());
    }

    #[test]
    fn y0_plane_never_carved_even_when_stone() {
        // The y=0 guard is by plane, not only by bedrock id: a base chunk
        // that wrongly holds stone at y=0 still keeps that plane intact.
        let pos = ChunkPos::new(0, 0);
        let stored = nine_stone_neighbors(pos, 96);
        let refs = refs_by_coord(&stored, pos);
        for seed in 0..20i64 {
            let mut c = solid_chunk(pos, 96);
            for z in 0..16u8 {
                for x in 0..16u8 {
                    c.set(x, 0, z, stone_state()).unwrap();
                }
            }
            carve_chunk(&mut c, seed, &refs);
            for z in 0..16u8 {
                for x in 0..16u8 {
                    assert_eq!(
                        c.get(x, 0, z),
                        stone_state(),
                        "y=0 stone carved at seed {seed} ({x},0,{z})"
                    );
                }
            }
        }
    }

    #[test]
    fn stone_seed42_chunk_is_carved() {
        let pos = ChunkPos::new(0, 0);
        let stored = nine_stone_neighbors(pos, 200);
        let refs = refs_by_coord(&stored, pos);
        let mut c = solid_chunk(pos, 200);
        carve_chunk(&mut c, 42, &refs);
        let carved = count_id(&c, BLOCK_AIR, 200) + count_id(&c, BLOCK_LAVA_FLOWING, 200);
        assert!(carved > 0, "seed 42 at (0,0) carved nothing in solid stone");
        // Underground pockets specifically (strictly below y=100):
        let below = carved_below(&c, 100);
        assert!(below > 0, "seed 42 at (0,0) carved nothing below y=100");
        println!("seed42 (0,0) solid-to-200: carved total={carved}, below y=100: {below}");
    }

    #[test]
    fn neighbor_origin_cave_crosses_border() {
        // Target (1,0); west origin (0,0) is the only variable: A supplies
        // it, B supplies nobody (self origin only). A seed where A differs
        // from B proves a west-origin worm crossed into the target.
        let target = ChunkPos::new(1, 0);
        let west = solid_chunk(ChunkPos::new(0, 0), 160);
        let mut found: Option<(i64, Chunk, Chunk)> = None;
        for seed in 0..512i64 {
            let mut a = solid_chunk(target, 160);
            let mut with_west: [Option<&Chunk>; 9] = [None; 9];
            with_west[3] = Some(&west); // neighbor_index(-1, 0)
            carve_chunk(&mut a, seed, &with_west);
            let mut b = solid_chunk(target, 160);
            let nobody: [Option<&Chunk>; 9] = [None; 9];
            carve_chunk(&mut b, seed, &nobody);
            if a != b {
                found = Some((seed, a, b));
                break;
            }
        }
        let (seed, a, _b) = found.expect("no seed in 0..512 lets a west-origin worm cross");
        let mut again = solid_chunk(target, 160);
        let mut with_west: [Option<&Chunk>; 9] = [None; 9];
        with_west[3] = Some(&west);
        carve_chunk(&mut again, seed, &with_west);
        assert_eq!(a, again, "crossing carve must be deterministic");
    }

    #[test]
    fn desert_surface_sand_is_protected() {
        let pos = ChunkPos::new(0, 0);
        let mut carved_stone_somewhere = false;
        for seed in 0..16i64 {
            let mut c = solid_chunk(pos, 128);
            let sand = BlockState::new(BlockId(BLOCK_SAND), 0);
            for y in 64..68u16 {
                for z in 0..16u8 {
                    for x in 0..16u8 {
                        c.set(x, y, z, sand).unwrap();
                    }
                }
            }
            for z in 0..16u8 {
                for x in 0..16u8 {
                    c.set_biome(x, z, BIOME_DESERT);
                }
            }
            let stored = nine_stone_neighbors(pos, 128);
            let refs = refs_by_coord(&stored, pos);
            let stone_before = count_id(&c, BLOCK_STONE, 128);
            carve_chunk(&mut c, seed, &refs);
            for y in 64..68u16 {
                for z in 0..16u8 {
                    for x in 0..16u8 {
                        assert_eq!(
                            c.get(x, y, z),
                            sand,
                            "desert surface sand carved at seed {seed} ({x},{y},{z})"
                        );
                    }
                }
            }
            if count_id(&c, BLOCK_STONE, 128) < stone_before {
                carved_stone_somewhere = true;
            }
        }
        assert!(
            carved_stone_somewhere,
            "worms never carved stone below the sand"
        );
    }

    #[test]
    fn liquids_are_never_replaceable() {
        let mut c = solid_chunk(ChunkPos::new(0, 0), 64);
        let water = BlockState::new(BlockId(BLOCK_WATER_FLOWING), 0);
        let lava = BlockState::new(BlockId(BLOCK_LAVA_STILL), 0);
        c.set(5, 30, 5, water).unwrap();
        c.set(6, 30, 5, lava).unwrap();
        let surface = SurfaceInfo::compute(&c);
        assert!(!is_replaceable(&c, 5, 30, 5, &surface));
        assert!(!is_replaceable(&c, 6, 30, 5, &surface));
        assert!(
            is_replaceable(&c, 7, 30, 7, &surface),
            "plain stone must be replaceable"
        );
        carve_cell(&mut c, 5, 30, 5, None, &surface);
        carve_cell(&mut c, 6, 30, 5, None, &surface);
        assert_eq!(c.get(5, 30, 5), water);
        assert_eq!(c.get(6, 30, 5), lava);
    }

    #[test]
    fn low_y_cells_fill_with_lava_over_floor() {
        let mut c = solid_chunk(ChunkPos::new(0, 0), 64);
        let surface = SurfaceInfo::compute(&c);
        // y=5 with stone below -> lava.
        carve_cell(&mut c, 5, 5, 5, None, &surface);
        assert_eq!(c.get(5, 5, 5).id().get(), BLOCK_LAVA_FLOWING);
        // y=1 with bedrock below -> lava.
        carve_cell(&mut c, 6, 1, 6, None, &surface);
        assert_eq!(c.get(6, 1, 6).id().get(), BLOCK_LAVA_FLOWING);
        // y=20 -> air (above lava band).
        carve_cell(&mut c, 7, 20, 7, None, &surface);
        assert_eq!(c.get(7, 20, 7), BlockState::AIR);
        // y=5 with air below -> stays air, no floating lava.
        c.set(8, 4, 8, BlockState::AIR).unwrap();
        carve_cell(&mut c, 8, 5, 8, None, &surface);
        assert_eq!(c.get(8, 5, 8), BlockState::AIR);
    }

    #[test]
    fn origin_random_is_deterministic_and_origin_sensitive() {
        let a = ChunkPos::new(4, -7);
        let stream = |p: ChunkPos| {
            let mut r = origin_random(99, p);
            (r.next_long(), r.next_long(), r.next_int_bound(1000))
        };
        assert_eq!(stream(a), stream(a));
        assert_ne!(stream(a), stream(ChunkPos::new(5, -7)));
        assert_ne!(stream(a), stream(ChunkPos::new(4, -6)));
    }

    #[test]
    fn ravine_profile_widens_upward_and_tapers() {
        let floor = ravine_radius_at(0.0, 1.0);
        let mid = ravine_radius_at(0.5, 1.0);
        let top = ravine_radius_at(1.0, 1.0);
        assert!(
            floor < mid && mid < top,
            "radius must widen floor->top: {floor} {mid} {top}"
        );
        assert!(
            ravine_radius_at(1.0, 0.25) < top,
            "end taper must shrink radius"
        );
        assert_eq!(
            ravine_radius_at(2.0, 1.0),
            top,
            "frac_depth clamps at the top"
        );
    }

    #[test]
    fn ravine_floor_undulates_without_dipping_below_one() {
        let base = 20;
        let floors: Vec<i32> = (0..=8)
            .map(|i| ravine_floor_at(base, i as f64 / 8.0))
            .collect();
        assert!(
            floors.iter().any(|&f| f != base),
            "floor must undulate: {floors:?}"
        );
        assert!(
            floors.iter().all(|&f| f >= 1),
            "floor below y=1: {floors:?}"
        );
        assert_eq!(ravine_floor_at(1, 0.75), 1, "clamp at y=1");
    }

    #[test]
    fn large_worm_fork_fires_and_stays_in_range() {
        let mut saw_fork_range = false;
        for seed in 0..512i64 {
            let mut rand = JavaRandom::new(seed);
            let scale = draw_initial_scale(&mut rand);
            assert!(
                (1.0..=1.0 + LARGE_WORM_SCALE_SPAN + f64::EPSILON).contains(&scale),
                "fork scale {scale} out of [1,4] at seed {seed}"
            );
            // Base scale never exceeds 1 + span(2) = 3; above that can
            // only come from the fork replacement draw.
            if scale > 1.0 + CAVE_INITIAL_SCALE_SPAN {
                saw_fork_range = true;
            }
        }
        assert!(
            saw_fork_range,
            "fork never produced a scale above the base range"
        );
    }

    #[test]
    fn ocean_floor_slab_and_water_are_protected() {
        let pos = ChunkPos::new(0, 0);
        // Floor top solid at y=39; water y=40..63. Protected slab: 37..=39.
        let mut carved_below_slab_somewhere = false;
        for seed in 0..20i64 {
            let mut c = ocean_floor_chunk(pos, 40);
            let stored = nine_stone_neighbors(pos, 64);
            let refs = refs_by_coord(&stored, pos);
            let water_before = count_id(&c, BLOCK_WATER_STILL, 64);
            carve_chunk(&mut c, seed, &refs);
            assert_eq!(
                count_id(&c, BLOCK_WATER_STILL, 64),
                water_before,
                "water carved at seed {seed}"
            );
            for y in 37..40u16 {
                for z in 0..16u8 {
                    for x in 0..16u8 {
                        assert_eq!(
                            c.get(x, y, z),
                            stone_state(),
                            "ocean floor slab carved at seed {seed} ({x},{y},{z})"
                        );
                    }
                }
            }
            if carved_below(&c, 37) > 0 {
                carved_below_slab_somewhere = true;
            }
        }
        assert!(
            carved_below_slab_somewhere,
            "enclosed caves below the ocean slab never formed in 20 seeds"
        );
    }

    #[test]
    fn entrance_shaping_keeps_roof_unless_centreline_at_surface() {
        // Stone to y=63 (top solid index 63), air above.
        let mut c = solid_chunk(ChunkPos::new(0, 0), 64);
        let surface = SurfaceInfo::compute(&c);
        // Sphere centred 3.5 blocks below the surface cell centre:
        // reaches the top cell geometrically, but must leave it (roof).
        carve_sphere(&mut c, (8.5, 60.0, 8.5), 5.0, &surface);
        assert_eq!(
            c.get(8, 63, 8),
            stone_state(),
            "top cell carved by a below-surface centre"
        );
        assert_eq!(
            c.get(8, 60, 8),
            BlockState::AIR,
            "sphere centre cell must be carved"
        );
        // Sphere centred on the surface cell opens an entrance.
        let mut c2 = solid_chunk(ChunkPos::new(0, 0), 64);
        let surface2 = SurfaceInfo::compute(&c2);
        carve_sphere(&mut c2, (8.5, 63.5, 8.5), 2.0, &surface2);
        assert_eq!(
            c2.get(8, 63, 8),
            BlockState::AIR,
            "surface centreline must open the top cell"
        );
    }

    #[test]
    fn surface_stays_largely_intact_over_seed_sweep() {
        // Land surface at y=69 (stone 1..70). Count carved cells in the
        // top layer (y=69) versus carved cells below it across seeds:
        // entrances and ravine crossings are allowed, wholesale
        // cratering is not.
        let pos = ChunkPos::new(0, 0);
        let mut total_top_carved = 0usize;
        let mut total_below = 0usize;
        for seed in 0..20i64 {
            let stored = nine_stone_neighbors(pos, 70);
            let refs = refs_by_coord(&stored, pos);
            let mut c = solid_chunk(pos, 70);
            carve_chunk(&mut c, seed, &refs);
            let top_carved = count_id_in_band(&c, BLOCK_AIR, 69, 70)
                + count_id_in_band(&c, BLOCK_LAVA_FLOWING, 69, 70);
            let below = carved_below(&c, 69);
            total_top_carved += top_carved;
            total_below += below;
            assert!(below > 0, "seed {seed} carved nothing below the surface");
            assert_eq!(
                c.get(8, 0, 8).id().get(),
                BLOCK_BEDROCK,
                "bedrock disturbed at seed {seed}"
            );
        }
        println!(
            "surface sweep 20 seeds: top-layer carved={total_top_carved} (of {}), below={total_below}",
            20 * 256
        );
        assert!(total_below > 0, "no underground carving in the whole sweep");
        assert!(
            total_top_carved * 10 < 20 * 256,
            "surface top layer too heavily carved: {total_top_carved} of {} entries",
            20 * 256
        );
    }

    #[test]
    fn heightmap_is_recomputed_after_carve() {
        let pos = ChunkPos::new(1, 1);
        let stored = nine_stone_neighbors(pos, 80);
        let refs = refs_by_coord(&stored, pos);
        let mut c = solid_chunk(pos, 80);
        // Stale heightmap on purpose.
        c.heightmap.fill(7);
        carve_chunk(&mut c, 1234, &refs);
        for lz in 0..16u8 {
            for lx in 0..16u8 {
                let expect = (0..256u16)
                    .rev()
                    .find(|&y| !c.get(lx, y, lz).is_air())
                    .map(|y| y + 1)
                    .unwrap_or(0);
                assert_eq!(
                    c.heightmap[(lz as usize) * 16 + lx as usize],
                    expect,
                    "heightmap mismatch at ({lx},{lz})"
                );
            }
        }
    }

    #[test]
    fn ravine_fires_end_to_end_after_caves_on_same_stream() {
        // Replays one origin stream exactly as carve_chunk does (caves,
        // then the ravine on the continuing stream) against a caves-only
        // replay: a differing seed proves the ravine stage carves end to
        // end, beyond its profile/floor helper tests.
        let pos = ChunkPos::new(0, 0);
        let surface = SurfaceInfo::compute(&solid_chunk(pos, 128));
        let mut found = false;
        for seed in 0..512i64 {
            let mut caves_only = solid_chunk(pos, 128);
            let mut rand = origin_random(seed, pos);
            carve_caves_for_origin(&mut caves_only, &mut rand, pos, &surface);
            let mut with_ravine = solid_chunk(pos, 128);
            let mut rand = origin_random(seed, pos);
            carve_caves_for_origin(&mut with_ravine, &mut rand, pos, &surface);
            carve_ravine_for_origin(&mut with_ravine, &mut rand, pos, &surface);
            if with_ravine != caves_only {
                let mut again = solid_chunk(pos, 128);
                let mut rand = origin_random(seed, pos);
                carve_caves_for_origin(&mut again, &mut rand, pos, &surface);
                carve_ravine_for_origin(&mut again, &mut rand, pos, &surface);
                assert_eq!(with_ravine, again, "ravine replay must be deterministic");
                found = true;
                break;
            }
        }
        assert!(found, "no seed in 0..512 fired a ravine for origin (0,0)");
    }

    #[test]
    fn centre_supply_slot_is_ignored() {
        let pos = ChunkPos::new(6, -3);
        let wrong_pos_centre = solid_chunk(ChunkPos::new(99, 99), 128);
        let mut with_centre: [Option<&Chunk>; 9] = [None; 9];
        with_centre[NEIGHBOR_CENTER_INDEX] = Some(&wrong_pos_centre);
        let nobody: [Option<&Chunk>; 9] = [None; 9];
        let mut a = solid_chunk(pos, 128);
        let mut b = solid_chunk(pos, 128);
        carve_chunk(&mut a, 4242, &with_centre);
        carve_chunk(&mut b, 4242, &nobody);
        assert_eq!(a, b, "centre slot must not affect the result");
    }

    #[test]
    fn no_panic_over_twenty_seeds_and_edge_seeds() {
        for (i, seed) in [
            i64::MIN,
            i64::MAX,
            -1,
            0,
            1,
            3364116392406593341,
            -3369461037977538742,
        ]
        .iter()
        .chain((0..20i64).collect::<Vec<_>>().iter())
        .enumerate()
        {
            let s = *seed;
            let pos = ChunkPos::new(i as i32 - 13, (i as i32 * 7) - 40);
            let stored = nine_stone_neighbors(pos, 96);
            let refs = refs_by_coord(&stored, pos);
            let mut c = solid_chunk(pos, 96);
            carve_chunk(&mut c, s, &refs);
            for z in 0..16u8 {
                for x in 0..16u8 {
                    assert_eq!(c.get(x, 0, z), bedrock_state(), "seed {s} at ({x},0,{z})");
                }
            }
            // Same call on an ocean-floored chunk must also be panic-free.
            let mut o = ocean_floor_chunk(pos, 40);
            carve_chunk(&mut o, s, &refs);
        }
    }
}
