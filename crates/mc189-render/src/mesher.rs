//! Chunk mesher.
//! Replaces the earlier empty stub.
//!
//! # Exact signatures used (for central wiring)
//!
//! ```ignore
//! pub fn mesh_chunk(
//!     chunk: &Chunk,
//!     nbrs: &dyn WorldAccess,
//!     opts: &RenderOpts,
//!     atlas: &AtlasIndex,
//! ) -> MeshedChunk
//! pub fn mesh_chunk_with_models(
//!     chunk: &Chunk,
//!     nbrs: &dyn WorldAccess,
//!     opts: &RenderOpts,
//!     atlas: &AtlasIndex,
//!     models: Option<&BlockModelSet>,
//! ) -> MeshedChunk
//! ```
//!
//! `mesh_chunk` is frozen for the glow backend call site
//! (`glow_renderer.rs::prepare_chunk`, one line, unchanged); it
//! delegates with `models == None`, i.e. the placeholder path below,
//! byte-identical to the previous behaviour. `mesh_chunk_with_models` is
//! the entry point: pass `Some(&set)` where `set` is a
//! `crate::block_models::BlockModelSet` loaded once from the assets
//! tree (`BlockModelSet::load_from_prepared`). **Integrator TODO**
//! (glow_renderer.rs is outside this module's file set): store an
//! `Option<BlockModelSet>` on `GlowRenderer` next to `atlas_index`,
//! add `set_block_models(...)` mirroring `set_atlas_index`, load the
//! set in play.rs next to the atlas, and change the one call in
//! `prepare_chunk` to
//! `mesher::mesh_chunk_with_models(chunk, nbrs, &opts,
//! &self.atlas_index, self.block_models.as_ref())`. Until then the
//! glow path keeps the placeholder — no signature break, no global
//! state (there is no `OnceLock` singleton, deliberately).
//!
//! * `MeshedChunk { solid, cutout_mipped, cutout, translucent }` holds
//!   one `crate::Mesh` per render layer, because the landed
//!   `crate::Mesh { vertices, indices }` has no layer field and the
//!   glow backend draws one layer per `draw_mesh` call. Section
//!   meshes also carry optional `occlusion: Option<SectionOcclusion>`
//!   side metadata (occupancy + directional vis graph) excluded from
//!   mesh equality; column meshes leave it `None` (fail-open).
//!   Central must
//!   adapt `glow_renderer.rs::prepare_chunk` (currently
//!   `mesher::mesh_chunk(chunk, nbrs, &opts) -> Mesh`) to call this
//!   signature and store/upload per layer. A compatibility helper,
//!   [`mesh_chunk_merged`], merges the four buckets in painter's order
//!   into a single `Mesh` for a one-line interim adaptation.
//! * `atlas` is `crate::atlas::AtlasIndex`, not `crate::AtlasImage`:
//!   the `AtlasImage` is a bare RGBA pixel buffer with no
//!   sprite rectangles, so it cannot answer UV lookups. `AtlasIndex`
//!   is the sprite-name -> rect type (`atlas.rs`).
//! * Requires `pub mod atlas;` in `lib.rs` (not yet declared when
//!   this file was written; `atlas.rs` exists but is orphaned).
//! * Section and snapshot entry points: [`mesh_section`] meshes one
//!   16^3 section, [`mesh_sections`] a range of sections, and
//!   [`mesh_section_snapshot`] the range recorded in an owned
//!   [`MesherSnapshot`] with no `WorldAccess` at all. Section
//!   concatenation reproduces the column mesh exactly (see those
//!   functions). All paths share one core: a flat 18^3 light cache
//!   per section (reset, not reallocated, between sections),
//!   per-run sprite-UV interning behind a per-block texture cache
//!   (one atlas lookup per distinct texture per face/quad/block,
//!   never per corner), and AO/light neighbourhoods gathered once
//!   per face/quad and shared by its four corners. All-air
//!   sections return empty without iterating their blocks.
//!
//! # Frozen-type conventions honoured (from `lib.rs`)
//!
//! * [`Vertex`] is the frozen 32-byte record: world-space `pos`,
//!   `color` RGBA8 with directional shade + tint + AO baked in,
//!   `uv` u16-normalized (0..=65535) with v=1 at the *top* of a
//!   sprite, `light = [block_light, sky_light]` raw nibbles 0..=15
//!   (averaged where smooth lighting applies), `normal` i8.
//! * `RenderOpts` is the frozen `{ graphics, smooth_lighting,
//!   mipmap_levels }`. There is no ambient-occlusion toggle field, so
//!   the AO condition reduces to the dispatch form:
//!   `smooth_lighting && block_light(own) == 0`. Fancy/fast leaves
//!   behaviour keys off `graphics == GraphicsMode::Fancy`.
//!   `mipmap_levels` is not consulted by the mesher (the
//!   cutout-mipped bucket exists regardless; filtering is a backend
//!   concern).
//!
//! # Simplifications / TODO registry join (v1 placeholders)
//!
//! * **Real block models**: when a `BlockModelSet` is supplied
//!   via [`mesh_chunk_with_models`], each non-fluid block resolves
//!   its blockstate variant (meta/family rules in
//!   `Mesher::explicit_blockstate` + generic fallbacks in
//!   `Mesher::generic_blockstate_name`) and is baked from
//!   `block_models::BuiltQuad`s — per-face textures, declared
//!   `cullface` culling (cull iff the neighbour in the cull
//!   direction hides the face per `should_cull`), `tintindex` biome
//!   tint dispatch, element `shade`, model `ambientocclusion`, and
//!   per-vertex AO/light via the `ao_sample_offsets` helper feeding the
//!   same averaging core as the cube path. Blocks the set cannot
//!   resolve (unknown id, unmapped family, missing variant/model)
//!   fall back to the placeholder path unchanged: cube via
//!   [`cube_model`]/`texture_name_for`, nothing for
//!   [`is_non_cube_placeholder`] blocks. Fluids (8..=11) always use
//!   the existing corner-height path, never block models (vanilla
//!   fluid models are not blockstate elements).
//! * **Grass overlay coplanar fix kept**: the real grass model
//!   overlay element is coplanar with the side faces; the model
//!   path offsets overlay quads 0.005 along their normal (the placeholder fix) to avoid z-fighting.
//!   Documented deviation.
//! * **Stair shape / fence+wall heights simplified**: stair corner
//!   shapes (`outer_*`/`inner_*`) need neighbour-stair context and
//!   degrade to `shape=straight`; fence/pane connections *are*
//!   computed from neighbours (east/north/south/west keys), cobble
//!   wall (139) is not (placeholder cube). Snowy grass always
//!   resolves `snowy=false` (snow cover is not in meta).
//! * **AO corner-gating quirk skipped**: vanilla only consults the
//!   diagonal (corner) cell under specific conditions (a known
//!   off-by-one). v1 always consults it; replicate
//!   only after differential testing pins it down.
//! * **Partial side quads skip interpolation**: fluid side quads with
//!   sloped tops use flat per-quad lighting sampled at the owning
//!   cell; vanilla bilinearly interpolates. Skipped in v1.
//! * **Slab-at-zero flat-path quirk skipped**: vanilla drops a
//!   block's light sample in a specific slab-at-y==0 case. Not
//!   replicated in v1 (no slab shapes exist here yet).
//! * **Unloaded-neighbour => empty mesh NOT implemented**: vanilla
//!   refuses to mesh a section whose neighbour chunks are missing.
//!   Not in this file's dispatch scope and single-chunk tests mesh
//!   against stub worlds, so the caller owns readiness checks.
//!   TODO(central): gate `prepare_chunk` on the 3x3 neighbourhood if
//!   vanilla parity is wanted (`WorldAccess` defaults already return
//!   air/0 for unloaded chunks, so this never panics).
//! * **Grass tint is UNVERIFIED / not pixel-exact**: the signature has
//!   no colormap-pixel parameter, so [`grass_tint`] approximates the
//!   grass colormap texel `(1 - temp, 1 - rain * temp)` with a
//!   documented linear mix. Replace with a real lookup once the
//!   atlas layer exposes colormap pixels. Spruce/birch/water/swamp
//!   tints are the constants.
//! * **Fluid corner heights use a weighted mean** of the same-family
//!   fluid cells meeting at each corner, x10 weight at level 0 /
//!   falling (meta >= 8), dry cells ignored. Formula-faithful to the
//!   summary (deficit `(lvl + 1) / 9`, top -0.001, raw side
//!   heights inset 0.001, single-sided sides, lower-half V) but a
//!   simplification of vanilla's exact corner reduction; verify
//!   against differential screenshots before claiming parity.
//! * Leaves are never AO occluders in fancy mode (not opaque cubes);
//!   in fast mode they are opaque (see `is_opaque_cube_opts`).

use crate::atlas::AtlasIndex;
use crate::block_models::{BlockModelSet, BuiltQuad};
use crate::{GraphicsMode, Mesh, RenderLayer, RenderOpts, Vertex};
use mc189_core::{BiomeId, BlockId, BlockPos, BlockState, ChunkPos};
use mc189_world::{Chunk, WorldAccess};
use std::collections::HashMap;

// ---------------------------------------------------------------------------
// Section occlusion metadata
// ---------------------------------------------------------------------------

/// Number of section faces used by [`SectionOcclusion`]'s directional
/// visibility graph: `[-X, +X, -Y, +Y, -Z, +Z]`.
pub const VIS_FACE_COUNT: usize = 6;

/// All six face-direction bits set.
pub const VIS_ALL_FACES: u8 = 0b11_1111;

/// Offset of the neighbouring section across face `face` (see
/// [`VIS_FACE_COUNT`] for the face order).
#[inline]
pub fn vis_face_offset(face: usize) -> [i32; 3] {
    const OFFSETS: [[i32; 3]; VIS_FACE_COUNT] = [
        [-1, 0, 0],
        [1, 0, 0],
        [0, -1, 0],
        [0, 1, 0],
        [0, 0, -1],
        [0, 0, 1],
    ];
    OFFSETS[face]
}

/// The face a path exits the neighbour through when it crossed from
/// `face` on the other section: opposite faces are paired `0,1`,
/// `2,3`, `4,5`, so the opposite is `face ^ 1`.
#[inline]
pub fn vis_opposite_face(face: usize) -> usize {
    face ^ 1
}

fn section_bits_get(bits: &[u64; 64], index: usize) -> bool {
    (bits[index >> 6] >> (index & 63)) & 1 != 0
}

fn section_bits_set(bits: &mut [u64; 64], index: usize) {
    bits[index >> 6] |= 1u64 << (index & 63);
}

/// Per-section opaque occupancy plus its 6×6 directional visibility
/// matrix, computed at mesh time from the same opacity predicate the
/// mesher uses for face culling (`is_opaque_cube_opts`, including the
/// fast-vs-fancy leaves rule).
///
/// `occupancy` is a 4096-bit bitmap in `y * 256 + z * 16 + x` order.
/// `vis` packs one 6-bit row per entry face `from`: bit `from * 6 + to`
/// is set when an air cell on face `from` is connected through
/// non-opaque cells of this section to an air cell on face `to`
/// (rays can enter through `from` and leave through `to`). A fully
/// opaque section has `vis == 0`; an all-air section has every row
/// set. The renderer's occlusion flood uses these rows and treats a
/// reached section as visible even when its own `vis` is zero (an
/// opaque wall reached from open air is still the visible geometry).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SectionOcclusion {
    pub occupancy: [u64; 64],
    pub vis: u64,
}

impl SectionOcclusion {
    /// All-air section: no opaque cells and full face-to-face
    /// visibility.
    pub fn all_air() -> Self {
        Self {
            occupancy: [0u64; 64],
            vis: (1u64 << (VIS_FACE_COUNT * VIS_FACE_COUNT)) - 1,
        }
    }

    /// Build occupancy from a per-cell opacity predicate (local
    /// section coordinates `0..16` on each axis) and derive the
    /// directional visibility matrix by flood-filling each connected
    /// component of non-opaque cells once.
    pub fn from_opaque_mask(mut opaque: impl FnMut(u8, u8, u8) -> bool) -> Self {
        let mut occupancy = [0u64; 64];
        for y in 0..16u8 {
            for z in 0..16u8 {
                for x in 0..16u8 {
                    if opaque(x, y, z) {
                        let i = y as usize * 256 + z as usize * 16 + x as usize;
                        section_bits_set(&mut occupancy, i);
                    }
                }
            }
        }
        Self::from_occupancy(occupancy)
    }

    /// Derive the directional visibility matrix from an existing
    /// 4096-bit occupancy bitmap.
    pub fn from_occupancy(occupancy: [u64; 64]) -> Self {
        if occupancy == [0u64; 64] {
            return Self::all_air();
        }
        let mut visited = [0u64; 64];
        let mut queue: Vec<u16> = Vec::new();
        let mut vis = 0u64;
        for start in 0..4096usize {
            if section_bits_get(&occupancy, start) || section_bits_get(&visited, start) {
                continue;
            }
            queue.clear();
            queue.push(start as u16);
            section_bits_set(&mut visited, start);
            let mut touch = 0u8;
            let mut head = 0usize;
            while head < queue.len() {
                let cell = queue[head] as usize;
                head += 1;
                let x = cell & 15;
                let z = (cell >> 4) & 15;
                let y = (cell >> 8) & 15;
                if x == 0 {
                    touch |= 1 << 0;
                }
                if x == 15 {
                    touch |= 1 << 1;
                }
                if y == 0 {
                    touch |= 1 << 2;
                }
                if y == 15 {
                    touch |= 1 << 3;
                }
                if z == 0 {
                    touch |= 1 << 4;
                }
                if z == 15 {
                    touch |= 1 << 5;
                }
                // Six face neighbours inside the 16^3 grid.
                let deltas: [[i32; 3]; 6] = [
                    [-1, 0, 0],
                    [1, 0, 0],
                    [0, -1, 0],
                    [0, 1, 0],
                    [0, 0, -1],
                    [0, 0, 1],
                ];
                for delta in deltas {
                    let nx = x as i32 + delta[0];
                    let ny = y as i32 + delta[1];
                    let nz = z as i32 + delta[2];
                    if !(0..16).contains(&nx) || !(0..16).contains(&ny) || !(0..16).contains(&nz) {
                        continue;
                    }
                    let ni = (ny as usize) * 256 + (nz as usize) * 16 + nx as usize;
                    if !section_bits_get(&occupancy, ni) && !section_bits_get(&visited, ni) {
                        section_bits_set(&mut visited, ni);
                        queue.push(ni as u16);
                    }
                }
            }
            let mut faces = touch;
            while faces != 0 {
                let from = faces.trailing_zeros() as usize;
                faces &= faces - 1;
                vis |= (touch as u64) << (from * VIS_FACE_COUNT);
            }
        }
        Self { occupancy, vis }
    }

    /// Whether local cell `(x, y, z)` is opaque.
    pub fn opaque_at(&self, x: u8, y: u8, z: u8) -> bool {
        let i = y as usize * 256 + z as usize * 16 + x as usize;
        section_bits_get(&self.occupancy, i)
    }

    /// Union of the visibility rows of every incoming face bit in
    /// `incoming`: the set of exit faces reachable from any of them.
    pub fn exit_mask(&self, incoming: u8) -> u8 {
        let mut exits = 0u8;
        let mut faces = incoming & VIS_ALL_FACES;
        while faces != 0 {
            let from = faces.trailing_zeros() as usize;
            faces &= faces - 1;
            exits |= ((self.vis >> (from * VIS_FACE_COUNT)) & VIS_ALL_FACES as u64) as u8;
        }
        exits
    }
}

/// All layer buckets produced for one chunk by [`mesh_chunk`].
/// Each field is a `crate::Mesh` (world-space vertices). `occlusion`
/// carries section occlusion metadata for single-section meshes
/// (`None` for column concatenations and hand-built meshes); it is
/// side metadata and excluded from mesh equality.
#[derive(Debug, Clone, Default)]
pub struct MeshedChunk {
    pub solid: Mesh,
    pub cutout_mipped: Mesh,
    pub cutout: Mesh,
    pub translucent: Mesh,
    /// Occlusion metadata for a single-section mesh. `None` when the
    /// mesh covers a whole column or was not produced by a section
    /// entry point; the renderer treats `None` occupancy as unknown
    /// and fails open.
    pub occlusion: Option<SectionOcclusion>,
}

impl PartialEq for MeshedChunk {
    fn eq(&self, other: &Self) -> bool {
        self.solid == other.solid
            && self.cutout_mipped == other.cutout_mipped
            && self.cutout == other.cutout
            && self.translucent == other.translucent
    }
}

impl MeshedChunk {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.solid.is_empty()
            && self.cutout_mipped.is_empty()
            && self.cutout.is_empty()
            && self.translucent.is_empty()
    }

    pub fn layer(&self, layer: RenderLayer) -> &Mesh {
        match layer {
            RenderLayer::Solid => &self.solid,
            RenderLayer::CutoutMipped => &self.cutout_mipped,
            RenderLayer::Cutout => &self.cutout,
            RenderLayer::Translucent => &self.translucent,
            // Entity/Gui meshes are not produced by chunk meshing.
            RenderLayer::Entity | RenderLayer::Gui => &self.solid,
        }
    }

    pub fn layer_mut(&mut self, layer: RenderLayer) -> &mut Mesh {
        match layer {
            RenderLayer::Solid => &mut self.solid,
            RenderLayer::CutoutMipped => &mut self.cutout_mipped,
            RenderLayer::Cutout => &mut self.cutout,
            RenderLayer::Translucent => &mut self.translucent,
            RenderLayer::Entity | RenderLayer::Gui => &mut self.solid,
        }
    }

    pub fn quad_count(&self, layer: RenderLayer) -> usize {
        self.layer(layer).indices.len() / 6
    }

    pub fn total_quads(&self) -> usize {
        self.solid.indices.len() / 6
            + self.cutout_mipped.indices.len() / 6
            + self.cutout.indices.len() / 6
            + self.translucent.indices.len() / 6
    }

    /// Merge all buckets in painter's order into one `Mesh`
    /// (indices rebased). For backends that store a single mesh per
    /// chunk; loses per-layer GL state, so prefer per-layer upload.
    pub fn merged(&self) -> Mesh {
        let mut out = Mesh::empty();
        for layer in [
            RenderLayer::Solid,
            RenderLayer::CutoutMipped,
            RenderLayer::Cutout,
            RenderLayer::Translucent,
        ] {
            let m = self.layer(layer);
            let base = out.vertices.len() as u32;
            out.vertices.extend_from_slice(&m.vertices);
            out.indices.extend(m.indices.iter().map(|i| base + i));
        }
        out
    }
}

fn push_quad(mesh: &mut Mesh, verts: [Vertex; 4]) {
    let base = mesh.vertices.len() as u32;
    mesh.vertices.extend_from_slice(&verts);
    mesh.indices
        .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

// ---------------------------------------------------------------------------
// Owned world snapshot (worker-ready input)
// ---------------------------------------------------------------------------

/// Owned, copied copy of the block/light/biome data the mesher reads
/// for one meshed range, padded by one cell on every side.
///
/// The meshed range is `mesh_origin .. mesh_origin + mesh_size`
/// (world coordinates); the stored arrays cover
/// `origin = mesh_origin - 1` with `size = mesh_size + 2` on every
/// axis. Every neighbour sample the mesher makes (face neighbour,
/// AO side/corner cells, fluid corners, fence connections, biome
/// 3x3) stays within Chebyshev distance 1 of the meshed block, so
/// the padded arrays contain every value the live path would read
/// for those blocks. Reads outside the padded range return the
/// air/0/Ocean defaults instead of consulting a live world.
///
/// Indexing (row-major, x fastest):
/// `((ly * size[2]) + lz) * size[0] + lx` where
/// `l = world - origin`; biomes are indexed `lz * size[0] + lx`
/// (one raw byte per column, y-independent). `blocks`, `sky_light`
/// and `block_light` have `size[0] * size[1] * size[2]` entries;
/// light bytes are stored raw as read and clamped to 15 on use,
/// exactly as on the live path. Build one with
/// [`MesherSnapshot::capture_section`] /
/// [`MesherSnapshot::capture_column`] on the thread that owns the
/// live world, then hand it to [`mesh_section_snapshot`] from any
/// thread — the struct is owned plain data (`Vec`s of `Copy`
/// scalars) and needs no `WorldAccess`.
#[derive(Debug, Clone, PartialEq)]
pub struct MesherSnapshot {
    /// World coordinate of stored cell `[0, 0, 0]` (mesh origin - 1).
    pub origin: [i32; 3],
    /// Stored array dimensions (mesh size + 2 per axis).
    pub size: [usize; 3],
    /// World coordinate of the first meshed block.
    pub mesh_origin: [i32; 3],
    /// Number of meshed blocks per axis (16^3 for a section,
    /// 16x256x16 for a column).
    pub mesh_size: [usize; 3],
    pub blocks: Vec<BlockState>,
    /// Raw stored sky-light bytes (clamped to 15 on use).
    pub sky_light: Vec<u8>,
    /// Raw stored block-light bytes (clamped to 15 on use).
    pub block_light: Vec<u8>,
    /// Raw biome bytes (`BiomeId::get()`), `size[0] * size[2]` entries.
    pub biomes: Vec<i8>,
    /// Chunk columns covered by the padded range that were loaded in
    /// the live world at capture time (includes the meshed chunk).
    /// Mirrors `WorldAccess::is_chunk_loaded` so snapshot fluid-side
    /// emission matches the live path: a stored air cell in an
    /// unloaded neighbour is an unverified default, not known-dry.
    pub known_chunks: Vec<ChunkPos>,
}

/// A [`MesherSnapshot`] of one 16^3 section (see
/// [`MesherSnapshot::capture_section`]).
pub type SectionSnapshot = MesherSnapshot;
/// A [`MesherSnapshot`] of a whole 16x256x16 column (see
/// [`MesherSnapshot::capture_column`]).
pub type ColumnSnapshot = MesherSnapshot;

impl MesherSnapshot {
    /// Copy the padded neighbourhood of `mesh_origin .. + mesh_size`
    /// from the live world, using the same read rules as the live
    /// mesher: inside `chunk` (y in 0..256) blocks/biomes come from
    /// `chunk`, lights always from `nbrs`, everything else from
    /// `nbrs`. Capturing through these rules is what makes
    /// snapshot meshing bit-identical to live meshing.
    pub fn capture_range(
        chunk: &Chunk,
        nbrs: &dyn WorldAccess,
        mesh_origin: [i32; 3],
        mesh_size: [usize; 3],
    ) -> Self {
        let origin = [mesh_origin[0] - 1, mesh_origin[1] - 1, mesh_origin[2] - 1];
        let size = [mesh_size[0] + 2, mesh_size[1] + 2, mesh_size[2] + 2];
        let cells = size[0] * size[1] * size[2];
        let mut blocks = Vec::with_capacity(cells);
        let mut sky_light = Vec::with_capacity(cells);
        let mut block_light = Vec::with_capacity(cells);
        for ly in 0..size[1] {
            let wy = origin[1] + ly as i32;
            for lz in 0..size[2] {
                let wz = origin[2] + lz as i32;
                for lx in 0..size[0] {
                    let pos = BlockPos::new(origin[0] + lx as i32, wy, wz);
                    blocks.push(
                        if pos.chunk_pos() == chunk.pos && (0..256).contains(&pos.y) {
                            chunk.get((pos.x & 15) as u8, pos.y as u16, (pos.z & 15) as u8)
                        } else {
                            nbrs.block(pos)
                        },
                    );
                    sky_light.push(nbrs.sky_light(pos));
                    block_light.push(nbrs.block_light(pos));
                }
            }
        }
        let mut biomes = Vec::with_capacity(size[0] * size[2]);
        for lz in 0..size[2] {
            let wz = origin[2] + lz as i32;
            for lx in 0..size[0] {
                let wx = origin[0] + lx as i32;
                let cp = ChunkPos::new(wx >> 4, wz >> 4);
                let b = if cp == chunk.pos {
                    chunk.biome((wx & 15) as u8, (wz & 15) as u8)
                } else {
                    nbrs.biome(wx, wz)
                };
                biomes.push(b.get());
            }
        }
        let mut known_chunks = Vec::new();
        let (min_cx, max_cx) = (origin[0] >> 4, (origin[0] + size[0] as i32 - 1) >> 4);
        let (min_cz, max_cz) = (origin[2] >> 4, (origin[2] + size[2] as i32 - 1) >> 4);
        for cz in min_cz..=max_cz {
            for cx in min_cx..=max_cx {
                let cp = ChunkPos::new(cx, cz);
                if cp == chunk.pos || nbrs.is_chunk_loaded(cp) {
                    known_chunks.push(cp);
                }
            }
        }
        Self {
            origin,
            size,
            mesh_origin,
            mesh_size,
            blocks,
            sky_light,
            block_light,
            biomes,
            known_chunks,
        }
    }

    /// Snapshot of the single 16^3 section `section_y` (0..16) of
    /// `chunk`'s column.
    pub fn capture_section(chunk: &Chunk, nbrs: &dyn WorldAccess, section_y: u8) -> Self {
        Self::capture_range(
            chunk,
            nbrs,
            [chunk.pos.x * 16, section_y as i32 * 16, chunk.pos.z * 16],
            [16, 16, 16],
        )
    }

    /// Snapshot of the whole 16x256x16 column of `chunk`.
    pub fn capture_column(chunk: &Chunk, nbrs: &dyn WorldAccess) -> Self {
        Self::capture_range(
            chunk,
            nbrs,
            [chunk.pos.x * 16, 0, chunk.pos.z * 16],
            [16, 256, 16],
        )
    }

    fn cell_index(&self, pos: BlockPos) -> Option<usize> {
        let lx = pos.x - self.origin[0];
        let ly = pos.y - self.origin[1];
        let lz = pos.z - self.origin[2];
        if (0..self.size[0] as i32).contains(&lx)
            && (0..self.size[1] as i32).contains(&ly)
            && (0..self.size[2] as i32).contains(&lz)
        {
            Some(((ly as usize * self.size[2]) + lz as usize) * self.size[0] + lx as usize)
        } else {
            None
        }
    }

    /// Block at a world position; `AIR` outside the padded range.
    pub fn block_at(&self, pos: BlockPos) -> BlockState {
        match self.cell_index(pos) {
            Some(i) => self.blocks[i],
            None => BlockState::AIR,
        }
    }

    /// Raw stored sky light at a world position; 0 outside.
    pub fn sky_light_at(&self, pos: BlockPos) -> u8 {
        match self.cell_index(pos) {
            Some(i) => self.sky_light[i],
            None => 0,
        }
    }

    /// Raw stored block light at a world position; 0 outside.
    pub fn block_light_at(&self, pos: BlockPos) -> u8 {
        match self.cell_index(pos) {
            Some(i) => self.block_light[i],
            None => 0,
        }
    }

    /// Biome at a world column; Ocean (0) outside the padded range.
    pub fn biome_at(&self, x: i32, z: i32) -> BiomeId {
        let lx = x - self.origin[0];
        let lz = z - self.origin[2];
        if (0..self.size[0] as i32).contains(&lx) && (0..self.size[2] as i32).contains(&lz) {
            BiomeId(self.biomes[lz as usize * self.size[0] + lx as usize])
        } else {
            BiomeId(0)
        }
    }

    /// Chunk position of the meshed range, derived from
    /// `mesh_origin` (floor division by 16 per axis).
    pub fn chunk_pos(&self) -> ChunkPos {
        ChunkPos::new(self.mesh_origin[0] >> 4, self.mesh_origin[2] >> 4)
    }

    /// Whether the chunk column was loaded at capture time (see
    /// [`Self::known_chunks`]).
    pub fn is_chunk_known(&self, pos: ChunkPos) -> bool {
        self.known_chunks.contains(&pos)
    }

    /// Stored payload bytes: block states (`BlockState` is a packed
    /// `u16`) plus the sky-light, block-light and biome byte arrays.
    /// A column snapshot is 18x258x18 cells (334,692 bytes); a single
    /// section snapshot is 18^3 cells (23,652 bytes).
    pub fn byte_len(&self) -> usize {
        self.blocks.len() * core::mem::size_of::<BlockState>()
            + self.sky_light.len()
            + self.block_light.len()
            + self.biomes.len()
    }
}

// ---------------------------------------------------------------------------
// Faces and the placeholder cube model
// ---------------------------------------------------------------------------

/// Geometric face direction. In the placeholder cube the declared
/// `cullface` equals this direction (see module docs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FaceDir {
    Down,
    Up,
    North,
    South,
    West,
    East,
}

impl FaceDir {
    pub const ALL: [FaceDir; 6] = [
        FaceDir::Down,
        FaceDir::Up,
        FaceDir::North,
        FaceDir::South,
        FaceDir::West,
        FaceDir::East,
    ];

    /// Unit offset of the neighbouring cell in this direction.
    pub const fn offset(self) -> [i32; 3] {
        match self {
            FaceDir::Down => [0, -1, 0],
            FaceDir::Up => [0, 1, 0],
            FaceDir::North => [0, 0, -1],
            FaceDir::South => [0, 0, 1],
            FaceDir::West => [-1, 0, 0],
            FaceDir::East => [1, 0, 0],
        }
    }

    /// Axis index: 0 = x, 1 = y, 2 = z.
    pub const fn axis(self) -> usize {
        match self {
            FaceDir::West | FaceDir::East => 0,
            FaceDir::Down | FaceDir::Up => 1,
            FaceDir::North | FaceDir::South => 2,
        }
    }

    pub const fn normal(self) -> [f32; 3] {
        let o = self.offset();
        [o[0] as f32, o[1] as f32, o[2] as f32]
    }

    /// i8 normal for the frozen `Vertex` record.
    pub const fn normal_i8(self) -> [i8; 3] {
        let o = self.offset();
        [(o[0] * 127) as i8, (o[1] * 127) as i8, (o[2] * 127) as i8]
    }

    /// Directional face shade: down 0.5, up 1.0,
    /// north/south 0.8, east/west 0.6.
    pub const fn shade(self) -> f32 {
        match self {
            FaceDir::Down => 0.5,
            FaceDir::Up => 1.0,
            FaceDir::North | FaceDir::South => 0.8,
            FaceDir::West | FaceDir::East => 0.6,
        }
    }

    pub const fn is_horizontal(self) -> bool {
        matches!(
            self,
            FaceDir::North | FaceDir::South | FaceDir::West | FaceDir::East
        )
    }
}

/// One quad of a placeholder model, in unit-block space (0..=1).
/// `corners` are wound counter-clockwise seen from outside; `uvs`
/// pair with them, `uv.1` = 0 at the bottom of the face.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FaceTemplate {
    pub dir: FaceDir,
    pub corners: [[f32; 3]; 4],
    pub uvs: [[f32; 2]; 4],
}

/// Placeholder full-cube model: six geometric faces. Corner windings
/// were verified so triangles `(0,1,2) (0,2,3)` face outward.
pub const CUBE_FACES: [FaceTemplate; 6] = [
    FaceTemplate {
        dir: FaceDir::Down,
        corners: [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
        ],
        uvs: [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
    },
    FaceTemplate {
        dir: FaceDir::Up,
        corners: [
            [0.0, 1.0, 1.0],
            [1.0, 1.0, 1.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        ],
        uvs: [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
    },
    FaceTemplate {
        dir: FaceDir::North,
        corners: [
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
        ],
        uvs: [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
    },
    FaceTemplate {
        dir: FaceDir::South,
        corners: [
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
        ],
        uvs: [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
    },
    FaceTemplate {
        dir: FaceDir::West,
        corners: [
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0, 1.0, 1.0],
            [0.0, 1.0, 0.0],
        ],
        uvs: [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
    },
    FaceTemplate {
        dir: FaceDir::East,
        corners: [
            [1.0, 0.0, 1.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [1.0, 1.0, 1.0],
        ],
        uvs: [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
    },
];

/// Placeholder model resolution — the fallback used when no
/// `BlockModelSet` is supplied or a block fails to resolve against
/// it. Returns the full cube for cube-like blocks, and an empty
/// slice for fluids (handled by the fluid path) and for
/// [`is_non_cube_placeholder`] blocks.
pub fn cube_model(state: BlockState) -> &'static [FaceTemplate] {
    if state.is_air() || is_fluid(state) || is_non_cube_placeholder(state.id()) {
        return &[];
    }
    &CUBE_FACES
}

/// Block IDs whose real shape is not a full cube. With no model
/// resolving for them they emit nothing (the previous behaviour);
/// anything not listed and not a fluid is drawn as a placeholder
/// cube. Partial list of well-known 1.8.9 non-cubes.
pub fn is_non_cube_placeholder(id: BlockId) -> bool {
    matches!(
        id.get(),
        6 // sapling
        | 26 // bed
        | 27 | 28 // rails
        | 31 // tall grass
        | 37 | 38 // flowers
        | 39 | 40 // mushrooms
        | 44 // slab
        | 50 // torch
        | 53 // oak stairs
        | 55 // redstone wire
        | 59 // wheat
        | 63 | 68 // signs
        | 64 | 71 // doors
        | 65 // ladder
        | 66 // rail
        | 67 // cobblestone stairs
        | 69 // lever
        | 70 | 72 // pressure plates
        | 75 | 76 | 77 // repeaters / comparator
        | 78 // snow layer
        | 83 // sugar cane
        | 85 // fence
        | 90 // tripwire
        | 92 // cake
        | 93 | 94 // comparator / repeater
        | 96 // trapdoor
        | 104 // pumpkin stem
        | 105 // melon stem
        | 106 // vines
        | 107 | 108 // fence gates
        | 111 // lily pad
        | 118 // cauldron
        | 126 // slab
        | 141 // carrots
        | 142 // potatoes
        | 144 // skull
        | 145 // anvil
        | 146 // trapped chest (chest shape)
        | 147 | 148 // weighted pressure plates
        | 149 | 150 // redstone comparators
        | 167 // iron trapdoor
        | 171 // carpet
        | 175 // sunflower / double plant
        | 166 // barrier (invisible in vanilla, no texture)
        | 176 | 177 // standing / wall banner
        | 178 // daylight detector (inverted)
        | 193 | 194 | 195 | 196 | 197 // wood door blocks
    )
}

// ---------------------------------------------------------------------------
// Sprite names (stub table) and UV conversion
// ---------------------------------------------------------------------------

/// Stub sprite-key table (TODO(registry): keys come from model
/// texture variables once models land). Keys use the `atlas.rs`
/// naming (`"blocks/<relative path without .png>"`); unknown keys
/// fall back to the atlas `missingno` sprite via
/// [`AtlasIndex::uv_rect`]. Face-dependent only where vanilla
/// models differ per face (grass, logs, bookshelf); wood-type
/// variants key off meta.
///
/// Names were diffed against the real 1.8.9 file list under
/// `local-assets/vanilla-1.8.9/assets/minecraft/textures/blocks/`
/// (see the `texture_names_exist_in_vanilla_189_blocks` test):
/// several era names do not exist as files (`wool_white`,
/// `mossy_cobblestone`, `packed_ice`, `note_block`, ...) and are
/// mapped to the actual 1.8.9 files (`wool_colored_white`,
/// `cobblestone_mossy`, `ice_packed`, `noteblock`, ...). The
/// ender chest (130) intentionally falls back to `missingno`:
/// its texture is `entity/chest/ender.png`, and the atlas only
/// collects `blocks/` + `items/` sprites (plus chests are
/// entity-rendered, not cubes), so no `blocks/...` name can
/// resolve until the atlas/registry join lands.
pub fn texture_name_for(state: BlockState, dir: FaceDir) -> &'static str {
    let id = state.id().get();
    let meta = state.meta();
    match id {
        1 => match meta & 7 {
            1 => "blocks/stone_granite",
            2 => "blocks/stone_granite_smooth",
            3 => "blocks/stone_diorite",
            4 => "blocks/stone_diorite_smooth",
            5 => "blocks/stone_andesite",
            6 => "blocks/stone_andesite_smooth",
            _ => "blocks/stone",
        },
        2 => match dir {
            FaceDir::Up => "blocks/grass_top",
            FaceDir::Down => "blocks/dirt",
            _ => "blocks/grass_side",
        },
        3 => match (meta, dir) {
            (2, FaceDir::Up) => "blocks/dirt_podzol_top",
            (2, FaceDir::Down) => "blocks/dirt",
            (2, _) => "blocks/dirt_podzol_side",
            (1, _) => "blocks/coarse_dirt",
            _ => "blocks/dirt",
        },
        4 => "blocks/cobblestone",
        5 => match meta & 7 {
            1 => "blocks/planks_spruce",
            2 => "blocks/planks_birch",
            3 => "blocks/planks_jungle",
            4 => "blocks/planks_acacia",
            5 => "blocks/planks_big_oak",
            _ => "blocks/planks_oak",
        },
        7 => "blocks/bedrock",
        8 => {
            if meta == 0 {
                "blocks/water_still"
            } else {
                "blocks/water_flow"
            }
        }
        9 => "blocks/water_flow",
        10 => {
            if meta == 0 {
                "blocks/lava_still"
            } else {
                "blocks/lava_flow"
            }
        }
        11 => "blocks/lava_flow",
        12 => {
            if meta & 1 != 0 {
                "blocks/red_sand"
            } else {
                "blocks/sand"
            }
        }
        13 => "blocks/gravel",
        14 => "blocks/gold_ore",
        15 => "blocks/iron_ore",
        16 => "blocks/coal_ore",
        17 => match (meta & 3, dir) {
            (1, FaceDir::Up) | (1, FaceDir::Down) => "blocks/log_spruce_top",
            (2, FaceDir::Up) | (2, FaceDir::Down) => "blocks/log_birch_top",
            (3, FaceDir::Up) | (3, FaceDir::Down) => "blocks/log_jungle_top",
            (_, FaceDir::Up) | (_, FaceDir::Down) => "blocks/log_oak_top",
            (1, _) => "blocks/log_spruce",
            (2, _) => "blocks/log_birch",
            (3, _) => "blocks/log_jungle",
            _ => "blocks/log_oak",
        },
        18 => match meta & 3 {
            1 => "blocks/leaves_spruce",
            2 => "blocks/leaves_birch",
            3 => "blocks/leaves_jungle",
            _ => "blocks/leaves_oak",
        },
        19 => {
            if meta & 1 != 0 {
                "blocks/sponge_wet"
            } else {
                "blocks/sponge"
            }
        }
        20 => "blocks/glass",
        21 => "blocks/lapis_ore",
        22 => "blocks/lapis_block",
        23 => "blocks/dispenser_front_horizontal",
        24 => match (meta & 3, dir) {
            (1, _) => "blocks/sandstone_carved",
            (2, _) => "blocks/sandstone_smooth",
            (_, FaceDir::Up) => "blocks/sandstone_top",
            (_, FaceDir::Down) => "blocks/sandstone_bottom",
            _ => "blocks/sandstone_normal",
        },
        25 => "blocks/noteblock",
        29 => "blocks/piston_side",
        30 => "blocks/web",
        33 => "blocks/piston_side",
        35 => match meta & 15 {
            0 => "blocks/wool_colored_white",
            1 => "blocks/wool_colored_orange",
            2 => "blocks/wool_colored_magenta",
            3 => "blocks/wool_colored_light_blue",
            4 => "blocks/wool_colored_yellow",
            5 => "blocks/wool_colored_lime",
            6 => "blocks/wool_colored_pink",
            7 => "blocks/wool_colored_gray",
            8 => "blocks/wool_colored_silver",
            9 => "blocks/wool_colored_cyan",
            10 => "blocks/wool_colored_purple",
            11 => "blocks/wool_colored_blue",
            12 => "blocks/wool_colored_brown",
            13 => "blocks/wool_colored_green",
            14 => "blocks/wool_colored_red",
            _ => "blocks/wool_colored_black",
        },
        41 => "blocks/gold_block",
        42 => "blocks/iron_block",
        45 => "blocks/brick",
        47 => match dir {
            FaceDir::Up | FaceDir::Down => "blocks/planks_oak",
            _ => "blocks/bookshelf",
        },
        48 => "blocks/cobblestone_mossy",
        49 => "blocks/obsidian",
        52 => "blocks/mob_spawner",
        56 => "blocks/diamond_ore",
        57 => "blocks/diamond_block",
        61 => match dir {
            FaceDir::North => "blocks/furnace_front_off",
            FaceDir::Up | FaceDir::Down => "blocks/furnace_top",
            _ => "blocks/furnace_side",
        },
        62 => match dir {
            FaceDir::North => "blocks/furnace_front_on",
            FaceDir::Up | FaceDir::Down => "blocks/furnace_top",
            _ => "blocks/furnace_side",
        },
        73 | 74 => "blocks/redstone_ore",
        79 => "blocks/ice",
        80 => "blocks/snow",
        82 => "blocks/clay",
        84 => match dir {
            FaceDir::Up => "blocks/jukebox_top",
            _ => "blocks/jukebox_side",
        },
        86 => match dir {
            FaceDir::North => "blocks/pumpkin_face_off",
            FaceDir::Up => "blocks/pumpkin_top",
            _ => "blocks/pumpkin_side",
        },
        87 => "blocks/netherrack",
        88 => "blocks/soul_sand",
        89 => "blocks/glowstone",
        91 => match dir {
            FaceDir::North => "blocks/pumpkin_face_on",
            FaceDir::Up => "blocks/pumpkin_top",
            _ => "blocks/pumpkin_side",
        },
        95 | 102 => match meta & 15 {
            // 95 = stained glass, 102 = stained glass pane (pane
            // texture per `glass_<color>_pane_*` models); both use
            // the `glass_<color>` files in 1.8.9. Previously 95
            // always drew plain `glass` and 102 the nonexistent
            // `glass_tint`.
            0 => "blocks/glass_white",
            1 => "blocks/glass_orange",
            2 => "blocks/glass_magenta",
            3 => "blocks/glass_light_blue",
            4 => "blocks/glass_yellow",
            5 => "blocks/glass_lime",
            6 => "blocks/glass_pink",
            7 => "blocks/glass_gray",
            8 => "blocks/glass_silver",
            9 => "blocks/glass_cyan",
            10 => "blocks/glass_purple",
            11 => "blocks/glass_blue",
            12 => "blocks/glass_brown",
            13 => "blocks/glass_green",
            14 => "blocks/glass_red",
            _ => "blocks/glass_black",
        },
        98 => match meta & 3 {
            1 => "blocks/stonebrick_mossy",
            2 => "blocks/stonebrick_cracked",
            3 => "blocks/stonebrick_carved",
            _ => "blocks/stonebrick",
        },
        103 => match dir {
            FaceDir::Up | FaceDir::Down => "blocks/melon_top",
            _ => "blocks/melon_side",
        },
        110 => match dir {
            FaceDir::Up => "blocks/mycelium_top",
            _ => "blocks/mycelium_side",
        },
        112 => "blocks/nether_brick",
        121 => "blocks/end_stone",
        122 => "blocks/dragon_egg",
        123 => "blocks/redstone_lamp_off",
        124 => "blocks/redstone_lamp_on",
        129 => "blocks/emerald_ore",
        // Ender chest texture is entity/chest/ender.png (entity-
        // rendered chest, not a blocks/ sprite the atlas collects);
        // intentional missingno until atlas/registry join (see docs).
        130 => "missingno",
        133 => "blocks/emerald_block",
        152 => "blocks/redstone_block",
        153 => "blocks/quartz_ore",
        155 => match (meta & 3, dir) {
            (1, FaceDir::Up) | (1, FaceDir::Down) => "blocks/quartz_block_chiseled_top",
            (1, _) => "blocks/quartz_block_chiseled",
            (2, FaceDir::Up) | (2, FaceDir::Down) => "blocks/quartz_block_lines_top",
            (2, _) => "blocks/quartz_block_lines",
            (_, FaceDir::Up) => "blocks/quartz_block_top",
            (_, FaceDir::Down) => "blocks/quartz_block_bottom",
            _ => "blocks/quartz_block_side",
        },
        168 => match meta & 3 {
            1 => "blocks/prismarine_bricks",
            2 => "blocks/prismarine_dark",
            _ => "blocks/prismarine_rough",
        },
        169 => "blocks/sea_lantern",
        172 => match meta & 15 {
            0 => "blocks/hardened_clay",
            1 => "blocks/hardened_clay_stained_orange",
            2 => "blocks/hardened_clay_stained_magenta",
            3 => "blocks/hardened_clay_stained_light_blue",
            4 => "blocks/hardened_clay_stained_yellow",
            5 => "blocks/hardened_clay_stained_lime",
            6 => "blocks/hardened_clay_stained_pink",
            7 => "blocks/hardened_clay_stained_gray",
            8 => "blocks/hardened_clay_stained_silver",
            9 => "blocks/hardened_clay_stained_cyan",
            10 => "blocks/hardened_clay_stained_purple",
            11 => "blocks/hardened_clay_stained_blue",
            12 => "blocks/hardened_clay_stained_brown",
            13 => "blocks/hardened_clay_stained_green",
            14 => "blocks/hardened_clay_stained_red",
            _ => "blocks/hardened_clay_stained_black",
        },
        173 => "blocks/coal_block",
        174 => "blocks/ice_packed",
        179 => match (meta & 3, dir) {
            (1, _) => "blocks/red_sandstone_carved",
            (2, _) => "blocks/red_sandstone_smooth",
            (_, FaceDir::Up) => "blocks/red_sandstone_top",
            (_, FaceDir::Down) => "blocks/red_sandstone_bottom",
            _ => "blocks/red_sandstone_normal",
        },
        6 => match meta & 7 {
            1 => "blocks/sapling_spruce",
            2 => "blocks/sapling_birch",
            3 => "blocks/sapling_jungle",
            4 => "blocks/sapling_roofed_oak",
            5 => "blocks/sapling_acacia",
            _ => "blocks/sapling_oak",
        },
        158 => match dir {
            FaceDir::North => "blocks/dropper_front_vertical",
            _ => "blocks/dropper_front_horizontal",
        },
        32 => "blocks/deadbush",
        34 => "blocks/piston_top_normal",
        36 => "blocks/piston_side",
        37 => "blocks/flower_dandelion",
        38 => match meta {
            1 => "blocks/flower_blue_orchid",
            2 => "blocks/flower_allium",
            3 => "blocks/flower_houstonia",
            4 => "blocks/flower_tulip_red",
            5 => "blocks/flower_tulip_orange",
            6 => "blocks/flower_tulip_white",
            7 => "blocks/flower_tulip_pink",
            8 => "blocks/flower_oxeye_daisy",
            _ => "blocks/flower_rose",
        },
        39 => "blocks/mushroom_brown",
        40 => "blocks/mushroom_red",
        46 => match dir {
            FaceDir::Up => "blocks/tnt_top",
            FaceDir::Down => "blocks/tnt_bottom",
            _ => "blocks/tnt_side",
        },
        51 => "blocks/fire_layer_0",
        55 => "blocks/redstone_dust_cross",
        58 => match dir {
            FaceDir::Up => "blocks/crafting_table_top",
            FaceDir::North => "blocks/crafting_table_front",
            _ => "blocks/crafting_table_side",
        },
        59 => match meta & 7 {
            1 => "blocks/wheat_stage_1",
            2 => "blocks/wheat_stage_2",
            3 => "blocks/wheat_stage_3",
            4 => "blocks/wheat_stage_4",
            5 => "blocks/wheat_stage_5",
            6 => "blocks/wheat_stage_6",
            7 => "blocks/wheat_stage_7",
            _ => "blocks/wheat_stage_0",
        },
        60 => {
            if meta & 1 != 0 {
                "blocks/farmland_wet"
            } else {
                "blocks/farmland_dry"
            }
        }
        65 => "blocks/ladder",
        66 => "blocks/rail_normal",
        69 => "blocks/lever",
        70 => "blocks/stone",
        72 => "blocks/planks_oak",
        75 => "blocks/redstone_torch_off",
        76 => "blocks/redstone_torch_on",
        77 => "blocks/stone",
        81 => match dir {
            FaceDir::Up => "blocks/cactus_top",
            FaceDir::Down => "blocks/cactus_bottom",
            _ => "blocks/cactus_side",
        },
        83 => "blocks/reeds",
        90 => "blocks/portal",
        92 => match dir {
            FaceDir::Up => "blocks/cake_top",
            FaceDir::Down => "blocks/cake_bottom",
            _ => "blocks/cake_side",
        },
        93 => "blocks/repeater_off",
        94 => "blocks/repeater_on",
        96 => "blocks/trapdoor",
        97 => match meta & 7 {
            1 => "blocks/cobblestone",
            2 => "blocks/stonebrick",
            3 => "blocks/cobblestone_mossy",
            4 => "blocks/brick",
            5 => "blocks/brick",
            _ => "blocks/stone",
        },
        99 => match dir {
            FaceDir::Up => "blocks/mushroom_block_skin_brown",
            FaceDir::Down => "blocks/mushroom_block_skin_stem",
            _ => "blocks/mushroom_block_skin_brown",
        },
        100 => match dir {
            FaceDir::Up => "blocks/mushroom_block_skin_red",
            FaceDir::Down => "blocks/mushroom_block_skin_stem",
            _ => "blocks/mushroom_block_skin_red",
        },
        101 => "blocks/iron_bars",
        104 => "blocks/pumpkin_stem_disconnected",
        105 => "blocks/melon_stem_disconnected",
        106 => "blocks/vine",
        107 => "blocks/planks_oak",
        111 => "blocks/waterlily",
        113 => "blocks/nether_brick",
        115 => match meta & 3 {
            1 => "blocks/nether_wart_stage_1",
            2 => "blocks/nether_wart_stage_2",
            _ => "blocks/nether_wart_stage_0",
        },
        116 => match dir {
            FaceDir::Up => "blocks/enchanting_table_top",
            FaceDir::Down => "blocks/enchanting_table_bottom",
            _ => "blocks/enchanting_table_side",
        },
        117 => "blocks/brewing_stand",
        118 => match dir {
            FaceDir::Up => "blocks/cauldron_top",
            FaceDir::Down => "blocks/cauldron_bottom",
            _ => "blocks/cauldron_side",
        },
        119 => "blocks/portal",
        120 => match dir {
            FaceDir::Up => "blocks/endframe_top",
            _ => "blocks/endframe_side",
        },
        127 => match (meta >> 2) & 3 {
            1 => "blocks/cocoa_stage_1",
            2 => "blocks/cocoa_stage_2",
            _ => "blocks/cocoa_stage_0",
        },
        131 => "blocks/trip_wire_source",
        132 => "blocks/trip_wire",
        137 => "blocks/command_block",
        138 => "blocks/beacon",
        139 => {
            if meta & 2 != 0 {
                "blocks/cobblestone_mossy"
            } else {
                "blocks/cobblestone"
            }
        }
        140 => "blocks/flower_pot",
        141 => match meta & 7 {
            1 => "blocks/carrots_stage_1",
            2 => "blocks/carrots_stage_2",
            3 => "blocks/carrots_stage_3",
            4 => "blocks/carrots_stage_3",
            5 => "blocks/carrots_stage_3",
            6 => "blocks/carrots_stage_3",
            7 => "blocks/carrots_stage_3",
            _ => "blocks/carrots_stage_0",
        },
        142 => match meta & 7 {
            1 => "blocks/potatoes_stage_1",
            2 => "blocks/potatoes_stage_2",
            3 => "blocks/potatoes_stage_3",
            4 => "blocks/potatoes_stage_3",
            5 => "blocks/potatoes_stage_3",
            6 => "blocks/potatoes_stage_3",
            7 => "blocks/potatoes_stage_3",
            _ => "blocks/potatoes_stage_0",
        },
        143 => "blocks/planks_oak",
        145 => match dir {
            FaceDir::Up => match (meta >> 1) & 3 {
                1 => "blocks/anvil_top_damaged_1",
                2 => "blocks/anvil_top_damaged_2",
                _ => "blocks/anvil_top_damaged_0",
            },
            _ => "blocks/anvil_base",
        },
        147 => "blocks/gold_block",
        148 => "blocks/iron_block",
        149 => "blocks/comparator_off",
        150 => "blocks/comparator_on",
        151 => match dir {
            FaceDir::Up | FaceDir::Down => "blocks/daylight_detector_top",
            _ => "blocks/daylight_detector_side",
        },
        154 => "blocks/hopper_outside",
        157 => "blocks/rail_activator",
        159 => match meta & 15 {
            0 => "blocks/hardened_clay",
            1 => "blocks/hardened_clay_stained_orange",
            2 => "blocks/hardened_clay_stained_magenta",
            3 => "blocks/hardened_clay_stained_light_blue",
            4 => "blocks/hardened_clay_stained_yellow",
            5 => "blocks/hardened_clay_stained_lime",
            6 => "blocks/hardened_clay_stained_pink",
            7 => "blocks/hardened_clay_stained_gray",
            8 => "blocks/hardened_clay_stained_silver",
            9 => "blocks/hardened_clay_stained_cyan",
            10 => "blocks/hardened_clay_stained_purple",
            11 => "blocks/hardened_clay_stained_blue",
            12 => "blocks/hardened_clay_stained_brown",
            13 => "blocks/hardened_clay_stained_green",
            14 => "blocks/hardened_clay_stained_red",
            _ => "blocks/hardened_clay_stained_black",
        },
        160 => match meta & 15 {
            0 => "blocks/glass_white",
            1 => "blocks/glass_orange",
            2 => "blocks/glass_magenta",
            3 => "blocks/glass_light_blue",
            4 => "blocks/glass_yellow",
            5 => "blocks/glass_lime",
            6 => "blocks/glass_pink",
            7 => "blocks/glass_gray",
            8 => "blocks/glass_silver",
            9 => "blocks/glass_cyan",
            10 => "blocks/glass_purple",
            11 => "blocks/glass_blue",
            12 => "blocks/glass_brown",
            13 => "blocks/glass_green",
            14 => "blocks/glass_red",
            _ => "blocks/glass_black",
        },
        161 => {
            if meta & 1 != 0 {
                "blocks/leaves_big_oak"
            } else {
                "blocks/leaves_acacia"
            }
        }
        162 => match (meta & 1, dir) {
            (1, FaceDir::Up) | (1, FaceDir::Down) => "blocks/log_big_oak_top",
            (1, _) => "blocks/log_big_oak",
            (_, FaceDir::Up) | (_, FaceDir::Down) => "blocks/log_acacia_top",
            _ => "blocks/log_acacia",
        },
        165 => "blocks/slime",
        167 => "blocks/iron_trapdoor",
        170 => match dir {
            FaceDir::Up | FaceDir::Down => "blocks/hay_block_top",
            _ => "blocks/hay_block_side",
        },
        171 => match meta & 15 {
            0 => "blocks/wool_colored_white",
            1 => "blocks/wool_colored_orange",
            2 => "blocks/wool_colored_magenta",
            3 => "blocks/wool_colored_light_blue",
            4 => "blocks/wool_colored_yellow",
            5 => "blocks/wool_colored_lime",
            6 => "blocks/wool_colored_pink",
            7 => "blocks/wool_colored_gray",
            8 => "blocks/wool_colored_silver",
            9 => "blocks/wool_colored_cyan",
            10 => "blocks/wool_colored_purple",
            11 => "blocks/wool_colored_blue",
            12 => "blocks/wool_colored_brown",
            13 => "blocks/wool_colored_green",
            14 => "blocks/wool_colored_red",
            _ => "blocks/wool_colored_black",
        },
        175 => match meta & 7 {
            1 => "blocks/double_plant_syringa_bottom",
            2 => "blocks/double_plant_grass_bottom",
            3 => "blocks/double_plant_fern_bottom",
            4 => "blocks/double_plant_rose_bottom",
            5 => "blocks/double_plant_paeonia_bottom",
            _ => "blocks/double_plant_sunflower_bottom",
        },
        178 => match dir {
            FaceDir::Up | FaceDir::Down => "blocks/daylight_detector_inverted_top",
            _ => "blocks/daylight_detector_side",
        },
        43 => match meta & 7 {
            1 => "blocks/sandstone_top",
            2 => "blocks/planks_oak",
            3 => "blocks/cobblestone",
            4 => "blocks/brick",
            5 => "blocks/stonebrick",
            6 => "blocks/nether_brick",
            7 => "blocks/quartz_block_top",
            _ => "blocks/stone_slab_top",
        },
        125 => match meta & 7 {
            1 => "blocks/planks_spruce",
            2 => "blocks/planks_birch",
            3 => "blocks/planks_jungle",
            4 => "blocks/planks_acacia",
            5 => "blocks/planks_big_oak",
            _ => "blocks/planks_oak",
        },
        181 | 182 => "blocks/red_sandstone_normal",
        183 => "blocks/planks_spruce",
        184 => "blocks/planks_birch",
        185 => "blocks/planks_jungle",
        186 => "blocks/planks_big_oak",
        187 => "blocks/planks_acacia",
        193 => "blocks/door_spruce_lower",
        194 => "blocks/door_birch_lower",
        195 => "blocks/door_jungle_lower",
        196 => "blocks/door_acacia_lower",
        197 => "blocks/door_dark_oak_lower",
        64 => "blocks/door_wood_lower",
        71 => "blocks/door_iron_lower",
        // Remaining ids (placeholder/particle sampling): entity-rendered
        // blocks fall back to their closest block-atlas texture.
        26 => "blocks/bed_feet_side",
        27 => "blocks/rail_golden_powered",
        28 => "blocks/rail_detector",
        31 => match meta & 1 {
            1 => "blocks/fern",
            _ => "blocks/tallgrass",
        },
        44 => match meta & 7 {
            1 => "blocks/sandstone_normal",
            2 => "blocks/cobblestone",
            3 => "blocks/brick",
            4 => "blocks/stonebrick",
            5 => "blocks/nether_brick",
            6 => "blocks/quartz_block_side",
            7 => "blocks/stone",
            _ => "blocks/stone_slab_side",
        },
        50 => "blocks/torch_on",
        53 => "blocks/planks_oak",
        54 => "blocks/planks_oak",
        63 => "blocks/planks_oak",
        67 => "blocks/cobblestone",
        68 => "blocks/planks_oak",
        78 => "blocks/snow",
        85 => "blocks/planks_oak",
        108 => "blocks/brick",
        109 => "blocks/stonebrick",
        114 => "blocks/cake_side",
        126 => match meta & 7 {
            1 => "blocks/planks_spruce",
            2 => "blocks/planks_birch",
            3 => "blocks/planks_jungle",
            4 => "blocks/planks_acacia",
            5 => "blocks/planks_big_oak",
            _ => "blocks/planks_oak",
        },
        128 => "blocks/sandstone_normal",
        134 => "blocks/planks_spruce",
        135 => "blocks/planks_birch",
        136 => "blocks/planks_jungle",
        144 => "blocks/stone",
        146 => "blocks/planks_oak",
        156 => "blocks/quartz_block_side",
        163 => "blocks/planks_acacia",
        164 => "blocks/planks_big_oak",
        176 | 177 => "blocks/wool_colored_red",
        180 => "blocks/red_sandstone_normal",
        188 => "blocks/planks_spruce",
        189 => "blocks/planks_birch",
        190 => "blocks/planks_jungle",
        191 => "blocks/planks_big_oak",
        192 => "blocks/planks_acacia",
        _ => "missingno",
    }
}

fn norm_u16(x: f32) -> u16 {
    (x.clamp(0.0, 1.0) * 65535.0).round() as u16
}

/// Atlas UVs for one quad corner, in the frozen `Vertex.uv` encoding.
/// `cu`, `cv` are unit-quad coords with `cv` = 0 at the sprite bottom.
/// `AtlasIndex::uv_rect` returns pixel-space `[u0, v0, u1, v1]` with
/// v0 at the sprite's top edge (image y grows downward); the glow
/// backend flips the image on upload, so GL v=1 is the sprite top:
/// `v_gl = 1 - v_pixel`.
///
/// The rect is resolved once per face/quad/block (see the per-block
/// texture cache in the mesher core) and reused for all four corners
/// via [`sprite_uv_rect`] below; the rect depends only on the
/// texture name, never on the corner, so resolving it once per
/// face/quad/block and reusing the float arithmetic per corner
/// is identical to resolving it per corner.
fn sprite_uv_rect(rect: [f32; 4], cu: f32, cv: f32) -> [u16; 2] {
    let [u0, v0, u1, v1] = rect;
    let u = u0 + cu * (u1 - u0);
    let v_pixel = v1 - cv * (v1 - v0);
    let v_gl = 1.0 - v_pixel;
    [norm_u16(u), norm_u16(v_gl)]
}

fn color8(tint: [f32; 3], factor: f32) -> [u8; 4] {
    let c = |t: f32| (t.clamp(0.0, 1.0) * factor.clamp(0.0, 1.0) * 255.0).round() as u8;
    [c(tint[0]), c(tint[1]), c(tint[2]), 255]
}

/// Vertex alpha for water quads: `0.82 x 255 = 209`. Vanilla draws
/// water in the translucent layer with an effective alpha of ~0.56
/// (the `water_still` texture's own mean alpha is 0.703), measured
/// from the original 1.8.9 water plateau `(85,107,244)` over the
/// fogged deep floor. Hard-coded 255 left water at ~0.686 effective
/// and the plateau at `(64,87,230)` (cycle2-sky-live §S2). Only the
/// top-surface plateau is measured; the same layer alpha is applied
/// to every water face. Lava stays opaque.
pub const WATER_VERTEX_ALPHA: u8 = 209;

// ---------------------------------------------------------------------------
// Opacity / layers (local placeholders until registry lands)
// ---------------------------------------------------------------------------

pub fn is_fluid(state: BlockState) -> bool {
    matches!(state.id().get(), 8..=11)
}

/// Same fluid family: water {8, 9}, lava {10, 11}.
fn fluid_family(id: u8) -> Option<u8> {
    match id {
        8 | 9 => Some(8),
        10 | 11 => Some(10),
        _ => None,
    }
}

fn is_glass_family(id: u8) -> bool {
    matches!(id, 20 | 95 | 102 | 160)
}

fn fancy(opts: &RenderOpts) -> bool {
    opts.graphics == GraphicsMode::Fancy
}

/// Whether `state` hides neighbouring cube faces (vanilla
/// "is opaque cube" test, simplified to a local table).
///
/// Exceptions: air, fluids, glass family, ice and leaves are not
/// opaque; known non-cube placeholders are not opaque; everything
/// else (including unknown/modded IDs) defaults to opaque until the
/// registry table replaces this function. Fast-mode leaves are
/// handled by [`is_opaque_cube_opts`], not here.
pub fn is_opaque_cube(state: BlockState) -> bool {
    let id = state.id().get();
    if id == 0 || is_fluid(state) || is_glass_family(id) {
        return false;
    }
    match id {
        18 => false,  // leaves (fancy-mode opacity)
        79 => false,  // ice
        101 => false, // iron bars (thin model, not an opaque cube)
        _ => !is_non_cube_placeholder(state.id()),
    }
}

fn is_opaque_cube_opts(state: BlockState, opts: &RenderOpts) -> bool {
    // Fast graphics: leaves become solid opaque cubes.
    if state.id().get() == 18 && !fancy(opts) {
        return true;
    }
    is_opaque_cube(state)
}

/// Render-layer assignment (local table; registry will own this).
/// Returns the mesher's four chunk layers only.
pub fn render_layer_for(state: BlockState, opts: &RenderOpts) -> RenderLayer {
    match state.id().get() {
        8..=11 => RenderLayer::Translucent, // fluids (lava layer: TODO verify vs oracle)
        18 => {
            if fancy(opts) {
                RenderLayer::Cutout
            } else {
                RenderLayer::Solid
            }
        }
        20 | 95 | 102 | 160 => RenderLayer::Cutout, // glass family (incl. stained pane)
        79 => RenderLayer::Translucent,             // ice
        165 => RenderLayer::Translucent,            // slime block
        _ => RenderLayer::Solid,
    }
}

/// Face-cull test between `current` and its neighbour in `dir`.
/// Simplified geometric bucket logic (see module docs on cullface):
/// cull iff the neighbour hides the face — opaque-cube neighbour, or
/// same-type glass/ice, or leaf-leaf in fancy mode.
fn should_cull(current: BlockState, neighbour: BlockState, opts: &RenderOpts) -> bool {
    if neighbour.is_air() {
        return false;
    }
    let (cid, nid) = (current.id().get(), neighbour.id().get());
    if is_glass_family(cid) && is_glass_family(nid) {
        return true;
    }
    if cid == 79 && nid == 79 {
        return true; // ice-ice
    }
    if cid == 18 && nid == 18 && fancy(opts) {
        return true; // leaves fancy-only cull
    }
    is_opaque_cube_opts(neighbour, opts)
}

// ---------------------------------------------------------------------------
// Biome temperature/rainfall and tints
// ---------------------------------------------------------------------------
//
// `WorldAccess` has no biome temperature/rainfall API, so this is a
// local match on the raw biome byte (1.8.9 IDs, corrected
// table). Mutated biomes (raw >= 128) recurse into their parent
// (raw - 128). Unknown IDs fall back to Plains (0.8, 0.4). Values are
// approximate vanilla biome constants for tinting only; the registry
// will own the authoritative table.

/// `(temperature, rainfall)` for a raw stored biome byte.
pub fn biome_temp_rain(raw: u8) -> (f32, f32) {
    if raw >= 128 {
        return biome_temp_rain(raw - 128);
    }
    match raw {
        0 => (0.5, 0.5),   // Ocean
        1 => (0.8, 0.4),   // Plains
        2 => (2.0, 0.0),   // Desert
        3 => (0.2, 0.3),   // Extreme Hills
        4 => (0.7, 0.8),   // Forest
        5 => (0.25, 0.8),  // Taiga
        6 => (0.8, 0.9),   // Swamp
        7 => (0.5, 0.5),   // River
        8 => (2.0, 0.0),   // Hell (Nether)
        9 => (0.5, 0.5),   // Sky (End)
        10 => (0.0, 0.5),  // Frozen Ocean
        11 => (0.0, 0.5),  // Frozen River
        12 => (0.0, 0.5),  // Ice Plains
        13 => (0.0, 0.5),  // Ice Mountains
        14 => (0.9, 1.0),  // Mushroom Island
        15 => (0.9, 1.0),  // Mushroom Island Shore
        16 => (0.8, 0.4),  // Beach
        17 => (2.0, 0.0),  // Desert Hills
        18 => (0.7, 0.8),  // Forest Hills
        19 => (0.25, 0.8), // Taiga Hills
        20 => (0.2, 0.3),  // Extreme Hills Edge
        21 => (0.95, 0.9), // Jungle
        22 => (0.95, 0.9), // Jungle Hills
        23 => (0.95, 0.9), // Jungle Edge
        24 => (0.5, 0.5),  // Deep Ocean
        25 => (0.8, 0.4),  // Stone Beach
        26 => (0.05, 0.3), // Cold Beach
        27 => (0.6, 0.6),  // Birch Forest
        28 => (0.6, 0.6),  // Birch Forest Hills
        29 => (0.8, 0.5),  // Roofed Forest (grass darkening TODO)
        30 => (0.0, 0.5),  // Cold Taiga
        31 => (0.0, 0.5),  // Cold Taiga Hills
        32 => (0.25, 0.8), // Mega Taiga
        33 => (0.25, 0.8), // Mega Taiga Hills
        34 => (0.2, 0.3),  // Extreme Hills+
        35 => (1.2, 0.0),  // Savanna
        36 => (1.2, 0.0),  // Savanna Plateau
        37 => (2.0, 0.0),  // Mesa
        38 => (2.0, 0.0),  // Mesa Plateau F
        39 => (2.0, 0.0),  // Mesa Plateau
        _ => (0.8, 0.4),   // unknown / unregistered -> Plains default
    }
}

fn is_swamp_raw(raw: u8) -> bool {
    raw == 6 || raw == 134
}

/// Approximate grass tint for `(temp, rain)`.
///
/// Vanilla samples the grass colormap at
/// `((1 - temp) * 255, (1 - rain * temp) * 255)`. Those pixels are not
/// available through this signature, so this is a documented linear
/// approximation between estimated colormap regions:
///
/// * lush (wet): `(104, 184, 88)`
/// * dry temperate: `(178, 176, 96)`
/// * arid (hot, unwet): `(196, 186, 120)`
///
/// At Plains `(0.8, 0.4)` this yields about `(157, 180, 96)`, near the
/// familiar plains grass tint. **UNVERIFIED, not pixel-exact** —
/// replace with a real colormap texel lookup when the atlas layer
/// exposes colormap pixels.
pub fn grass_tint(temp: f32, rain: f32) -> [u8; 3] {
    let t = temp.clamp(0.0, 1.0);
    let r = rain.clamp(0.0, 1.0);
    let wet = (t * r).clamp(0.0, 1.0);
    let dryness = 1.0 - t;
    let lush = [104.0f32, 184.0, 88.0];
    let dry = [178.0f32, 176.0, 96.0];
    let arid = [196.0f32, 186.0, 120.0];
    let mut out = [0u8; 3];
    for i in 0..3 {
        let base = dry[i] * (1.0 - dryness) + arid[i] * dryness;
        out[i] = (base * (1.0 - wet) + lush[i] * wet)
            .round()
            .clamp(0.0, 255.0) as u8;
    }
    out
}

fn rgb8(r: u8, g: u8, b: u8) -> [f32; 3] {
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0]
}

fn hex_rgb(hex: u32) -> [f32; 3] {
    rgb8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// Vertex tint (before directional shade and AO) for one cube face.
/// `centre_raw` is the raw biome byte at the block's own (x, z);
/// `temp`/`rain` are the 3x3-XZ-averaged biome values at the block.
fn tint_for(state: BlockState, dir: FaceDir, centre_raw: u8, temp: f32, rain: f32) -> [f32; 3] {
    match state.id().get() {
        // Grass block: only the top element is tinted here; sides get
        // a separate tinted overlay element (see mesh_cube_block),
        // the side base texture is white-tinted.
        2 => {
            if dir == FaceDir::Up {
                grass_tint_color(centre_raw, temp, rain)
            } else {
                [1.0, 1.0, 1.0]
            }
        }
        18 => leaves_tint_color(state, centre_raw, temp, rain),
        8 | 9 => {
            if is_swamp_raw(centre_raw) {
                hex_rgb(0x00E0_FFAE) // swamp water #E0FFAE
            } else {
                hex_rgb(0x003F_76E4) // water #3F76E4
            }
        }
        _ => [1.0, 1.0, 1.0],
    }
}

fn grass_tint_color(centre_raw: u8, temp: f32, rain: f32) -> [f32; 3] {
    if is_swamp_raw(centre_raw) {
        return hex_rgb(0x005C_694E); // swamp grass #5C694E
    }
    let c = grass_tint(temp, rain);
    rgb8(c[0], c[1], c[2])
}

fn leaves_tint_color(state: BlockState, centre_raw: u8, temp: f32, rain: f32) -> [f32; 3] {
    if is_swamp_raw(centre_raw) {
        return hex_rgb(0x0049_6137); // swamp foliage #496137
    }
    match state.meta() & 3 {
        1 => hex_rgb(0x0061_9961), // spruce #619961
        2 => hex_rgb(0x0080_A755), // birch #80A755
        // Oak / jungle: foliage colormap approximated by the grass
        // tint formula (documented approximation, TODO colormap).
        _ => {
            let c = grass_tint(temp, rain);
            rgb8(c[0], c[1], c[2])
        }
    }
}

// ---------------------------------------------------------------------------
// Fluids (simplified but formula-faithful)
// ---------------------------------------------------------------------------

/// Height of one fluid cell by itself: falling (meta >= 8) -> 1.0;
/// otherwise `1 - (lvl + 1) / 9` where `lvl = meta & 7` (level 0
/// source -> 8/9 = 0.888..., level 7 -> 1/9). This is the
/// `(lvl + 1) / 9` deficit. `None` for non-fluids /
/// different-family cells.
fn fluid_cell_height(state: BlockState, family: u8) -> Option<f32> {
    if fluid_family(state.id().get()) != Some(family) {
        return None;
    }
    let meta = state.meta();
    if meta >= 8 {
        Some(1.0)
    } else {
        let lvl = (meta & 7) as f32;
        Some(1.0 - (lvl + 1.0) / 9.0)
    }
}

/// Weight of a corner candidate: x10 at level 0 or falling (>= 8),
/// else 1.
fn fluid_cell_weight(state: BlockState) -> f32 {
    let meta = state.meta();
    if meta == 0 || meta >= 8 {
        10.0
    } else {
        1.0
    }
}

// ---------------------------------------------------------------------------
// Mesher core
// ---------------------------------------------------------------------------

/// Where block/light/biome reads come from: the live world, or an
/// owned [`MesherSnapshot`]. Reads and their precedence (chunk
/// snapshot inside the meshed chunk, live world outside; lights
/// always from the world) are identical on both paths — the
/// snapshot is filled through exactly those rules by
/// [`MesherSnapshot::capture_range`].
enum MesherSource<'a> {
    Live {
        chunk: &'a Chunk,
        nbrs: &'a dyn WorldAccess,
    },
    Snapshot(&'a MesherSnapshot),
}

/// Per-block texture -> UV-rect cache: at most 8 distinct textures
/// (a cube block needs <= 6, model blocks a handful). Linear
/// search beats hashing for this size and allocates nothing.
struct BlockTextureCache<'n> {
    entries: [Option<(&'n str, [f32; 4])>; 8],
    len: usize,
}

impl<'n> BlockTextureCache<'n> {
    fn new() -> Self {
        Self {
            entries: [None; 8],
            len: 0,
        }
    }

    fn get(&self, name: &str) -> Option<[f32; 4]> {
        self.entries[..self.len]
            .iter()
            .filter_map(|e| *e)
            .find(|(n, _)| *n == name)
            .map(|(_, r)| r)
    }

    fn put(&mut self, name: &'n str, rect: [f32; 4]) {
        if self.len < self.entries.len() {
            self.entries[self.len] = Some((name, rect));
            self.len += 1;
        }
    }
}

/// Flat light-cache geometry for the live path: one section plus a
/// one-cell border per axis, `[x][y][z]` linearized as
/// `((ly * 18) + lz) * 18 + lx` with two bytes (sky, block) per
/// cell. Every sample for a block in the section lies within the
/// padded 18^3 neighbourhood (see [`MesherSnapshot`] docs); a
/// sample outside it falls back to a direct uncached read, which
/// keeps results identical regardless.
const LIGHT_CACHE_DIM: usize = 18;
const LIGHT_CACHE_CELLS: usize = LIGHT_CACHE_DIM * LIGHT_CACHE_DIM * LIGHT_CACHE_DIM;
const LIGHT_CACHE_MISS: u8 = 255;

struct Mesher<'a> {
    source: MesherSource<'a>,
    opts: &'a RenderOpts,
    atlas: &'a AtlasIndex,
    /// Real block models; `None` = placeholder-only path.
    models: Option<&'a BlockModelSet>,
    /// Sprite-name -> resolved UV rect interning table for this
    /// mesh run. A miss resolves through `AtlasIndex::uv_rect`
    /// (missingno fallback included) exactly once per distinct
    /// texture; hits are plain copies. Values are pure functions
    /// of the atlas, so sharing the table across sections of a
    /// column cannot change output.
    uv_intern: HashMap<String, [f32; 4]>,
    /// Flat `(sky, block)` light cache for the live path, two
    /// clamped bytes per cell (`LIGHT_CACHE_MISS` = empty; clamped
    /// values are <= 15 so the sentinel is unambiguous). Empty on
    /// the snapshot path, which reads its arrays directly.
    light_cells: Vec<u8>,
    /// World coordinate of light-cache cell `[0, 0, 0]`; reset per
    /// section by `reset_light_cache`.
    light_origin: [i32; 3],
    base_x: i32,
    base_z: i32,
}

impl<'a> Mesher<'a> {
    fn new_live(
        chunk: &'a Chunk,
        nbrs: &'a dyn WorldAccess,
        opts: &'a RenderOpts,
        atlas: &'a AtlasIndex,
        models: Option<&'a BlockModelSet>,
    ) -> Self {
        Self {
            source: MesherSource::Live { chunk, nbrs },
            opts,
            atlas,
            models,
            uv_intern: HashMap::new(),
            light_cells: vec![LIGHT_CACHE_MISS; LIGHT_CACHE_CELLS * 2],
            light_origin: [chunk.pos.x * 16 - 1, -1, chunk.pos.z * 16 - 1],
            base_x: chunk.pos.x * 16,
            base_z: chunk.pos.z * 16,
        }
    }

    fn new_snapshot(
        snap: &'a MesherSnapshot,
        opts: &'a RenderOpts,
        atlas: &'a AtlasIndex,
        models: Option<&'a BlockModelSet>,
    ) -> Self {
        Self {
            source: MesherSource::Snapshot(snap),
            opts,
            atlas,
            models,
            uv_intern: HashMap::new(),
            light_cells: Vec::new(),
            light_origin: snap.origin,
            base_x: snap.mesh_origin[0],
            base_z: snap.mesh_origin[2],
        }
    }

    /// Block at a world position. Inside the meshed chunk the snapshot
    /// `chunk` is authoritative; outside, `nbrs` is. On the snapshot
    /// path the copied arrays are authoritative inside the padded
    /// range and air outside it.
    fn block_at(&self, pos: BlockPos) -> BlockState {
        match &self.source {
            MesherSource::Live { chunk, nbrs } => {
                if pos.chunk_pos() == chunk.pos && (0..256).contains(&pos.y) {
                    chunk.get((pos.x & 15) as u8, pos.y as u16, (pos.z & 15) as u8)
                } else {
                    nbrs.block(pos)
                }
            }
            MesherSource::Snapshot(snap) => snap.block_at(pos),
        }
    }

    /// Whether the cell at `pos` is verified data rather than a
    /// default read. Live path: the chunk holding `pos` is loaded
    /// (an unloaded chunk reads as air by default, which says
    /// nothing about the real neighbour). Snapshot path: `pos` lies
    /// inside the padded captured range and its chunk column was
    /// loaded when the snapshot was captured.
    fn neighbour_known(&self, pos: BlockPos) -> bool {
        match &self.source {
            MesherSource::Live { nbrs, .. } => nbrs.is_chunk_loaded(pos.chunk_pos()),
            MesherSource::Snapshot(snap) => {
                snap.cell_index(pos).is_some() && snap.is_chunk_known(pos.chunk_pos())
            }
        }
    }

    fn biome_at(&self, x: i32, z: i32) -> BiomeId {
        match &self.source {
            MesherSource::Live { chunk, nbrs } => {
                let cp = ChunkPos::new(x >> 4, z >> 4);
                if cp == chunk.pos {
                    chunk.biome((x & 15) as u8, (z & 15) as u8)
                } else {
                    nbrs.biome(x, z)
                }
            }
            MesherSource::Snapshot(snap) => snap.biome_at(x, z),
        }
    }

    /// Uncached clamped `(sky, block)` light bytes at a world
    /// position, from the live world or the snapshot arrays.
    fn raw_light(&self, pos: BlockPos) -> (u8, u8) {
        match &self.source {
            MesherSource::Live { nbrs, .. } => {
                (nbrs.sky_light(pos).min(15), nbrs.block_light(pos).min(15))
            }
            MesherSource::Snapshot(snap) => (
                snap.sky_light_at(pos).min(15),
                snap.block_light_at(pos).min(15),
            ),
        }
    }

    /// Raw (unclamped) block light at `pos` for the AO gate,
    /// mirroring the direct world read on the live path.
    fn own_block_light(&self, pos: BlockPos) -> u8 {
        match &self.source {
            MesherSource::Live { nbrs, .. } => nbrs.block_light(pos),
            MesherSource::Snapshot(snap) => snap.block_light_at(pos),
        }
    }

    /// Cached clamped `(sky, block)` light at a world position, as
    /// f32s. The flat section cache stores the same clamped bytes
    /// the old map stored as f32s (integers 0..=15 are exact in
    /// f32), so hits return identical values.
    fn light_at(&mut self, pos: BlockPos) -> (f32, f32) {
        if matches!(self.source, MesherSource::Snapshot(_)) {
            let (sky, block) = self.raw_light(pos);
            return (sky as f32, block as f32);
        }
        let lx = pos.x - self.light_origin[0];
        let ly = pos.y - self.light_origin[1];
        let lz = pos.z - self.light_origin[2];
        let dim = LIGHT_CACHE_DIM as i32;
        if (0..dim).contains(&lx) && (0..dim).contains(&ly) && (0..dim).contains(&lz) {
            let i = (((ly as usize * LIGHT_CACHE_DIM) + lz as usize) * LIGHT_CACHE_DIM
                + lx as usize)
                * 2;
            if self.light_cells[i] != LIGHT_CACHE_MISS {
                return (self.light_cells[i] as f32, self.light_cells[i + 1] as f32);
            }
            let (sky, block) = self.raw_light(pos);
            self.light_cells[i] = sky;
            self.light_cells[i + 1] = block;
            (sky as f32, block as f32)
        } else {
            let (sky, block) = self.raw_light(pos);
            (sky as f32, block as f32)
        }
    }

    /// Point the flat light cache at the padded neighbourhood of
    /// the section starting at world `section_y0` and clear it
    /// (allocation reused). No-op on the snapshot path.
    fn reset_light_cache(&mut self, section_y0: i32) {
        if matches!(self.source, MesherSource::Live { .. }) {
            self.light_cells.fill(LIGHT_CACHE_MISS);
            self.light_origin = [self.base_x - 1, section_y0 - 1, self.base_z - 1];
        }
    }

    /// Resolved UV rect for `name`: interned per mesh run, so the
    /// atlas lookup (with its missingno fallback) happens once per
    /// distinct texture instead of once per corner.
    fn intern_rect(&mut self, name: &str) -> [f32; 4] {
        if let Some(r) = self.uv_intern.get(name).copied() {
            return r;
        }
        let atlas = self.atlas;
        let r = atlas.uv_rect(name);
        self.uv_intern.insert(name.to_string(), r);
        r
    }

    /// Rect for `name` through a per-block cache first, then the
    /// run-wide interning table.
    fn cached_block_rect<'n>(
        &mut self,
        cache: &mut BlockTextureCache<'n>,
        name: &'n str,
    ) -> [f32; 4] {
        if let Some(r) = cache.get(name) {
            return r;
        }
        let r = self.intern_rect(name);
        cache.put(name, r);
        r
    }

    /// 3x3 XZ-averaged biome temp/rain around world (x, z),
    /// averaging first and then sampling the colormap once.
    fn biome_temp_rain_avg(&self, x: i32, z: i32) -> (f32, f32) {
        let mut t = 0.0f32;
        let mut r = 0.0f32;
        for dz in -1..=1 {
            for dx in -1..=1 {
                let (bt, br) = biome_temp_rain(self.biome_at(x + dx, z + dz).to_raw_u8());
                t += bt;
                r += br;
            }
        }
        (t / 9.0, r / 9.0)
    }

    fn needs_biome_tint(state: BlockState) -> bool {
        matches!(state.id().get(), 2 | 8 | 9 | 18)
    }

    /// Corner height of the fluid cell at `pos` for corner
    /// `(cx, cz)` (each 0 or 1): weighted mean over the up-to-four
    /// same-family cells meeting at that corner. Dry/other-family
    /// cells are ignored; if none qualify the height is 0.
    fn fluid_corner_height(&self, pos: BlockPos, family: u8, cx: i32, cz: i32) -> f32 {
        let dx = if cx == 1 { 0 } else { -1 };
        let dz = if cz == 1 { 0 } else { -1 };
        let mut sum = 0.0f32;
        let mut wsum = 0.0f32;
        for (ox, oz) in [(0, 0), (dx, 0), (0, dz), (dx, dz)] {
            let p = BlockPos::new(pos.x + ox, pos.y, pos.z + oz);
            let s = self.block_at(p);
            if let Some(h) = fluid_cell_height(s, family) {
                let w = fluid_cell_weight(s);
                sum += h * w;
                wsum += w;
            }
        }
        if wsum > 0.0 {
            sum / wsum
        } else {
            0.0
        }
    }

    /// Per-corner AO factor and averaged light nibbles for the
    /// four corners of one geometric face, as `(ao, sky, block)`
    /// f32s in corner order.
    ///
    /// AO path (caller guarantees smooth && blocklight == 0): four
    /// samples per corner — the face-neighbour cell, the two
    /// tangent-side cells and the diagonal corner cell — each
    /// contributing 0.2 if opaque-cube else 1.0; vertex AO is their
    /// mean (practical values 1.0 / 0.8 / 0.6 / 0.4 for 0..3
    /// occluders). Light channels are the mean of the same four
    /// samples with zero channels replaced by the centre
    /// (face-neighbour) cell's channel first.
    ///
    /// Flat path: single sample at the face-neighbour cell (bucket
    /// direction); AO factor 1.0.
    ///
    /// The 3x3 neighbourhood of the face-neighbour cell (centre +
    /// the 8 tangent offsets the four corners can reach) is read
    /// once per face and shared by all four corners; each corner
    /// then sums its four samples in the original
    /// `[centre, side1, side2, corner]` order, so the f32 sums are
    /// identical to recomputing them per corner.
    fn gather_face_ao(
        &mut self,
        pos: BlockPos,
        dir: FaceDir,
        corners: [[f32; 3]; 4],
        ao_path: bool,
    ) -> [(f32, f32, f32); 4] {
        let o = dir.offset();
        let centre = BlockPos::new(pos.x + o[0], pos.y + o[1], pos.z + o[2]);
        let centre_light = self.light_at(centre);
        if !ao_path {
            return [(1.0, centre_light.0, centre_light.1); 4];
        }

        let axis = dir.axis();
        let mut tangents = [0usize, 0];
        let mut ti = 0;
        for a in 0..3 {
            if a != axis {
                tangents[ti] = a;
                ti += 1;
            }
        }
        let (t1, t2) = (tangents[0], tangents[1]);

        // Grid over tangent offsets -1..=1 from the centre cell,
        // indexed [t1 + 1][t2 + 1].
        let mut occ = [[0.0f32; 3]; 3];
        let mut sky = [[0.0f32; 3]; 3];
        let mut block = [[0.0f32; 3]; 3];
        for d1 in -1i32..=1 {
            for d2 in -1i32..=1 {
                let mut c = [centre.x, centre.y, centre.z];
                c[t1] += d1;
                c[t2] += d2;
                let p = BlockPos::new(c[0], c[1], c[2]);
                let s = self.block_at(p);
                occ[(d1 + 1) as usize][(d2 + 1) as usize] = if is_opaque_cube_opts(s, self.opts) {
                    0.2
                } else {
                    1.0
                };
                let (sk, bl) = self.light_at(p);
                sky[(d1 + 1) as usize][(d2 + 1) as usize] = sk;
                block[(d1 + 1) as usize][(d2 + 1) as usize] = bl;
            }
        }

        let mut out = [(0.0f32, 0.0f32, 0.0f32); 4];
        for (i, corner) in corners.iter().enumerate() {
            let sign = |a: usize| -> usize {
                if corner[a] > 0.5 {
                    2
                } else {
                    0
                }
            };
            let (s1, s2) = (sign(t1), sign(t2));
            // [centre, side1, side2, corner] in grid indices.
            let pts = [(1, 1), (s1, 1), (1, s2), (s1, s2)];
            let mut occ_sum = 0.0f32;
            let mut sky_sum = 0.0f32;
            let mut block_sum = 0.0f32;
            for (a, b) in pts {
                occ_sum += occ[a][b];
                // Zero samples replaced by the centre cell FIRST.
                let sk = sky[a][b];
                let bl = block[a][b];
                sky_sum += if sk == 0.0 { centre_light.0 } else { sk };
                block_sum += if bl == 0.0 { centre_light.1 } else { bl };
            }
            out[i] = (occ_sum / 4.0, sky_sum / 4.0, block_sum / 4.0);
        }
        out
    }

    fn light_nibbles(sky: f32, block: f32) -> [u8; 2] {
        // Frozen Vertex.light = [block_light, sky_light], raw nibbles.
        [
            block.round().clamp(0.0, 15.0) as u8,
            sky.round().clamp(0.0, 15.0) as u8,
        ]
    }

    fn mesh_cube_block(&mut self, out: &mut MeshedChunk, pos: BlockPos, state: BlockState) {
        // World-space origin of this block (frozen Vertex.pos is
        // world space, lib.rs crate docs).
        let wx = pos.x as f32;
        let wy = pos.y as f32;
        let wz = pos.z as f32;

        let layer = render_layer_for(state, self.opts);
        let is_grass = state.id().get() == 2;

        let (centre_raw, temp, rain) = if Self::needs_biome_tint(state) {
            let raw = self.biome_at(pos.x, pos.z).to_raw_u8();
            let (t, r) = self.biome_temp_rain_avg(pos.x, pos.z);
            (raw, t, r)
        } else {
            (0, 0.8, 0.4)
        };

        // AO path iff smooth lighting && the block's own block light
        // is 0 (RenderOpts has no AO toggle field).
        let own_block_light = self.own_block_light(pos);
        let ao_path = self.opts.smooth_lighting && own_block_light == 0;

        // Per-blockstate texture -> UV-rect table for this block;
        // the grass overlay rect joins it on first side face.
        let mut tex_cache: BlockTextureCache<'static> = BlockTextureCache::new();

        for face in CUBE_FACES {
            let dir = face.dir;
            let o = dir.offset();
            let npos = BlockPos::new(pos.x + o[0], pos.y + o[1], pos.z + o[2]);
            let nstate = self.block_at(npos);
            if should_cull(state, nstate, self.opts) {
                continue;
            }

            let tint = tint_for(state, dir, centre_raw, temp, rain);
            let tex = texture_name_for(state, dir);
            let rect = self.cached_block_rect(&mut tex_cache, tex);
            let shade = dir.shade();
            let normal = dir.normal_i8();
            // AO/light neighbourhood gathered once per face and
            // shared by the four corners.
            let ao_results = self.gather_face_ao(pos, dir, face.corners, ao_path);

            let mut verts = [Vertex::new([0.0; 3], [0; 4], [0; 2], [0; 2], normal); 4];
            for (i, corner) in face.corners.iter().enumerate() {
                let (ao, sky, block) = ao_results[i];
                verts[i] = Vertex::new(
                    [wx + corner[0], wy + corner[1], wz + corner[2]],
                    color8(tint, shade * ao),
                    sprite_uv_rect(rect, face.uvs[i][0], face.uvs[i][1]),
                    Self::light_nibbles(sky, block),
                    normal,
                );
            }
            push_quad(out.layer_mut(layer), verts);

            // Grass block special case (two-element model): a second,
            // tinted overlay element on the four sides only, in the
            // cutout-mipped layer (tintindex 0). Placeholder geometry
            // is the full side inset outward by 0.005 (was
            // 0.002 — depth precision with `FAR` reduced; vanilla's
            // overlay element is a partial strip; registry join will
            // supply the real element).
            if is_grass && dir.is_horizontal() {
                let gtint = grass_tint_color(centre_raw, temp, rain);
                let orect_name = "blocks/grass_side_overlay";
                let orect = self.cached_block_rect(&mut tex_cache, orect_name);
                let n = dir.normal();
                let mut overts = verts;
                for (i, v) in overts.iter_mut().enumerate() {
                    // Clone the base vertex first (verts is still
                    // borrowed immutably below via index copies).
                    let base = verts[i];
                    v.pos = [
                        base.pos[0] + n[0] * 0.005,
                        base.pos[1] + n[1] * 0.005,
                        base.pos[2] + n[2] * 0.005,
                    ];
                    v.uv = sprite_uv_rect(orect, face.uvs[i][0], face.uvs[i][1]);
                    // Base side tint is white, so base.color already
                    // equals shade*AO per channel; multiply by gtint.
                    v.color = [
                        (gtint[0] * base.color[0] as f32).round().clamp(0.0, 255.0) as u8,
                        (gtint[1] * base.color[1] as f32).round().clamp(0.0, 255.0) as u8,
                        (gtint[2] * base.color[2] as f32).round().clamp(0.0, 255.0) as u8,
                        255,
                    ];
                }
                push_quad(out.layer_mut(RenderLayer::CutoutMipped), overts);
            }
        }
    }

    // -----------------------------------------------------------------
    // Real block models: resolution + quad emission. Reuses the
    // cube path's tint/light/AO machinery; fluids never enter here.
    // -----------------------------------------------------------------

    /// Dominant-axis face direction of a (possibly diagonal) normal.
    fn dominant_face_dir(normal: [f32; 3]) -> FaceDir {
        let (ax, ay, az) = (normal[0].abs(), normal[1].abs(), normal[2].abs());
        if ay >= ax && ay >= az {
            if normal[1] >= 0.0 {
                FaceDir::Up
            } else {
                FaceDir::Down
            }
        } else if ax >= az {
            if normal[0] >= 0.0 {
                FaceDir::East
            } else {
                FaceDir::West
            }
        } else if normal[2] >= 0.0 {
            FaceDir::South
        } else {
            FaceDir::North
        }
    }

    /// Light/shade direction for a built quad: geometric face dir, or
    /// dominant axis for diagonally-rotated quads (cross plants).
    fn quad_light_dir(quad: &BuiltQuad) -> FaceDir {
        quad.face_dir
            .unwrap_or_else(|| Self::dominant_face_dir(quad.normal))
    }

    /// Per-corner AO/light for one model quad, gathered once.
    /// Axis-aligned quads use the shared `ao_sample_offsets`
    /// (centre/side/corner cells): the distinct sample cells
    /// across the four corners (centre shared by all, sides and
    /// corners shared pairwise) are read once each, then every
    /// corner sums its four samples in the original order with
    /// its own centre cell's light as the zero-replacement, so
    /// the f32 arithmetic matches per-corner recomputation.
    /// Diagonal quads fall back to the dominant-axis
    /// [`Self::gather_face_ao`] approximation.
    fn gather_quad_ao(
        &mut self,
        pos: BlockPos,
        quad: &BuiltQuad,
        ao_enabled: bool,
    ) -> [(f32, f32, f32); 4] {
        if let Some(offsets) = quad.ao_sample_offsets() {
            // Distinct cells to read: all four samples per corner
            // on the AO path; centre cells only on the flat path
            // (the averaging core reads nothing else there).
            let mut uniq = [[0i32; 3]; 16];
            let mut occ = [0.0f32; 16];
            let mut sky = [0.0f32; 16];
            let mut block = [0.0f32; 16];
            let mut n = 0usize;
            let take = |uniq: &[[i32; 3]; 16], n: usize, off: [i32; 3]| -> Option<usize> {
                uniq[..n].iter().position(|u| *u == off)
            };
            for corner_offsets in &offsets {
                for (j, off) in corner_offsets.iter().enumerate() {
                    if !ao_enabled && j > 0 {
                        continue;
                    }
                    if take(&uniq, n, *off).is_none() {
                        let p = BlockPos::new(pos.x + off[0], pos.y + off[1], pos.z + off[2]);
                        let s = self.block_at(p);
                        occ[n] = if is_opaque_cube_opts(s, self.opts) {
                            0.2
                        } else {
                            1.0
                        };
                        let (sk, bl) = self.light_at(p);
                        sky[n] = sk;
                        block[n] = bl;
                        uniq[n] = *off;
                        n += 1;
                    }
                }
            }
            let mut out = [(0.0f32, 0.0f32, 0.0f32); 4];
            for (i, corner_offsets) in offsets.iter().enumerate() {
                let ci = take(&uniq, n, corner_offsets[0]).expect("centre cell gathered above");
                let centre_light = (sky[ci], block[ci]);
                if !ao_enabled {
                    out[i] = (1.0, centre_light.0, centre_light.1);
                    continue;
                }
                let mut occ_sum = 0.0f32;
                let mut sky_sum = 0.0f32;
                let mut block_sum = 0.0f32;
                for off in corner_offsets {
                    let k = take(&uniq, n, *off).expect("sample cell gathered above");
                    occ_sum += occ[k];
                    // Zero samples replaced by the centre cell FIRST.
                    sky_sum += if sky[k] == 0.0 {
                        centre_light.0
                    } else {
                        sky[k]
                    };
                    block_sum += if block[k] == 0.0 {
                        centre_light.1
                    } else {
                        block[k]
                    };
                }
                out[i] = (occ_sum / 4.0, sky_sum / 4.0, block_sum / 4.0);
            }
            return out;
        }
        let dir = Self::quad_light_dir(quad);
        self.gather_face_ao(pos, dir, quad.positions, ao_enabled)
    }

    /// Biome tint for one built quad: `tintindex` present dispatches
    /// on texture (leaves -> foliage, water -> water, else grass
    /// colormap, the vanilla tintindex-0 default); absent keeps the
    /// placeholder grass-top/leaves behaviour via `tint_for`.
    fn model_tint_for(
        state: BlockState,
        quad: &BuiltQuad,
        centre_raw: u8,
        temp: f32,
        rain: f32,
    ) -> [f32; 3] {
        if quad.tintindex.is_some() {
            if quad.texture.contains("leaves") {
                leaves_tint_color(state, centre_raw, temp, rain)
            } else if quad.texture.contains("water") {
                tint_for(state, FaceDir::Up, centre_raw, temp, rain)
            } else {
                grass_tint_color(centre_raw, temp, rain)
            }
        } else if matches!(state.id().get(), 2 | 18) {
            tint_for(state, Self::quad_light_dir(quad), centre_raw, temp, rain)
        } else {
            [1.0, 1.0, 1.0]
        }
    }

    /// Render layer for one built quad: state layer by default, the
    /// grass overlay goes to CutoutMipped (previous pin), plant-like
    /// cutout shapes to CutoutMipped, other alpha-test shapes
    /// (torch, rails, ladder, signs…) to Cutout. v1 approximation —
    /// the registry will own authoritative layers.
    fn model_layer_for(state: BlockState, quad: &BuiltQuad, opts: &RenderOpts) -> RenderLayer {
        if state.id().get() == 2 && quad.texture == "blocks/grass_side_overlay" {
            return RenderLayer::CutoutMipped;
        }
        let base = render_layer_for(state, opts);
        if base != RenderLayer::Solid {
            return base;
        }
        match state.id().get() {
            // Plants / crops / flowers (vanilla CUTOUT_MIPPED).
            6 | 30 | 31 | 32 | 37 | 38 | 39 | 40 | 59 | 83 | 104 | 105 | 106 | 111 | 115 | 127
            | 140 | 141 | 142 | 175 => RenderLayer::CutoutMipped,
            // Alpha-test shapes (vanilla CUTOUT).
            27 | 28 | 50 | 51 | 55 | 63 | 65 | 66 | 68 | 69 | 75 | 76 | 101 | 131 | 132 | 144
            | 154 | 157 | 176 | 177 => RenderLayer::Cutout,
            _ => RenderLayer::Solid,
        }
    }

    /// Fence/pane connection key from neighbours (v1 rule: connects
    /// to opaque cubes and to fence/pane/wall-family blocks).
    fn connection_key(&self, pos: BlockPos) -> String {
        let connects = |dir: FaceDir| -> bool {
            let o = dir.offset();
            let s = self.block_at(BlockPos::new(pos.x + o[0], pos.y + o[1], pos.z + o[2]));
            is_opaque_cube_opts(s, self.opts)
                || matches!(
                    s.id().get(),
                    85 | 101 | 102 | 113 | 139 | 160 | 188 | 189 | 190 | 191 | 192
                )
        };
        format!(
            "east={},north={},south={},west={}",
            connects(FaceDir::East),
            connects(FaceDir::North),
            connects(FaceDir::South),
            connects(FaceDir::West)
        )
    }

    /// Explicit family resolution `(blockstate name, variant key)`
    /// for blocks whose variant is not selection-by-meta alone:
    /// slabs (type file + half bit), stairs (facing/half, shape
    /// straight — corner shapes need neighbour stairs), fences and
    /// panes (neighbour connections), torch (facing meta), grass
    /// (snowy), logs/leaves/planks/sponge (species/axis/wet bits).
    /// Meta conventions follow `mc189-sim::collision` (slab bit3 =
    /// top, stairs facing `meta&3` = S/W/N/E, bit2 = upside-down).
    fn explicit_blockstate(&self, pos: BlockPos, state: BlockState) -> Option<(String, String)> {
        let id = state.id().get();
        let meta = state.meta();
        const DYE: [&str; 16] = [
            "white",
            "orange",
            "magenta",
            "light_blue",
            "yellow",
            "lime",
            "pink",
            "gray",
            "silver",
            "cyan",
            "purple",
            "blue",
            "brown",
            "green",
            "red",
            "black",
        ];
        let half = if meta & 8 != 0 { "top" } else { "bottom" };
        // Horizontal facing (EnumFacing.getHorizontalIndex order).
        const HF: [&str; 4] = ["south", "west", "north", "east"];
        let hf = HF[(meta & 3) as usize];
        // Dispenser-style facing by meta & 7.
        const DF: [&str; 8] = [
            "down", "up", "north", "south", "west", "east", "down", "down",
        ];
        let df = DF[(meta & 7) as usize];
        const RAIL_SHAPES: [&str; 10] = [
            "north_south",
            "east_west",
            "ascending_east",
            "ascending_west",
            "ascending_north",
            "ascending_south",
            "south_east",
            "south_west",
            "north_west",
            "north_east",
        ];
        let rail_shape = RAIL_SHAPES[(meta & 15).min(9) as usize];
        // Powered rails encode only the first six shapes.
        let powered_rail_shape = RAIL_SHAPES[(meta & 7).min(5) as usize];
        let r = match id {
            44 => {
                const T: [&str; 8] = [
                    "stone_slab",
                    "sandstone_slab",
                    "wood_old_slab",
                    "cobblestone_slab",
                    "brick_slab",
                    "stone_brick_slab",
                    "nether_brick_slab",
                    "quartz_slab",
                ];
                (T[(meta & 7) as usize].to_string(), format!("half={half}"))
            }
            126 => {
                const T: [&str; 6] = [
                    "oak_slab",
                    "spruce_slab",
                    "birch_slab",
                    "jungle_slab",
                    "acacia_slab",
                    "dark_oak_slab",
                ];
                (
                    T[(meta & 7).min(5) as usize].to_string(),
                    format!("half={half}"),
                )
            }
            182 => ("red_sandstone_slab".to_string(), format!("half={half}")),
            43 => {
                const T: [&str; 8] = [
                    "stone_double_slab",
                    "sandstone_double_slab",
                    "wood_old_double_slab",
                    "cobblestone_double_slab",
                    "brick_double_slab",
                    "stone_brick_double_slab",
                    "nether_brick_double_slab",
                    "quartz_double_slab",
                ];
                (T[(meta & 7) as usize].to_string(), String::new())
            }
            125 => {
                const T: [&str; 6] = [
                    "oak_double_slab",
                    "spruce_double_slab",
                    "birch_double_slab",
                    "jungle_double_slab",
                    "acacia_double_slab",
                    "dark_oak_double_slab",
                ];
                (T[(meta & 7).min(5) as usize].to_string(), String::new())
            }
            181 => ("red_sandstone_double_slab".to_string(), String::new()),
            53 | 67 | 108 | 109 | 114 | 128 | 134 | 135 | 136 | 156 | 163 | 164 | 180 => {
                let name = match id {
                    53 => "oak_stairs",
                    67 => "stone_stairs",
                    108 => "brick_stairs",
                    109 => "stone_brick_stairs",
                    114 => "nether_brick_stairs",
                    128 => "sandstone_stairs",
                    134 => "spruce_stairs",
                    135 => "birch_stairs",
                    136 => "jungle_stairs",
                    156 => "quartz_stairs",
                    163 => "acacia_stairs",
                    164 => "dark_oak_stairs",
                    _ => "red_sandstone_stairs",
                };
                let facing = ["south", "west", "north", "east"][(meta & 3) as usize];
                let half = if meta & 4 != 0 { "top" } else { "bottom" };
                (
                    name.to_string(),
                    format!("facing={facing},half={half},shape=straight"),
                )
            }
            85 | 188 | 189 | 190 | 191 | 192 => {
                let name = match id {
                    85 => "fence",
                    188 => "spruce_fence",
                    189 => "birch_fence",
                    190 => "jungle_fence",
                    191 => "acacia_fence",
                    _ => "dark_oak_fence",
                };
                (name.to_string(), self.connection_key(pos))
            }
            102 => ("glass_pane".to_string(), self.connection_key(pos)),
            160 => (
                format!("{}_stained_glass_pane", DYE[(meta & 15) as usize]),
                self.connection_key(pos),
            ),
            50 => {
                // Vanilla torch meta: 1 east, 2 west, 3 south, 4 north, else up.
                let facing = match meta {
                    1 => "east",
                    2 => "west",
                    3 => "south",
                    4 => "north",
                    _ => "up",
                };
                ("torch".to_string(), format!("facing={facing}"))
            }
            2 => ("grass".to_string(), "snowy=false".to_string()),
            17 => {
                const T: [&str; 4] = ["oak_log", "spruce_log", "birch_log", "jungle_log"];
                let axis = match (meta >> 2) & 3 {
                    0 => "y",
                    1 => "x",
                    2 => "z",
                    _ => return None,
                };
                (T[(meta & 3) as usize].to_string(), format!("axis={axis}"))
            }
            162 => {
                let name = if meta & 1 == 0 {
                    "acacia_log"
                } else {
                    "dark_oak_log"
                };
                let axis = match (meta >> 2) & 3 {
                    0 => "y",
                    1 => "x",
                    2 => "z",
                    _ => return None,
                };
                (name.to_string(), format!("axis={axis}"))
            }
            18 => {
                const T: [&str; 4] = [
                    "oak_leaves",
                    "spruce_leaves",
                    "birch_leaves",
                    "jungle_leaves",
                ];
                (T[(meta & 3) as usize].to_string(), "normal".to_string())
            }
            161 => (
                if meta & 1 != 0 {
                    "dark_oak_leaves".to_string()
                } else {
                    "acacia_leaves".to_string()
                },
                "normal".to_string(),
            ),
            5 => {
                const T: [&str; 6] = [
                    "oak_planks",
                    "spruce_planks",
                    "birch_planks",
                    "jungle_planks",
                    "acacia_planks",
                    "dark_oak_planks",
                ];
                (
                    T.get((meta & 7) as usize)?.to_string(),
                    "normal".to_string(),
                )
            }
            19 => ("sponge".to_string(), format!("wet={}", meta & 1 != 0)),
            6 => {
                const T: [&str; 6] = [
                    "oak_sapling",
                    "spruce_sapling",
                    "birch_sapling",
                    "jungle_sapling",
                    "acacia_sapling",
                    "dark_oak_sapling",
                ];
                (
                    T[(meta & 7).min(5) as usize].to_string(),
                    format!("stage={}", (meta >> 3) & 1),
                )
            }
            23 | 158 => (
                if id == 23 {
                    "dispenser".to_string()
                } else {
                    "dropper".to_string()
                },
                format!("facing={df}"),
            ),
            26 => (
                "bed".to_string(),
                format!(
                    "facing={hf},part={}",
                    if meta & 8 != 0 { "head" } else { "foot" }
                ),
            ),
            27 | 28 | 157 => (
                match id {
                    27 => "golden_rail",
                    28 => "detector_rail",
                    _ => "activator_rail",
                }
                .to_string(),
                format!("powered={},shape={powered_rail_shape}", meta & 8 != 0),
            ),
            29 | 33 => (
                if id == 29 {
                    "sticky_piston".to_string()
                } else {
                    "piston".to_string()
                },
                format!("extended={},facing={df}", meta & 8 != 0),
            ),
            31 => {
                const T: [&str; 3] = ["tall_grass", "tall_grass", "fern"];
                (
                    T[(meta & 3).min(2) as usize].to_string(),
                    "normal".to_string(),
                )
            }
            34 => (
                "piston_head".to_string(),
                format!("facing={df},short=false,type=normal"),
            ),
            51 => (
                "fire".to_string(),
                "alt=false,east=false,flip=false,north=false,south=false,upper=0,west=false"
                    .to_string(),
            ),
            55 => {
                let conn = |dir: FaceDir| -> &'static str {
                    let o = dir.offset();
                    let s = self.block_at(BlockPos::new(pos.x + o[0], pos.y + o[1], pos.z + o[2]));
                    if s.id().get() == 55 {
                        "side"
                    } else {
                        "none"
                    }
                };
                (
                    "redstone_wire".to_string(),
                    format!(
                        "east={},north={},south={},west={}",
                        conn(FaceDir::East),
                        conn(FaceDir::North),
                        conn(FaceDir::South),
                        conn(FaceDir::West)
                    ),
                )
            }
            59 | 141 | 142 => (
                match id {
                    59 => "wheat",
                    141 => "carrots",
                    _ => "potatoes",
                }
                .to_string(),
                format!("age={}", meta & 7),
            ),
            60 => ("farmland".to_string(), format!("moisture={}", meta & 7)),
            61 | 62 | 86 | 91 => (
                match id {
                    61 => "furnace",
                    62 => "lit_furnace",
                    86 => "pumpkin",
                    _ => "lit_pumpkin",
                }
                .to_string(),
                format!("facing={hf}"),
            ),
            64 | 71 | 193 | 194 | 195 | 196 | 197 => {
                let name = match id {
                    64 => "wooden_door",
                    71 => "iron_door",
                    193 => "spruce_door",
                    194 => "birch_door",
                    195 => "jungle_door",
                    196 => "acacia_door",
                    _ => "dark_oak_door",
                };
                (
                    name.to_string(),
                    format!(
                        "facing={hf},half=lower,hinge={},open={}",
                        if meta & 8 != 0 { "right" } else { "left" },
                        meta & 4 != 0
                    ),
                )
            }
            65 => ("ladder".to_string(), format!("facing={hf}")),
            66 => ("rail".to_string(), format!("shape={rail_shape}")),
            69 => {
                const LEV: [&str; 8] = [
                    "down_z", "down_x", "up_z", "up_x", "east", "west", "south", "north",
                ];
                (
                    "lever".to_string(),
                    format!(
                        "facing={},powered={}",
                        LEV[(meta & 7) as usize],
                        meta & 8 != 0
                    ),
                )
            }
            70 | 72 => (
                if id == 70 {
                    "stone_pressure_plate".to_string()
                } else {
                    "wooden_pressure_plate".to_string()
                },
                format!("powered={}", meta & 1 != 0),
            ),
            75 | 76 => {
                let facing = match meta {
                    1 => "east",
                    2 => "west",
                    3 => "south",
                    4 => "north",
                    _ => "up",
                };
                (
                    if id == 75 {
                        "unlit_redstone_torch".to_string()
                    } else {
                        "redstone_torch".to_string()
                    },
                    format!("facing={facing}"),
                )
            }
            77 | 143 => (
                if id == 77 {
                    "stone_button".to_string()
                } else {
                    "wooden_button".to_string()
                },
                format!("facing={df},powered={}", meta & 8 != 0),
            ),
            78 => (
                "snow_layer".to_string(),
                format!("layers={}", (meta & 7) + 1),
            ),
            90 => (
                "portal".to_string(),
                format!("axis={}", if meta & 1 != 0 { "x" } else { "z" }),
            ),
            92 => ("cake".to_string(), format!("bites={}", (meta & 7).min(6))),
            93 | 94 => (
                if id == 93 {
                    "unpowered_repeater".to_string()
                } else {
                    "powered_repeater".to_string()
                },
                format!("delay={},facing={hf},locked=false", ((meta >> 2) & 3) + 1),
            ),
            96 | 167 => (
                if id == 96 {
                    "trapdoor".to_string()
                } else {
                    "iron_trapdoor".to_string()
                },
                format!(
                    "facing={hf},half={},open={}",
                    if meta & 8 != 0 { "top" } else { "bottom" },
                    meta & 4 != 0
                ),
            ),
            101 | 113 => (
                if id == 101 {
                    "iron_bars".to_string()
                } else {
                    "nether_brick_fence".to_string()
                },
                self.connection_key(pos),
            ),
            104 | 105 => (
                if id == 104 {
                    "pumpkin_stem".to_string()
                } else {
                    "melon_stem".to_string()
                },
                format!("age={},facing=up", meta & 7),
            ),
            106 => {
                let up = {
                    let s = self.block_at(BlockPos::new(pos.x, pos.y + 1, pos.z));
                    is_opaque_cube_opts(s, self.opts)
                };
                (
                    "vine".to_string(),
                    format!(
                        "east={},north={},south={},up={},west={}",
                        meta & 8 != 0,
                        meta & 4 != 0,
                        meta & 1 != 0,
                        up,
                        meta & 2 != 0
                    ),
                )
            }
            107 | 183 | 184 | 185 | 186 | 187 => {
                let name = match id {
                    107 => "fence_gate",
                    183 => "spruce_fence_gate",
                    184 => "birch_fence_gate",
                    185 => "jungle_fence_gate",
                    186 => "dark_oak_fence_gate",
                    _ => "acacia_fence_gate",
                };
                (
                    name.to_string(),
                    format!("facing={hf},in_wall=false,open={}", meta & 4 != 0),
                )
            }
            110 => ("mycelium".to_string(), "snowy=false".to_string()),
            115 => ("nether_wart".to_string(), format!("age={}", meta & 3)),
            117 => (
                "brewing_stand".to_string(),
                "has_bottle_0=false,has_bottle_1=false,has_bottle_2=false".to_string(),
            ),
            118 => ("cauldron".to_string(), format!("level={}", meta & 3)),
            120 => (
                "end_portal_frame".to_string(),
                format!("eye={},facing={hf}", meta & 4 != 0),
            ),
            127 => (
                "cocoa".to_string(),
                format!("age={},facing={hf}", (meta >> 2) & 3),
            ),
            131 => (
                "tripwire_hook".to_string(),
                format!(
                    "attached={},facing={hf},powered={},suspended=false",
                    meta & 8 != 0,
                    meta & 4 != 0
                ),
            ),
            139 => {
                let name = if meta & 2 != 0 {
                    "mossy_cobblestone_wall"
                } else {
                    "cobblestone_wall"
                };
                (
                    name.to_string(),
                    format!("{},up=false", self.connection_key(pos)),
                )
            }
            140 => ("flower_pot".to_string(), "contents=empty".to_string()),
            145 => (
                "anvil".to_string(),
                format!("damage={},facing={hf}", ((meta >> 1) & 3).min(2)),
            ),
            147 | 148 => (
                if id == 147 {
                    "light_weighted_pressure_plate".to_string()
                } else {
                    "heavy_weighted_pressure_plate".to_string()
                },
                format!("power={meta}"),
            ),
            149 | 150 => (
                if id == 149 {
                    "unpowered_comparator".to_string()
                } else {
                    "powered_comparator".to_string()
                },
                format!(
                    "facing={hf},mode={},powered=false",
                    if meta & 4 != 0 { "subtract" } else { "compare" }
                ),
            ),
            151 | 178 => (
                if id == 151 {
                    "daylight_detector".to_string()
                } else {
                    "daylight_detector_inverted".to_string()
                },
                format!("power={meta}"),
            ),
            154 => {
                let facing = match meta & 7 {
                    2 => "north",
                    3 => "south",
                    4 => "west",
                    5 => "east",
                    _ => "down",
                };
                ("hopper".to_string(), format!("facing={facing}"))
            }
            155 => match meta & 3 {
                1 => ("chiseled_quartz_block".to_string(), "normal".to_string()),
                2 => ("quartz_column".to_string(), "axis=y".to_string()),
                _ => ("quartz_block".to_string(), "normal".to_string()),
            },
            170 => {
                let axis = match (meta >> 2) & 3 {
                    1 => "z",
                    2 => "x",
                    _ => "y",
                };
                ("hay_block".to_string(), format!("axis={axis}"))
            }
            175 => {
                const T: [&str; 6] = [
                    "sunflower",
                    "syringa",
                    "double_grass",
                    "double_fern",
                    "double_rose",
                    "paeonia",
                ];
                (
                    T[(meta & 7).min(5) as usize].to_string(),
                    format!("half={}", if meta & 8 != 0 { "upper" } else { "lower" }),
                )
            }
            _ => return None,
        };
        Some(r)
    }

    /// Generic blockstate-file name for simple cube blocks (single
    /// or `normal`/`meta=`-keyed variants). Names verified against
    /// the 1.8.9 blockstate file list; a wrong/missing name simply
    /// fails resolution and keeps the placeholder cube.
    fn generic_blockstate_name(state: BlockState) -> Option<String> {
        let id = state.id().get();
        let meta = state.meta();
        const DYE: [&str; 16] = [
            "white",
            "orange",
            "magenta",
            "light_blue",
            "yellow",
            "lime",
            "pink",
            "gray",
            "silver",
            "cyan",
            "purple",
            "blue",
            "brown",
            "green",
            "red",
            "black",
        ];
        let name: &str =
            match id {
                1 => {
                    const T: [&str; 7] = [
                        "stone",
                        "granite",
                        "smooth_granite",
                        "diorite",
                        "smooth_diorite",
                        "andesite",
                        "smooth_andesite",
                    ];
                    T.get((meta & 7) as usize)?
                }
                3 => ["dirt", "coarse_dirt", "podzol"].get(meta as usize)?,
                4 => "cobblestone",
                25 => "noteblock",
                30 => "web",
                32 => "dead_bush",
                37 => "dandelion",
                38 => [
                    "poppy",
                    "blue_orchid",
                    "allium",
                    "houstonia",
                    "red_tulip",
                    "orange_tulip",
                    "white_tulip",
                    "pink_tulip",
                    "oxeye_daisy",
                ]
                .get((meta & 15).min(8) as usize)?,
                7 => "bedrock",
                12 => ["sand", "red_sand"][(meta & 1) as usize],
                13 => "gravel",
                14 => "gold_ore",
                15 => "iron_ore",
                16 => "coal_ore",
                20 => "glass",
                21 => "lapis_ore",
                22 => "lapis_block",
                24 => ["sandstone", "chiseled_sandstone", "smooth_sandstone"]
                    .get((meta & 3) as usize)?,
                35 => return Some(format!("{}_wool", DYE[(meta & 15) as usize])),
                39 => "brown_mushroom",
                40 => "red_mushroom",
                41 => "gold_block",
                42 => "iron_block",
                45 => "brick_block",
                48 => "mossy_cobblestone",
                81 => "cactus",
                83 => "reeds",
                84 => "jukebox",
                46 => "tnt",
                47 => "bookshelf",
                49 => "obsidian",
                52 => "mob_spawner",
                56 => "diamond_ore",
                57 => "diamond_block",
                73 | 74 => "redstone_ore",
                79 => "ice",
                80 => "snow",
                82 => "clay",
                86 => "pumpkin",
                87 => "netherrack",
                88 => "soul_sand",
                89 => "glowstone",
                91 => "lit_pumpkin",
                95 => return Some(format!("{}_stained_glass", DYE[(meta & 15) as usize])),
                97 => [
                    "stone_monster_egg",
                    "cobblestone_monster_egg",
                    "stone_brick_monster_egg",
                    "mossy_cobblestone_monster_egg",
                    "cracked_brick_monster_egg",
                    "mossy_brick_monster_egg",
                ]
                .get((meta & 7).min(5) as usize)?,
                99 => "brown_mushroom_block",
                100 => "red_mushroom_block",
                111 => "waterlily",
                112 => "nether_brick",
                116 => "enchanting_table",
                122 => "dragon_egg",
                123 => "redstone_lamp",
                124 => "lit_redstone_lamp",
                137 => "command_block",
                138 => "beacon",
                159 => {
                    return Some(format!(
                        "{}_stained_hardened_clay",
                        DYE[(meta & 15) as usize]
                    ))
                }
                165 => "slime",
                98 => [
                    "stonebrick",
                    "mossy_stonebrick",
                    "cracked_stonebrick",
                    "chiseled_stonebrick",
                ]
                .get((meta & 3) as usize)?,
                103 => "melon_block",
                110 => "mycelium",
                121 => "end_stone",
                129 => "emerald_ore",
                133 => "emerald_block",
                152 => "redstone_block",
                153 => "quartz_ore",
                168 => ["prismarine", "prismarine_bricks", "dark_prismarine"]
                    .get((meta & 3) as usize)?,
                169 => "sea_lantern",
                171 => return Some(format!("{}_carpet", DYE[(meta & 15) as usize])),
                172 => {
                    return Some(if meta & 15 == 0 {
                        "hardened_clay".to_string()
                    } else {
                        format!("{}_stained_hardened_clay", DYE[(meta & 15) as usize])
                    })
                }
                173 => "coal_block",
                174 => "packed_ice",
                179 => [
                    "red_sandstone",
                    "chiseled_red_sandstone",
                    "smooth_red_sandstone",
                ]
                .get((meta & 3) as usize)?,
                _ => return None,
            };
        Some(name.to_string())
    }

    /// Resolve built quads for one block against the supplied model
    /// set: explicit family rule first, then generic name with
    /// `variant_for_meta` / `""` / `"normal"` / single-variant
    /// fallbacks. `None` (no set, or nothing resolves) keeps the
    /// placeholder path in `run`.
    fn resolve_model_quads(&self, pos: BlockPos, state: BlockState) -> Option<Vec<BuiltQuad>> {
        let set = self.models?;
        if let Some((name, key)) = self.explicit_blockstate(pos, state) {
            if let Ok(quads) = set.build_quads(&name, &key) {
                if !quads.is_empty() {
                    return Some(quads);
                }
            }
        }
        let name = Self::generic_blockstate_name(state)?;
        if let Ok(variant) = set.variant_for_meta(&name, state.meta()) {
            if let Ok(quads) = set.build_quads_for_ref(variant) {
                if !quads.is_empty() {
                    return Some(quads);
                }
            }
        }
        for key in ["", "normal", "inventory"] {
            if let Ok(quads) = set.build_quads(&name, key) {
                if !quads.is_empty() {
                    return Some(quads);
                }
            }
        }
        if let Some(def) = set.blockstate(&name) {
            // Single-variant fast path, then a last-resort pass over
            // every authored variant: a block whose meta decoding
            // above missed its exact property key still renders with
            // a correctly textured vanilla model (orientation/state
            // may default to the first authored variant) instead of
            // falling back to the placeholder cube / missingno.
            for variant in &def.variants {
                if let Ok(quads) = set.build_quads(&name, &variant.key) {
                    if !quads.is_empty() {
                        return Some(quads);
                    }
                }
            }
        }
        None
    }

    /// Emit one block from its built model quads: declared-cullface
    /// culling, tintindex tint, element shade, AO/light. The grass
    /// overlay is offset 0.005 along its normal (see module docs).
    fn mesh_model_block(
        &mut self,
        out: &mut MeshedChunk,
        pos: BlockPos,
        state: BlockState,
        quads: &[BuiltQuad],
    ) {
        let wx = pos.x as f32;
        let wy = pos.y as f32;
        let wz = pos.z as f32;
        let needs_tint =
            Self::needs_biome_tint(state) || quads.iter().any(|q| q.tintindex.is_some());
        let (centre_raw, temp, rain) = if needs_tint {
            let raw = self.biome_at(pos.x, pos.z).to_raw_u8();
            let (t, r) = self.biome_temp_rain_avg(pos.x, pos.z);
            (raw, t, r)
        } else {
            (0, 0.8, 0.4)
        };
        let own_block_light = self.own_block_light(pos);
        let ao_path = self.opts.smooth_lighting && own_block_light == 0;
        // Per-blockstate texture -> UV-rect table for this block's
        // quads (cube models reuse one texture across faces).
        let mut tex_cache: BlockTextureCache<'_> = BlockTextureCache::new();

        for quad in quads {
            // Declared-cullface culling (first version): cull iff
            // the neighbour in the cull direction hides the face
            // (`should_cull`: opaque cube, glass-glass, ice-ice,
            // leaves-leaves fancy). No cullface = never culled.
            if let Some(cd) = quad.cull_dir {
                let o = cd.offset();
                let npos = BlockPos::new(pos.x + o[0], pos.y + o[1], pos.z + o[2]);
                let nstate = self.block_at(npos);
                if should_cull(state, nstate, self.opts) {
                    continue;
                }
            }
            let dir = Self::quad_light_dir(quad);
            let shade = if quad.shade { dir.shade() } else { 1.0 };
            let tint = Self::model_tint_for(state, quad, centre_raw, temp, rain);
            let normal = quad.normal_i8();
            let layer = Self::model_layer_for(state, quad, self.opts);
            let ao_enabled = ao_path && quad.ambient_occlusion;
            let is_overlay = state.id().get() == 2 && quad.texture == "blocks/grass_side_overlay";
            let n = quad.normal;
            // AO/light gathered once per quad; UV rect resolved
            // once per distinct texture of this block.
            let ao_results = self.gather_quad_ao(pos, quad, ao_enabled);
            let rect = self.cached_block_rect(&mut tex_cache, quad.texture.as_str());
            let mut verts = [Vertex::new([0.0; 3], [0; 4], [0; 2], [0; 2], normal); 4];
            for (i, vert) in verts.iter_mut().enumerate() {
                let (ao, sky, block) = ao_results[i];
                let mut p = [
                    wx + quad.positions[i][0],
                    wy + quad.positions[i][1],
                    wz + quad.positions[i][2],
                ];
                if is_overlay {
                    p[0] += n[0] * 0.005;
                    p[1] += n[1] * 0.005;
                    p[2] += n[2] * 0.005;
                }
                *vert = Vertex::new(
                    p,
                    color8(tint, shade * ao),
                    sprite_uv_rect(rect, quad.uvs[i][0], quad.uvs[i][1]),
                    Self::light_nibbles(sky, block),
                    normal,
                );
            }
            push_quad(out.layer_mut(layer), verts);
        }
    }

    fn mesh_fluid_block(&mut self, out: &mut MeshedChunk, pos: BlockPos, state: BlockState) {
        let family = fluid_family(state.id().get()).unwrap_or(8);
        let wx = pos.x as f32;
        let wy = pos.y as f32;
        let wz = pos.z as f32;

        // Heights per corner (cx, cz): index cx + cz * 2.
        let mut h = [0.0f32; 4];
        for cz in 0..2 {
            for cx in 0..2 {
                h[(cx + cz * 2) as usize] = self.fluid_corner_height(pos, family, cx, cz);
            }
        }
        let corner_h = |cx: i32, cz: i32| h[(cx + cz * 2) as usize];

        let tint: [f32; 3] = if family == 8 {
            let centre_raw = self.biome_at(pos.x, pos.z).to_raw_u8();
            tint_for(state, FaceDir::Up, centre_raw, 0.8, 0.4)
        } else {
            [1.0, 1.0, 1.0] // lava: untinted
        };
        let tex = texture_name_for(state, FaceDir::Up);

        let above = BlockPos::new(pos.x, pos.y + 1, pos.z);
        let below = BlockPos::new(pos.x, pos.y - 1, pos.z);
        let above_fluid = fluid_family(self.block_at(above).id().get()) == Some(family);
        let below_fluid = fluid_family(self.block_at(below).id().get()) == Some(family);

        // One UV rect for every fluid vertex of this block.
        let rect = self.intern_rect(tex);
        let mk = |p: [f32; 3], uv: [f32; 2], normal: [i8; 3], shade: f32, light: (f32, f32)| {
            let mut color = color8(tint, shade);
            if family == 8 {
                color[3] = WATER_VERTEX_ALPHA;
            }
            Vertex::new(
                p,
                color,
                sprite_uv_rect(rect, uv[0], uv[1]),
                Self::light_nibbles(light.0, light.1),
                normal,
            )
        };

        // Top face: corner heights minus 0.001, only if the cell
        // above is not the same fluid. Flat lighting sampled at the
        // cell above (the surface cell).
        if !above_fluid {
            let light = self.light_at(above);
            let y = |cx: i32, cz: i32| wy + corner_h(cx, cz) - 0.001;
            // Up winding: (0,1) (1,1) (1,0) (0,0) in (x, z).
            let verts = [
                mk(
                    [wx, y(0, 1), wz + 1.0],
                    [0.0, 0.0],
                    FaceDir::Up.normal_i8(),
                    1.0,
                    light,
                ),
                mk(
                    [wx + 1.0, y(1, 1), wz + 1.0],
                    [1.0, 0.0],
                    FaceDir::Up.normal_i8(),
                    1.0,
                    light,
                ),
                mk(
                    [wx + 1.0, y(1, 0), wz],
                    [1.0, 1.0],
                    FaceDir::Up.normal_i8(),
                    1.0,
                    light,
                ),
                mk(
                    [wx, y(0, 0), wz],
                    [0.0, 1.0],
                    FaceDir::Up.normal_i8(),
                    1.0,
                    light,
                ),
            ];
            push_quad(&mut out.translucent, verts);
        }

        // Bottom quad at the block base, only if below is not the
        // same fluid (v1 flat bottom; see module docs).
        if !below_fluid {
            let light = self.light_at(below);
            let verts = [
                mk(
                    [wx, wy, wz],
                    [0.0, 0.0],
                    FaceDir::Down.normal_i8(),
                    0.5,
                    light,
                ),
                mk(
                    [wx + 1.0, wy, wz],
                    [1.0, 0.0],
                    FaceDir::Down.normal_i8(),
                    0.5,
                    light,
                ),
                mk(
                    [wx + 1.0, wy, wz + 1.0],
                    [1.0, 1.0],
                    FaceDir::Down.normal_i8(),
                    0.5,
                    light,
                ),
                mk(
                    [wx, wy, wz + 1.0],
                    [0.0, 1.0],
                    FaceDir::Down.normal_i8(),
                    0.5,
                    light,
                ),
            ];
            push_quad(&mut out.translucent, verts);
        }

        // Sides: raw corner heights (NO 0.125 drop in 1.8.9), edges
        // inset 0.001 from the cell bounds, single outward quad per
        // side, V restricted to the lower half of the sprite
        // (0 .. 0.5). Flat lighting at own cell; partial-side
        // interpolation skipped in v1 (module docs).
        // The reversed (inside-facing) back quad is deleted —
        // under the renderer's global no-cull (`CULL_FACE` disabled in
        // the glow backend) a front+back pair at the same position
        // only double-blends the translucent side. Coupling: enabling
        // CULL_FACE must restore the back quad (known residual).
        let own_light = self.light_at(pos);
        type FluidSide = (FaceDir, (i32, i32), (i32, i32));
        let sides: [FluidSide; 4] = [
            (FaceDir::North, (1, 0), (0, 0)),
            (FaceDir::South, (0, 1), (1, 1)),
            (FaceDir::West, (0, 0), (0, 1)),
            (FaceDir::East, (1, 1), (1, 0)),
        ];
        for (dir, ca, cb) in sides {
            let o = dir.offset();
            let npos = BlockPos::new(pos.x + o[0], pos.y, pos.z + o[2]);
            let nstate = self.block_at(npos);
            if fluid_family(nstate.id().get()) == Some(family) {
                continue;
            }
            // Same-family neighbour already handled above. A
            // neighbour in an unloaded chunk (or outside the
            // snapshot range) is unverified, not known-dry: it
            // reads as air, so emitting here would paint a side
            // facing territory that may load as the same fluid.
            // Skip it; sides toward known-dry neighbours (loaded
            // air/other blocks) still emit below.
            if !self.neighbour_known(npos) {
                continue;
            }
            let shade = dir.shade();
            let normal = dir.normal_i8();
            let edge = |c: (i32, i32)| -> [f32; 3] {
                let mut p = [wx + c.0 as f32, wy + corner_h(c.0, c.1), wz + c.1 as f32];
                // Inset 0.001 toward the cell interior along the
                // face normal.
                let n = dir.normal();
                p[0] -= n[0] * 0.001;
                p[1] -= n[1] * 0.001;
                p[2] -= n[2] * 0.001;
                p
            };
            let base = |c: (i32, i32)| -> [f32; 3] {
                let mut p = edge(c);
                p[1] = wy;
                p
            };
            // Order: A bottom, B bottom, B top, A top (matches the
            // cube-face winding for these corner pairs).
            let front = [
                mk(base(ca), [0.0, 0.0], normal, shade, own_light),
                mk(base(cb), [1.0, 0.0], normal, shade, own_light),
                mk(edge(cb), [1.0, 0.5], normal, shade, own_light),
                mk(edge(ca), [0.0, 0.5], normal, shade, own_light),
            ];
            push_quad(&mut out.translucent, front);
        }
    }

    /// Whether the 16-aligned chunk of `height` blocks starting at
    /// world `y0` contains only air. On the live path a full
    /// section reads the section's block-id bytes directly
    /// (absent section = all air); other ranges fall back to
    /// per-cell reads. An all-air range emits no quads — blocks in
    /// neighbouring ranges still emit their faces toward it — so
    /// skipping it cannot change output.
    fn range_is_all_air(&self, y0: i32, height: i32) -> bool {
        match &self.source {
            MesherSource::Live { chunk, .. } => {
                if height == 16 && y0 % 16 == 0 && (0..256).contains(&y0) {
                    match chunk.section((y0 >> 4) as u8) {
                        Some(s) => s.is_all_air(),
                        None => true,
                    }
                } else {
                    (y0..y0 + height).all(|ly| {
                        (0..16u8)
                            .all(|lz| (0..16u8).all(|lx| chunk.get(lx, ly as u16, lz).is_air()))
                    })
                }
            }
            MesherSource::Snapshot(snap) => (y0..y0 + height).all(|ly| {
                (0..16i32).all(|lz| {
                    (0..16i32).all(|lx| {
                        snap.block_at(BlockPos::new(
                            snap.mesh_origin[0] + lx,
                            ly,
                            snap.mesh_origin[2] + lz,
                        ))
                        .is_air()
                    })
                })
            }),
        }
    }

    /// Mesh blocks with world y in `y0..y1` (a range of at most 16
    /// in y, so the flat light cache covers every sample), in the
    /// original `y -> z -> x` order.
    fn run_blocks_into(&mut self, out: &mut MeshedChunk, y0: i32, y1: i32) {
        for ly in y0..y1 {
            for lz in 0..16u8 {
                for lx in 0..16u8 {
                    let state = match &self.source {
                        MesherSource::Live { chunk, .. } => chunk.get(lx, ly as u16, lz),
                        MesherSource::Snapshot(snap) => snap.block_at(BlockPos::new(
                            self.base_x + lx as i32,
                            ly,
                            self.base_z + lz as i32,
                        )),
                    };
                    if state.is_air() {
                        continue;
                    }
                    let pos = BlockPos::new(self.base_x + lx as i32, ly, self.base_z + lz as i32);
                    if is_fluid(state) {
                        // Fluids always use the corner-height path,
                        // never block models (module docs).
                        self.mesh_fluid_block(out, pos, state);
                    } else if let Some(quads) = self.resolve_model_quads(pos, state) {
                        self.mesh_model_block(out, pos, state, &quads);
                    } else if !cube_model(state).is_empty() {
                        self.mesh_cube_block(out, pos, state);
                    }
                    // else: known non-cube placeholder, emits nothing
                    // (no model resolved; see module docs).
                }
            }
        }
    }

    /// Mesh world y in `y0..y1` in successive <=16-tall chunks
    /// (sections when the range is section-aligned), resetting
    /// the flat light cache per chunk and skipping all-air chunks.
    /// Chunk order is ascending y and block order inside a chunk
    /// is the original `y -> z -> x`, so a full column processed
    /// this way emits vertices/indices in exactly the order the
    /// flat loop did.
    fn run_into(&mut self, out: &mut MeshedChunk, y0: i32, y1: i32) {
        let mut cy = y0;
        while cy < y1 {
            let end = (cy + 16).min(y1);
            if !self.range_is_all_air(cy, end - cy) {
                self.reset_light_cache(cy);
                self.run_blocks_into(out, cy, end);
            }
            cy = end;
        }
    }
}

/// Opaque occupancy of one live chunk section under the mesher's own
/// opacity rule (the exact predicate face culling uses).
fn live_section_occlusion(chunk: &Chunk, section_y: u8, opts: &RenderOpts) -> SectionOcclusion {
    let Some(section) = chunk.section(section_y) else {
        return SectionOcclusion::all_air();
    };
    if section.is_all_air() {
        return SectionOcclusion::all_air();
    }
    SectionOcclusion::from_opaque_mask(|x, y, z| {
        is_opaque_cube_opts(section.get_block(x, y, z), opts)
    })
}

/// Opaque occupancy of one section-sized [`MesherSnapshot`] under the
/// same opacity rule. Caller guarantees `mesh_size == [16, 16, 16]`.
fn snapshot_section_occlusion(snap: &MesherSnapshot, opts: &RenderOpts) -> SectionOcclusion {
    let base = snap.mesh_origin;
    SectionOcclusion::from_opaque_mask(|x, y, z| {
        let state = snap.block_at(BlockPos::new(
            base[0] + i32::from(x),
            base[1] + i32::from(y),
            base[2] + i32::from(z),
        ));
        is_opaque_cube_opts(state, opts)
    })
}

/// Mesh one chunk into the four render-layer buckets.
///
/// Iterates local `0..16 x 0..256 x 0..16`, culls cube faces against
/// `nbrs` neighbours (inside-chunk neighbours come from the `chunk`
/// snapshot), bakes directional shading (0.5/1.0/0.8/0.6) and biome
/// tints into vertex colour, and either flat neighbour-cell lighting
/// or the smooth per-vertex AO path (iff `opts.smooth_lighting &&
/// block_light(pos) == 0`; the `RenderOpts` has no AO toggle).
/// Fluids (ids 8..=11) use the corner-height algorithm in the module
/// docs. Vertices are world-space per the frozen `Vertex` contract.
pub fn mesh_chunk(
    chunk: &Chunk,
    nbrs: &dyn WorldAccess,
    opts: &RenderOpts,
    atlas: &AtlasIndex,
) -> MeshedChunk {
    mesh_chunk_with_models(chunk, nbrs, opts, atlas, None)
}

/// Mesh one chunk with real block models (entry point).
///
/// `models` is a once-loaded [`BlockModelSet`] (see
/// `block_models::BlockModelSet::load_from_prepared`); pass `None`
/// for the placeholder path. Blocks the set cannot resolve fall
/// back to the placeholder cube / non-cube exclusion exactly as
/// before; fluids always use the corner-height path.
pub fn mesh_chunk_with_models(
    chunk: &Chunk,
    nbrs: &dyn WorldAccess,
    opts: &RenderOpts,
    atlas: &AtlasIndex,
    models: Option<&BlockModelSet>,
) -> MeshedChunk {
    let mut m = Mesher::new_live(chunk, nbrs, opts, atlas, models);
    let mut out = MeshedChunk::empty();
    m.run_into(&mut out, 0, 256);
    out
}

/// Mesh one 16x16x16 section (`section_y` in 0..16) of a column.
///
/// Same emission, culling and AO rules as
/// [`mesh_chunk_with_models`], restricted to blocks with world y in
/// `section_y * 16 .. section_y * 16 + 16`; neighbour, light and
/// biome reads still come from the full live world, so faces and
/// AO at the section border match the column mesh exactly. An
/// all-air section returns an empty [`MeshedChunk`] without
/// iterating its blocks. Concatenating the 16 sections in
/// ascending order reproduces the column mesh per layer (vertices
/// in the same order; indices rebased per section).
pub fn mesh_section(
    chunk: &Chunk,
    nbrs: &dyn WorldAccess,
    section_y: u8,
    opts: &RenderOpts,
    atlas: &AtlasIndex,
    models: Option<&BlockModelSet>,
) -> MeshedChunk {
    let mut m = Mesher::new_live(chunk, nbrs, opts, atlas, models);
    let mut out = MeshedChunk::empty();
    let y0 = section_y as i32 * 16;
    m.run_into(&mut out, y0, y0 + 16);
    out.occlusion = Some(live_section_occlusion(chunk, section_y, opts));
    out
}

/// Mesh a range of sections (`sections` in 0..16, ascending) into
/// one [`MeshedChunk`]: the concatenation of [`mesh_section`] over
/// the range, sharing the run's UV interning table. `0..16` is
/// exactly [`mesh_chunk_with_models`]' output per layer.
pub fn mesh_sections(
    chunk: &Chunk,
    nbrs: &dyn WorldAccess,
    sections: std::ops::Range<u8>,
    opts: &RenderOpts,
    atlas: &AtlasIndex,
    models: Option<&BlockModelSet>,
) -> MeshedChunk {
    let mut m = Mesher::new_live(chunk, nbrs, opts, atlas, models);
    let mut out = MeshedChunk::empty();
    for section_y in sections {
        let y0 = section_y as i32 * 16;
        m.run_into(&mut out, y0, y0 + 16);
    }
    out
}

/// Mesh all 16 sections of a column into separate outputs in one
/// run, sharing the run's UV interning table and flat light cache.
/// Element `sy` is exactly [`mesh_section`] for `section_y = sy`
/// (same emission, culling and AO rules; border faces and AO read
/// the full live world), and concatenating the elements in
/// ascending order reproduces [`mesh_chunk_with_models`]' output
/// per layer, so a renderer can store one buffer set per section
/// with no extra meshing cost over the column path: the column
/// run already processes the same <=16-tall chunks in the same
/// order, only the output bucket differs.
pub fn mesh_chunk_sections(
    chunk: &Chunk,
    nbrs: &dyn WorldAccess,
    opts: &RenderOpts,
    atlas: &AtlasIndex,
    models: Option<&BlockModelSet>,
) -> [MeshedChunk; 16] {
    let mut m = Mesher::new_live(chunk, nbrs, opts, atlas, models);
    let mut out: [MeshedChunk; 16] = std::array::from_fn(|_| MeshedChunk::empty());
    for (section_y, section) in out.iter_mut().enumerate() {
        let y0 = section_y as i32 * 16;
        m.run_into(section, y0, y0 + 16);
        section.occlusion = Some(live_section_occlusion(chunk, section_y as u8, opts));
    }
    out
}

/// Mesh the range recorded in an owned [`MesherSnapshot`] (see
/// [`MesherSnapshot::capture_section`] /
/// [`MesherSnapshot::capture_column`]) without consulting any live
/// world. For a snapshot built from the same chunk/world through
/// `capture_*`, the output is bit-identical to the corresponding
/// live mesh ([`mesh_section`], [`mesh_sections`] or
/// [`mesh_chunk_with_models`]), because the snapshot was copied
/// through the live read rules and covers every neighbour sample
/// with its one-cell padding.
pub fn mesh_section_snapshot(
    snap: &MesherSnapshot,
    opts: &RenderOpts,
    atlas: &AtlasIndex,
    models: Option<&BlockModelSet>,
) -> MeshedChunk {
    let mut m = Mesher::new_snapshot(snap, opts, atlas, models);
    let mut out = MeshedChunk::empty();
    let y0 = snap.mesh_origin[1];
    m.run_into(&mut out, y0, y0 + snap.mesh_size[1] as i32);
    if snap.mesh_size == [16, 16, 16] {
        out.occlusion = Some(snapshot_section_occlusion(snap, opts));
    }
    out
}

/// Alias for [`mesh_section_snapshot`] for snapshots whose meshed
/// range is a whole column rather than a single section.
pub fn mesh_snapshot(
    snap: &MesherSnapshot,
    opts: &RenderOpts,
    atlas: &AtlasIndex,
    models: Option<&BlockModelSet>,
) -> MeshedChunk {
    mesh_section_snapshot(snap, opts, atlas, models)
}

/// Compatibility entry point: [`mesh_chunk`] buckets merged in
/// painter's order into a single `Mesh` (matches the old stub's
/// `-> Mesh` shape for a minimal `prepare_chunk` adaptation; loses
/// per-layer GL state until the backend stores buckets).
pub fn mesh_chunk_merged(
    chunk: &Chunk,
    nbrs: &dyn WorldAccess,
    opts: &RenderOpts,
    atlas: &AtlasIndex,
) -> Mesh {
    mesh_chunk(chunk, nbrs, opts, atlas).merged()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc189_core::ChunkPos;
    use std::collections::BTreeMap;

    /// Stub world: blocks delegate to the stored chunk, sky light 15
    /// everywhere, block light 0 everywhere (AO path eligible),
    /// biome Plains.
    struct TestWorld {
        chunk: Chunk,
    }

    impl TestWorld {
        fn new(chunk: Chunk) -> Self {
            Self { chunk }
        }
        fn stone_world() -> (Chunk, TestWorld) {
            let mut c = Chunk::new(ChunkPos::new(0, 0));
            c.set(8, 10, 8, BlockState::new(BlockId::new(1), 0))
                .unwrap();
            let w = TestWorld::new(c.clone());
            (c, w)
        }
    }

    impl WorldAccess for TestWorld {
        fn block(&self, pos: BlockPos) -> BlockState {
            if pos.chunk_pos() == self.chunk.pos && (0..256).contains(&pos.y) {
                self.chunk
                    .get((pos.x & 15) as u8, pos.y as u16, (pos.z & 15) as u8)
            } else {
                BlockState::AIR
            }
        }
        fn biome(&self, _x: i32, _z: i32) -> BiomeId {
            BiomeId(1) // Plains
        }
        fn sky_light(&self, _pos: BlockPos) -> u8 {
            15
        }
        fn block_light(&self, _pos: BlockPos) -> u8 {
            0
        }
        fn is_chunk_loaded(&self, pos: ChunkPos) -> bool {
            pos == self.chunk.pos
        }
        fn chunk_if_loaded(&self, pos: ChunkPos) -> Option<&Chunk> {
            if pos == self.chunk.pos {
                Some(&self.chunk)
            } else {
                None
            }
        }
        fn height_at(&self, _x: i32, _z: i32) -> u16 {
            0
        }
    }

    fn test_atlas() -> AtlasIndex {
        let mut rects: BTreeMap<String, [u16; 4]> = BTreeMap::new();
        rects.insert("blocks/stone".to_string(), [0, 0, 16, 16]);
        rects.insert("missingno".to_string(), [16, 0, 16, 16]);
        AtlasIndex {
            rects,
            width: 256,
            height: 256,
            skipped: Vec::new(),
        }
    }

    fn assert_indices_in_bounds(mesh: &Mesh) {
        assert_eq!(mesh.indices.len() % 6, 0);
        assert_eq!(mesh.vertices.len(), mesh.indices.len() / 6 * 4);
        for &i in &mesh.indices {
            assert!((i as usize) < mesh.vertices.len(), "index {i} OOB");
        }
    }

    fn quads(mesh: &Mesh) -> usize {
        mesh.indices.len() / 6
    }

    #[test]
    fn single_stone_block_six_quads() {
        let (chunk, world) = TestWorld::stone_world();
        let out = mesh_chunk(&chunk, &world, &RenderOpts::default(), &test_atlas());
        assert_eq!(quads(&out.solid), 6);
        assert_eq!(out.solid.vertices.len(), 24);
        assert_eq!(out.solid.indices.len(), 36);
        assert_indices_in_bounds(&out.solid);
        assert!(out.cutout.is_empty());
        assert!(out.translucent.is_empty());
        // Up face fully bright: shade 1.0, white tint, AO 1.0.
        // (Filter by normal: side faces also have verts at y == 11.)
        assert!(out
            .solid
            .vertices
            .iter()
            .filter(|v| v.normal == [0, 127, 0])
            .all(|v| v.color[0] == 255));
        // Frozen record: light nibbles [block=0, sky=15], normal up.
        let up = out
            .solid
            .vertices
            .iter()
            .find(|v| v.normal == [0, 127, 0])
            .unwrap();
        assert_eq!(up.light, [0, 15]);
        assert_eq!(up.normal, [0, 127, 0]);
        // Atlas UVs: stone rect [0,0,16,16] in 256x256 -> u in
        // ~(0.002..0.060) of 65535, top corners v near 65535.
        assert!(out.solid.vertices.iter().any(|v| v.uv[1] > 60_000));
        assert!(out.solid.vertices.iter().all(|v| v.uv[0] < 10_000));
    }

    #[test]
    fn adjacent_stone_shared_faces_culled_ten_faces() {
        let mut c = Chunk::new(ChunkPos::new(0, 0));
        let stone = BlockState::new(BlockId::new(1), 0);
        c.set(8, 10, 8, stone).unwrap();
        c.set(9, 10, 8, stone).unwrap();
        let world = TestWorld::new(c.clone());
        let out = mesh_chunk(&c, &world, &RenderOpts::default(), &test_atlas());
        assert_eq!(quads(&out.solid), 10);
        assert_eq!(out.solid.vertices.len(), 40);
        assert_indices_in_bounds(&out.solid);
        // Merged compat path agrees on totals.
        let merged = mesh_chunk_merged(&c, &world, &RenderOpts::default(), &test_atlas());
        assert_eq!(quads(&merged), 10);
        assert_indices_in_bounds(&merged);
    }

    /// Find the one quad (4 consecutive verts, as pushed) whose verts
    /// all lie in the given world-space box.
    fn find_quad(mesh: &Mesh, lo: [f32; 3], hi: [f32; 3]) -> &[Vertex] {
        mesh.vertices
            .chunks_exact(4)
            .find(|q| {
                q.iter().all(|v| {
                    v.pos[0] >= lo[0]
                        && v.pos[0] <= hi[0]
                        && v.pos[1] >= lo[1]
                        && v.pos[1] <= hi[1]
                        && v.pos[2] >= lo[2]
                        && v.pos[2] <= hi[2]
                })
            })
            .expect("quad in box")
    }

    #[test]
    fn ao_corner_occluder_reduces_vertex_color() {
        // Target stone (8,10,8); occluder at (9,11,9): the diagonal
        // corner cell for the target's east-face top-south vertex.
        let mut c = Chunk::new(ChunkPos::new(0, 0));
        let stone = BlockState::new(BlockId::new(1), 0);
        c.set(8, 10, 8, stone).unwrap();
        c.set(9, 11, 9, stone).unwrap();
        let world = TestWorld::new(c.clone());
        let opts = RenderOpts {
            graphics: GraphicsMode::Fancy,
            smooth_lighting: true,
            mipmap_levels: 4,
        };
        let out = mesh_chunk(&c, &world, &opts, &test_atlas());
        // Target east face lies in plane x=9, y 10..11, z 8..9.
        let east = find_quad(&out.solid, [9.0, 10.0, 8.0], [9.0, 11.0, 9.0]);
        // East shade 0.6 -> 153. Occluded corner vertex (9,11,9):
        // AO mean(1,1,1,0.2)=0.8 -> 0.6*0.8*255 = 122.4 -> 122.
        let corner = east
            .iter()
            .find(|v| v.pos[1] == 11.0 && v.pos[2] == 9.0)
            .expect("corner vertex");
        assert_eq!(corner.color[0], 122, "occluded vertex color");
        for v in east
            .iter()
            .filter(|v| !(v.pos[1] == 11.0 && v.pos[2] == 9.0))
        {
            assert_eq!(v.color[0], 153, "unoccluded vertex {:?} color", v.pos);
        }
    }

    #[test]
    fn flat_path_without_smooth_lighting_has_no_ao() {
        let mut c = Chunk::new(ChunkPos::new(0, 0));
        let stone = BlockState::new(BlockId::new(1), 0);
        c.set(8, 10, 8, stone).unwrap();
        c.set(9, 11, 9, stone).unwrap();
        let world = TestWorld::new(c.clone());
        let opts = RenderOpts {
            graphics: GraphicsMode::Fancy,
            smooth_lighting: false,
            mipmap_levels: 4,
        };
        let out = mesh_chunk(&c, &world, &opts, &test_atlas());
        let east = find_quad(&out.solid, [9.0, 10.0, 8.0], [9.0, 11.0, 9.0]);
        assert!(east.iter().all(|v| v.color[0] == 153));
    }

    #[test]
    fn water_source_top_height_point_889() {
        let mut c = Chunk::new(ChunkPos::new(0, 0));
        c.set(8, 10, 8, BlockState::new(BlockId::new(8), 0))
            .unwrap();
        let world = TestWorld::new(c.clone());
        let out = mesh_chunk(&c, &world, &RenderOpts::default(), &test_atlas());
        assert!(out.solid.is_empty());
        assert!(!out.translucent.is_empty());
        assert_indices_in_bounds(&out.translucent);
        // Isolated source: corner height 1 - 1/9 = 0.888..., top face
        // 0.001 below it -> world y = 10.8879, i.e. ~.889.
        let max_y = out
            .translucent
            .vertices
            .iter()
            .map(|v| v.pos[1])
            .fold(f32::MIN, f32::max);
        let expect_top = 10.0 + (8.0f32 / 9.0) - 0.001;
        assert!(
            (max_y - expect_top).abs() < 0.002,
            "water top y {max_y}, want ~{expect_top}"
        );
        assert!((max_y - 10.889).abs() < 0.002, "water top ~.889: {max_y}");
        // 1 top + 1 bottom + 4 sides x 1 (single-sided;
        // the reversed back quads double-blended under no-cull) = 6.
        assert_eq!(quads(&out.translucent), 6);
        // Every water vertex carries the translucent-layer alpha
        // (0.82 x 255); the texture supplies the rest (~0.703).
        assert!(
            out.translucent
                .vertices
                .iter()
                .all(|v| v.color[3] == WATER_VERTEX_ALPHA),
            "water vertex alpha must be {WATER_VERTEX_ALPHA}"
        );
    }

    #[test]
    fn lava_faces_stay_opaque() {
        let mut c = Chunk::new(ChunkPos::new(0, 0));
        c.set(8, 10, 8, BlockState::new(BlockId::new(10), 0))
            .unwrap();
        let world = TestWorld::new(c.clone());
        let out = mesh_chunk(&c, &world, &RenderOpts::default(), &test_atlas());
        assert!(!out.translucent.is_empty());
        assert!(out.translucent.vertices.iter().all(|v| v.color[3] == 255));
    }

    /// World backed by two chunks side by side (x = 0..32), so
    /// cross-chunk neighbour reads are real.
    struct TwoChunkWorld {
        chunks: Vec<Chunk>,
    }

    impl WorldAccess for TwoChunkWorld {
        fn block(&self, pos: BlockPos) -> BlockState {
            if !(0..256).contains(&pos.y) {
                return BlockState::AIR;
            }
            match self.chunks.iter().find(|c| c.pos == pos.chunk_pos()) {
                Some(c) => c.get((pos.x & 15) as u8, pos.y as u16, (pos.z & 15) as u8),
                None => BlockState::AIR,
            }
        }
        fn biome(&self, _x: i32, _z: i32) -> BiomeId {
            BiomeId(1)
        }
        fn sky_light(&self, _pos: BlockPos) -> u8 {
            15
        }
        fn block_light(&self, _pos: BlockPos) -> u8 {
            0
        }
        fn is_chunk_loaded(&self, pos: ChunkPos) -> bool {
            self.chunks.iter().any(|c| c.pos == pos)
        }
        fn chunk_if_loaded(&self, pos: ChunkPos) -> Option<&Chunk> {
            self.chunks.iter().find(|c| c.pos == pos)
        }
        fn height_at(&self, _x: i32, _z: i32) -> u16 {
            0
        }
    }

    /// `(border, other)` side-quad counts for a translucent mesh:
    /// side quads carry a horizontal normal; border quads lie in
    /// the world plane x=16 (the (0,0)|(1,0) chunk seam).
    fn border_side_counts(mesh: &Mesh) -> (usize, usize) {
        let (mut border, mut other) = (0usize, 0usize);
        for quad in mesh.vertices.chunks_exact(4) {
            if quad[0].normal[1] != 0 {
                continue;
            }
            if quad.iter().all(|v| (v.pos[0] - 16.0).abs() < 0.01) {
                border += 1;
            } else {
                other += 1;
            }
        }
        (border, other)
    }

    fn water_plane_chunk(cx: i32) -> Chunk {
        let mut c = Chunk::new(ChunkPos::new(cx, 0));
        let water = BlockState::new(BlockId::new(8), 0);
        for x in 0..16u8 {
            for z in 0..16u8 {
                c.set(x, 10, z, water).unwrap();
            }
        }
        c
    }

    #[test]
    fn two_chunk_water_plane_no_border_side_quads() {
        // Flat source-water plane at y=10 spanning chunks (0,0) and
        // (1,0): the shared border is the world plane x=16. Same-level
        // fluids across the border must not emit side quads there
        // (they render as dark bands on the chunk grid); only the
        // outer perimeter toward loaded air chunks may have sides.
        let mut chunks = vec![water_plane_chunk(0), water_plane_chunk(1)];
        for (cx, cz) in [(-1, 0), (0, -1), (0, 1), (2, 0), (1, -1), (1, 1)] {
            chunks.push(Chunk::new(ChunkPos::new(cx, cz)));
        }
        let world = TwoChunkWorld { chunks };
        let atlas = test_atlas();
        let opts = RenderOpts::default();
        let (mut border_sides, mut outer_sides, mut total_quads) = (0, 0, 0);
        for chunk in &world.chunks[..2] {
            let out = mesh_chunk(chunk, &world, &opts, &atlas);
            assert_indices_in_bounds(&out.translucent);
            total_quads += quads(&out.translucent);
            let (b, o) = border_side_counts(&out.translucent);
            border_sides += b;
            outer_sides += o;
            // Snapshot path (section y=0 carries the y=10 plane) must
            // match live mesh quads and side culling exactly.
            let snap = MesherSnapshot::capture_section(chunk, &world, 0);
            let snap_out = mesh_section_snapshot(&snap, &opts, &atlas, None);
            assert_eq!(snap_out, out);
        }
        // 32x16 surface cells: top + bottom each, no internal sides.
        assert_eq!(total_quads, 2 * 32 * 16 + outer_sides);
        assert_eq!(outer_sides, 96, "perimeter sides toward loaded air emit");
        assert_eq!(border_sides, 0, "no side quads on the x=16 border");
    }

    #[test]
    fn water_border_sides_unloaded_vs_loaded_air_neighbour() {
        let atlas = test_atlas();
        let opts = RenderOpts::default();
        // Neighbour chunk (1,0) not loaded at all, while the west,
        // north and south neighbours are loaded air: the east border
        // faces unverified territory, so no sides there (the 48
        // known-air perimeter sides still emit).
        let lone = TwoChunkWorld {
            chunks: vec![
                water_plane_chunk(0),
                Chunk::new(ChunkPos::new(-1, 0)),
                Chunk::new(ChunkPos::new(0, -1)),
                Chunk::new(ChunkPos::new(0, 1)),
            ],
        };
        let out0 = mesh_chunk(&lone.chunks[0], &lone, &opts, &atlas);
        let (border, other) = border_side_counts(&out0.translucent);
        assert_eq!(border, 0, "no sides into an unloaded neighbour");
        assert_eq!(other, 48, "known perimeter sides still emit");
        assert_eq!(quads(&out0.translucent), 2 * 16 * 16 + 48);
        // Snapshot parity: the padded snapshot stores default air
        // for the unloaded east chunk, but `known_chunks` records it
        // as unloaded, so the east sides stay suppressed.
        let snap0 = MesherSnapshot::capture_section(&lone.chunks[0], &lone, 0);
        assert!(!snap0.is_chunk_known(ChunkPos::new(1, 0)));
        assert!(snap0.is_chunk_known(ChunkPos::new(0, 0)));
        assert_eq!(mesh_section_snapshot(&snap0, &opts, &atlas, None), out0);
        // Neighbour chunk loaded but air at the border: known-dry,
        // so the east sides emit again (16, one per z), both live
        // and through a snapshot captured against that world.
        let loaded_air = TwoChunkWorld {
            chunks: vec![
                water_plane_chunk(0),
                Chunk::new(ChunkPos::new(1, 0)),
                Chunk::new(ChunkPos::new(-1, 0)),
                Chunk::new(ChunkPos::new(0, -1)),
                Chunk::new(ChunkPos::new(0, 1)),
            ],
        };
        let out1 = mesh_chunk(&loaded_air.chunks[0], &loaded_air, &opts, &atlas);
        let (border, other) = border_side_counts(&out1.translucent);
        assert_eq!(border, 16, "sides toward loaded-air neighbour emit");
        assert_eq!(other, 48);
        let snap1 = MesherSnapshot::capture_section(&loaded_air.chunks[0], &loaded_air, 0);
        assert!(snap1.is_chunk_known(ChunkPos::new(1, 0)));
        assert_eq!(mesh_section_snapshot(&snap1, &opts, &atlas, None), out1);
    }

    #[test]
    fn glass_glass_faces_culled() {
        let mut c = Chunk::new(ChunkPos::new(0, 0));
        let glass = BlockState::new(BlockId::new(20), 0);
        c.set(8, 10, 8, glass).unwrap();
        c.set(9, 10, 8, glass).unwrap();
        let world = TestWorld::new(c.clone());
        let out = mesh_chunk(&c, &world, &RenderOpts::default(), &test_atlas());
        assert_eq!(quads(&out.cutout), 10);
        assert_indices_in_bounds(&out.cutout);
    }

    #[test]
    fn grass_block_emits_tinted_side_overlay() {
        let mut c = Chunk::new(ChunkPos::new(0, 0));
        c.set(8, 10, 8, BlockState::new(BlockId::new(2), 0))
            .unwrap();
        let world = TestWorld::new(c.clone());
        let out = mesh_chunk(&c, &world, &RenderOpts::default(), &test_atlas());
        assert_eq!(quads(&out.solid), 6);
        assert_eq!(quads(&out.cutout_mipped), 4);
        // Overlay verts tinted green-dominant (plains grass tint),
        // unlike the white-tinted side base element.
        assert!(out
            .cutout_mipped
            .vertices
            .iter()
            .any(|v| v.color[1] > v.color[0] && v.color[1] > v.color[2] && v.color[0] < 200));
        // Overlay offset pinned at 0.005 (was 0.002): the
        // east overlay sits at x = 9 + 0.005 and the south at
        // z = 9 + 0.005 for the block at (8,10,8); no vert remains
        // at the old 0.002 offset planes.
        let near = |x: f32, target: f32| (x - target).abs() < 1e-4;
        assert!(out
            .cutout_mipped
            .vertices
            .iter()
            .any(|v| near(v.pos[0], 9.005)));
        assert!(out
            .cutout_mipped
            .vertices
            .iter()
            .any(|v| near(v.pos[2], 9.005)));
        assert!(out
            .cutout_mipped
            .vertices
            .iter()
            .all(|v| !near(v.pos[0], 9.002) && !near(v.pos[2], 9.002)));
        // Top face (solid, normal up) tinted: green channel dominant.
        let top = out
            .solid
            .vertices
            .iter()
            .find(|v| v.normal == [0, 127, 0])
            .unwrap();
        assert!(top.color[1] > top.color[0] && top.color[1] > top.color[2]);
    }

    #[test]
    fn world_space_positions_for_offset_chunk() {
        // Frozen Vertex.pos is world space: chunk (2,-1) -> x base 32,
        // z base -16.
        let mut c = Chunk::new(ChunkPos::new(2, -1));
        c.set(0, 10, 0, BlockState::new(BlockId::new(1), 0))
            .unwrap();
        let world = TestWorld::new(c.clone());
        let out = mesh_chunk(&c, &world, &RenderOpts::default(), &test_atlas());
        assert_eq!(quads(&out.solid), 6);
        assert!(out
            .solid
            .vertices
            .iter()
            .all(|v| v.pos[0] >= 32.0 && v.pos[0] <= 33.0));
        assert!(out
            .solid
            .vertices
            .iter()
            .all(|v| v.pos[2] >= -16.0 && v.pos[2] <= -15.0));
    }

    #[test]
    fn grass_tint_plains_plausible_and_biome_table() {
        let c = grass_tint(0.8, 0.4);
        // Documented linear approximation; plains should land in a
        // yellow-green range, not an exact-vanilla claim.
        assert!(c[1] > c[0] && c[1] > c[2], "green dominant: {c:?}");
        assert!(c[0] > 100 && c[0] < 200);
        assert_eq!(biome_temp_rain(1), (0.8, 0.4));
        assert_eq!(biome_temp_rain(2), (2.0, 0.0));
        // Mutant plains (129) folds to parent.
        assert_eq!(biome_temp_rain(129), (0.8, 0.4));
    }

    #[test]
    fn empty_chunk_empty_mesh() {
        let c = Chunk::new(ChunkPos::new(3, -2));
        let world = TestWorld::new(c.clone());
        let out = mesh_chunk(&c, &world, &RenderOpts::default(), &test_atlas());
        assert!(out.is_empty());
        assert_eq!(out.total_quads(), 0);
    }

    /// Every `blocks/*.png` file in the prepared vanilla 1.8.9 tree
    /// (`local-assets/vanilla-1.8.9/assets/minecraft/textures/blocks/`,
    /// relative path without `.png`, prefixed `blocks/`), sorted.
    /// Generated from that directory listing; regenerate if the asset
    /// tree changes. Embedded so the test needs no filesystem access.
    const VANILLA_189_BLOCK_SPRITES: &[&str] = &[
        "blocks/anvil_base",
        "blocks/anvil_top_damaged_0",
        "blocks/anvil_top_damaged_1",
        "blocks/anvil_top_damaged_2",
        "blocks/beacon",
        "blocks/bed_feet_end",
        "blocks/bed_feet_side",
        "blocks/bed_feet_top",
        "blocks/bed_head_end",
        "blocks/bed_head_side",
        "blocks/bed_head_top",
        "blocks/bedrock",
        "blocks/bookshelf",
        "blocks/brewing_stand",
        "blocks/brewing_stand_base",
        "blocks/brick",
        "blocks/cactus_bottom",
        "blocks/cactus_side",
        "blocks/cactus_top",
        "blocks/cake_bottom",
        "blocks/cake_inner",
        "blocks/cake_side",
        "blocks/cake_top",
        "blocks/carrots_stage_0",
        "blocks/carrots_stage_1",
        "blocks/carrots_stage_2",
        "blocks/carrots_stage_3",
        "blocks/cauldron_bottom",
        "blocks/cauldron_inner",
        "blocks/cauldron_side",
        "blocks/cauldron_top",
        "blocks/clay",
        "blocks/coal_block",
        "blocks/coal_ore",
        "blocks/coarse_dirt",
        "blocks/cobblestone",
        "blocks/cobblestone_mossy",
        "blocks/cocoa_stage_0",
        "blocks/cocoa_stage_1",
        "blocks/cocoa_stage_2",
        "blocks/command_block",
        "blocks/comparator_off",
        "blocks/comparator_on",
        "blocks/crafting_table_front",
        "blocks/crafting_table_side",
        "blocks/crafting_table_top",
        "blocks/daylight_detector_inverted_top",
        "blocks/daylight_detector_side",
        "blocks/daylight_detector_top",
        "blocks/deadbush",
        "blocks/destroy_stage_0",
        "blocks/destroy_stage_1",
        "blocks/destroy_stage_2",
        "blocks/destroy_stage_3",
        "blocks/destroy_stage_4",
        "blocks/destroy_stage_5",
        "blocks/destroy_stage_6",
        "blocks/destroy_stage_7",
        "blocks/destroy_stage_8",
        "blocks/destroy_stage_9",
        "blocks/diamond_block",
        "blocks/diamond_ore",
        "blocks/dirt",
        "blocks/dirt_podzol_side",
        "blocks/dirt_podzol_top",
        "blocks/dispenser_front_horizontal",
        "blocks/dispenser_front_vertical",
        "blocks/door_acacia_lower",
        "blocks/door_acacia_upper",
        "blocks/door_birch_lower",
        "blocks/door_birch_upper",
        "blocks/door_dark_oak_lower",
        "blocks/door_dark_oak_upper",
        "blocks/door_iron_lower",
        "blocks/door_iron_upper",
        "blocks/door_jungle_lower",
        "blocks/door_jungle_upper",
        "blocks/door_spruce_lower",
        "blocks/door_spruce_upper",
        "blocks/door_wood_lower",
        "blocks/door_wood_upper",
        "blocks/double_plant_fern_bottom",
        "blocks/double_plant_fern_top",
        "blocks/double_plant_grass_bottom",
        "blocks/double_plant_grass_top",
        "blocks/double_plant_paeonia_bottom",
        "blocks/double_plant_paeonia_top",
        "blocks/double_plant_rose_bottom",
        "blocks/double_plant_rose_top",
        "blocks/double_plant_sunflower_back",
        "blocks/double_plant_sunflower_bottom",
        "blocks/double_plant_sunflower_front",
        "blocks/double_plant_sunflower_top",
        "blocks/double_plant_syringa_bottom",
        "blocks/double_plant_syringa_top",
        "blocks/dragon_egg",
        "blocks/dropper_front_horizontal",
        "blocks/dropper_front_vertical",
        "blocks/emerald_block",
        "blocks/emerald_ore",
        "blocks/enchanting_table_bottom",
        "blocks/enchanting_table_side",
        "blocks/enchanting_table_top",
        "blocks/end_stone",
        "blocks/endframe_eye",
        "blocks/endframe_side",
        "blocks/endframe_top",
        "blocks/farmland_dry",
        "blocks/farmland_wet",
        "blocks/fern",
        "blocks/fire_layer_0",
        "blocks/fire_layer_1",
        "blocks/flower_allium",
        "blocks/flower_blue_orchid",
        "blocks/flower_dandelion",
        "blocks/flower_houstonia",
        "blocks/flower_oxeye_daisy",
        "blocks/flower_paeonia",
        "blocks/flower_pot",
        "blocks/flower_rose",
        "blocks/flower_tulip_orange",
        "blocks/flower_tulip_pink",
        "blocks/flower_tulip_red",
        "blocks/flower_tulip_white",
        "blocks/furnace_front_off",
        "blocks/furnace_front_on",
        "blocks/furnace_side",
        "blocks/furnace_top",
        "blocks/glass",
        "blocks/glass_black",
        "blocks/glass_blue",
        "blocks/glass_brown",
        "blocks/glass_cyan",
        "blocks/glass_gray",
        "blocks/glass_green",
        "blocks/glass_light_blue",
        "blocks/glass_lime",
        "blocks/glass_magenta",
        "blocks/glass_orange",
        "blocks/glass_pane_top",
        "blocks/glass_pane_top_black",
        "blocks/glass_pane_top_blue",
        "blocks/glass_pane_top_brown",
        "blocks/glass_pane_top_cyan",
        "blocks/glass_pane_top_gray",
        "blocks/glass_pane_top_green",
        "blocks/glass_pane_top_light_blue",
        "blocks/glass_pane_top_lime",
        "blocks/glass_pane_top_magenta",
        "blocks/glass_pane_top_orange",
        "blocks/glass_pane_top_pink",
        "blocks/glass_pane_top_purple",
        "blocks/glass_pane_top_red",
        "blocks/glass_pane_top_silver",
        "blocks/glass_pane_top_white",
        "blocks/glass_pane_top_yellow",
        "blocks/glass_pink",
        "blocks/glass_purple",
        "blocks/glass_red",
        "blocks/glass_silver",
        "blocks/glass_white",
        "blocks/glass_yellow",
        "blocks/glowstone",
        "blocks/gold_block",
        "blocks/gold_ore",
        "blocks/grass_side",
        "blocks/grass_side_overlay",
        "blocks/grass_side_snowed",
        "blocks/grass_top",
        "blocks/gravel",
        "blocks/hardened_clay",
        "blocks/hardened_clay_stained_black",
        "blocks/hardened_clay_stained_blue",
        "blocks/hardened_clay_stained_brown",
        "blocks/hardened_clay_stained_cyan",
        "blocks/hardened_clay_stained_gray",
        "blocks/hardened_clay_stained_green",
        "blocks/hardened_clay_stained_light_blue",
        "blocks/hardened_clay_stained_lime",
        "blocks/hardened_clay_stained_magenta",
        "blocks/hardened_clay_stained_orange",
        "blocks/hardened_clay_stained_pink",
        "blocks/hardened_clay_stained_purple",
        "blocks/hardened_clay_stained_red",
        "blocks/hardened_clay_stained_silver",
        "blocks/hardened_clay_stained_white",
        "blocks/hardened_clay_stained_yellow",
        "blocks/hay_block_side",
        "blocks/hay_block_top",
        "blocks/hopper_inside",
        "blocks/hopper_outside",
        "blocks/hopper_top",
        "blocks/ice",
        "blocks/ice_packed",
        "blocks/iron_bars",
        "blocks/iron_block",
        "blocks/iron_ore",
        "blocks/iron_trapdoor",
        "blocks/itemframe_background",
        "blocks/jukebox_side",
        "blocks/jukebox_top",
        "blocks/ladder",
        "blocks/lapis_block",
        "blocks/lapis_ore",
        "blocks/lava_flow",
        "blocks/lava_still",
        "blocks/leaves_acacia",
        "blocks/leaves_big_oak",
        "blocks/leaves_birch",
        "blocks/leaves_jungle",
        "blocks/leaves_oak",
        "blocks/leaves_spruce",
        "blocks/lever",
        "blocks/log_acacia",
        "blocks/log_acacia_top",
        "blocks/log_big_oak",
        "blocks/log_big_oak_top",
        "blocks/log_birch",
        "blocks/log_birch_top",
        "blocks/log_jungle",
        "blocks/log_jungle_top",
        "blocks/log_oak",
        "blocks/log_oak_top",
        "blocks/log_spruce",
        "blocks/log_spruce_top",
        "blocks/melon_side",
        "blocks/melon_stem_connected",
        "blocks/melon_stem_disconnected",
        "blocks/melon_top",
        "blocks/mob_spawner",
        "blocks/mushroom_block_inside",
        "blocks/mushroom_block_skin_brown",
        "blocks/mushroom_block_skin_red",
        "blocks/mushroom_block_skin_stem",
        "blocks/mushroom_brown",
        "blocks/mushroom_red",
        "blocks/mycelium_side",
        "blocks/mycelium_top",
        "blocks/nether_brick",
        "blocks/nether_wart_stage_0",
        "blocks/nether_wart_stage_1",
        "blocks/nether_wart_stage_2",
        "blocks/netherrack",
        "blocks/noteblock",
        "blocks/obsidian",
        "blocks/piston_bottom",
        "blocks/piston_inner",
        "blocks/piston_side",
        "blocks/piston_top_normal",
        "blocks/piston_top_sticky",
        "blocks/planks_acacia",
        "blocks/planks_big_oak",
        "blocks/planks_birch",
        "blocks/planks_jungle",
        "blocks/planks_oak",
        "blocks/planks_spruce",
        "blocks/portal",
        "blocks/potatoes_stage_0",
        "blocks/potatoes_stage_1",
        "blocks/potatoes_stage_2",
        "blocks/potatoes_stage_3",
        "blocks/prismarine_bricks",
        "blocks/prismarine_dark",
        "blocks/prismarine_rough",
        "blocks/pumpkin_face_off",
        "blocks/pumpkin_face_on",
        "blocks/pumpkin_side",
        "blocks/pumpkin_stem_connected",
        "blocks/pumpkin_stem_disconnected",
        "blocks/pumpkin_top",
        "blocks/quartz_block_bottom",
        "blocks/quartz_block_chiseled",
        "blocks/quartz_block_chiseled_top",
        "blocks/quartz_block_lines",
        "blocks/quartz_block_lines_top",
        "blocks/quartz_block_side",
        "blocks/quartz_block_top",
        "blocks/quartz_ore",
        "blocks/rail_activator",
        "blocks/rail_activator_powered",
        "blocks/rail_detector",
        "blocks/rail_detector_powered",
        "blocks/rail_golden",
        "blocks/rail_golden_powered",
        "blocks/rail_normal",
        "blocks/rail_normal_turned",
        "blocks/red_sand",
        "blocks/red_sandstone_bottom",
        "blocks/red_sandstone_carved",
        "blocks/red_sandstone_normal",
        "blocks/red_sandstone_smooth",
        "blocks/red_sandstone_top",
        "blocks/redstone_block",
        "blocks/redstone_dust_cross",
        "blocks/redstone_dust_cross_overlay",
        "blocks/redstone_dust_line",
        "blocks/redstone_dust_line_overlay",
        "blocks/redstone_lamp_off",
        "blocks/redstone_lamp_on",
        "blocks/redstone_ore",
        "blocks/redstone_torch_off",
        "blocks/redstone_torch_on",
        "blocks/reeds",
        "blocks/repeater_off",
        "blocks/repeater_on",
        "blocks/sand",
        "blocks/sandstone_bottom",
        "blocks/sandstone_carved",
        "blocks/sandstone_normal",
        "blocks/sandstone_smooth",
        "blocks/sandstone_top",
        "blocks/sapling_acacia",
        "blocks/sapling_birch",
        "blocks/sapling_jungle",
        "blocks/sapling_oak",
        "blocks/sapling_roofed_oak",
        "blocks/sapling_spruce",
        "blocks/sea_lantern",
        "blocks/slime",
        "blocks/snow",
        "blocks/soul_sand",
        "blocks/sponge",
        "blocks/sponge_wet",
        "blocks/stone",
        "blocks/stone_andesite",
        "blocks/stone_andesite_smooth",
        "blocks/stone_diorite",
        "blocks/stone_diorite_smooth",
        "blocks/stone_granite",
        "blocks/stone_granite_smooth",
        "blocks/stone_slab_side",
        "blocks/stone_slab_top",
        "blocks/stonebrick",
        "blocks/stonebrick_carved",
        "blocks/stonebrick_cracked",
        "blocks/stonebrick_mossy",
        "blocks/tallgrass",
        "blocks/tnt_bottom",
        "blocks/tnt_side",
        "blocks/tnt_top",
        "blocks/torch_on",
        "blocks/trapdoor",
        "blocks/trip_wire",
        "blocks/trip_wire_source",
        "blocks/vine",
        "blocks/water_flow",
        "blocks/water_still",
        "blocks/waterlily",
        "blocks/web",
        "blocks/wheat_stage_0",
        "blocks/wheat_stage_1",
        "blocks/wheat_stage_2",
        "blocks/wheat_stage_3",
        "blocks/wheat_stage_4",
        "blocks/wheat_stage_5",
        "blocks/wheat_stage_6",
        "blocks/wheat_stage_7",
        "blocks/wool_colored_black",
        "blocks/wool_colored_blue",
        "blocks/wool_colored_brown",
        "blocks/wool_colored_cyan",
        "blocks/wool_colored_gray",
        "blocks/wool_colored_green",
        "blocks/wool_colored_light_blue",
        "blocks/wool_colored_lime",
        "blocks/wool_colored_magenta",
        "blocks/wool_colored_orange",
        "blocks/wool_colored_pink",
        "blocks/wool_colored_purple",
        "blocks/wool_colored_red",
        "blocks/wool_colored_silver",
        "blocks/wool_colored_white",
        "blocks/wool_colored_yellow",
    ];

    #[test]
    fn texture_names_exist_in_vanilla_189_blocks() {
        assert!(
            VANILLA_189_BLOCK_SPRITES.windows(2).all(|w| w[0] < w[1]),
            "sprite list must stay sorted"
        );
        // Every name `texture_name_for` can return (ids 0..=197 x
        // metas 0..15 x all faces) must be a real 1.8.9 file, or the
        // intentional "missingno" fallback (unhandled ids, and id 130
        // whose texture is entity-only; see `texture_name_for` docs).
        for id in 0u8..=197 {
            for meta in 0u8..=15 {
                for dir in FaceDir::ALL {
                    let name = texture_name_for(BlockState::new(BlockId::new(id), meta), dir);
                    assert!(
                        name == "missingno"
                            || VANILLA_189_BLOCK_SPRITES.binary_search(&name).is_ok(),
                        "id {id} meta {meta} dir {dir:?} -> {name} has no 1.8.9 file"
                    );
                }
            }
        }
        // Regression pins for the era-name fixes (names that used to
        // have no file and rendered as missingno).
        let tex = |id: u8, meta: u8, dir: FaceDir| {
            texture_name_for(BlockState::new(BlockId::new(id), meta), dir)
        };
        assert_eq!(
            tex(23, 0, FaceDir::North),
            "blocks/dispenser_front_horizontal"
        );
        assert_eq!(tex(24, 0, FaceDir::Up), "blocks/sandstone_top");
        assert_eq!(tex(24, 0, FaceDir::Down), "blocks/sandstone_bottom");
        assert_eq!(tex(24, 0, FaceDir::North), "blocks/sandstone_normal");
        assert_eq!(tex(25, 0, FaceDir::North), "blocks/noteblock");
        assert_eq!(tex(29, 0, FaceDir::North), "blocks/piston_side");
        assert_eq!(tex(35, 0, FaceDir::North), "blocks/wool_colored_white");
        assert_eq!(tex(35, 15, FaceDir::North), "blocks/wool_colored_black");
        assert_eq!(tex(48, 0, FaceDir::North), "blocks/cobblestone_mossy");
        assert_eq!(tex(91, 0, FaceDir::North), "blocks/pumpkin_face_on");
        assert_eq!(tex(95, 1, FaceDir::North), "blocks/glass_orange");
        assert_eq!(tex(102, 1, FaceDir::North), "blocks/glass_orange");
        assert_eq!(tex(168, 0, FaceDir::North), "blocks/prismarine_rough");
        assert_eq!(tex(168, 1, FaceDir::North), "blocks/prismarine_bricks");
        assert_eq!(tex(168, 2, FaceDir::North), "blocks/prismarine_dark");
        assert_eq!(tex(174, 0, FaceDir::North), "blocks/ice_packed");
        assert_eq!(tex(179, 0, FaceDir::Up), "blocks/red_sandstone_top");
        assert_eq!(tex(179, 0, FaceDir::Down), "blocks/red_sandstone_bottom");
        assert_eq!(tex(179, 0, FaceDir::North), "blocks/red_sandstone_normal");
        // Intentional: ender chest texture is entity/chest/ender.png,
        // which the atlas (blocks/ + items/ only) never packs.
        assert_eq!(tex(130, 0, FaceDir::North), "missingno");
    }

    // -- real-model integration --------------------------------------
    //
    // Synthetic model tree replicating vanilla 1.8.9 geometry for
    // slab / stairs / fence / torch / grass (element boxes and face
    // cullfaces copied from the vanilla JSON shapes), loaded through
    // the real `BlockModelSet` filesystem loader.

    fn write_model_tree(tag: &str, files: &[(&str, &str)]) -> BlockModelSet {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let base = std::env::temp_dir().join(format!(
            "mc189-mesher-b3-{tag}-{}-{seq}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let mc = base.join("assets/minecraft");
        for (rel, text) in files {
            let p = mc.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, text).unwrap();
        }
        let set = BlockModelSet::load_from_prepared(&base).unwrap();
        let _ = std::fs::remove_dir_all(&base);
        set
    }

    const SYNTH_CUBE: &str = r##"{
        "textures": {"all": "blocks/stone"},
        "elements": [{"from":[0,0,0],"to":[16,16,16],"faces":{
            "down":{"uv":[0,0,16,16],"texture":"#all","cullface":"down"},
            "up":{"uv":[0,0,16,16],"texture":"#all","cullface":"up"},
            "north":{"uv":[0,0,16,16],"texture":"#all","cullface":"north"},
            "south":{"uv":[0,0,16,16],"texture":"#all","cullface":"south"},
            "west":{"uv":[0,0,16,16],"texture":"#all","cullface":"west"},
            "east":{"uv":[0,0,16,16],"texture":"#all","cullface":"east"}}}] }"##;

    const SYNTH_SLAB: &str = r##"{
        "textures": {"bottom":"blocks/stone_slab_top","top":"blocks/stone_slab_top","side":"blocks/stone_slab_side"},
        "elements": [{"from":[0,0,0],"to":[16,8,16],"faces":{
            "down":{"uv":[0,0,16,16],"texture":"#bottom","cullface":"down"},
            "up":{"uv":[0,0,16,16],"texture":"#top"},
            "north":{"uv":[0,8,16,16],"texture":"#side","cullface":"north"},
            "south":{"uv":[0,8,16,16],"texture":"#side","cullface":"south"},
            "west":{"uv":[0,8,16,16],"texture":"#side","cullface":"west"},
            "east":{"uv":[0,8,16,16],"texture":"#side","cullface":"east"}}}] }"##;

    const SYNTH_UPPER_SLAB: &str = r##"{
        "textures": {"bottom":"blocks/stone_slab_top","top":"blocks/stone_slab_top","side":"blocks/stone_slab_side"},
        "elements": [{"from":[0,8,0],"to":[16,16,16],"faces":{
            "down":{"uv":[0,0,16,16],"texture":"#bottom"},
            "up":{"uv":[0,0,16,16],"texture":"#top","cullface":"up"},
            "north":{"uv":[0,0,16,8],"texture":"#side","cullface":"north"},
            "south":{"uv":[0,0,16,8],"texture":"#side","cullface":"south"},
            "west":{"uv":[0,0,16,8],"texture":"#side","cullface":"west"},
            "east":{"uv":[0,0,16,8],"texture":"#side","cullface":"east"}}}] }"##;

    const SYNTH_STAIRS: &str = r##"{
        "textures": {"bottom":"blocks/planks_oak","top":"blocks/planks_oak","side":"blocks/planks_oak"},
        "elements": [
          {"from":[0,0,0],"to":[16,8,16],"faces":{
            "down":{"uv":[0,0,16,16],"texture":"#bottom","cullface":"down"},
            "up":{"uv":[0,0,16,16],"texture":"#top"},
            "north":{"uv":[0,8,16,16],"texture":"#side","cullface":"north"},
            "south":{"uv":[0,8,16,16],"texture":"#side","cullface":"south"},
            "west":{"uv":[0,8,16,16],"texture":"#side","cullface":"west"},
            "east":{"uv":[0,8,16,16],"texture":"#side","cullface":"east"}}},
          {"from":[8,8,0],"to":[16,16,16],"faces":{
            "down":{"uv":[8,0,16,16],"texture":"#bottom","cullface":"down"},
            "up":{"uv":[8,0,16,16],"texture":"#top","cullface":"up"},
            "north":{"uv":[0,0,8,8],"texture":"#side","cullface":"north"},
            "south":{"uv":[8,0,16,8],"texture":"#side","cullface":"south"},
            "west":{"uv":[0,0,16,8],"texture":"#side"},
            "east":{"uv":[0,0,16,16],"texture":"#side","cullface":"east"}}}] }"##;

    const SYNTH_FENCE_POST: &str = r##"{
        "textures": {"texture":"blocks/planks_oak"},
        "elements": [{"from":[6,0,6],"to":[10,16,10],"faces":{
            "down":{"uv":[6,6,10,10],"texture":"#texture","cullface":"down"},
            "up":{"uv":[6,6,10,10],"texture":"#texture","cullface":"up"},
            "north":{"uv":[6,0,10,16],"texture":"#texture"},
            "south":{"uv":[6,0,10,16],"texture":"#texture"},
            "west":{"uv":[6,0,10,16],"texture":"#texture"},
            "east":{"uv":[6,0,10,16],"texture":"#texture"}}}] }"##;

    const SYNTH_FENCE_EW: &str = r##"{
        "textures": {"texture":"blocks/planks_oak"},
        "elements": [
          {"from":[6,0,6],"to":[10,16,10],"faces":{
            "down":{"uv":[6,6,10,10],"texture":"#texture","cullface":"down"},
            "up":{"uv":[6,6,10,10],"texture":"#texture","cullface":"up"},
            "north":{"uv":[6,0,10,16],"texture":"#texture"},
            "south":{"uv":[6,0,10,16],"texture":"#texture"},
            "west":{"uv":[6,0,10,16],"texture":"#texture"},
            "east":{"uv":[6,0,10,16],"texture":"#texture"}}},
          {"from":[0,8,6],"to":[6,12,10],"faces":{
            "west":{"uv":[0,8,16,12],"texture":"#texture","cullface":"west"},
            "north":{"uv":[0,8,6,12],"texture":"#texture"}}},
          {"from":[10,8,6],"to":[16,12,10],"faces":{
            "east":{"uv":[0,8,16,12],"texture":"#texture","cullface":"east"},
            "north":{"uv":[10,8,16,12],"texture":"#texture"}}}] }"##;

    const SYNTH_TORCH: &str = r##"{
        "ambientocclusion": false,
        "textures": {"torch":"blocks/torch_on"},
        "elements": [
          {"from":[7,0,7],"to":[9,10,9],"shade":false,"faces":{
            "down":{"uv":[7,13,9,15],"texture":"#torch"},
            "up":{"uv":[7,6,9,8],"texture":"#torch"}}},
          {"from":[7,0,0],"to":[9,16,16],"shade":false,"faces":{
            "west":{"uv":[0,0,16,16],"texture":"#torch"},
            "east":{"uv":[0,0,16,16],"texture":"#torch"}}},
          {"from":[0,0,7],"to":[16,16,9],"shade":false,"faces":{
            "north":{"uv":[0,0,16,16],"texture":"#torch"},
            "south":{"uv":[0,0,16,16],"texture":"#torch"}}}] }"##;

    const SYNTH_GRASS: &str = r##"{
        "textures": {"bottom":"blocks/dirt","top":"blocks/grass_top","side":"blocks/grass_side","overlay":"blocks/grass_side_overlay"},
        "elements": [
          {"from":[0,0,0],"to":[16,16,16],"faces":{
            "down":{"uv":[0,0,16,16],"texture":"#bottom","cullface":"down"},
            "up":{"uv":[0,0,16,16],"texture":"#top","cullface":"up","tintindex":0},
            "north":{"uv":[0,0,16,16],"texture":"#side","cullface":"north"},
            "south":{"uv":[0,0,16,16],"texture":"#side","cullface":"south"},
            "west":{"uv":[0,0,16,16],"texture":"#side","cullface":"west"},
            "east":{"uv":[0,0,16,16],"texture":"#side","cullface":"east"}}},
          {"from":[0,0,0],"to":[16,16,16],"faces":{
            "north":{"uv":[0,0,16,16],"texture":"#overlay","tintindex":0,"cullface":"north"},
            "south":{"uv":[0,0,16,16],"texture":"#overlay","tintindex":0,"cullface":"south"},
            "west":{"uv":[0,0,16,16],"texture":"#overlay","tintindex":0,"cullface":"west"},
            "east":{"uv":[0,0,16,16],"texture":"#overlay","tintindex":0,"cullface":"east"}}}] }"##;

    fn synthetic_model_set() -> BlockModelSet {
        write_model_tree(
            "synthetic",
            &[
                (
                    "blockstates/stone_slab.json",
                    r##"{"variants":{"half=bottom":{"model":"half_slab_test"},"half=top":{"model":"upper_slab_test"}}}"##,
                ),
                (
                    "blockstates/oak_stairs.json",
                    r##"{"variants":{"facing=east,half=bottom,shape=straight":{"model":"stairs_test"},"facing=east,half=top,shape=straight":{"model":"stairs_test","x":180}}}"##,
                ),
                (
                    "blockstates/fence.json",
                    r##"{"variants":{"east=false,north=false,south=false,west=false":{"model":"fence_post_test"},"east=true,north=false,south=false,west=true":{"model":"fence_ew_test"}}}"##,
                ),
                (
                    "blockstates/torch.json",
                    r##"{"variants":{"facing=up":{"model":"torch_test"}}}"##,
                ),
                (
                    "blockstates/grass.json",
                    r##"{"variants":{"snowy=false":{"model":"grass_test"}}}"##,
                ),
                (
                    "blockstates/stone.json",
                    r##"{"variants":{"normal":{"model":"cube_test"}}}"##,
                ),
                ("models/block/cube_test.json", SYNTH_CUBE),
                ("models/block/half_slab_test.json", SYNTH_SLAB),
                ("models/block/upper_slab_test.json", SYNTH_UPPER_SLAB),
                ("models/block/stairs_test.json", SYNTH_STAIRS),
                ("models/block/fence_post_test.json", SYNTH_FENCE_POST),
                ("models/block/fence_ew_test.json", SYNTH_FENCE_EW),
                ("models/block/torch_test.json", SYNTH_TORCH),
                ("models/block/grass_test.json", SYNTH_GRASS),
            ],
        )
    }

    /// Atlas with a distinct 16px slot per sprite (slot = index).
    fn model_atlas() -> AtlasIndex {
        let names = [
            "blocks/stone",
            "blocks/dirt",
            "blocks/grass_top",
            "blocks/grass_side",
            "blocks/grass_side_overlay",
            "blocks/stone_slab_top",
            "blocks/stone_slab_side",
            "blocks/planks_oak",
            "blocks/torch_on",
            "missingno",
        ];
        let mut rects: BTreeMap<String, [u16; 4]> = BTreeMap::new();
        for (i, n) in names.iter().enumerate() {
            rects.insert(n.to_string(), [(i * 16) as u16, 0, 16, 16]);
        }
        AtlasIndex {
            rects,
            width: 256,
            height: 256,
            skipped: Vec::new(),
        }
    }

    fn u_in_slot(u: u16, slot: f32) -> bool {
        let lo = slot * 16.0 / 256.0 * 65535.0;
        let hi = (slot + 1.0) * 16.0 / 256.0 * 65535.0;
        (u as f32) >= lo - 1.0 && (u as f32) <= hi + 1.0
    }

    fn mesh_one(chunk: &Chunk, set: Option<&BlockModelSet>) -> MeshedChunk {
        let world = TestWorld::new(chunk.clone());
        mesh_chunk_with_models(chunk, &world, &RenderOpts::default(), &model_atlas(), set)
    }

    #[test]
    fn model_slab_half_height_and_side_culling() {
        let set = synthetic_model_set();
        let mut c = Chunk::new(ChunkPos::new(0, 0));
        c.set(8, 10, 8, BlockState::new(BlockId::new(44), 0))
            .unwrap();
        let out = mesh_one(&c, Some(&set));
        // Full slab element: 6 faces, but support is the bottom half
        // only (y in [10, 10.5]) where the placeholder cube reached 11.
        assert_eq!(quads(&out.solid), 6);
        assert!(out
            .solid
            .vertices
            .iter()
            .all(|v| v.pos[1] >= 10.0 && v.pos[1] <= 10.5));
        assert!(out.solid.vertices.iter().any(|v| v.pos[1] == 10.5));
        assert_indices_in_bounds(&out.solid);

        // Top-half slab (meta bit3): support [10.5, 11].
        let mut c = Chunk::new(ChunkPos::new(0, 0));
        c.set(8, 10, 8, BlockState::new(BlockId::new(44), 8))
            .unwrap();
        let out = mesh_one(&c, Some(&set));
        assert_eq!(quads(&out.solid), 6);
        assert!(out
            .solid
            .vertices
            .iter()
            .all(|v| v.pos[1] >= 10.5 && v.pos[1] <= 11.0));

        // Surrounded laterally and below by stone: the slab's four
        // side faces and bottom (all declared cullfaces) are culled;
        // only its top plane (y=10.5, no cullface) remains in the
        // slab box — strictly fewer slab quads than a cube's faces.
        let mut c = Chunk::new(ChunkPos::new(0, 0));
        let stone = BlockState::new(BlockId::new(1), 0);
        c.set(8, 10, 8, BlockState::new(BlockId::new(44), 0))
            .unwrap();
        c.set(9, 10, 8, stone).unwrap();
        c.set(7, 10, 8, stone).unwrap();
        c.set(8, 10, 9, stone).unwrap();
        c.set(8, 10, 7, stone).unwrap();
        c.set(8, 9, 8, stone).unwrap();
        let out = mesh_one(&c, Some(&set));
        let in_slab_box =
            |v: &Vertex| v.pos[0] >= 8.0 && v.pos[0] <= 9.0 && v.pos[2] >= 8.0 && v.pos[2] <= 9.0;
        let top_planes = out
            .solid
            .vertices
            .chunks_exact(4)
            .filter(|q| q.iter().all(|v| in_slab_box(v) && v.pos[1] == 10.5))
            .count();
        assert_eq!(top_planes, 1, "only the uncullable slab top remains");
        // No slab side quad survives: no horizontal-normal quad fully
        // inside the slab box (the stone below's top face at y=10 is
        // vertical-normal and legitimately remains).
        assert!(!out.solid.vertices.chunks_exact(4).any(|q| {
            q.iter()
                .all(|v| in_slab_box(v) && v.pos[1] >= 10.0 && v.pos[1] <= 10.5)
                && q.iter().all(|v| v.normal[1] == 0)
        }));
        // And no down-facing quad at the slab bottom plane y=10
        // inside the box (bottom culled by the stone below).
        assert!(!out.solid.vertices.chunks_exact(4).any(|q| {
            q.iter().all(|v| in_slab_box(v) && v.pos[1] == 10.0)
                && q.iter().all(|v| v.normal == [0, -127, 0])
        }));
    }

    #[test]
    fn model_stairs_quads_and_shape() {
        let set = synthetic_model_set();
        let mut c = Chunk::new(ChunkPos::new(0, 0));
        // Meta 3 = facing east, bottom half.
        c.set(8, 10, 8, BlockState::new(BlockId::new(53), 3))
            .unwrap();
        let out = mesh_one(&c, Some(&set));
        // Two elements x six faces, no neighbours to cull against.
        assert_eq!(quads(&out.solid), 12);
        assert_indices_in_bounds(&out.solid);
        // Tall back half only above y=10.5, and only on the east half.
        for v in &out.solid.vertices {
            if v.pos[1] > 10.5 {
                assert!(
                    v.pos[0] >= 8.5,
                    "upper step vert west of tall half: {:?}",
                    v.pos
                );
            }
        }
        assert!(out
            .solid
            .vertices
            .iter()
            .any(|v| v.pos[0] == 8.0 && v.pos[1] == 11.0 - 0.5));

        // Upside-down (meta 3|4): variant x=180 flips the base slab
        // to the top half (top plane at y=11); the step hangs in the
        // lower half, still only on the tall (east) side.
        let mut c = Chunk::new(ChunkPos::new(0, 0));
        c.set(8, 10, 8, BlockState::new(BlockId::new(53), 7))
            .unwrap();
        let out = mesh_one(&c, Some(&set));
        assert_eq!(quads(&out.solid), 12);
        assert!(out.solid.vertices.iter().any(|v| v.pos[1] == 11.0));
        for v in &out.solid.vertices {
            assert!(v.pos[1] >= 10.0 && v.pos[1] <= 11.0);
            if v.pos[1] < 10.5 {
                assert!(
                    v.pos[0] >= 8.5,
                    "lower step vert west of tall half: {:?}",
                    v.pos
                );
            }
        }
    }

    #[test]
    fn model_fence_post_and_connected_arms() {
        let set = synthetic_model_set();
        // Isolated: post only, inset footprint x/z in [8.375, 8.625].
        let mut c = Chunk::new(ChunkPos::new(0, 0));
        c.set(8, 10, 8, BlockState::new(BlockId::new(85), 0))
            .unwrap();
        let out = mesh_one(&c, Some(&set));
        assert_eq!(quads(&out.solid), 6);
        assert!(out.solid.vertices.iter().all(|v| v.pos[0] >= 8.375
            && v.pos[0] <= 8.625
            && v.pos[2] >= 8.375
            && v.pos[2] <= 8.625));

        // Stone neighbours east+west: connection key selects the
        // post+arms model; arms reach the block edges (x=8 and x=9)
        // in the arm band y in [10.5, 10.75].
        let mut c = Chunk::new(ChunkPos::new(0, 0));
        let stone = BlockState::new(BlockId::new(1), 0);
        c.set(8, 10, 8, BlockState::new(BlockId::new(85), 0))
            .unwrap();
        c.set(9, 10, 8, stone).unwrap();
        c.set(7, 10, 8, stone).unwrap();
        let out = mesh_one(&c, Some(&set));
        let arm_vert = |v: &Vertex, x: f32| {
            v.pos[0] == x
                && v.pos[1] >= 10.5
                && v.pos[1] <= 10.75
                && v.pos[2] >= 8.375
                && v.pos[2] <= 8.625
        };
        assert!(
            out.solid.vertices.iter().any(|v| arm_vert(v, 8.0)),
            "west arm reaches edge"
        );
        assert!(
            out.solid.vertices.iter().any(|v| arm_vert(v, 9.0)),
            "east arm reaches edge"
        );
        assert_indices_in_bounds(&out.solid);
    }

    #[test]
    fn model_torch_small_box_unshaded_cutout() {
        let set = synthetic_model_set();
        let mut c = Chunk::new(ChunkPos::new(0, 0));
        // Meta 5 = floor torch (facing=up).
        c.set(8, 10, 8, BlockState::new(BlockId::new(50), 5))
            .unwrap();
        let out = mesh_one(&c, Some(&set));
        assert_eq!(quads(&out.cutout), 6);
        assert!(out.solid.is_empty() && out.translucent.is_empty());
        // shade=false elements + ambientocclusion=false model:
        // every vertex full white, regardless of face direction.
        assert!(out
            .cutout
            .vertices
            .iter()
            .all(|v| v.color == [255, 255, 255, 255]));
        // The stick box [7,0,7]-[9,10,9] appears as small-footprint
        // quads (its up/down faces).
        assert!(out
            .cutout
            .vertices
            .chunks_exact(4)
            .any(|q| q.iter().all(|v| {
                v.pos[0] >= 8.4375 && v.pos[0] <= 8.5625 && v.pos[2] >= 8.4375 && v.pos[2] <= 8.5625
            })));
        assert_indices_in_bounds(&out.cutout);
    }

    #[test]
    fn model_grass_faces_textures_and_cullface() {
        let set = synthetic_model_set();
        let mut c = Chunk::new(ChunkPos::new(0, 0));
        c.set(8, 10, 8, BlockState::new(BlockId::new(2), 0))
            .unwrap();
        let out = mesh_one(&c, Some(&set));
        assert_eq!(quads(&out.solid), 6);
        assert_eq!(quads(&out.cutout_mipped), 4);
        let solid = &out.solid.vertices;
        // Per-face textures via atlas slots: top=grass_top(2),
        // bottom=dirt(1), sides=grass_side(3), overlay slot(4).
        assert!(solid
            .iter()
            .filter(|v| v.normal == [0, 127, 0])
            .all(|v| u_in_slot(v.uv[0], 2.0)));
        assert!(solid
            .iter()
            .filter(|v| v.normal == [0, -127, 0])
            .all(|v| u_in_slot(v.uv[0], 1.0)));
        assert!(solid
            .iter()
            .filter(|v| v.normal[1] == 0)
            .all(|v| u_in_slot(v.uv[0], 3.0)));
        assert!(out
            .cutout_mipped
            .vertices
            .iter()
            .all(|v| u_in_slot(v.uv[0], 4.0)));
        // Overlay offset 0.005 preserved (east overlay at x=9.005).
        assert!(out
            .cutout_mipped
            .vertices
            .iter()
            .any(|v| (v.pos[0] - 9.005).abs() < 1e-4));
        // Top tinted green-dominant (tintindex 0 -> grass tint).
        let top = solid.iter().find(|v| v.normal == [0, 127, 0]).unwrap();
        assert!(top.color[1] > top.color[0] && top.color[1] > top.color[2]);

        // Stone below: declared down cullface culls grass bottom
        // (5 grass faces left); stone's own top is culled by the
        // opaque grass (5 stone faces). Air-below case above kept 6.
        let stone = BlockState::new(BlockId::new(1), 0);
        let mut c = Chunk::new(ChunkPos::new(0, 0));
        c.set(8, 11, 8, BlockState::new(BlockId::new(2), 0))
            .unwrap();
        c.set(8, 10, 8, stone).unwrap();
        let out = mesh_one(&c, Some(&set));
        assert_eq!(quads(&out.solid), 10);
        assert_eq!(
            out.solid
                .vertices
                .iter()
                .filter(|v| v.normal == [0, -127, 0])
                .count(),
            4,
            "only the stone bottom faces down; grass bottom culled"
        );

        // Stone above: up cullface culls grass top.
        let mut c = Chunk::new(ChunkPos::new(0, 0));
        c.set(8, 10, 8, BlockState::new(BlockId::new(2), 0))
            .unwrap();
        c.set(8, 11, 8, stone).unwrap();
        let out = mesh_one(&c, Some(&set));
        assert_eq!(quads(&out.solid), 10);
        assert_eq!(
            out.solid
                .vertices
                .iter()
                .filter(|v| v.normal == [0, 127, 0])
                .count(),
            4,
            "only the stone top faces up; grass top culled"
        );
    }

    #[test]
    fn model_fallbacks_preserved() {
        let set = synthetic_model_set();
        // No set (legacy mesh_chunk): slab still emits nothing.
        let mut c = Chunk::new(ChunkPos::new(0, 0));
        c.set(8, 10, 8, BlockState::new(BlockId::new(44), 0))
            .unwrap();
        let out = mesh_one(&c, None);
        assert!(out.is_empty());

        // Empty set: stone falls back to the placeholder cube.
        let mut c = Chunk::new(ChunkPos::new(0, 0));
        c.set(8, 10, 8, BlockState::new(BlockId::new(1), 0))
            .unwrap();
        let out = mesh_one(&c, Some(&BlockModelSet::default()));
        assert_eq!(quads(&out.solid), 6);
        // With the synthetic set, stone resolves via the generic
        // `stone` blockstate (normal variant) to the cube model.
        let out = mesh_one(&c, Some(&set));
        assert_eq!(quads(&out.solid), 6);
        assert!(out.solid.vertices.iter().all(|v| u_in_slot(v.uv[0], 0.0)));

        // Unknown id with a set: placeholder cube (missingno slot),
        // never a panic, never the non-cube exclusion.
        let mut c = Chunk::new(ChunkPos::new(0, 0));
        c.set(8, 10, 8, BlockState::new(BlockId::new(200), 0))
            .unwrap();
        let out = mesh_one(&c, Some(&set));
        assert_eq!(quads(&out.solid), 6);
        assert!(out.solid.vertices.iter().all(|v| u_in_slot(v.uv[0], 9.0)));
    }

    #[test]
    fn model_real_tree_smoke() {
        let root = match std::env::var_os("CASCADE_ASSETS") {
            Some(v) if !v.is_empty() => std::path::PathBuf::from(v),
            _ => std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../local-assets/vanilla-1.8.9"),
        };
        if !root.join("assets/minecraft/blockstates").is_dir() {
            return; // soft-skip without runtime assets
        }
        let set = BlockModelSet::load_from_prepared(&root).unwrap();
        let mut c = Chunk::new(ChunkPos::new(0, 0));
        c.set(8, 64, 8, BlockState::new(BlockId::new(44), 0))
            .unwrap(); // stone slab
        c.set(10, 64, 8, BlockState::new(BlockId::new(53), 3))
            .unwrap(); // oak stairs east
        c.set(12, 64, 8, BlockState::new(BlockId::new(50), 5))
            .unwrap(); // torch up
        c.set(14, 64, 8, BlockState::new(BlockId::new(2), 0))
            .unwrap(); // grass
        c.set(8, 64, 12, BlockState::new(BlockId::new(85), 0))
            .unwrap(); // oak fence
        let out = mesh_one(&c, Some(&set));
        // slab 6 + stairs 12 + grass 6 + fence post 6 = 30 solid;
        // torch 6 cutout; grass overlay 4 cutout-mipped. All blocks
        // isolated (no shared faces), so counts are exact.
        assert_eq!(quads(&out.solid), 30, "solid: slab+stairs+grass+fence");
        assert_eq!(quads(&out.cutout), 6, "torch faces");
        assert_eq!(quads(&out.cutout_mipped), 4, "grass overlay");
        assert!(out.translucent.is_empty());
        // Slab support stays in the bottom half of its cell.
        assert!(out
            .solid
            .vertices
            .iter()
            .filter(|v| v.pos[0] >= 8.0 && v.pos[0] <= 9.0 && v.pos[2] >= 8.0 && v.pos[2] <= 9.0)
            .all(|v| v.pos[1] >= 64.0 && v.pos[1] <= 64.5));
        assert_indices_in_bounds(&out.solid);
        assert_indices_in_bounds(&out.cutout);
    }

    // -- section / snapshot parity ------------------------------------
    //
    // A column cut into 16-high sections, and the same column read
    // through an owned snapshot, must reproduce the column mesh
    // exactly (vertex order included; section indices rebased).

    /// Stub world with position-varying light/biome/neighbour
    /// fill, so light-cache and border reads are exercised
    /// beyond the uniform `TestWorld`.
    struct VarWorld {
        chunk: Chunk,
    }

    impl WorldAccess for VarWorld {
        fn block(&self, pos: BlockPos) -> BlockState {
            if pos.chunk_pos() == self.chunk.pos && (0..256).contains(&pos.y) {
                self.chunk
                    .get((pos.x & 15) as u8, pos.y as u16, (pos.z & 15) as u8)
            } else if (0..12).contains(&pos.y) {
                BlockState::new(BlockId::new(1), 0)
            } else {
                BlockState::AIR
            }
        }
        fn biome(&self, x: i32, z: i32) -> BiomeId {
            BiomeId([1, 4, 6, 5, 21][(x * 31 + z * 17).rem_euclid(5) as usize])
        }
        fn sky_light(&self, pos: BlockPos) -> u8 {
            (pos.x * 3 + pos.y * 5 + pos.z * 7).rem_euclid(16) as u8
        }
        fn block_light(&self, pos: BlockPos) -> u8 {
            if pos.x.rem_euclid(8) == 0 && pos.y.rem_euclid(16) == 0 {
                5
            } else {
                0
            }
        }
        fn is_chunk_loaded(&self, pos: ChunkPos) -> bool {
            pos == self.chunk.pos
        }
        fn chunk_if_loaded(&self, pos: ChunkPos) -> Option<&Chunk> {
            if pos == self.chunk.pos {
                Some(&self.chunk)
            } else {
                None
            }
        }
        fn height_at(&self, _x: i32, _z: i32) -> u16 {
            64
        }
    }

    /// Chunk exercising section borders (y 15/16 and 31/32), chunk
    /// borders (x/z 0 and 15), fluids, glass, leaves, grass and
    /// AO occluders across the borders.
    fn rich_chunk() -> Chunk {
        let mut c = Chunk::new(ChunkPos::new(0, 0));
        let stone = BlockState::new(BlockId::new(1), 0);
        let dirt = BlockState::new(BlockId::new(3), 0);
        let grass = BlockState::new(BlockId::new(2), 0);
        let glass = BlockState::new(BlockId::new(20), 0);
        let sand = BlockState::new(BlockId::new(12), 0);
        for x in 0..16u8 {
            for z in 0..16u8 {
                c.set(x, 12, z, stone).unwrap();
                c.set(x, 13, z, dirt).unwrap();
                if (x + z) % 3 == 0 {
                    c.set(x, 14, z, grass).unwrap();
                }
            }
        }
        // Border column at the chunk corner, crossing y=15/16.
        c.set(0, 15, 8, glass).unwrap();
        c.set(0, 16, 8, sand).unwrap();
        c.set(0, 17, 8, stone).unwrap();
        c.set(15, 31, 15, stone).unwrap();
        c.set(15, 32, 15, grass).unwrap();
        c.set(15, 20, 15, glass).unwrap();
        // AO occluder pair across the 15/16 border.
        c.set(8, 14, 8, stone).unwrap();
        c.set(9, 15, 9, stone).unwrap();
        c.set(9, 16, 9, stone).unwrap();
        c.set(8, 16, 8, dirt).unwrap();
        // Water body crossing the border, with a falling neighbour.
        c.set(5, 15, 5, BlockState::new(BlockId::new(8), 0))
            .unwrap();
        c.set(5, 16, 5, BlockState::new(BlockId::new(8), 3))
            .unwrap();
        c.set(6, 16, 5, BlockState::new(BlockId::new(9), 8))
            .unwrap();
        // Leaves cluster and a lone border block.
        c.set(3, 17, 3, BlockState::new(BlockId::new(18), 0))
            .unwrap();
        c.set(3, 18, 3, BlockState::new(BlockId::new(18), 1))
            .unwrap();
        c.set(0, 33, 0, stone).unwrap();
        c
    }

    /// Concatenate per-section meshes layer by layer, rebasing
    /// indices — the exact-order composition a column mesh must
    /// equal.
    fn concat_meshed(parts: &[MeshedChunk]) -> MeshedChunk {
        let mut out = MeshedChunk::empty();
        for part in parts {
            for layer in [
                RenderLayer::Solid,
                RenderLayer::CutoutMipped,
                RenderLayer::Cutout,
                RenderLayer::Translucent,
            ] {
                let m = part.layer(layer);
                let base = out.layer_mut(layer).vertices.len() as u32;
                out.layer_mut(layer).vertices.extend_from_slice(&m.vertices);
                out.layer_mut(layer)
                    .indices
                    .extend(m.indices.iter().map(|i| base + i));
            }
        }
        out
    }

    #[test]
    fn section_concat_equals_column_exact_placeholder() {
        let c = rich_chunk();
        let world = VarWorld { chunk: c.clone() };
        let atlas = model_atlas();
        let opts = RenderOpts::default();
        let column = mesh_chunk(&c, &world, &opts, &atlas);
        assert!(column.total_quads() > 100, "rich chunk must mesh");
        let parts: Vec<MeshedChunk> = (0..16u8)
            .map(|sy| mesh_section(&c, &world, sy, &opts, &atlas, None))
            .collect();
        assert_eq!(concat_meshed(&parts), column);
        // Range entry point: 0..16 is the column; sub-ranges are
        // the matching section concatenations.
        assert_eq!(
            mesh_sections(&c, &world, 0..16, &opts, &atlas, None),
            column
        );
        assert_eq!(
            mesh_sections(&c, &world, 1..3, &opts, &atlas, None),
            concat_meshed(&parts[1..3])
        );
        assert_eq!(
            mesh_sections(&c, &world, 2..2, &opts, &atlas, None),
            MeshedChunk::empty()
        );
    }

    #[test]
    fn section_concat_equals_column_exact_with_models() {
        let set = synthetic_model_set();
        let mut c = Chunk::new(ChunkPos::new(0, 0));
        // Model blocks straddling the y=15/16 section border.
        c.set(8, 15, 8, BlockState::new(BlockId::new(44), 0))
            .unwrap(); // bottom slab
        c.set(9, 16, 8, BlockState::new(BlockId::new(44), 8))
            .unwrap(); // top slab
        c.set(8, 16, 9, BlockState::new(BlockId::new(53), 3))
            .unwrap(); // stairs east
        c.set(10, 15, 8, BlockState::new(BlockId::new(2), 0))
            .unwrap(); // grass
        c.set(11, 16, 8, BlockState::new(BlockId::new(85), 0))
            .unwrap(); // fence
        c.set(12, 16, 8, BlockState::new(BlockId::new(50), 5))
            .unwrap(); // torch
        c.set(8, 14, 8, BlockState::new(BlockId::new(1), 0))
            .unwrap(); // stone support below slab
        c.set(7, 15, 8, BlockState::new(BlockId::new(1), 0))
            .unwrap();
        let world = VarWorld { chunk: c.clone() };
        let atlas = model_atlas();
        let opts = RenderOpts::default();
        let column = mesh_chunk_with_models(&c, &world, &opts, &atlas, Some(&set));
        assert!(column.total_quads() >= 30, "model blocks must mesh");
        let parts: Vec<MeshedChunk> = (0..16u8)
            .map(|sy| mesh_section(&c, &world, sy, &opts, &atlas, Some(&set)))
            .collect();
        assert_eq!(concat_meshed(&parts), column);
    }

    #[test]
    fn chunk_sections_concat_equals_column_and_each_section() {
        let c = rich_chunk();
        let world = VarWorld { chunk: c.clone() };
        let atlas = model_atlas();
        let opts = RenderOpts::default();
        let column = mesh_chunk(&c, &world, &opts, &atlas);
        let sections = mesh_chunk_sections(&c, &world, &opts, &atlas, None);
        assert_eq!(concat_meshed(&sections), column);
        for (sy, section) in sections.iter().enumerate() {
            assert_eq!(
                section,
                &mesh_section(&c, &world, sy as u8, &opts, &atlas, None),
                "section {sy}"
            );
        }
        // Model path: one shared run, same concatenation contract.
        let set = synthetic_model_set();
        let mut mc = Chunk::new(ChunkPos::new(0, 0));
        mc.set(8, 15, 8, BlockState::new(BlockId::new(44), 0))
            .unwrap();
        mc.set(9, 16, 8, BlockState::new(BlockId::new(44), 8))
            .unwrap();
        mc.set(8, 16, 9, BlockState::new(BlockId::new(53), 3))
            .unwrap();
        let mworld = VarWorld { chunk: mc.clone() };
        let msected = mesh_chunk_sections(&mc, &mworld, &opts, &atlas, Some(&set));
        assert_eq!(
            concat_meshed(&msected),
            mesh_chunk_with_models(&mc, &mworld, &opts, &atlas, Some(&set))
        );
    }

    #[test]
    fn snapshot_equals_live_column_and_sections() {
        let c = rich_chunk();
        let world = VarWorld { chunk: c.clone() };
        let atlas = model_atlas();
        let opts = RenderOpts::default();
        let live = mesh_chunk(&c, &world, &opts, &atlas);
        let snap = MesherSnapshot::capture_column(&c, &world);
        assert_eq!(mesh_section_snapshot(&snap, &opts, &atlas, None), live);
        assert_eq!(mesh_snapshot(&snap, &opts, &atlas, None), live);
        for sy in [0u8, 1, 2, 4, 15] {
            let s = MesherSnapshot::capture_section(&c, &world, sy);
            assert_eq!(
                mesh_section_snapshot(&s, &opts, &atlas, None),
                mesh_section(&c, &world, sy, &opts, &atlas, None),
                "section {sy}"
            );
        }
        // Snapshot of a model-path chunk: capture reads go through
        // the same rules with a model set attached at mesh time.
        let set = synthetic_model_set();
        let mut mc = Chunk::new(ChunkPos::new(0, 0));
        mc.set(8, 15, 8, BlockState::new(BlockId::new(44), 0))
            .unwrap();
        mc.set(8, 16, 8, BlockState::new(BlockId::new(2), 0))
            .unwrap();
        let mworld = VarWorld { chunk: mc.clone() };
        let msnap = MesherSnapshot::capture_column(&mc, &mworld);
        assert_eq!(
            mesh_section_snapshot(&msnap, &opts, &atlas, Some(&set)),
            mesh_chunk_with_models(&mc, &mworld, &opts, &atlas, Some(&set))
        );
    }

    /// Texture-resolution audit over the real asset tree: every
    /// block id 0..=197 x metas 0..=15 must resolve (real block
    /// model, fluid texture, or placeholder cube) to sprite names
    /// present in the production atlas built the way play.rs builds
    /// it (16px tiles, FirstFrame oversize, gutter 4). The only
    /// allowed unresolved ids are the vanilla entity-rendered
    /// blocks with no blockstate file (chest/ender/trapped chest,
    /// signs, skull, banners) plus barrier (invisible, no texture
    /// in vanilla). Name-level resolution runs for every meta; a
    /// baked-quad spot check runs at meta 0 per id. Soft-skips
    /// without the runtime asset tree.
    #[test]
    fn texture_audit_unresolved_only_entity_rendered() {
        let root = match std::env::var_os("CASCADE_ASSETS") {
            Some(v) if !v.is_empty() => std::path::PathBuf::from(v),
            _ => std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../local-assets/vanilla-1.8.9"),
        };
        if !root.join("assets/minecraft/blockstates").is_dir() {
            return;
        }
        const JUSTIFIED: &[u8] = &[54, 63, 68, 130, 144, 146, 166, 176, 177];
        let set = BlockModelSet::load_from_prepared(&root).unwrap();
        let builder = crate::atlas::AtlasBuilder::new(16, 4)
            .with_too_large_policy(crate::atlas::TooLargePolicy::FirstFrame)
            .with_gutter(crate::atlas::BLOCK_GUTTER);
        let (_img, atlas) = builder.build(&root).unwrap();
        let chunk = Chunk::new(ChunkPos::new(0, 0));
        let world = TestWorld::new(chunk.clone());
        let opts = RenderOpts::default();
        let m = Mesher::new_live(&chunk, &world, &opts, &atlas, Some(&set));
        let pos = BlockPos::new(8, 64, 8);
        // Resolved sprite names for one state at name level (no
        // geometry bake): explicit family, then generic fallbacks
        // mirroring `resolve_model_quads`, then any variant.
        let sprites_for = |state: BlockState| -> Option<Vec<String>> {
            let model_textures = |r: &crate::block_models::VariantRef| -> Option<Vec<String>> {
                let model = set.model(&r.model)?;
                Some(model.resolved_textures().into_values().collect())
            };
            if let Some((name, key)) = m.explicit_blockstate(pos, state) {
                if let Ok(r) = set.variant_for_key(&name, &key) {
                    if let Some(t) = model_textures(r) {
                        return Some(t);
                    }
                }
            }
            let name = Mesher::generic_blockstate_name(state)?;
            if let Ok(r) = set.variant_for_meta(&name, state.meta()) {
                if let Some(t) = model_textures(r) {
                    return Some(t);
                }
            }
            for key in ["", "normal", "inventory"] {
                if let Ok(r) = set.variant_for_key(&name, key) {
                    if let Some(t) = model_textures(r) {
                        return Some(t);
                    }
                }
            }
            let def = set.blockstate(&name)?;
            let r = def.variants.first()?.refs.first()?;
            model_textures(r)
        };
        let mut bad_ids: Vec<u8> = Vec::new();
        for id in 0u8..=197 {
            if id == 0 || JUSTIFIED.contains(&id) {
                continue;
            }
            for meta in 0u8..=15 {
                let state = BlockState::new(BlockId::new(id), meta);
                let bad = if is_fluid(state) {
                    let t = texture_name_for(state, FaceDir::Up);
                    t == "missingno" || atlas.get(t).is_none()
                } else if let Some(sprites) = sprites_for(state) {
                    sprites
                        .iter()
                        .any(|s| s == "missingno" || atlas.get(s).is_none())
                } else if !cube_model(state).is_empty() {
                    FaceDir::ALL.iter().any(|d| {
                        let t = texture_name_for(state, *d);
                        t == "missingno" || atlas.get(t).is_none()
                    })
                } else {
                    true
                };
                assert!(!bad, "unresolved texture id={id} meta={meta}");
            }
            // Baked spot check at meta 0 (real geometry path).
            let state = BlockState::new(BlockId::new(id), 0);
            if !is_fluid(state) {
                if let Some(quads) = m.resolve_model_quads(pos, state) {
                    for q in &quads {
                        assert!(
                            q.texture != "missingno" && atlas.get(&q.texture).is_some(),
                            "baked meta0 id={id} texture {} unresolved",
                            q.texture
                        );
                    }
                } else {
                    assert!(
                        !cube_model(state).is_empty() || is_non_cube_placeholder(BlockId::new(id)),
                        "meta0 id={id} neither model nor cube nor non-cube"
                    );
                    if !bad_ids.contains(&id) {
                        bad_ids.push(id);
                    }
                }
            }
        }
    }

    #[test]
    fn section_occlusion_visibility_matrix_directional() {
        assert_eq!(
            SectionOcclusion::all_air().exit_mask(VIS_ALL_FACES),
            VIS_ALL_FACES
        );
        let solid = SectionOcclusion::from_opaque_mask(|_, _, _| true);
        assert_eq!(solid.vis, 0);
        assert_eq!(solid.exit_mask(VIS_ALL_FACES), 0);
        assert_eq!(solid.occupancy, [u64::MAX; 64]);
        assert_eq!(SectionOcclusion::from_occupancy(solid.occupancy), solid);

        // A wall on x == 8 splits the section: -X and +X are not
        // visible from one another, while each side still connects
        // to the four side faces.
        let wall = SectionOcclusion::from_opaque_mask(|x, _, _| x == 8);
        let from_minus_x = wall.exit_mask(1 << 0);
        assert_eq!(
            from_minus_x & (1 << 1),
            0,
            "-X cannot reach +X through wall"
        );
        assert_ne!(from_minus_x & (1 << 0), 0);
        assert_eq!(from_minus_x & (0b1111 << 2), 0b1111 << 2);
        let from_plus_x = wall.exit_mask(1 << 1);
        assert_eq!(from_plus_x & (1 << 0), 0);
        assert_ne!(from_plus_x & (1 << 1), 0);

        // A one-cell doorway at (8, 0, 0) reconnects the two sides.
        let door = SectionOcclusion::from_opaque_mask(|x, y, z| x == 8 && !(y == 0 && z == 0));
        assert_ne!(door.exit_mask(1 << 0) & (1 << 1), 0);
        assert!(door.opaque_at(8, 1, 1));
        assert!(!door.opaque_at(8, 0, 0));
        // Rows for a component include the reverse direction too
        // (connectivity is symmetric).
        assert_ne!(door.exit_mask(1 << 1) & (1 << 0), 0);
    }

    #[test]
    fn section_occlusion_metadata_matches_mesher_opacity_and_snapshots() {
        let atlas = model_atlas();
        // All-air section still records occupancy metadata (all air).
        let empty_chunk = Chunk::new(ChunkPos::new(0, 0));
        let empty_world = VarWorld {
            chunk: empty_chunk.clone(),
        };
        let fancy = RenderOpts::default();
        let air_mesh = mesh_section(&empty_chunk, &empty_world, 0, &fancy, &atlas, None);
        assert_eq!(air_mesh.occlusion, Some(SectionOcclusion::all_air()));
        let air_snap = MesherSnapshot::capture_section(&empty_chunk, &empty_world, 0);
        let air_snap_mesh = mesh_section_snapshot(&air_snap, &fancy, &atlas, None);
        assert_eq!(air_snap_mesh.occlusion, air_mesh.occlusion);

        // Fancy leaves are not opaque; fast leaves are, matching
        // is_opaque_cube_opts / mesher face culling.
        let mut leaves = Chunk::new(ChunkPos::new(0, 0));
        leaves
            .set(8, 3, 8, BlockState::new(BlockId::new(18), 0))
            .unwrap();
        let leaves_world = VarWorld {
            chunk: leaves.clone(),
        };
        let fast = RenderOpts {
            graphics: GraphicsMode::Fast,
            ..RenderOpts::default()
        };
        let fancy_occ = mesh_section(&leaves, &leaves_world, 0, &fancy, &atlas, None)
            .occlusion
            .unwrap();
        let fast_occ = mesh_section(&leaves, &leaves_world, 0, &fast, &atlas, None)
            .occlusion
            .unwrap();
        assert!(!fancy_occ.opaque_at(8, 3, 8));
        assert_eq!(fancy_occ.occupancy, [0u64; 64]);
        assert!(fast_occ.opaque_at(8, 3, 8));
        assert_eq!(
            fast_occ
                .occupancy
                .iter()
                .map(|w| w.count_ones())
                .sum::<u32>(),
            1
        );

        // Non-trivial sections: metadata equals the bitmap built from
        // the mesher's own opacity predicate, for live, snapshot and
        // batched section entry points; the column path leaves it None.
        let c = rich_chunk();
        let world = VarWorld { chunk: c.clone() };
        for sy in 0..2u8 {
            for opts in [fancy, fast] {
                let live = mesh_section(&c, &world, sy, &opts, &atlas, None);
                let mut expected = [0u64; 64];
                for y in 0..16u8 {
                    for z in 0..16u8 {
                        for x in 0..16u8 {
                            let state = c.get(x, u16::from(sy) * 16 + u16::from(y), z);
                            if is_opaque_cube_opts(state, &opts) {
                                section_bits_set(
                                    &mut expected,
                                    y as usize * 256 + z as usize * 16 + x as usize,
                                );
                            }
                        }
                    }
                }
                let occ = live.occlusion.expect("section metadata present");
                assert_eq!(occ.occupancy, expected, "sy={sy} opacity parity");
                assert_eq!(occ, SectionOcclusion::from_occupancy(expected));
                let snap = MesherSnapshot::capture_section(&c, &world, sy);
                let snap_out = mesh_section_snapshot(&snap, &opts, &atlas, None);
                assert_eq!(snap_out.occlusion, Some(occ));
                // Concatenation equality ignores side metadata (PartialEq).
                assert_eq!(snap_out, live);
            }
        }
        let batch = mesh_chunk_sections(&c, &world, &fancy, &atlas, None);
        for sy in 0..16u8 {
            let per = mesh_section(&c, &world, sy, &fancy, &atlas, None);
            assert_eq!(batch[sy as usize].occlusion, per.occlusion, "batch sy={sy}");
        }
        assert!(mesh_chunk(&c, &world, &fancy, &atlas).occlusion.is_none());
    }

    #[test]
    fn empty_section_and_snapshot_defaults() {
        let mut c = Chunk::new(ChunkPos::new(0, 0));
        c.set(8, 10, 8, BlockState::new(BlockId::new(1), 0))
            .unwrap();
        let world = TestWorld::new(c.clone());
        let atlas = test_atlas();
        let opts = RenderOpts::default();
        assert_eq!(
            quads(&mesh_section(&c, &world, 0, &opts, &atlas, None).solid),
            6
        );
        assert!(mesh_section(&c, &world, 7, &opts, &atlas, None).is_empty());
        let snap = MesherSnapshot::capture_section(&c, &world, 7);
        assert!(mesh_section_snapshot(&snap, &opts, &atlas, None).is_empty());
        // Outside the padded range: air / 0 / Ocean defaults.
        let far = BlockPos::new(999, 999, 999);
        assert_eq!(snap.block_at(far), BlockState::AIR);
        assert_eq!(snap.sky_light_at(far), 0);
        assert_eq!(snap.block_light_at(far), 0);
        assert_eq!(snap.biome_at(999, 999), BiomeId(0));
    }
}
