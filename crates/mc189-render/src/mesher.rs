//! Chunk mesher (Agent 7 behavioral spec, see RESEARCH.md "Agent 7").
//! Replaces the N19 empty stub.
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
//! byte-identical to pre-B3 behaviour. `mesh_chunk_with_models` is
//! the B3 entry point: pass `Some(&set)` where `set` is a
//! `crate::block_models::BlockModelSet` loaded once from the assets
//! tree (`BlockModelSet::load_from_prepared`). **Integrator TODO**
//! (glow_renderer.rs is outside B3's file set): store an
//! `Option<BlockModelSet>` on `GlowRenderer` next to `atlas_index`,
//! add `set_block_models(...)` mirroring `set_atlas_index`, load the
//! set in play.rs next to the atlas, and change the one call in
//! `prepare_chunk` to
//! `mesher::mesh_chunk_with_models(chunk, nbrs, &opts,
//! &self.atlas_index, self.block_models.as_ref())`. Until then the
//! glow path keeps the placeholder — no signature break, no global
//! state (B2 provides no `OnceLock` singleton, deliberately).
//!
//! * `MeshedChunk { solid, cutout_mipped, cutout, translucent }` holds
//!   one `crate::Mesh` per render layer, because the landed
//!   `crate::Mesh { vertices, indices }` has no layer field and the
//!   glow backend draws one layer per `draw_mesh` call. Central must
//!   adapt `glow_renderer.rs::prepare_chunk` (currently
//!   `mesher::mesh_chunk(chunk, nbrs, &opts) -> Mesh`) to call this
//!   signature and store/upload per layer. A compatibility helper,
//!   [`mesh_chunk_merged`], merges the four buckets in painter's order
//!   into a single `Mesh` for a one-line interim adaptation.
//! * `atlas` is `crate::atlas::AtlasIndex`, not `crate::AtlasImage`:
//!   the landed `AtlasImage` is a bare RGBA pixel buffer with no
//!   sprite rectangles, so it cannot answer UV lookups. `AtlasIndex`
//!   is the landed sprite-name -> rect type (`atlas.rs`).
//! * Requires `pub mod atlas;` in `lib.rs` (not yet declared when
//!   this file was written; `atlas.rs` exists but is orphaned).
//!
//! # Frozen-type conventions honoured (from `lib.rs`)
//!
//! * [`Vertex`] is the frozen 32-byte record: world-space `pos`,
//!   `color` RGBA8 with directional shade + tint + AO baked in,
//!   `uv` u16-normalized (0..=65535) with v=1 at the *top* of a
//!   sprite, `light = [block_light, sky_light]` raw nibbles 0..=15
//!   (averaged where smooth lighting applies), `normal` i8.
//! * `RenderOpts` is the landed `{ graphics, smooth_lighting,
//!   mipmap_levels }`. There is no ambient-occlusion toggle field, so
//!   the Agent 7 AO condition reduces to the dispatch form:
//!   `smooth_lighting && block_light(own) == 0`. Fancy/fast leaves
//!   behaviour keys off `graphics == GraphicsMode::Fancy`.
//!   `mipmap_levels` is not consulted by the mesher (the
//!   cutout-mipped bucket exists regardless; filtering is a backend
//!   concern).
//!
//! # Simplifications / TODO registry join (v1 placeholders)
//!
//! * **Real block models (B3)**: when a `BlockModelSet` is supplied
//!   via [`mesh_chunk_with_models`], each non-fluid block resolves
//!   its blockstate variant (meta/family rules in
//!   `Mesher::explicit_blockstate` + generic fallbacks in
//!   `Mesher::generic_blockstate_name`) and is baked from
//!   `block_models::BuiltQuad`s — per-face textures, declared
//!   `cullface` culling (cull iff the neighbour in the cull
//!   direction hides the face per `should_cull`), `tintindex` biome
//!   tint dispatch, element `shade`, model `ambientocclusion`, and
//!   per-vertex AO/light via B2's `ao_sample_offsets` feeding the
//!   same averaging core as the cube path. Blocks the set cannot
//!   resolve (unknown id, unmapped family, missing variant/model)
//!   fall back to the placeholder path unchanged: cube via
//!   [`cube_model`]/`texture_name_for`, nothing for
//!   [`is_non_cube_placeholder`] blocks. Fluids (8..=11) always use
//!   the existing corner-height path, never block models (vanilla
//!   fluid models are not blockstate elements).
//! * **Grass overlay coplanar fix kept**: the real grass model
//!   overlay element is coplanar with the side faces; the model
//!   path offsets overlay quads 0.005 along their normal (the Wave 7
//!   placeholder fix) to avoid z-fighting. Documented deviation.
//! * **Stair shape / fence+wall heights simplified**: stair corner
//!   shapes (`outer_*`/`inner_*`) need neighbour-stair context and
//!   degrade to `shape=straight`; fence/pane connections *are*
//!   computed from neighbours (east/north/south/west keys), cobble
//!   wall (139) is not (placeholder cube). Snowy grass always
//!   resolves `snowy=false` (snow cover is not in meta).
//! * **AO corner-gating quirk skipped**: vanilla only consults the
//!   diagonal (corner) cell under specific conditions (a known
//!   off-by-one, RESEARCH Agent 7). v1 always consults it; replicate
//!   only after differential test T2 pins it down.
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
//!   tints are the Agent 7 constants.
//! * **Fluid corner heights use a weighted mean** of the same-family
//!   fluid cells meeting at each corner, x10 weight at level 0 /
//!   falling (meta >= 8), dry cells ignored. Formula-faithful to the
//!   Agent 7 summary (deficit `(lvl + 1) / 9`, top -0.001, raw side
//!   heights inset 0.001, single-sided sides since Wave 7, lower-half V) but a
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
// Output buckets
// ---------------------------------------------------------------------------

/// All layer buckets produced for one chunk by [`mesh_chunk`].
/// Each field is a landed `crate::Mesh` (world-space vertices).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MeshedChunk {
    pub solid: Mesh,
    pub cutout_mipped: Mesh,
    pub cutout: Mesh,
    pub translucent: Mesh,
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

    /// Directional face shade (Agent 7 / Agent 8): down 0.5, up 1.0,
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
/// resolving for them they emit nothing (pre-B3 behaviour);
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
        | 81 // cactus (near-cube, placeholder-skipped)
        | 83 // sugar cane
        | 85 // fence
        | 90 // tripwire
        | 92 // cake
        | 93 | 94 // comparator / repeater
        | 96 // trapdoor
        | 101 // barrier (invisible)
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
        1 => "blocks/stone",
        2 => match dir {
            FaceDir::Up => "blocks/grass_top",
            FaceDir::Down => "blocks/dirt",
            _ => "blocks/grass_side",
        },
        3 => "blocks/dirt",
        4 => "blocks/cobblestone",
        5 => match meta & 3 {
            1 => "blocks/planks_spruce",
            2 => "blocks/planks_birch",
            3 => "blocks/planks_jungle",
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
        12 => "blocks/sand",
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
        19 => "blocks/sponge",
        20 => "blocks/glass",
        21 => "blocks/lapis_ore",
        22 => "blocks/lapis_block",
        23 => "blocks/dispenser_front_horizontal",
        24 => match dir {
            FaceDir::Up => "blocks/sandstone_top",
            FaceDir::Down => "blocks/sandstone_bottom",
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
        61 | 62 => "blocks/furnace_side",
        73 | 74 => "blocks/redstone_ore",
        79 => "blocks/ice",
        80 => "blocks/snow",
        82 => "blocks/clay",
        84 => "blocks/jukebox_side",
        86 => "blocks/pumpkin_side",
        87 => "blocks/netherrack",
        88 => "blocks/soul_sand",
        89 => "blocks/glowstone",
        91 => "blocks/pumpkin_side",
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
        98 => "blocks/stonebrick",
        103 => "blocks/melon_side",
        110 => "blocks/mycelium_side",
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
        155 => "blocks/quartz_block_side",
        168 => match meta & 3 {
            1 => "blocks/prismarine_bricks",
            2 => "blocks/prismarine_dark",
            _ => "blocks/prismarine_rough",
        },
        169 => "blocks/sea_lantern",
        172 => "blocks/hardened_clay",
        173 => "blocks/coal_block",
        174 => "blocks/ice_packed",
        179 => match dir {
            FaceDir::Up => "blocks/red_sandstone_top",
            FaceDir::Down => "blocks/red_sandstone_bottom",
            _ => "blocks/red_sandstone_normal",
        },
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
fn sprite_uv(atlas: &AtlasIndex, name: &str, cu: f32, cv: f32) -> [u16; 2] {
    let [u0, v0, u1, v1] = atlas.uv_rect(name);
    let u = u0 + cu * (u1 - u0);
    let v_pixel = v1 - cv * (v1 - v0);
    let v_gl = 1.0 - v_pixel;
    [norm_u16(u), norm_u16(v_gl)]
}

fn color8(tint: [f32; 3], factor: f32) -> [u8; 4] {
    let c = |t: f32| (t.clamp(0.0, 1.0) * factor.clamp(0.0, 1.0) * 255.0).round() as u8;
    [c(tint[0]), c(tint[1]), c(tint[2]), 255]
}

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
    matches!(id, 20 | 95 | 102)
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
        18 => false, // leaves (fancy-mode opacity)
        79 => false, // ice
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
        20 | 95 | 102 => RenderLayer::Cutout, // glass family
        79 => RenderLayer::Translucent,       // ice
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
// local match on the raw biome byte (1.8.9 IDs, Agent 11 corrected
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
        return hex_rgb(0x005C_694E); // swamp grass #5C694E (Agent 7)
    }
    let c = grass_tint(temp, rain);
    rgb8(c[0], c[1], c[2])
}

fn leaves_tint_color(state: BlockState, centre_raw: u8, temp: f32, rain: f32) -> [f32; 3] {
    if is_swamp_raw(centre_raw) {
        return hex_rgb(0x0049_6137); // swamp foliage #496137 (Agent 7)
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
// Fluids (Agent 7 section 8, simplified but formula-faithful)
// ---------------------------------------------------------------------------

/// Height of one fluid cell by itself: falling (meta >= 8) -> 1.0;
/// otherwise `1 - (lvl + 1) / 9` where `lvl = meta & 7` (level 0
/// source -> 8/9 = 0.888..., level 7 -> 1/9). This is the
/// `(lvl + 1) / 9` deficit from the spec. `None` for non-fluids /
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
/// else 1 (Agent 7).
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

struct Mesher<'a> {
    chunk: &'a Chunk,
    nbrs: &'a dyn WorldAccess,
    opts: &'a RenderOpts,
    atlas: &'a AtlasIndex,
    /// Real block models (B3); `None` = placeholder-only path.
    models: Option<&'a BlockModelSet>,
    /// Mixed-brightness cache: world pos -> (sky, block), clamped 0..15.
    light_cache: HashMap<BlockPos, (f32, f32)>,
}

impl<'a> Mesher<'a> {
    /// Block at a world position. Inside the meshed chunk the snapshot
    /// `chunk` is authoritative; outside, `nbrs` is.
    fn block_at(&self, pos: BlockPos) -> BlockState {
        if pos.chunk_pos() == self.chunk.pos && (0..256).contains(&pos.y) {
            self.chunk
                .get((pos.x & 15) as u8, pos.y as u16, (pos.z & 15) as u8)
        } else {
            self.nbrs.block(pos)
        }
    }

    fn biome_at(&self, x: i32, z: i32) -> BiomeId {
        let cp = ChunkPos::new(x >> 4, z >> 4);
        if cp == self.chunk.pos {
            self.chunk.biome((x & 15) as u8, (z & 15) as u8)
        } else {
            self.nbrs.biome(x, z)
        }
    }

    /// Cached clamped `(sky, block)` light at a world position.
    fn light_at(&mut self, pos: BlockPos) -> (f32, f32) {
        if let Some(v) = self.light_cache.get(&pos) {
            return *v;
        }
        let sky = self.nbrs.sky_light(pos).min(15) as f32;
        let block = self.nbrs.block_light(pos).min(15) as f32;
        let v = (sky, block);
        self.light_cache.insert(pos, v);
        v
    }

    /// 3x3 XZ-averaged biome temp/rain around world (x, z) (Agent 7:
    /// average first, then sample the colormap once).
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

    /// Per-vertex AO factor and averaged light nibbles for one
    /// cube-face corner, returned as `(ao, sky, block)` f32s.
    ///
    /// AO path (caller guarantees smooth && blocklight == 0): four
    /// samples — the face-neighbour cell, the two tangent-side cells
    /// and the diagonal corner cell — each contributing 0.2 if
    /// opaque-cube else 1.0; vertex AO is their mean (practical
    /// values 1.0 / 0.8 / 0.6 / 0.4 for 0..3 occluders). Light
    /// channels are the mean of the same four samples with zero
    /// channels replaced by the centre (face-neighbour) cell's
    /// channel first.
    ///
    /// Flat path: single sample at the face-neighbour cell (bucket
    /// direction); AO factor 1.0.
    fn ao_and_light(
        &mut self,
        pos: BlockPos,
        dir: FaceDir,
        corner: [f32; 3],
        ao_path: bool,
    ) -> (f32, f32, f32) {
        let o = dir.offset();
        let centre = BlockPos::new(pos.x + o[0], pos.y + o[1], pos.z + o[2]);
        let centre_light = self.light_at(centre);
        if !ao_path {
            return (1.0, centre_light.0, centre_light.1);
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
        let sign = |a: usize| -> i32 {
            if corner[a] > 0.5 {
                1
            } else {
                -1
            }
        };
        let step = |base: BlockPos, a: usize, s: i32| -> BlockPos {
            let mut c = [base.x, base.y, base.z];
            c[a] += s;
            BlockPos::new(c[0], c[1], c[2])
        };
        let (t1, t2) = (tangents[0], tangents[1]);
        let side1 = step(centre, t1, sign(t1));
        let side2 = step(centre, t2, sign(t2));
        let corner_pos = step(side1, t2, sign(t2));

        self.ao_light_from_samples([centre, side1, side2, corner_pos], centre_light, true)
    }

    /// Shared AO/light averaging core (extracted from
    /// [`Self::ao_and_light`]; cube-path arithmetic unchanged).
    /// `samples` are `[centre, side1, side2, corner]` cells;
    /// `ao_path == false` yields the flat centre sample, factor 1.
    fn ao_light_from_samples(
        &mut self,
        samples: [BlockPos; 4],
        centre_light: (f32, f32),
        ao_path: bool,
    ) -> (f32, f32, f32) {
        if !ao_path {
            return (1.0, centre_light.0, centre_light.1);
        }
        let mut occ_sum = 0.0f32;
        let mut sky_sum = 0.0f32;
        let mut block_sum = 0.0f32;
        for p in samples {
            let s = self.block_at(p);
            occ_sum += if is_opaque_cube_opts(s, self.opts) {
                0.2
            } else {
                1.0
            };
            let (sky, block) = self.light_at(p);
            // Zero samples replaced by the centre cell FIRST.
            sky_sum += if sky == 0.0 { centre_light.0 } else { sky };
            block_sum += if block == 0.0 { centre_light.1 } else { block };
        }
        (occ_sum / 4.0, sky_sum / 4.0, block_sum / 4.0)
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
        // is 0 (Agent 7; landed RenderOpts has no AO toggle field).
        let own_block_light = self.nbrs.block_light(pos);
        let ao_path = self.opts.smooth_lighting && own_block_light == 0;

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
            let shade = dir.shade();
            let normal = dir.normal_i8();

            let mut verts = [Vertex::new([0.0; 3], [0; 4], [0; 2], [0; 2], normal); 4];
            for (i, corner) in face.corners.iter().enumerate() {
                let (ao, sky, block) = self.ao_and_light(pos, dir, *corner, ao_path);
                verts[i] = Vertex::new(
                    [wx + corner[0], wy + corner[1], wz + corner[2]],
                    color8(tint, shade * ao),
                    sprite_uv(self.atlas, tex, face.uvs[i][0], face.uvs[i][1]),
                    Self::light_nibbles(sky, block),
                    normal,
                );
            }
            push_quad(out.layer_mut(layer), verts);

            // Grass block special case (two-element model): a second,
            // tinted overlay element on the four sides only, in the
            // cutout-mipped layer (tintindex 0). Placeholder geometry
            // is the full side inset outward by 0.005 (Wave 7, was
            // 0.002 — depth precision with `FAR` reduced; vanilla's
            // overlay element is a partial strip; registry join will
            // supply the real element).
            if is_grass && dir.is_horizontal() {
                let gtint = grass_tint_color(centre_raw, temp, rain);
                let orect_name = "blocks/grass_side_overlay";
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
                    v.uv = sprite_uv(self.atlas, orect_name, face.uvs[i][0], face.uvs[i][1]);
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
    // Real block models (B3): resolution + quad emission. Reuses the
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

    /// Per-vertex AO/light for one model quad corner. Axis-aligned
    /// quads use B2's `ao_sample_offsets` (centre/side/corner cells)
    /// through the shared averaging core; diagonal quads fall back
    /// to the dominant-axis `ao_and_light` approximation.
    fn quad_ao_and_light(
        &mut self,
        pos: BlockPos,
        quad: &BuiltQuad,
        idx: usize,
        ao_enabled: bool,
    ) -> (f32, f32, f32) {
        if let Some(offsets) = quad.ao_sample_offsets() {
            let cell = |o: [i32; 3]| BlockPos::new(pos.x + o[0], pos.y + o[1], pos.z + o[2]);
            let samples = [
                cell(offsets[idx][0]),
                cell(offsets[idx][1]),
                cell(offsets[idx][2]),
                cell(offsets[idx][3]),
            ];
            let centre_light = self.light_at(samples[0]);
            return self.ao_light_from_samples(samples, centre_light, ao_enabled);
        }
        let dir = Self::quad_light_dir(quad);
        self.ao_and_light(pos, dir, quad.positions[idx], ao_enabled)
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
    /// grass overlay goes to CutoutMipped (pre-B3 pin), plant-like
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
            6 | 30 | 31 | 37 | 38 | 39 | 40 | 59 | 83 | 104 | 105 | 106 | 111 | 115 | 140 | 141
            | 142 | 175 => RenderLayer::CutoutMipped,
            // Alpha-test shapes (vanilla CUTOUT).
            27 | 28 | 50 | 51 | 55 | 63 | 65 | 66 | 68 | 69 | 75 | 76 | 131 | 132 | 144 | 157
            | 176 | 177 => RenderLayer::Cutout,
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
                    85 | 102 | 139 | 160 | 188 | 189 | 190 | 191 | 192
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
                    T.get((meta & 7) as usize)?.to_string(),
                    format!("half={half}"),
                )
            }
            182 if meta & 7 == 0 => ("red_sandstone_slab".to_string(), format!("half={half}")),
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
                (T.get((meta & 7) as usize)?.to_string(), String::new())
            }
            181 if meta & 7 == 0 => ("red_sandstone_double_slab".to_string(), String::new()),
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
            160 => ("glass_pane".to_string(), self.connection_key(pos)),
            102 => (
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
            161 => ("acacia_leaves".to_string(), "normal".to_string()),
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
                41 => "gold_block",
                42 => "iron_block",
                45 => "brick_block",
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
                179 => ["red_sandstone", "smooth_red_sandstone"].get((meta & 3) as usize)?,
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
            if def.variants.len() == 1 {
                if let Ok(quads) = set.build_quads(&name, &def.variants[0].key) {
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
        let own_block_light = self.nbrs.block_light(pos);
        let ao_path = self.opts.smooth_lighting && own_block_light == 0;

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
            let mut verts = [Vertex::new([0.0; 3], [0; 4], [0; 2], [0; 2], normal); 4];
            for (i, vert) in verts.iter_mut().enumerate() {
                let (ao, sky, block) = self.quad_ao_and_light(pos, quad, i, ao_enabled);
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
                    sprite_uv(self.atlas, &quad.texture, quad.uvs[i][0], quad.uvs[i][1]),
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

        let atlas = self.atlas;
        let mk = |p: [f32; 3], uv: [f32; 2], normal: [i8; 3], shade: f32, light: (f32, f32)| {
            Vertex::new(
                p,
                color8(tint, shade),
                sprite_uv(atlas, tex, uv[0], uv[1]),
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
        // Wave 7: the reversed (inside-facing) back quad is deleted —
        // under the renderer's global no-cull (`CULL_FACE` disabled in
        // the glow backend) a front+back pair at the same position
        // only double-blends the translucent side. Coupling: enabling
        // CULL_FACE must restore back quad, KD#17 residual.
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

    fn run(&mut self) -> MeshedChunk {
        let mut out = MeshedChunk::empty();
        let base_x = self.chunk.pos.x * 16;
        let base_z = self.chunk.pos.z * 16;
        for ly in 0..256u16 {
            for lz in 0..16u8 {
                for lx in 0..16u8 {
                    let state = self.chunk.get(lx, ly, lz);
                    if state.is_air() {
                        continue;
                    }
                    let pos = BlockPos::new(base_x + lx as i32, ly as i32, base_z + lz as i32);
                    if is_fluid(state) {
                        // Fluids always use the corner-height path,
                        // never block models (module docs).
                        self.mesh_fluid_block(&mut out, pos, state);
                    } else if let Some(quads) = self.resolve_model_quads(pos, state) {
                        self.mesh_model_block(&mut out, pos, state, &quads);
                    } else if !cube_model(state).is_empty() {
                        self.mesh_cube_block(&mut out, pos, state);
                    }
                    // else: known non-cube placeholder, emits nothing
                    // (no model resolved; see module docs).
                }
            }
        }
        out
    }
}

/// Mesh one chunk into the four render-layer buckets.
///
/// Iterates local `0..16 x 0..256 x 0..16`, culls cube faces against
/// `nbrs` neighbours (inside-chunk neighbours come from the `chunk`
/// snapshot), bakes directional shading (0.5/1.0/0.8/0.6) and biome
/// tints into vertex colour, and either flat neighbour-cell lighting
/// or the smooth per-vertex AO path (iff `opts.smooth_lighting &&
/// block_light(pos) == 0`; the landed `RenderOpts` has no AO toggle).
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

/// Mesh one chunk with real block models (B3 entry point).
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
    let mut m = Mesher {
        chunk,
        nbrs,
        opts,
        atlas,
        models,
        light_cache: HashMap::new(),
    };
    m.run()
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
        // 1 top + 1 bottom + 4 sides x 1 (single-sided since Wave 7;
        // the reversed back quads double-blended under no-cull) = 6.
        assert_eq!(quads(&out.translucent), 6);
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
        // Overlay offset pinned at 0.005 (Wave 7, was 0.002): the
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
        assert_eq!(tex(91, 0, FaceDir::North), "blocks/pumpkin_side");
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

    // -- B3 real-model integration --------------------------------------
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
            return; // soft-skip without runtime assets (as in B2)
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
}
