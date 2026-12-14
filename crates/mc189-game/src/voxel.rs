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
/// (`heightmap[z*16+x]`, top-solid + 1).
///
/// Play-parity semantics (Wave 2 dedupe, parity trap a): `start` is
/// `raw.min(256)` with NO special 63-case, so a stored raw heightmap 0
/// lights `0..256` — exactly the former `play.rs::light_chunk`
/// (`h.clamp(0, 256)..256`). This agrees with the former voxel fill on
/// raw `1..=256`; it differs only for raw 0, which the terrain
/// generator never yields (generated chunks store `effective_top + 1`,
/// bedrock at y=0) but hand-made/synthetic chunks can. Aligning voxel
/// to play preserves the game's settled behaviour bit-for-bit.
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
            let start: u16 = raw.min(256);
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

    /// Test-only differential oracle: the former `play.rs` raycast
    /// (pre-Wave-2-dedupe), transcribed verbatim except that blocks
    /// are read via `VoxelWorld::block` (the deleted code read its
    /// `ChunkStore` directly; `VoxelWorld::block` forwards to that
    /// same store). Returns `(pos, normal)` like the old hit type.
    /// Kept ONLY as a test oracle so the dedupe parity claims below
    /// are proven against the actual former algorithm, not memory.
    fn former_play_raycast(
        world: &VoxelWorld,
        origin: [f64; 3],
        dir: [f64; 3],
        max_dist: f64,
    ) -> Option<(BlockPos, [i32; 3])> {
        let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
        if len <= f64::EPSILON || !len.is_finite() {
            return None;
        }
        let d = [dir[0] / len, dir[1] / len, dir[2] / len];
        let mut voxel = [
            origin[0].floor() as i32,
            origin[1].floor() as i32,
            origin[2].floor() as i32,
        ];
        let mut step = [0; 3];
        let mut t_max = [f64::INFINITY; 3];
        let mut t_delta = [f64::INFINITY; 3];
        for i in 0..3 {
            step[i] = if d[i] > 0.0 {
                1
            } else if d[i] < 0.0 {
                -1
            } else {
                0
            };
            if step[i] > 0 {
                t_delta[i] = 1.0 / d[i];
                t_max[i] = (voxel[i] as f64 + 1.0 - origin[i]) / d[i];
            } else if step[i] < 0 {
                t_delta[i] = -1.0 / d[i];
                t_max[i] = (origin[i] - voxel[i] as f64) / -d[i];
            }
        }
        let here = BlockPos::new(voxel[0], voxel[1], voxel[2]);
        if !world.block(here).is_air() {
            return Some((here, [0, 1, 0]));
        }
        loop {
            let axis = if t_max[0] <= t_max[1] && t_max[0] <= t_max[2] {
                0
            } else if t_max[1] <= t_max[2] {
                1
            } else {
                2
            };
            let t = t_max[axis];
            if t > max_dist {
                return None;
            }
            voxel[axis] += step[axis];
            t_max[axis] += t_delta[axis];
            let pos = BlockPos::new(voxel[0], voxel[1], voxel[2]);
            if !world.block(pos).is_air() {
                let mut normal = [0, 0, 0];
                normal[axis] = -step[axis];
                return Some((pos, normal));
            }
        }
    }

    /// Hand-made world whose only solid block is (9, 63, 8).
    fn single_stone_world() -> VoxelWorld {
        let mut chunk = Chunk::new(ChunkPos::new(0, 0));
        chunk.set(9, 63, 8, STONE).unwrap();
        let mut world = VoxelWorld::new();
        let _ = world.store.insert_chunk(chunk);
        world
    }

    /// Hand-made chunk with every heightmap column set to `raw`,
    /// sky-filled by the (play-parity) fill, in a fresh world.
    fn sky_filled_world(raw_heightmap: u16) -> VoxelWorld {
        let mut chunk = Chunk::new(ChunkPos::new(0, 0));
        chunk.heightmap = [raw_heightmap; 256];
        fill_sky_light_from_heightmap(&mut chunk);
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
        assert!((1..256).contains(&height), "height {height}");
        assert_eq!(world.store.sky_light(BlockPos::new(0, 255, 0)), 15);
        assert_eq!(
            world.store.sky_light(BlockPos::new(0, height as i32, 0)),
            15
        );
        // Below the heightmap the fill does not reach: sky light stays
        // 0 (raw-64 hand-made pin is in the sky-fill parity test below).
        assert_eq!(
            world
                .store
                .sky_light(BlockPos::new(0, height as i32 - 1, 0)),
            0
        );
        assert_eq!(world.store.sky_light(BlockPos::new(15, 255, 15)), 15);
        assert_eq!(world.store.block_light(BlockPos::new(0, 255, 0)), 0);
    }

    #[test]
    fn raycast_matches_former_play_on_normal_air_rays() {
        // Wave 2 dedupe parity trap b, normal cases: eye-in-air rays
        // with finite origin/dir/max_dist must agree EXACTLY with the
        // former play raycast (pos + face normal). Any diff here is a
        // parity break (spec §I2: STOP + report).
        let world = stone_floor_world();
        let cases = [
            // Downward onto the floor top.
            (
                [8.5, 70.0, 8.5],
                [0.0, -1.0, 0.0],
                100.0,
                Some((BlockPos::new(8, 63, 8), [0, 1, 0])),
            ),
            // Level +x into the chunk side.
            (
                [-5.5, 32.5, 8.5],
                [1.0, 0.0, 0.0],
                100.0,
                Some((BlockPos::new(0, 32, 8), [-1, 0, 0])),
            ),
            // Level -x into the chunk side.
            (
                [20.5, 32.5, 8.5],
                [-1.0, 0.0, 0.0],
                100.0,
                Some((BlockPos::new(15, 32, 8), [1, 0, 0])),
            ),
            // Level +z into the chunk side.
            (
                [8.5, 32.5, -5.5],
                [0.0, 0.0, 1.0],
                100.0,
                Some((BlockPos::new(8, 32, 0), [0, 0, -1])),
            ),
            // Level -z into the chunk side.
            (
                [8.5, 32.5, 20.5],
                [0.0, 0.0, -1.0],
                100.0,
                Some((BlockPos::new(8, 32, 15), [0, 0, 1])),
            ),
            // Diagonal down-east onto the floor top (x=11.5 at the
            // y=64 boundary, so the top face of voxel (11, 63, 8)).
            (
                [8.5, 70.0, 8.5],
                [1.0, -2.0, 0.0],
                100.0,
                Some((BlockPos::new(11, 63, 8), [0, 1, 0])),
            ),
            // Up into air: no hit.
            ([8.5, 70.0, 8.5], [0.0, 1.0, 0.0], 100.0, None),
            // Downward but max_dist short of the face.
            ([8.5, 70.0, 8.5], [0.0, -1.0, 0.0], 5.0, None),
            // max_dist exactly at the face distance (6.0): hit in both.
            (
                [8.5, 70.0, 8.5],
                [0.0, -1.0, 0.0],
                6.0,
                Some((BlockPos::new(8, 63, 8), [0, 1, 0])),
            ),
            // Zero direction: None in both.
            ([8.5, 70.0, 8.5], [0.0, 0.0, 0.0], 100.0, None),
            // NaN direction component: None in both.
            ([8.5, 70.0, 8.5], [f64::NAN, -1.0, 0.0], 100.0, None),
        ];
        for (origin, dir, max_dist, expected) in cases {
            assert_eq!(
                former_play_raycast(&world, origin, dir, max_dist),
                expected,
                "oracle origin={origin:?} dir={dir:?} max={max_dist}"
            );
            let got = raycast(&world, origin, dir, max_dist).map(|h| (h.pos, h.normal));
            assert_eq!(
                got, expected,
                "voxel origin={origin:?} dir={dir:?} max={max_dist}"
            );
        }
    }

    #[test]
    fn raycast_tie_uses_lowest_axis_like_former_play() {
        // Perfect 45-degree ray: tMax ties between x and y at the
        // corner. Both algorithms pick the lowest axis (x) first, so
        // the stone at (9, 63, 8) is entered via its TOP face
        // (normal [0,1,0] after the y-step at the same t). A y-first
        // tie-break would report normal [-1,0,0] instead.
        let world = single_stone_world();
        let origin = [8.5, 64.5, 8.5];
        let dir = [1.0, -1.0, 0.0];
        let expected = (BlockPos::new(9, 63, 8), [0, 1, 0]);
        assert_eq!(
            former_play_raycast(&world, origin, dir, 10.0),
            Some(expected)
        );
        let hit = raycast(&world, origin, dir, 10.0).expect("tie ray must hit");
        assert_eq!((hit.pos, hit.normal), expected);
        assert!((hit.dist - 0.5f64.sqrt()).abs() < 1e-9, "dist {}", hit.dist);
    }

    #[test]
    fn raycast_start_inside_normal_is_deliberate_diff_from_former_play() {
        // Parity trap b, the ONE allowed normal-case diff (spec §I2
        // adopts voxel::raycast wholesale): starting-voxel normal.
        // Former play always reported [0,1,0]; voxel reports the
        // dominant-axis component of dir, negated. Pinned here as a
        // DELIBERATE difference; only gameplay-adjacent case is a
        // downward ray from inside a block, where both coincide.
        let world = stone_floor_world();
        let origin = [8.5, 32.5, 8.5]; // inside stone
        let pos = BlockPos::new(8, 32, 8);

        // Downward dominant: coincide at [0,1,0].
        let dir = [0.0, -1.0, 0.0];
        assert_eq!(
            former_play_raycast(&world, origin, dir, 10.0),
            Some((pos, [0, 1, 0]))
        );
        let hit = raycast(&world, origin, dir, 10.0).unwrap();
        assert_eq!((hit.pos, hit.normal, hit.dist), (pos, [0, 1, 0], 0.0));

        for (dir, voxel_normal) in [
            ([1.0, 0.0, 0.0], [-1, 0, 0]),
            ([-1.0, 0.0, 0.0], [1, 0, 0]),
            ([0.0, 0.0, 1.0], [0, 0, -1]),
            ([0.25, 1.0, 0.1], [0, -1, 0]),
        ] {
            // Former play: fixed up, whatever the direction.
            assert_eq!(
                former_play_raycast(&world, origin, dir, 10.0),
                Some((pos, [0, 1, 0])),
                "oracle dir={dir:?}"
            );
            // Voxel (kept, deliberate): dominant axis negated.
            let hit = raycast(&world, origin, dir, 10.0).unwrap();
            assert_eq!(
                (hit.pos, hit.normal, hit.dist),
                (pos, voxel_normal, 0.0),
                "dir={dir:?}"
            );
        }
    }

    #[test]
    fn raycast_degenerate_guards_are_deliberate_diffs_from_former_play() {
        // Parity trap b, finiteness/normalization guards (the other
        // allowed diff class, spec §I2): voxel rejects or rescales
        // inputs the former play code mishandled. Each diff below is
        // pinned DELIBERATE against the oracle; gameplay rays (eye in
        // air, finite unit-ish look dir, REACH=6) never reach these.
        let world = stone_floor_world();

        // Huge finite dir: former len overflows to inf -> None.
        // Voxel max-abs scaling normalizes safely and hits the floor.
        let origin = [8.5, 70.0, 8.5];
        let huge = [1e308, -1e308, 0.0];
        assert_eq!(former_play_raycast(&world, origin, huge, 100.0), None);
        let hit = raycast(&world, origin, huge, 100.0).expect("huge dir must hit");
        assert_eq!((hit.pos, hit.normal), (BlockPos::new(14, 63, 8), [0, 1, 0]));
        assert!(
            (hit.dist - 6.0 * 2.0f64.sqrt()).abs() < 1e-9,
            "dist {}",
            hit.dist
        );

        // Tiny dir: former rejects len <= EPSILON; voxel scaling
        // normalizes any non-zero finite dir and hits.
        let west = [-5.5, 32.5, 8.5];
        let tiny = [1e-20, 0.0, 0.0];
        assert_eq!(former_play_raycast(&world, west, tiny, 100.0), None);
        let hit = raycast(&world, west, tiny, 100.0).expect("tiny dir must hit");
        assert_eq!((hit.pos, hit.normal), (BlockPos::new(0, 32, 8), [-1, 0, 0]));

        // NaN origin: voxel None. Former play cast floor(NaN) to 0
        // and spuriously hit column x=0.
        let nan_origin = [f64::NAN, 70.0, 8.5];
        let down = [0.0, -1.0, 0.0];
        assert_eq!(
            former_play_raycast(&world, nan_origin, down, 100.0),
            Some((BlockPos::new(0, 63, 8), [0, 1, 0]))
        );
        assert_eq!(raycast(&world, nan_origin, down, 100.0), None);

        // Non-finite max_dist: voxel None. Former play compared
        // `t > max_dist` (false for NaN, false forever for inf) and
        // hit the floor.
        let floor_hit = Some((BlockPos::new(8, 63, 8), [0, 1, 0]));
        assert_eq!(
            former_play_raycast(&world, origin, down, f64::NAN),
            floor_hit
        );
        assert_eq!(raycast(&world, origin, down, f64::NAN), None);
        assert_eq!(
            former_play_raycast(&world, origin, down, f64::INFINITY),
            floor_hit
        );
        assert_eq!(raycast(&world, origin, down, f64::INFINITY), None);

        // Negative max_dist with origin inside stone: voxel guard
        // fires before the starting-voxel check (None); former play
        // returned the starting hit without ever checking max_dist.
        let inside = [8.5, 32.5, 8.5];
        assert_eq!(
            former_play_raycast(&world, inside, down, -1.0),
            Some((BlockPos::new(8, 32, 8), [0, 1, 0]))
        );
        assert_eq!(raycast(&world, inside, down, -1.0), None);
    }

    #[test]
    fn sky_fill_matches_former_play_light_chunk_semantics() {
        // Wave 2 dedupe parity trap a (spec §I2): voxel fill aligned
        // to former play semantics `start = raw.min(256)`, lying
        // exactly where the dedupe decision says. Raw 0 now lights
        // 0..256 (the former voxel 63-fallback expectation is GONE:
        // sky at y=0 is 15, pinned below); raw 1..=256 unchanged.
        // Generated chunks never store raw 0, so real terrain is
        // unaffected; only hand-made/synthetic chunks differ.
        let world = sky_filled_world(0);
        assert_eq!(world.store.sky_light(BlockPos::new(0, 0, 0)), 15);
        assert_eq!(world.store.sky_light(BlockPos::new(8, 0, 8)), 15);
        assert_eq!(world.store.sky_light(BlockPos::new(15, 255, 15)), 15);
        assert_eq!(world.store.block_light(BlockPos::new(0, 0, 0)), 0);

        let world = sky_filled_world(64);
        assert_eq!(world.store.sky_light(BlockPos::new(0, 63, 0)), 0);
        assert_eq!(world.store.sky_light(BlockPos::new(0, 64, 0)), 15);
        assert_eq!(world.store.sky_light(BlockPos::new(15, 255, 15)), 15);

        let world = sky_filled_world(1);
        assert_eq!(world.store.sky_light(BlockPos::new(0, 0, 0)), 0);
        assert_eq!(world.store.sky_light(BlockPos::new(0, 1, 0)), 15);

        // Above 256 both semantics agree on an empty fill
        // (play: clamp(h,0,256)..256; voxel: raw.min(256)..256).
        for raw in [256u16, 300] {
            let world = sky_filled_world(raw);
            assert_eq!(
                world.store.sky_light(BlockPos::new(0, 255, 0)),
                0,
                "raw {raw}"
            );
            assert_eq!(
                world.store.sky_light(BlockPos::new(0, 0, 0)),
                0,
                "raw {raw}"
            );
        }
    }
}
