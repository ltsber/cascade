//! Cave and ravine carving over a base [`Chunk`] — candidate (Agent 41, P0).
//!
//! Frozen API: [`carve_chunk`] mutates only the target chunk. Cave/ravine
//! "worms" are generated per *origin chunk* in the 3×3 neighborhood of the
//! target (including the target itself) and clipped to the target, so the
//! same worm is replayed — and carved into its own chunk — when that chunk
//! is later the target. This mirrors the MapGenBase shape of 1.8.9, but
//! every numeric parameter below is a **P0 UNVERIFIED candidate**
//! (WORLDGEN.md §P0 #9, RESEARCH Agent 41): attempts, skip gate, start-Y
//! form, drift, radii, branching, room and ravine profile must be fitted
//! against golden carver-isolated chunks before any exactness claim.
//! Sequential `JavaRandom` consumption order is fixed in this file; any
//! extra/missing draw desyncs the stream (see WORLDGEN.md).
//!
//! Iteration order (documented, deterministic): origins are visited
//! **X-major** — `dx` is the outer loop (-1..=1), `dz` the inner loop
//! (-1..=1) — regardless of the order in which the caller populated
//! `neighbor_base`. The slice index for offset `(dx, dz)` is
//! `(dz + 1) * 3 + (dx + 1)`; the center slot (4) is ignored and the
//! target chunk itself is always its own origin. A neighbor origin whose
//! slot is `None` is skipped (candidate batch-supply semantics, P0: the
//! alternative vanilla-shaped reading generates for all nine coords
//! regardless of loaded state — goldens must decide). Re-running
//! [`carve_chunk`] with the same seed is monotonic/idempotent for cells
//! already carved, so a deferred origin can be supplied later.
//!
//! The carver does not update `heightmap` or biomes; the terrain stage
//! owns those.

use mc189_core::{BiomeId, BlockId, BlockState, ChunkPos};
use mc189_java_math::JavaRandom;
use mc189_world::Chunk;

// ---------------------------------------------------------------------------
// Block ids (1.8.9 numeric ids; high confidence, not P0 parameters).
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

// Biome ids (raw signed bytes as stored). Protection uses exact matches —
// mutated (+128) and hills/plateau variants are excluded, candidate shape
// matching vanilla biome-object identity (P0, golden-fit decides).
pub const BIOME_DESERT: BiomeId = BiomeId(2);
pub const BIOME_MUSHROOM_ISLAND: BiomeId = BiomeId(14);
pub const BIOME_MEGA_TAIGA: BiomeId = BiomeId(32);
pub const BIOME_MESA: BiomeId = BiomeId(37);

// ---------------------------------------------------------------------------
// P0 UNVERIFIED parameters (WORLDGEN.md §4 / Agent 41). Named consts so
// golden fitting can tune them in one place.
// ---------------------------------------------------------------------------

/// Salt XORed into the per-origin seed. P0 candidate: none (0).
pub const ORIGIN_SEED_SALT: i64 = 0;

/// Cave attempts per origin chunk. P0 candidate (Agent 41: 15).
pub const CAVE_ATTEMPTS_PER_ORIGIN: i32 = 15;
/// Skip gate: an attempt runs only when `nextInt(bound) == 0`
/// (~15/7 ≈ 2.1 worms per origin). P0 candidate (Agent 41: nextInt(7)).
pub const CAVE_SKIP_BOUND: i32 = 7;
/// Start-Y form: `nextInt(nextInt(bound) + offset)`. P0 candidate
/// (Agent 41: nextInt(nextInt(120) + 8)).
pub const CAVE_START_Y_INNER_BOUND: i32 = 120;
pub const CAVE_START_Y_OUTER_OFFSET: i32 = 8;
/// Start X/Z inside the origin chunk: `nextInt(bound)`. P0 candidate.
pub const CAVE_START_XZ_BOUND: i32 = 16;
/// Worm length in steps: base + nextInt(span). P0 candidate.
pub const CAVE_WORM_STEPS_BASE: i32 = 20;
pub const CAVE_WORM_STEPS_SPAN: i32 = 20;
/// Distance travelled per worm step, in blocks. P0 candidate.
pub const CAVE_STEP_LENGTH: f64 = 1.0;
/// Initial worm scale: base + span * nextFloat(). P0 candidate.
pub const CAVE_INITIAL_SCALE_BASE: f64 = 1.0;
pub const CAVE_INITIAL_SCALE_SPAN: f64 = 2.0;
/// Per-step yaw/pitch drift: gaussian * drift. P0 candidate.
pub const CAVE_YAW_DRIFT: f64 = 0.2;
pub const CAVE_PITCH_DRIFT: f64 = 0.2;
/// Pitch clamp (radians). P0 candidate.
pub const CAVE_PITCH_LIMIT: f64 = 0.5;
/// Sphere radius factor along a worm: min + span * sin(pi * progress),
/// times scale, times jitter. P0 candidate (radius varies per step).
pub const CAVE_RADIUS_FACTOR_MIN: f64 = 0.6;
pub const CAVE_RADIUS_FACTOR_SPAN: f64 = 0.4;
/// Radius jitter: base + span * nextFloat(). P0 candidate.
pub const CAVE_RADIUS_JITTER_BASE: f64 = 0.9;
pub const CAVE_RADIUS_JITTER_SPAN: f64 = 0.2;
/// Scale shrink: on `nextInt(bound) == 0`, scale *= factor. P0 candidate.
pub const SCALE_SHRINK_BOUND: i32 = 10;
pub const SCALE_SHRINK_FACTOR: f64 = 0.75;
/// Early stop: on `nextInt(bound) == 0` the worm breaks. P0 candidate.
pub const CAVE_STOP_BOUND: i32 = 12;
/// Branching: on `nextInt(bound) == 0` (and depth below cap) a branch worm
/// starts at the current position. P0 candidate.
pub const BRANCH_BOUND: i32 = 10;
pub const MAX_BRANCH_DEPTH: i32 = 3;
pub const BRANCH_STEPS_DIVISOR: i32 = 2;
pub const BRANCH_MIN_STEPS: i32 = 4;
/// Branch yaw offset from the parent direction (sign by coin flip).
/// P0 candidate: ±90°.
pub const BRANCH_YAW_OFFSET: f64 = std::f64::consts::FRAC_PI_2;
/// Room chance per step: on `nextInt(bound) == 0` a larger sphere is
/// carved at the worm position. P0 candidate.
pub const ROOM_BOUND: i32 = 12;
pub const ROOM_RADIUS_FACTOR: f64 = 2.5;

/// Carved cells at or below this Y become flowing lava when the cell
/// below is a floor candidate (never air/water). P0 candidate: y<=10.
pub const LAVA_FILL_MAX_Y: i32 = 10;

/// Ravine gate per origin: generates when `nextInt(bound) == 0`.
/// P0 candidate (Agent 41: nextInt(50)==0).
pub const RAVINE_CHANCE_BOUND: i32 = 50;
pub const RAVINE_START_XZ_BOUND: i32 = 16;
/// Ravine centerline Y: base + nextInt(span). P0 candidate.
pub const RAVINE_CENTER_Y_BASE: i32 = 8;
pub const RAVINE_CENTER_Y_SPAN: i32 = 40;
/// Vertical extent of the ravine band. P0 candidate (Agent 41: depth ~40).
pub const RAVINE_DEPTH: i32 = 40;
pub const RAVINE_LENGTH_STEPS: i32 = 60;
pub const RAVINE_STEP_LENGTH: f64 = 1.0;
/// Horizontal radius at the ravine floor and top (width-by-Y profile:
/// radius grows linearly floor→top, candidate V/U profile). P0 candidates
/// (Agent 41: width ~5).
pub const RAVINE_MIN_RADIUS: f64 = 1.0;
pub const RAVINE_MAX_RADIUS: f64 = 5.0;
/// End taper: radius scale = min + (1 - min) * sin(pi * progress).
/// P0 candidate.
pub const RAVINE_END_TAPER_MIN: f64 = 0.25;
pub const RAVINE_YAW_DRIFT: f64 = 0.05;

// ---------------------------------------------------------------------------
// Per-origin seeding (population-seed family, WORLDGEN.md):
//   a, b = first two nextLong() from Random(worldSeed), forced odd;
//   originSeed = (originX * a) XOR (originZ * b) XOR worldSeed XOR salt.
// Salt/multiplier derivation is P0 UNVERIFIED (structure-salt class).
// ---------------------------------------------------------------------------

fn origin_seed(world_seed: i64, origin: ChunkPos, mult_a: i64, mult_b: i64) -> i64 {
    (origin.x as i64).wrapping_mul(mult_a)
        ^ (origin.z as i64).wrapping_mul(mult_b)
        ^ world_seed
        ^ ORIGIN_SEED_SALT
}

fn origin_random(world_seed: i64, origin: ChunkPos) -> JavaRandom {
    let mut base = JavaRandom::new(world_seed);
    let mult_a = base.next_long() | 1;
    let mult_b = base.next_long() | 1;
    JavaRandom::new(origin_seed(world_seed, origin, mult_a, mult_b))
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

/// Candidate surface protection (P0): in desert / mesa / mega-taiga /
/// mushroom-island biomes a cell is protected when the cell itself is a
/// surface material (sand, red sandstone, mycelium, podzol) or the cell
/// directly below it is one. Whether vanilla checks the cell, the cell
/// below, or both is UNVERIFIED — goldens decide.
fn is_protected_surface(chunk: &Chunk, lx: u8, y: i32, lz: u8, state: BlockState) -> bool {
    if y <= 0 || !is_protected_biome(chunk.biome(lx, lz)) {
        return false;
    }
    if is_surface_material(state) {
        return true;
    }
    is_surface_material(chunk.get(lx, (y - 1) as u16, lz))
}

/// A cell may be carved when it is not air, not bedrock, not a liquid
/// (flowing/still water or lava), and not a protected surface cell.
fn is_replaceable(chunk: &Chunk, lx: u8, y: i32, lz: u8) -> bool {
    let state = chunk.get(lx, y as u16, lz);
    let id = state.id().get();
    if state.is_air() || id == BLOCK_BEDROCK {
        return false;
    }
    if matches!(
        id,
        BLOCK_WATER_FLOWING | BLOCK_WATER_STILL | BLOCK_LAVA_FLOWING | BLOCK_LAVA_STILL
    ) {
        return false;
    }
    !is_protected_surface(chunk, lx, y, lz, state)
}

fn is_floor_candidate(state: BlockState) -> bool {
    let id = state.id().get();
    !state.is_air() && id != BLOCK_WATER_FLOWING && id != BLOCK_WATER_STILL
}

/// Carve one target-local cell (local coords checked by caller range).
/// Low-Y rule: y in 1..=LAVA_FILL_MAX_Y with a floor candidate below
/// becomes flowing lava; otherwise air. `y == 0` is never lava-filled
/// (and is bedrock in practice, hence not replaceable anyway).
fn carve_cell(chunk: &mut Chunk, lx: i32, y: i32, lz: i32) {
    if !(0..16).contains(&lx) || !(0..16).contains(&lz) || !(0..256).contains(&y) {
        return;
    }
    let (lxu, lzu) = (lx as u8, lz as u8);
    if !is_replaceable(chunk, lxu, y, lzu) {
        return;
    }
    let lava_fill =
        y > 0 && y <= LAVA_FILL_MAX_Y && is_floor_candidate(chunk.get(lxu, (y - 1) as u16, lzu));
    let next = if lava_fill {
        BlockState::new(BlockId(BLOCK_LAVA_FLOWING), 0)
    } else {
        BlockState::AIR
    };
    // Bounds were checked above; `set` only fails for y >= 256.
    let _ = chunk.set(lxu, y as u16, lzu, next);
}

/// Carve a sphere of `radius` around a world-space center, clipped to
/// the target chunk. Cell distance uses cell centers (block + 0.5);
/// candidate convention (P0). Loop order is x, z, then y ascending
/// innermost, so within a column the cell below is decided first
/// (matters for the low-Y lava fill).
fn carve_sphere(chunk: &mut Chunk, center: (f64, f64, f64), radius: f64) {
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
                    carve_cell(chunk, (wx - base_x) as i32, wy as i32, (wz - base_z) as i32);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Cave worm. Per-step draw order (fixed; P0 candidate sequence):
//   1 radius jitter (nextFloat) + sphere carve
//   2 move; yaw drift (nextGaussian); pitch drift (nextGaussian) + clamp
//   3 scale-shrink roll (nextInt)
//   4 branch roll (nextInt; recursion draws its own stream when it fires,
//     including one nextBoolean for the branch side)
//   5 room roll (nextInt; radius jitter nextFloat when it fires)
//   6 stop roll (nextInt)
// ---------------------------------------------------------------------------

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
        carve_sphere(chunk, pos, radius);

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
            );
        }

        if rand.next_int_bound(ROOM_BOUND) == 0 {
            let room_jitter =
                CAVE_RADIUS_JITTER_BASE + CAVE_RADIUS_JITTER_SPAN * rand.next_float() as f64;
            carve_sphere(chunk, pos, scale * ROOM_RADIUS_FACTOR * room_jitter);
        }

        if rand.next_int_bound(CAVE_STOP_BOUND) == 0 {
            break;
        }
    }
}

fn carve_caves_for_origin(chunk: &mut Chunk, rand: &mut JavaRandom, origin: ChunkPos) {
    for _ in 0..CAVE_ATTEMPTS_PER_ORIGIN {
        if rand.next_int_bound(CAVE_SKIP_BOUND) != 0 {
            continue;
        }
        // Start-Y candidate form: nextInt(nextInt(120) + 8), inner drawn first.
        let start_y_bound =
            rand.next_int_bound(CAVE_START_Y_INNER_BOUND) + CAVE_START_Y_OUTER_OFFSET;
        let start_y = rand.next_int_bound(start_y_bound);
        let start_x = origin.x as i64 * 16 + rand.next_int_bound(CAVE_START_XZ_BOUND) as i64;
        let start_z = origin.z as i64 * 16 + rand.next_int_bound(CAVE_START_XZ_BOUND) as i64;
        let yaw = rand.next_float() as f64 * std::f64::consts::TAU;
        let pitch = (rand.next_float() as f64 - 0.5) * CAVE_PITCH_LIMIT;
        let scale = CAVE_INITIAL_SCALE_BASE + CAVE_INITIAL_SCALE_SPAN * rand.next_float() as f64;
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
        );
    }
}

// ---------------------------------------------------------------------------
// Ravine: one gated attempt per origin. Horizontal centerline walk; each
// step carves a vertical slice whose horizontal radius follows the
// width-by-Y profile (narrow at the floor, widest at the top) scaled by
// an end taper. All parameters P0 candidates (see consts above).
// Draw order: chance roll, start X, start Z, center Y, yaw float, then
// one yaw gaussian per step (after that step's slice).
// ---------------------------------------------------------------------------

fn ravine_radius_at(frac_depth: f64, taper: f64) -> f64 {
    let t = frac_depth.clamp(0.0, 1.0);
    (RAVINE_MIN_RADIUS + (RAVINE_MAX_RADIUS - RAVINE_MIN_RADIUS) * t) * taper
}

fn carve_ravine_slice(chunk: &mut Chunk, center: (f64, f64), floor_y: i32, top_y: i32, taper: f64) {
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
                    carve_cell(chunk, (wx - base_x) as i32, wy, (wz - base_z) as i32);
                }
            }
        }
    }
}

fn carve_ravine_for_origin(chunk: &mut Chunk, rand: &mut JavaRandom, origin: ChunkPos) {
    if rand.next_int_bound(RAVINE_CHANCE_BOUND) != 0 {
        return;
    }
    let start_x = origin.x as i64 * 16 + rand.next_int_bound(RAVINE_START_XZ_BOUND) as i64;
    let start_z = origin.z as i64 * 16 + rand.next_int_bound(RAVINE_START_XZ_BOUND) as i64;
    let center_y = RAVINE_CENTER_Y_BASE + rand.next_int_bound(RAVINE_CENTER_Y_SPAN);
    let floor_y = (center_y - RAVINE_DEPTH / 2).max(1);
    let top_y = floor_y + RAVINE_DEPTH;
    let mut yaw = rand.next_float() as f64 * std::f64::consts::TAU;
    let mut pos = (start_x as f64, start_z as f64);
    for i in 0..RAVINE_LENGTH_STEPS {
        let progress = i as f64 / (RAVINE_LENGTH_STEPS - 1) as f64;
        let taper = RAVINE_END_TAPER_MIN
            + (1.0 - RAVINE_END_TAPER_MIN) * (progress * std::f64::consts::PI).sin();
        carve_ravine_slice(chunk, pos, floor_y, top_y, taper);
        pos.0 += yaw.cos() * RAVINE_STEP_LENGTH;
        pos.1 += yaw.sin() * RAVINE_STEP_LENGTH;
        yaw += rand.next_gaussian() * RAVINE_YAW_DRIFT;
    }
}

// ---------------------------------------------------------------------------
// Entry point (frozen API).
// ---------------------------------------------------------------------------

/// Carve caves and ravines into `chunk` (base terrain already filled).
///
/// `neighbor_base[(dz + 1) * 3 + (dx + 1)]` holds the base chunk at
/// offset `(dx, dz)` from `chunk.pos` for dx, dz in -1..=1. The center
/// slot is ignored (the target is always its own origin); a `None`
/// neighbor slot skips that origin (see module docs). Neighbor contents
/// are not read for RNG — worms are coord-seeded — the slice gates which
/// origins are supplied in this generation batch. Only the target chunk
/// is mutated; worm segments
/// outside it are clipped (they are carved when the owning chunk is the
/// target of its own call, replaying the identical stream).
pub fn carve_chunk(chunk: &mut Chunk, seed: i64, neighbor_base: &[Option<&Chunk>; 9]) {
    // X-major: dx outer, dz inner (documented above).
    for dx in -1..=1i32 {
        for dz in -1..=1i32 {
            let origin = ChunkPos::new(chunk.pos.x.wrapping_add(dx), chunk.pos.z.wrapping_add(dz));
            let idx = ((dz + 1) * 3 + (dx + 1)) as usize;
            if dx != 0 || dz != 0 {
                match &neighbor_base[idx] {
                    Some(supplied) => debug_assert_eq!(supplied.pos, origin),
                    None => continue,
                }
            }
            let mut rand = origin_random(seed, origin);
            carve_caves_for_origin(chunk, &mut rand, origin);
            carve_ravine_for_origin(chunk, &mut rand, origin);
        }
    }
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

    /// Neighbor refs keyed by coordinate, built in reverse iteration
    /// order (supply construction order must not matter).
    fn refs_by_coord(stored: &[Chunk], target: ChunkPos) -> [Option<&Chunk>; 9] {
        let mut out: [Option<&Chunk>; 9] = [None; 9]; // lifetimes elided from `stored` // lifetimes elided from `stored`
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
    fn stone_seed42_chunk_is_carved() {
        let pos = ChunkPos::new(0, 0);
        let stored = nine_stone_neighbors(pos, 200);
        let refs = refs_by_coord(&stored, pos);
        let mut c = solid_chunk(pos, 200);
        carve_chunk(&mut c, 42, &refs);
        let carved = count_id(&c, BLOCK_AIR, 200) + count_id(&c, BLOCK_LAVA_FLOWING, 200);
        assert!(carved > 0, "seed 42 at (0,0) carved nothing in solid stone");
    }

    #[test]
    fn neighbor_origin_cave_crosses_border() {
        // Target (1,0); west origin (0,0) is the only variable: A supplies
        // it, B supplies nobody (self origin only). A seed where A differs
        // from B proves a west-origin worm crossed into the target.
        let target = ChunkPos::new(1, 0);
        let west = solid_chunk(ChunkPos::new(0, 0), 160);
        let mut found: Option<(i64, Chunk, Chunk)> = None;
        for seed in 0..256i64 {
            let mut a = solid_chunk(target, 160);
            let mut with_west: [Option<&Chunk>; 9] = [None; 9];
            with_west[3] = Some(&west); // idx (0+1)*3 + (-1+1) = 3
            carve_chunk(&mut a, seed, &with_west);
            let mut b = solid_chunk(target, 160);
            let nobody: [Option<&Chunk>; 9] = [None; 9];
            carve_chunk(&mut b, seed, &nobody);
            if a != b {
                found = Some((seed, a, b));
                break;
            }
        }
        let (seed, a, _b) = found.expect("no seed in 0..256 lets a west-origin worm cross");
        // Determinism of the crossing run, and supply-order independence.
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
        assert!(!is_replaceable(&c, 5, 30, 5));
        assert!(!is_replaceable(&c, 6, 30, 5));
        assert!(
            is_replaceable(&c, 7, 30, 7),
            "plain stone must be replaceable"
        );
        carve_cell(&mut c, 5, 30, 5);
        carve_cell(&mut c, 6, 30, 5);
        assert_eq!(c.get(5, 30, 5), water);
        assert_eq!(c.get(6, 30, 5), lava);
    }

    #[test]
    fn low_y_cells_fill_with_lava_over_floor() {
        let mut c = solid_chunk(ChunkPos::new(0, 0), 64);
        // y=5 with stone below -> lava.
        carve_cell(&mut c, 5, 5, 5);
        assert_eq!(c.get(5, 5, 5).id().get(), BLOCK_LAVA_FLOWING);
        // y=1 with bedrock below -> lava.
        carve_cell(&mut c, 6, 1, 6);
        assert_eq!(c.get(6, 1, 6).id().get(), BLOCK_LAVA_FLOWING);
        // y=20 -> air (above lava band).
        carve_cell(&mut c, 7, 20, 7);
        assert_eq!(c.get(7, 20, 7), BlockState::AIR);
        // y=5 with air below -> stays air, no floating lava.
        c.set(8, 4, 8, BlockState::AIR).unwrap();
        carve_cell(&mut c, 8, 5, 8);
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
}
