//! Playable-slice voxel world: chunk store + terrain loading + raycast.
//!
//! [`VoxelWorld`] wraps the HashMap-backed
//! [`mc189_world::ChunkStore`](mc189_world::ChunkStore). On
//! [`VoxelWorld::load_chunk`] the generated chunk gets a heightmap sky-light
//! fill (full brightness above the surface) so the world is visible before
//! real lighting lands. Block light is left at its generated value (zero).

use mc189_core::{BlockPos, BlockState, ChunkPos};
use mc189_world::{ChunkStorage, WorldAccess, WorldAccessMut};

/// Gameplay voxel world backed by a [`mc189_world::ChunkStore`].
pub struct VoxelWorld {
    pub store: mc189_world::ChunkStore,
}

impl VoxelWorld {
    pub fn new() -> Self {
        Self {
            store: mc189_world::ChunkStore::new(),
        }
    }

    /// Generate chunk `pos` with `gen` and insert it (with sky-light fill).
    /// Returns `false` without generating if the chunk is already loaded.
    pub fn load_chunk(
        &mut self,
        gen: &mc189_worldgen::terrain::TerrainGenerator,
        pos: ChunkPos,
    ) -> bool {
        if self.is_loaded(pos) {
            return false;
        }
        let mut chunk = gen.generate_chunk(pos);
        fill_sky_light_from_heightmap(&mut chunk);
        // Not previously loaded (checked above), so no chunk is replaced.
        let _ = self.store.insert_chunk(chunk);
        true
    }

    pub fn is_loaded(&self, pos: ChunkPos) -> bool {
        self.store.is_chunk_loaded(pos)
    }

    /// Set a block in a loaded chunk; see
    /// [`WorldAccessMut::set_block`] for the failure modes.
    pub fn set_block(
        &mut self,
        pos: BlockPos,
        s: BlockState,
    ) -> Result<(), mc189_world::WorldError> {
        self.store.set_block(pos, s)
    }

    /// Block at `pos`; air if out of range or the chunk is not loaded.
    pub fn block(&self, pos: BlockPos) -> BlockState {
        self.store.block(pos)
    }
}

impl Default for VoxelWorld {
    fn default() -> Self {
        Self::new()
    }
}

impl mc189_sim::player::BlockWorld for VoxelWorld {
    fn block_at(&self, x: i32, y: i32, z: i32) -> BlockState {
        self.block(BlockPos::new(x, y, z))
    }
}

/// Set sky light 15 for every cell at or above the column heightmap value
/// (`heightmap[z*16+x]`, top-solid + 1; a stored 0 is treated as 63).
/// Block light is untouched (zero for a freshly generated chunk, and
/// `ensure_section` allocates zeroed light arrays).
///
/// Sections above the terrain are allocated via `ensure_section` so the
/// fill is visible through `WorldAccess::sky_light`, which returns 0 for
/// absent sections in v1.
fn fill_sky_light_from_heightmap(chunk: &mut mc189_world::Chunk) {
    for z in 0..16usize {
        for x in 0..16usize {
            let raw = chunk.heightmap[z * 16 + x];
            let start: u16 = if raw == 0 { 63 } else { raw.min(256) };
            for y in start..256u16 {
                let section = chunk.ensure_section((y >> 4) as u8);
                // 15 is always a valid light value, so this cannot fail.
                let _ = section.set_sky_light(x as u8, (y & 15) as u8, z as u8, 15);
            }
        }
    }
}

/// First solid voxel hit by a ray (see [`raycast`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RayHit {
    /// Block coordinates of the hit voxel.
    pub pos: BlockPos,
    /// Face normal of the entered face: unit axis opposite the step
    /// direction. For a hit in the starting voxel (distance 0) it is the
    /// dominant-axis component of the direction, negated.
    pub normal: [i32; 3],
    /// Euclidean distance from the origin to the entered face.
    pub dist: f64,
}

/// Amanatides & Woo voxel traversal (DDA).
///
/// `dir` need not be normalized. A voxel counts as solid-for-raycast iff
/// its block is not air; `y` outside `0..256` is air. Returns `None` if
/// `dir` is zero/non-finite, `origin` is non-finite, `max_dist` is
/// negative/non-finite, or no solid voxel is entered within `max_dist`.
/// The starting voxel is checked first (hit at distance 0).
pub fn raycast(
    world: &VoxelWorld,
    origin: [f64; 3],
    dir: [f64; 3],
    max_dist: f64,
) -> Option<RayHit> {
    if !max_dist.is_finite() || max_dist < 0.0 {
        return None;
    }
    if origin.iter().any(|v| !v.is_finite()) || dir.iter().any(|v| !v.is_finite()) {
        return None;
    }
    // Normalize via max-abs scaling first, so huge (but finite) components
    // cannot overflow the length computation.
    let scale = dir.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    if scale == 0.0 {
        return None;
    }
    let scaled = [dir[0] / scale, dir[1] / scale, dir[2] / scale];
    let len = scaled[0]
        .mul_add(scaled[0], scaled[1] * scaled[1] + scaled[2] * scaled[2])
        .sqrt();
    let d = [scaled[0] / len, scaled[1] / len, scaled[2] / len];

    let is_solid = |x: i32, y: i32, z: i32| !world.block(BlockPos::new(x, y, z)).is_air();

    let mut voxel = [
        origin[0].floor() as i32,
        origin[1].floor() as i32,
        origin[2].floor() as i32,
    ];

    // Starting voxel: hit at distance 0, normal along the dominant axis.
    if is_solid(voxel[0], voxel[1], voxel[2]) {
        let mut dom = 0usize;
        if d[1].abs() > d[dom].abs() {
            dom = 1;
        }
        if d[2].abs() > d[dom].abs() {
            dom = 2;
        }
        let mut normal = [0i32; 3];
        normal[dom] = if d[dom] > 0.0 { -1 } else { 1 };
        return Some(RayHit {
            pos: BlockPos::new(voxel[0], voxel[1], voxel[2]),
            normal,
            dist: 0.0,
        });
    }

    let mut step = [0i32; 3];
    let mut t_delta = [f64::INFINITY; 3];
    let mut t_max = [f64::INFINITY; 3];
    for i in 0..3 {
        if d[i] > 0.0 {
            step[i] = 1;
        } else if d[i] < 0.0 {
            step[i] = -1;
        }
        if step[i] != 0 {
            t_delta[i] = d[i].abs().recip();
            let boundary = if step[i] > 0 {
                voxel[i] as f64 + 1.0
            } else {
                voxel[i] as f64
            };
            t_max[i] = (boundary - origin[i]) / d[i];
        }
    }

    loop {
        // Smallest tMax wins; strict `<` keeps the lowest axis on ties.
        let mut axis = 0usize;
        if t_max[1] < t_max[axis] {
            axis = 1;
        }
        if t_max[2] < t_max[axis] {
            axis = 2;
        }
        let t = t_max[axis];
        if !t.is_finite() || t > max_dist {
            return None;
        }
        voxel[axis] += step[axis];
        t_max[axis] += t_delta[axis];
        if is_solid(voxel[0], voxel[1], voxel[2]) {
            let mut normal = [0i32; 3];
            normal[axis] = -step[axis];
            return Some(RayHit {
                pos: BlockPos::new(voxel[0], voxel[1], voxel[2]),
                normal,
                dist: t,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc189_core::BlockId;
    use mc189_world::Chunk;

    const STONE: BlockState = BlockState::new(BlockId(1), 0);

    /// Hand-made world: chunk (0,0) with stone for y < 64, air above.
    fn stone_floor_world() -> VoxelWorld {
        let mut chunk = Chunk::new(ChunkPos::new(0, 0));
        for z in 0..16u8 {
            for x in 0..16u8 {
                for y in 0..64u16 {
                    chunk.set(x, y, z, STONE).unwrap();
                }
                for i in 0..16 {
                    chunk.heightmap[(z as usize) * 16 + i] = 64;
                }
            }
        }
        let mut world = VoxelWorld::new();
        let _ = world.store.insert_chunk(chunk);
        world
    }

    #[test]
    fn downward_ray_hits_top_stone_with_up_normal() {
        let world = stone_floor_world();
        let hit = raycast(&world, [8.5, 70.0, 8.5], [0.0, -1.0, 0.0], 100.0)
            .expect("ray from above must hit the stone floor");
        assert_eq!(hit.pos, BlockPos::new(8, 63, 8));
        assert_eq!(hit.normal, [0, 1, 0]);
        assert!((hit.dist - 6.0).abs() < 1e-9, "dist {}", hit.dist);
    }

    #[test]
    fn horizontal_ray_hits_side_face() {
        let world = stone_floor_world();
        // From west of the loaded chunk, travelling +x into its side.
        let hit = raycast(&world, [-5.5, 32.5, 8.5], [1.0, 0.0, 0.0], 100.0)
            .expect("ray from the west must hit the chunk side");
        assert_eq!(hit.pos, BlockPos::new(0, 32, 8));
        assert_eq!(hit.normal, [-1, 0, 0]);
        assert!((hit.dist - 5.5).abs() < 1e-9, "dist {}", hit.dist);

        // Unnormalized direction: distance is along the normalized ray.
        let hit = raycast(&world, [-5.5, 32.5, 8.5], [3.0, 0.0, 0.0], 100.0).unwrap();
        assert_eq!(hit.pos, BlockPos::new(0, 32, 8));
        assert!((hit.dist - 5.5).abs() < 1e-9, "dist {}", hit.dist);
    }

    #[test]
    fn ray_into_air_returns_none() {
        let world = stone_floor_world();
        assert_eq!(
            raycast(&world, [8.5, 70.0, 8.5], [0.0, 1.0, 0.0], 20.0),
            None
        );
        assert_eq!(
            raycast(&world, [8.5, 65.5, 8.5], [1.0, 0.0, 0.0], 5.0),
            None
        );
    }

    #[test]
    fn starting_voxel_and_degenerate_inputs() {
        let world = stone_floor_world();
        // Origin inside stone: hit at distance 0 in the starting voxel.
        let hit = raycast(&world, [8.5, 32.5, 8.5], [0.0, -1.0, 0.0], 10.0)
            .expect("origin inside stone must hit the starting voxel");
        assert_eq!(hit.pos, BlockPos::new(8, 32, 8));
        assert_eq!(hit.normal, [0, 1, 0]);
        assert_eq!(hit.dist, 0.0);

        assert_eq!(
            raycast(&world, [8.5, 70.0, 8.5], [0.0, 0.0, 0.0], 10.0),
            None
        );
        assert_eq!(
            raycast(&world, [8.5, 70.0, 8.5], [f64::NAN, 0.0, 0.0], 10.0),
            None
        );
    }

    #[test]
    fn block_access_and_blockworld_impl() {
        let mut world = stone_floor_world();
        assert_eq!(world.block(BlockPos::new(8, 63, 8)), STONE);
        assert_eq!(world.block(BlockPos::new(8, 64, 8)), BlockState::AIR);
        assert_eq!(world.block(BlockPos::new(100, 0, 100)), BlockState::AIR);
        assert_eq!(world.block(BlockPos::new(8, 300, 8)), BlockState::AIR);

        use mc189_sim::player::BlockWorld;
        assert_eq!(BlockWorld::block_at(&world, 8, 63, 8), STONE);
        assert!(BlockWorld::is_solid(&world, 8, 63, 8));
        assert!(!BlockWorld::is_solid(&world, 8, 64, 8));

        world.set_block(BlockPos::new(8, 64, 8), STONE).unwrap();
        assert_eq!(world.block(BlockPos::new(8, 64, 8)), STONE);
        assert_eq!(
            world.set_block(BlockPos::new(100, 64, 100), STONE),
            Err(mc189_world::WorldError::ChunkNotLoaded(ChunkPos::new(6, 6)))
        );
    }

    #[test]
    fn load_chunk_generates_once_and_is_idempotent() {
        let gen = mc189_worldgen::terrain::TerrainGenerator::new(42, false);

        // Already-loaded (hand-made) chunk: load_chunk refuses and the
        // existing blocks are left untouched.
        let mut world = stone_floor_world();
        assert!(world.is_loaded(ChunkPos::new(0, 0)));
        assert!(!world.load_chunk(&gen, ChunkPos::new(0, 0)));
        assert_eq!(world.block(BlockPos::new(0, 0, 0)), STONE);

        // Fresh chunk: first load generates, second is a no-op.
        let mut world = VoxelWorld::new();
        assert!(!world.is_loaded(ChunkPos::new(0, 0)));
        assert!(world.load_chunk(&gen, ChunkPos::new(0, 0)));
        assert!(world.is_loaded(ChunkPos::new(0, 0)));
        assert!(!world.load_chunk(&gen, ChunkPos::new(0, 0)));

        // Sky-light fill: full brightness from the heightmap up, block
        // light still zero.
        let height = world.store.height_at(0, 0);
        assert!(height >= 1 && height < 256, "height {height}");
        assert_eq!(world.store.sky_light(BlockPos::new(0, 255, 0)), 15);
        assert_eq!(
            world.store.sky_light(BlockPos::new(0, height as i32, 0)),
            15
        );
        assert_eq!(world.store.sky_light(BlockPos::new(15, 255, 15)), 15);
        assert_eq!(world.store.block_light(BlockPos::new(0, 255, 0)), 0);
    }
}
