//! Minimal glow backend for the frozen [`Renderer`] trait.
//!
//! This is the ONLY glow-aware module in the crate. It owns an
//! `Arc<glow::Context>` (the `glow` crate is reached via
//! `eframe::glow`, so the context type is identical to the one eframe
//! hands out in `CreationContext` — no separate `glow` dependency, and
//! version unification is guaranteed by construction).
//!
//! v1 scope (explicitly simple, documented trade-offs):
//! - One shader program for everything: atlas texture × vertex colour
//!   × lightmap, `u_alpha_test` discard, manual linear fog.
//! - [`Renderer::draw_mesh`] (arbitrary, non-chunk meshes) re-uploads
//!   vertex/index data into scratch buffers on every call (immediate
//!   mode). Chunk meshes instead get persistent per-layer GPU buffers
//!   (own VAO/VBO/EBO, `STATIC_DRAW`) uploaded once in
//!   [`Renderer::prepare_chunk`] and stored alongside the CPU-side
//!   `MeshedChunk` per layer; [`GlowRenderer::draw_chunk`] then only
//!   binds + draws. Re-`prepare_chunk` / `remove_chunk` /
//!   [`GlowRenderer::destroy`] delete the old GPU buffers.
//! - `RenderLayer::Entity` draws sample the entity atlas (uploaded
//!   via `set_entity_atlas`: `NEAREST`, no mipmaps) on TEXTURE0 when
//!   one is set, else the block atlas; no shader change. Every draw
//!   rebinds TEXTURE0 and TEXTURE1 for its own layer, so an entity
//!   draw never leaks into subsequent block draws.
//! - No face culling, no MSAA control, no texture-array/atlas-shelf
//!   handling (the atlas arrives as one `AtlasImage`).
//! - [`Renderer::present`] is `gl.flush()` only: eframe owns the
//!   window framebuffer and swapping. Custom (non-eframe) hosts must
//!   call their own swap after `present`.
//!
//! Lifetime contract: a `GlowRenderer` must not outlive its GL
//! context. Call [`GlowRenderer::destroy`] before tearing the context
//! down if the handles should be released explicitly; dropping the
//! renderer without `destroy` leaks the GL objects into the (dying)
//! context, which is harmless at process/window shutdown.

use crate::atlas::AtlasIndex;
use crate::block_models::BlockModelSet;
use crate::mesher::{self, MeshedChunk};
use crate::{
    AtlasImage, Camera, Chunk, ChunkMeshHandle, ChunkPos, Environment, Lightmap16, Mesh,
    RenderError, RenderLayer, RenderOpts, Renderer, Vertex, WorldAccess,
};
use eframe::glow::{self, HasContext};
use std::collections::HashMap;
use std::sync::Arc;

/// Vertex record layout offsets (see `Vertex` in lib.rs, 32-byte stride).
const STRIDE: i32 = 32;
const OFF_POS: i32 = 0;
const OFF_COLOR: i32 = 12;
const OFF_UV: i32 = 16;
const OFF_LIGHT: i32 = 20;
const OFF_NORMAL: i32 = 22;

const VERT_SRC: &str = r#"#version 330 core
in vec3 a_pos;
in vec4 a_color;
in vec2 a_uv;
in vec2 a_light;
in vec3 a_normal;
uniform mat4 u_view_proj;
uniform vec3 u_cam_pos;
out vec2 v_uv;
out vec4 v_color;
out vec2 v_light;
out float v_dist;
void main() {
    v_uv = a_uv;
    v_color = a_color;
    v_light = a_light;
    v_dist = distance(a_pos, u_cam_pos);
    gl_Position = u_view_proj * vec4(a_pos, 1.0);
}
"#;

const FRAG_SRC: &str = r#"#version 330 core
uniform sampler2D u_atlas;
uniform sampler2D u_lightmap;
uniform float u_alpha_test;
uniform vec3 u_fog_color;
uniform float u_fog_start;
uniform float u_fog_end;
in vec2 v_uv;
in vec4 v_color;
in vec2 v_light;
in float v_dist;
out vec4 out_color;
void main() {
    vec4 tex = texture(u_atlas, v_uv);
    vec4 col = tex * v_color;
    if (col.a < u_alpha_test) discard;
    // a_light arrives u8-normalized (raw/255); raw is a 0..=15 nibble,
    // so *17.0 maps it to 0..=1 lightmap coordinates.
    vec2 light_uv = clamp(v_light * 17.0, 0.0, 1.0);
    vec3 light = texture(u_lightmap, light_uv).rgb;
    vec3 rgb = col.rgb * light;
    float denom = u_fog_end - u_fog_start;
    float fog = denom > 0.0
        ? clamp((v_dist - u_fog_start) / denom, 0.0, 1.0)
        : step(u_fog_start, v_dist);
    rgb = mix(rgb, u_fog_color, fog);
    out_color = vec4(rgb, col.a);
}
"#;

/// Serialize vertices field-by-field into zero-filled 32-byte records.
/// (Field-wise, not a raw struct copy: implicit tail padding in
/// `Vertex` is never read, and every uploaded byte is deterministic.)
fn serialize_vertices(vertices: &[Vertex]) -> Vec<u8> {
    let mut out = vec![0u8; vertices.len() * 32];
    for (i, v) in vertices.iter().enumerate() {
        let rec = &mut out[i * 32..(i + 1) * 32];
        for (j, component) in v.pos.iter().enumerate() {
            rec[j * 4..j * 4 + 4].copy_from_slice(&component.to_le_bytes());
        }
        rec[12..16].copy_from_slice(&v.color);
        for (j, component) in v.uv.iter().enumerate() {
            rec[16 + j * 2..18 + j * 2].copy_from_slice(&component.to_le_bytes());
        }
        rec[20..22].copy_from_slice(&v.light);
        for (j, component) in v.normal.iter().enumerate() {
            rec[22 + j] = *component as u8;
        }
        rec[25] = v.pad;
        // Bytes 26..32 stay zero (tail padding).
    }
    out
}

fn serialize_indices(indices: &[u32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(indices.len() * 4);
    for index in indices {
        out.extend_from_slice(&index.to_le_bytes());
    }
    out
}

/// Flip an RGBA8 image vertically (trait contract: first row is the
/// top; GL texture row 0 is v=0, the bottom). Caller has validated.
fn flip_vertical(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
    let row = width as usize * 4;
    let mut out = Vec::with_capacity(pixels.len());
    for y in 0..height as usize {
        let src_y = height as usize - 1 - y;
        out.extend_from_slice(&pixels[src_y * row..(src_y + 1) * row]);
    }
    out
}

fn compile_shader(
    gl: &glow::Context,
    shader_type: u32,
    source: &str,
) -> Result<glow::Shader, RenderError> {
    // Safety: `gl` is a live context owned by the caller; all handles
    // created here are passed back to the same context.
    unsafe {
        let shader = gl.create_shader(shader_type).map_err(RenderError::Gl)?;
        gl.shader_source(shader, source);
        gl.compile_shader(shader);
        if gl.get_shader_compile_status(shader) {
            Ok(shader)
        } else {
            let log = gl.get_shader_info_log(shader);
            gl.delete_shader(shader);
            Err(RenderError::ShaderCompile(log))
        }
    }
}

/// Chunk render layers in painter order; index into
/// [`PreparedGpu::layers`] via [`chunk_layer_index`].
const CHUNK_LAYERS: [RenderLayer; 4] = [
    RenderLayer::Solid,
    RenderLayer::CutoutMipped,
    RenderLayer::Cutout,
    RenderLayer::Translucent,
];

/// Opaque pass subset of [`CHUNK_LAYERS`] (spec §3): drawn by
/// [`GlowRenderer::draw_chunk_opaque`]. `Entity`/`Gui` are absent on
/// purpose — both alias the `Solid` slot (see [`chunk_layer_index`]
/// and `MeshedChunk::layer`), so listing `Entity` here would draw
/// the solid bucket a second time; the `Solid` draw already covers
/// that slot.
const OPAQUE_CHUNK_LAYERS: [RenderLayer; 3] = [
    RenderLayer::Solid,
    RenderLayer::CutoutMipped,
    RenderLayer::Cutout,
];

/// Translucent pass subset of [`CHUNK_LAYERS`] (spec §3): drawn by
/// [`GlowRenderer::draw_chunk_translucent`].
const TRANSLUCENT_CHUNK_LAYERS: [RenderLayer; 1] = [RenderLayer::Translucent];

/// Slot in [`PreparedGpu::layers`] for `layer`. `Entity`/`Gui` alias
/// `Solid`, matching `MeshedChunk::layer` (chunk meshing never
/// produces them; kept so the mapping is total).
fn chunk_layer_index(layer: RenderLayer) -> usize {
    match layer {
        RenderLayer::Solid | RenderLayer::Entity | RenderLayer::Gui => 0,
        RenderLayer::CutoutMipped => 1,
        RenderLayer::Cutout => 2,
        RenderLayer::Translucent => 3,
    }
}

/// Which texture a draw binds on TEXTURE0 (TEXTURE1 always carries
/// the lightmap). Pure selection logic for the entity binding
/// contract: the entity atlas is bound iff the draw layer is
/// [`RenderLayer::Entity`] *and* an entity texture is set; every
/// other case — all block layers, and Entity draws before any
/// `set_entity_atlas` — falls back to the block atlas. Stateless,
/// so a block draw after entity draws always re-selects the block
/// atlas (both draw paths rebind on every draw; nothing needs
/// restoring after an entity draw).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Texture0Source {
    BlockAtlas,
    EntityAtlas,
}

fn texture0_source(layer: RenderLayer, has_entity_texture: bool) -> Texture0Source {
    match (layer, has_entity_texture) {
        (RenderLayer::Entity, true) => Texture0Source::EntityAtlas,
        _ => Texture0Source::BlockAtlas,
    }
}

/// Upload-time `TEXTURE_MIN_FILTER` for a TEXTURE0 source (spec §3,
/// §5.1): filtering is a property of the *texture*, set once at
/// upload — never switched per layer/draw. The block atlas is
/// generated with mipmaps and sampled mipped
/// (`LINEAR_MIPMAP_LINEAR`) on every block layer; the entity atlas
/// has no mip chain and stays `NEAREST` always.
fn min_filter_for_source(src: Texture0Source) -> u32 {
    match src {
        Texture0Source::BlockAtlas => glow::LINEAR_MIPMAP_LINEAR,
        Texture0Source::EntityAtlas => glow::NEAREST,
    }
}

/// One persistent GPU layer buffer set. The VAO captures the VBO/EBO
/// bindings and attribute pointers, so drawing needs no `buffer_data`
/// and no per-draw attrib setup.
struct GpuLayer {
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    ebo: glow::Buffer,
    index_count: u32,
}

/// CPU mesh plus its persistent GPU buffers for one prepared chunk.
/// `layers[i]` is `Some` iff that layer was non-empty (and the upload
/// succeeded) at `prepare_chunk` time; `None` layers fall back to the
/// immediate `draw_mesh` path in `draw_chunk`.
struct PreparedGpu {
    meshed: MeshedChunk,
    layers: [Option<GpuLayer>; 4],
}

/// Glow-backed [`Renderer`]. See module docs for the v1 scope and the
/// GL-context lifetime contract.
pub struct GlowRenderer {
    gl: Arc<glow::Context>,
    program: Option<glow::Program>,
    vao: Option<glow::VertexArray>,
    vbo: Option<glow::Buffer>,
    ebo: Option<glow::Buffer>,
    atlas_texture: Option<glow::Texture>,
    /// Entity atlas (see `Renderer::set_entity_atlas`): bound on
    /// TEXTURE0 for `RenderLayer::Entity` draws only, per
    /// [`texture0_source`]. `None` until a valid image is set (and
    /// after `destroy`), in which case Entity draws use the block
    /// atlas exactly as before entity support landed.
    entity_texture: Option<glow::Texture>,
    lightmap_texture: Option<glow::Texture>,
    // Cached uniform locations (None = pruned by the compiler).
    u_view_proj: Option<glow::UniformLocation>,
    u_cam_pos: Option<glow::UniformLocation>,
    u_atlas: Option<glow::UniformLocation>,
    u_lightmap: Option<glow::UniformLocation>,
    u_alpha_test: Option<glow::UniformLocation>,
    u_fog_color: Option<glow::UniformLocation>,
    u_fog_start: Option<glow::UniformLocation>,
    u_fog_end: Option<glow::UniformLocation>,
    // Attribute locations resolved once in `new`; baked into the
    // scratch VAO and reused for every per-chunk VAO created in
    // `prepare_chunk` (a_normal is expected to be pruned by the
    // compiler in v1 since the vertex shader does not consume it).
    a_pos: Option<u32>,
    a_color: Option<u32>,
    a_uv: Option<u32>,
    a_light: Option<u32>,
    a_normal: Option<u32>,
    width: u32,
    height: u32,
    env: Environment,
    /// Sprite-name -> UV-rect index for the mesher (out-of-band: the
    /// frozen trait's `prepare_chunk` has no atlas parameter, and
    /// `AtlasImage` pixels alone cannot answer UV lookups). Set via
    /// [`Self::set_atlas_index`] alongside `set_atlas`; defaults to an
    /// empty index, for which mesher UVs degenerate to [0,0,0,0].
    atlas_index: AtlasIndex,
    /// Real block models for the mesher (B3): `Some` switches
    /// `prepare_chunk` to `mesher::mesh_chunk_with_models(..,
    /// Some(set))`; `None` (the default) keeps the placeholder
    /// path byte-identical (`mesh_chunk` delegates with `None`).
    /// Set via [`Self::set_block_models`] alongside
    /// [`Self::set_atlas_index`]; no global singleton by design.
    block_models: Option<BlockModelSet>,
    prepared: HashMap<ChunkPos, PreparedGpu>,
    handles: HashMap<ChunkPos, ChunkMeshHandle>,
    next_handle: u64,
}

impl GlowRenderer {
    /// Create a renderer on an existing glow context, compiling the
    /// shader program and setting up a scratch VAO/VBO/EBO triple for
    /// the immediate `draw_mesh` path (chunk layers get their own
    /// persistent buffers — see module docs). Also uploads a default
    /// full-bright lightmap so the first frame is not black if the
    /// host forgets `set_lightmap`.
    ///
    /// # Errors
    /// [`RenderError::ShaderCompile`], [`RenderError::ShaderLink`], or
    /// [`RenderError::Gl`] if any initial GL object creation fails.
    pub fn new(gl: Arc<glow::Context>) -> Result<Self, RenderError> {
        // Safety: context is live for the whole call (Arc held by self).
        let program = unsafe {
            let vs = compile_shader(&gl, glow::VERTEX_SHADER, VERT_SRC)?;
            let fs = compile_shader(&gl, glow::FRAGMENT_SHADER, FRAG_SRC)?;
            let program = gl.create_program().map_err(RenderError::Gl)?;
            gl.attach_shader(program, vs);
            gl.attach_shader(program, fs);
            gl.link_program(program);
            let linked = gl.get_program_link_status(program);
            let log = gl.get_program_info_log(program);
            gl.detach_shader(program, vs);
            gl.detach_shader(program, fs);
            gl.delete_shader(vs);
            gl.delete_shader(fs);
            if !linked {
                gl.delete_program(program);
                return Err(RenderError::ShaderLink(log));
            }
            program
        };

        let (
            u_view_proj,
            u_cam_pos,
            u_atlas,
            u_lightmap,
            u_alpha_test,
            u_fog_color,
            u_fog_start,
            u_fog_end,
        );
        let (a_pos, a_color, a_uv, a_light, a_normal);
        let (vao, vbo, ebo) = unsafe {
            // Safety: same live-context argument as above.
            u_view_proj = gl.get_uniform_location(program, "u_view_proj");
            u_cam_pos = gl.get_uniform_location(program, "u_cam_pos");
            u_atlas = gl.get_uniform_location(program, "u_atlas");
            u_lightmap = gl.get_uniform_location(program, "u_lightmap");
            u_alpha_test = gl.get_uniform_location(program, "u_alpha_test");
            u_fog_color = gl.get_uniform_location(program, "u_fog_color");
            u_fog_start = gl.get_uniform_location(program, "u_fog_start");
            u_fog_end = gl.get_uniform_location(program, "u_fog_end");
            a_pos = gl.get_attrib_location(program, "a_pos");
            a_color = gl.get_attrib_location(program, "a_color");
            a_uv = gl.get_attrib_location(program, "a_uv");
            a_light = gl.get_attrib_location(program, "a_light");
            a_normal = gl.get_attrib_location(program, "a_normal");

            let vao = gl.create_vertex_array().map_err(RenderError::Gl)?;
            let vbo = gl.create_buffer().map_err(RenderError::Gl)?;
            let ebo = gl.create_buffer().map_err(RenderError::Gl)?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ebo));
            // Attribute pointers are captured by the VAO and reference
            // `vbo`; per-draw we only rebind + refill the buffers.
            if let Some(loc) = a_pos {
                gl.enable_vertex_attrib_array(loc);
                gl.vertex_attrib_pointer_f32(loc, 3, glow::FLOAT, false, STRIDE, OFF_POS);
            }
            if let Some(loc) = a_color {
                gl.enable_vertex_attrib_array(loc);
                gl.vertex_attrib_pointer_f32(loc, 4, glow::UNSIGNED_BYTE, true, STRIDE, OFF_COLOR);
            }
            if let Some(loc) = a_uv {
                gl.enable_vertex_attrib_array(loc);
                gl.vertex_attrib_pointer_f32(loc, 2, glow::UNSIGNED_SHORT, true, STRIDE, OFF_UV);
            }
            if let Some(loc) = a_light {
                gl.enable_vertex_attrib_array(loc);
                gl.vertex_attrib_pointer_f32(loc, 2, glow::UNSIGNED_BYTE, true, STRIDE, OFF_LIGHT);
            }
            if let Some(loc) = a_normal {
                gl.enable_vertex_attrib_array(loc);
                gl.vertex_attrib_pointer_f32(loc, 3, glow::BYTE, true, STRIDE, OFF_NORMAL);
            }
            gl.bind_vertex_array(None);
            (vao, vbo, ebo)
        };

        let mut renderer = Self {
            gl,
            program: Some(program),
            vao: Some(vao),
            vbo: Some(vbo),
            ebo: Some(ebo),
            atlas_texture: None,
            entity_texture: None,
            lightmap_texture: None,
            u_view_proj,
            u_cam_pos,
            u_atlas,
            u_lightmap,
            u_alpha_test,
            u_fog_color,
            u_fog_start,
            u_fog_end,
            a_pos,
            a_color,
            a_uv,
            a_light,
            a_normal,
            width: 0,
            height: 0,
            env: Environment::default(),
            atlas_index: AtlasIndex::default(),
            block_models: None,
            prepared: HashMap::new(),
            handles: HashMap::new(),
            next_handle: 0,
        };
        renderer.set_lightmap(&Lightmap16::generate(1.0, 1.0));
        Ok(renderer)
    }

    /// Create on the glow context eframe provides in the app-creator
    /// callback (`cc.gl`, an `Arc<glow::Context>`).
    ///
    /// Requirements (eframe 0.29): the app must run with
    /// [`eframe::Renderer::Glow`] (the glow feature), and this must be
    /// called from the creation callback (on the GL thread, context
    /// current). Resources made there stay valid for later paint
    /// callbacks on the same context — the standard egui_glow pattern.
    /// Returns [`RenderError::NoGlContext`] when `cc.gl` is `None`
    /// (wgpu renderer or headless creation).
    pub fn new_from_eframe(cc: &eframe::CreationContext<'_>) -> Result<Self, RenderError> {
        let gl = cc.gl.clone().ok_or(RenderError::NoGlContext)?;
        Self::new(gl)
    }

    /// The underlying glow context (same `Arc` eframe handed out).
    pub fn gl(&self) -> &Arc<glow::Context> {
        &self.gl
    }

    /// CPU-side meshes currently stored by `prepare_chunk`.
    pub fn mesh_count(&self) -> usize {
        self.prepared.len()
    }

    /// Handle most recently issued for `pos`, if any.
    pub fn chunk_handle(&self, pos: ChunkPos) -> Option<ChunkMeshHandle> {
        self.handles.get(&pos).copied()
    }

    /// Set the sprite UV index used by `prepare_chunk` meshing.
    /// Call together with `Renderer::set_atlas` (same build product);
    /// see the `atlas_index` field docs.
    pub fn set_atlas_index(&mut self, index: AtlasIndex) {
        self.atlas_index = index;
    }

    /// The sprite UV index currently used by `prepare_chunk`.
    pub fn atlas_index(&self) -> &AtlasIndex {
        &self.atlas_index
    }

    /// Set the real block-model set used by `prepare_chunk`
    /// meshing (mirrors [`Self::set_atlas_index`]). `None` restores
    /// the placeholder cube path, byte-identical to pre-B3.
    pub fn set_block_models(&mut self, set: Option<BlockModelSet>) {
        self.block_models = set;
    }

    /// The block-model set currently used by `prepare_chunk`, if any.
    pub fn block_models(&self) -> Option<&BlockModelSet> {
        self.block_models.as_ref()
    }

    /// CPU-side per-layer meshes stored for `pos`.
    pub fn chunk_meshes(&self, pos: ChunkPos) -> Option<&MeshedChunk> {
        self.prepared.get(&pos).map(|p| &p.meshed)
    }

    /// CPU-side mesh stored for `pos` in `layer` (`Entity`/`Gui` alias
    /// `Solid` via `MeshedChunk::layer`, matching the mesher).
    pub fn chunk_mesh(&self, pos: ChunkPos, layer: RenderLayer) -> Option<&Mesh> {
        self.prepared.get(&pos).map(|p| p.meshed.layer(layer))
    }

    /// Texture to bind on TEXTURE0 for a draw of `layer`, per
    /// [`texture0_source`]: the entity texture iff `layer` is
    /// `Entity` and one is set, otherwise the block atlas. Shared
    /// by the immediate (`draw_mesh`) and persistent-GPU
    /// (`draw_gpu_layer`) paths so their TEXTURE0 binding can never
    /// diverge. Note the chunk-draw entry points only ever pass
    /// subsets of `CHUNK_LAYERS`
    /// (never `Entity` — `MeshedChunk::layer(Entity)` aliases the
    /// solid bucket, slot 0), so chunk draws always resolve to the
    /// block atlas here regardless of entity-texture state.
    fn texture0_for_layer(&self, layer: RenderLayer) -> Option<glow::Texture> {
        match texture0_source(layer, self.entity_texture.is_some()) {
            Texture0Source::EntityAtlas => self.entity_texture,
            Texture0Source::BlockAtlas => self.atlas_texture,
        }
    }

    /// Draw the stored prepared mesh for `pos` in painter order
    /// (`Solid`, `CutoutMipped`, `Cutout`, `Translucent`).
    ///
    /// Layers with persistent GPU buffers bind their VAO and draw
    /// with no `buffer_data` (the upload happened once in
    /// `prepare_chunk`); a layer without one (empty, or its upload
    /// failed / it was prepared after `destroy`) falls back to the
    /// immediate [`Renderer::draw_mesh`] path, which no-ops when
    /// destroyed.
    ///
    /// Temporarily takes the [`PreparedGpu`] out of `self.prepared`
    /// so each missing-buffer layer can be drawn via the `&mut self`
    /// `draw_mesh` call without holding a borrow of `self.prepared`
    /// across it, then re-inserts it. No-op if no mesh is stored for
    /// `pos`. Safe to call after [`Self::destroy`]: the GPU layers
    /// are gone and `draw_mesh` is a no-op then, and the entry is
    /// still re-inserted.
    pub fn draw_chunk(&mut self, pos: ChunkPos) {
        self.draw_chunk_layers(pos, &CHUNK_LAYERS);
    }

    /// Draw only the opaque chunk layers for `pos`
    /// (`Solid`, `CutoutMipped`, `Cutout`, in that order; spec §3).
    /// Inherent (not a [`Renderer`] trait method, which is frozen):
    /// callers that sort translucent chunks separately (back-to-front)
    /// draw every chunk's opaque pass first, then its translucent
    /// pass via [`Self::draw_chunk_translucent`]. `Entity`/`Gui` are
    /// not listed — they alias the `Solid` slot (see
    /// [`OPAQUE_CHUNK_LAYERS`]), already covered by the `Solid` draw.
    pub fn draw_chunk_opaque(&mut self, pos: ChunkPos) {
        self.draw_chunk_layers(pos, &OPAQUE_CHUNK_LAYERS);
    }

    /// Draw only the translucent chunk layer for `pos` (`Translucent`
    /// only; spec §3). See [`Self::draw_chunk_opaque`] for the
    /// two-pass calling pattern.
    pub fn draw_chunk_translucent(&mut self, pos: ChunkPos) {
        self.draw_chunk_layers(pos, &TRANSLUCENT_CHUNK_LAYERS);
    }

    /// Shared remove/reinsert implementation behind [`Self::draw_chunk`],
    /// [`Self::draw_chunk_opaque`] and [`Self::draw_chunk_translucent`]:
    /// draws `layers` for `pos` in slice order (persistent-GPU path
    /// where available, immediate fallback otherwise), exactly as
    /// `draw_chunk` did for all of [`CHUNK_LAYERS`].
    fn draw_chunk_layers(&mut self, pos: ChunkPos, layers: &[RenderLayer]) {
        let Some(prepared) = self.prepared.remove(&pos) else {
            return;
        };
        for layer in layers {
            let layer = *layer;
            if let Some(gpu) = prepared.layers[chunk_layer_index(layer)].as_ref() {
                self.draw_gpu_layer(gpu, layer);
            } else if !prepared.meshed.layer(layer).is_empty() {
                self.draw_mesh(prepared.meshed.layer(layer), layer);
            }
        }
        self.prepared.insert(pos, prepared);
    }

    /// Upload one layer mesh into a fresh persistent VAO/VBO/EBO
    /// (`STATIC_DRAW`). Returns `None` for an empty mesh or if any GL
    /// object creation fails (partially created objects are deleted),
    /// leaving the caller to fall back to the immediate path.
    fn upload_gpu_layer(&self, mesh: &Mesh) -> Option<GpuLayer> {
        if mesh.is_empty() {
            return None;
        }
        let vertex_bytes = serialize_vertices(&mesh.vertices);
        let index_bytes = serialize_indices(&mesh.indices);
        // Safety: live context; the new objects belong to it and are
        // returned to `self` (or deleted on failure below).
        unsafe {
            let gl = &*self.gl;
            let vao = gl.create_vertex_array().ok()?;
            let vbo = match gl.create_buffer() {
                Ok(b) => b,
                Err(_) => {
                    gl.delete_vertex_array(vao);
                    return None;
                }
            };
            let ebo = match gl.create_buffer() {
                Ok(b) => b,
                Err(_) => {
                    gl.delete_buffer(vbo);
                    gl.delete_vertex_array(vao);
                    return None;
                }
            };
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &vertex_bytes, glow::STATIC_DRAW);
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ebo));
            gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, &index_bytes, glow::STATIC_DRAW);
            // Same attribute layout as the scratch VAO in `new`;
            // capturing it per-VAO is what makes draws upload-free.
            if let Some(loc) = self.a_pos {
                gl.enable_vertex_attrib_array(loc);
                gl.vertex_attrib_pointer_f32(loc, 3, glow::FLOAT, false, STRIDE, OFF_POS);
            }
            if let Some(loc) = self.a_color {
                gl.enable_vertex_attrib_array(loc);
                gl.vertex_attrib_pointer_f32(loc, 4, glow::UNSIGNED_BYTE, true, STRIDE, OFF_COLOR);
            }
            if let Some(loc) = self.a_uv {
                gl.enable_vertex_attrib_array(loc);
                gl.vertex_attrib_pointer_f32(loc, 2, glow::UNSIGNED_SHORT, true, STRIDE, OFF_UV);
            }
            if let Some(loc) = self.a_light {
                gl.enable_vertex_attrib_array(loc);
                gl.vertex_attrib_pointer_f32(loc, 2, glow::UNSIGNED_BYTE, true, STRIDE, OFF_LIGHT);
            }
            if let Some(loc) = self.a_normal {
                gl.enable_vertex_attrib_array(loc);
                gl.vertex_attrib_pointer_f32(loc, 3, glow::BYTE, true, STRIDE, OFF_NORMAL);
            }
            gl.bind_vertex_array(None);
            Some(GpuLayer {
                vao,
                vbo,
                ebo,
                index_count: mesh.indices.len() as u32,
            })
        }
    }

    /// Draw one persistent layer: bind its VAO and draw, with no
    /// buffer uploads. State/texture/uniform setup mirrors
    /// `draw_mesh` so layer behaviour is identical either path:
    /// TEXTURE0 is resolved via `texture0_for_layer` (block atlas
    /// for every chunk layer this path is called with — see
    /// `texture0_for_layer` — and, should `Entity` ever be passed,
    /// the entity atlas when set, exactly as `draw_mesh`).
    fn draw_gpu_layer(&self, gpu: &GpuLayer, layer: RenderLayer) {
        let Some(_program) = self.program else {
            return; // destroyed
        };
        // Safety: live context; VAO/buffers/program belong to it.
        unsafe {
            let gl = &*self.gl;
            gl.use_program(self.program);
            gl.bind_vertex_array(Some(gpu.vao));
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, self.texture0_for_layer(layer));
            gl.active_texture(glow::TEXTURE0 + 1);
            gl.bind_texture(glow::TEXTURE_2D, self.lightmap_texture);
            gl.uniform_1_i32(self.u_atlas.as_ref(), 0);
            gl.uniform_1_i32(self.u_lightmap.as_ref(), 1);
            self.apply_layer_state(layer);
            gl.draw_elements(
                glow::TRIANGLES,
                gpu.index_count as i32,
                glow::UNSIGNED_INT,
                0,
            );
            gl.bind_vertex_array(None);
        }
    }

    /// Delete one layer's GL objects (if any). When already
    /// destroyed (`program` is `None`) the handles were deleted and
    /// cleared by `destroy`, so this only drops the names without
    /// touching a possibly-torn-down context.
    fn delete_gpu_layer(&self, layer: &mut Option<GpuLayer>) {
        if let Some(gpu) = layer.take() {
            if self.program.is_some() {
                // Safety: live context while `program` is `Some`
                // (see the lifetime contract on `destroy`).
                unsafe {
                    let gl = &*self.gl;
                    gl.delete_buffer(gpu.vbo);
                    gl.delete_buffer(gpu.ebo);
                    gl.delete_vertex_array(gpu.vao);
                }
            }
        }
    }

    fn delete_prepared_gpu(&self, prepared: &mut PreparedGpu) {
        for layer in prepared.layers.iter_mut() {
            self.delete_gpu_layer(layer);
        }
    }

    /// Environment most recently passed to `begin_frame`.
    pub fn environment(&self) -> &Environment {
        &self.env
    }

    /// Release all GL objects (textures, scratch + per-chunk buffers
    /// and VAOs, program).
    /// Idempotent; after `destroy` the renderer is inert (draws and
    /// uploads become no-ops) but still satisfies the trait. Must be
    /// called while the GL context is still alive.
    pub fn destroy(&mut self) {
        // Per-chunk GPU buffers first, while `program` is still
        // `Some` (the delete helpers key GL calls off it). CPU-side
        // meshes are kept, matching the pre-existing contract that
        // `chunk_mesh`/`mesh_count` still answer after `destroy`.
        // Take the map out so the `&self` delete helper does not
        // fight the `values_mut` borrow; restored right after.
        let mut prepared_map = std::mem::take(&mut self.prepared);
        for prepared in prepared_map.values_mut() {
            self.delete_prepared_gpu(prepared);
        }
        self.prepared = prepared_map;
        // Safety: caller contract is "context still alive" (see above).
        unsafe {
            if let Some(tex) = self.atlas_texture.take() {
                self.gl.delete_texture(tex);
            }
            if let Some(tex) = self.entity_texture.take() {
                self.gl.delete_texture(tex);
            }
            if let Some(tex) = self.lightmap_texture.take() {
                self.gl.delete_texture(tex);
            }
            if let Some(buf) = self.vbo.take() {
                self.gl.delete_buffer(buf);
            }
            if let Some(buf) = self.ebo.take() {
                self.gl.delete_buffer(buf);
            }
            if let Some(vao) = self.vao.take() {
                self.gl.delete_vertex_array(vao);
            }
            if let Some(program) = self.program.take() {
                self.gl.delete_program(program);
            }
        }
    }

    fn aspect(&self) -> f32 {
        if self.height == 0 {
            1.0
        } else {
            self.width as f32 / self.height as f32
        }
    }

    /// Per-layer GL state + alpha uniform. Called at the top of every
    /// draw so state never leaks between layers/frames.
    ///
    /// Deliberately does NOT touch the min filter (or the active
    /// texture unit): filtering is by *texture*, set once at upload
    /// via [`min_filter_for_source`] — the block atlas is
    /// `LINEAR_MIPMAP_LINEAR` with generated mipmaps on every layer
    /// (including `Solid`/`Translucent`, which the old per-draw
    /// switch forced to `NEAREST`), and the entity atlas is
    /// `NEAREST` with no mip chain whenever it is bound. Both callers
    /// (`draw_mesh`, `draw_gpu_layer`) have already bound the correct
    /// TEXTURE0 texture for `layer` (see `texture0_for_layer`) and the
    /// lightmap on TEXTURE1.
    ///
    /// Safety: live-context argument as in `new`.
    unsafe fn apply_layer_state(&self, layer: RenderLayer) {
        let gl = &*self.gl;
        let alpha_test = match layer {
            RenderLayer::Solid => 0.0,
            RenderLayer::CutoutMipped => 0.5,
            RenderLayer::Cutout | RenderLayer::Entity => 0.5,
            RenderLayer::Translucent => 0.01,
            RenderLayer::Gui => 0.0,
        };
        gl.uniform_1_f32(self.u_alpha_test.as_ref(), alpha_test);
        match layer {
            RenderLayer::Translucent | RenderLayer::Gui => {
                gl.enable(glow::BLEND);
                gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
            }
            _ => gl.disable(glow::BLEND),
        }
        if layer == RenderLayer::Gui {
            gl.disable(glow::DEPTH_TEST);
        } else {
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LEQUAL);
        }
        // Translucent geometry must not write depth (sort artifacts);
        // every other layer restores writes here, every draw.
        gl.depth_mask(layer != RenderLayer::Translucent);
        gl.disable(glow::CULL_FACE);
    }
}

impl Renderer for GlowRenderer {
    fn resize(&mut self, w: u32, h: u32) {
        self.width = w;
        self.height = h;
    }

    fn set_atlas(&mut self, atlas: &AtlasImage) {
        if atlas.validate().is_err() {
            return; // keep previous texture (trait returns ())
        }
        let flipped = flip_vertical(atlas.width, atlas.height, &atlas.pixels);
        // Safety: live context; on texture-creation failure the old
        // texture is kept untouched.
        unsafe {
            let gl = &*self.gl;
            let texture = match gl.create_texture() {
                Ok(t) => t,
                Err(_) => return,
            };
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA as i32,
                atlas.width as i32,
                atlas.height as i32,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                Some(&flipped),
            );
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MAG_FILTER,
                glow::NEAREST as i32,
            );
            // Filter-by-texture (see `min_filter_for_source`): the
            // block atlas is mipped here, once, and sampled mipped
            // on every layer (no per-draw MIN_FILTER switching).
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MIN_FILTER,
                min_filter_for_source(Texture0Source::BlockAtlas) as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_WRAP_S,
                glow::CLAMP_TO_EDGE as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_WRAP_T,
                glow::CLAMP_TO_EDGE as i32,
            );
            gl.generate_mipmap(glow::TEXTURE_2D);
            gl.bind_texture(glow::TEXTURE_2D, None);
            if let Some(old) = self.atlas_texture.replace(texture) {
                gl.delete_texture(old);
            }
        }
    }

    fn set_entity_atlas(&mut self, atlas: &AtlasImage) {
        // Same keep-previous rule as `set_atlas`: an invalid image
        // (or a texture-creation failure) leaves any previously
        // uploaded entity texture untouched.
        if atlas.validate().is_err() {
            return;
        }
        let flipped = flip_vertical(atlas.width, atlas.height, &atlas.pixels);
        // Safety: live context; on texture-creation failure the old
        // texture is kept untouched. Upload mirrors `set_atlas`
        // except sampling: `NEAREST` min *and* mag and NO
        // `generate_mipmap` (entity atlas is sampled nearest with
        // no mip chain — a mipmapped min filter on this texture
        // would be incomplete and sample black).
        unsafe {
            let gl = &*self.gl;
            let texture = match gl.create_texture() {
                Ok(t) => t,
                Err(_) => return,
            };
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA as i32,
                atlas.width as i32,
                atlas.height as i32,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                Some(&flipped),
            );
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MAG_FILTER,
                glow::NEAREST as i32,
            );
            // Filter-by-texture (see `min_filter_for_source`): the
            // entity atlas is NEAREST here, once, and stays NEAREST
            // whenever bound (no per-draw MIN_FILTER switching).
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MIN_FILTER,
                min_filter_for_source(Texture0Source::EntityAtlas) as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_WRAP_S,
                glow::CLAMP_TO_EDGE as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_WRAP_T,
                glow::CLAMP_TO_EDGE as i32,
            );
            // Deliberately no `generate_mipmap` (see above).
            gl.bind_texture(glow::TEXTURE_2D, None);
            if let Some(old) = self.entity_texture.replace(texture) {
                gl.delete_texture(old);
            }
        }
    }

    fn set_lightmap(&mut self, lightmap: &Lightmap16) {
        // Safety: live context; failure keeps the previous texture.
        unsafe {
            let gl = &*self.gl;
            let texture = match gl.create_texture() {
                Ok(t) => t,
                Err(_) => return,
            };
            gl.active_texture(glow::TEXTURE0 + 1);
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA as i32,
                16,
                16,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                Some(&lightmap.texels),
            );
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MAG_FILTER,
                glow::LINEAR as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MIN_FILTER,
                glow::LINEAR as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_WRAP_S,
                glow::CLAMP_TO_EDGE as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_WRAP_T,
                glow::CLAMP_TO_EDGE as i32,
            );
            gl.bind_texture(glow::TEXTURE_2D, None);
            if let Some(old) = self.lightmap_texture.replace(texture) {
                gl.delete_texture(old);
            }
        }
    }

    fn prepare_chunk(
        &mut self,
        chunk: &Chunk,
        nbrs: &dyn WorldAccess,
        opts: RenderOpts,
    ) -> Result<ChunkMeshHandle, RenderError> {
        // Mesher buckets per layer (MeshedChunk); stored CPU-side and
        // uploaded once per non-empty layer into persistent GPU
        // buffers. The atlas UV index comes from `set_atlas_index`
        // and the block models from `set_block_models` (trait has no
        // such params); `None` models = placeholder path, identical
        // to the old `mesh_chunk` call (which delegates with `None`).
        let meshed = mesher::mesh_chunk_with_models(
            chunk,
            nbrs,
            &opts,
            &self.atlas_index,
            self.block_models.as_ref(),
        );
        self.next_handle = self.next_handle.wrapping_add(1);
        if self.next_handle == 0 {
            self.next_handle = 1; // 0 is INVALID; skip on wrap
        }
        let handle = ChunkMeshHandle::new(self.next_handle);
        // Re-preparing a position replaces its mesh: release the old
        // GPU buffers before uploading the new ones.
        if let Some(mut old) = self.prepared.remove(&chunk.pos) {
            self.delete_prepared_gpu(&mut old);
        }
        let mut layers: [Option<GpuLayer>; 4] = [None, None, None, None];
        if self.program.is_some() {
            for layer in CHUNK_LAYERS {
                let idx = chunk_layer_index(layer);
                layers[idx] = self.upload_gpu_layer(meshed.layer(layer));
            }
        }
        // Destroyed (`program` None): keep the CPU mesh exactly as
        // before, with no GPU buffers and no GL calls; `draw_chunk`
        // falls back to `draw_mesh`, itself a no-op when destroyed.
        self.prepared
            .insert(chunk.pos, PreparedGpu { meshed, layers });
        self.handles.insert(chunk.pos, handle);
        Ok(handle)
    }

    fn remove_chunk(&mut self, pos: ChunkPos) {
        if let Some(mut prepared) = self.prepared.remove(&pos) {
            self.delete_prepared_gpu(&mut prepared);
        }
        self.handles.remove(&pos);
    }

    fn draw_mesh(&mut self, mesh: &Mesh, layer: RenderLayer) {
        let (Some(_program), Some(vao), Some(vbo), Some(ebo)) =
            (self.program, self.vao, self.vbo, self.ebo)
        else {
            return; // destroyed (or never fully constructed)
        };
        if mesh.is_empty() {
            return;
        }
        let vertex_bytes = serialize_vertices(&mesh.vertices);
        let index_bytes = serialize_indices(&mesh.indices);
        // Safety: live context; buffers/VAO/program all belong to it.
        // Immediate upload: refill the scratch buffers every draw.
        // Chunk layers normally take the persistent path in
        // `draw_chunk`; this serves arbitrary meshes (and layers
        // whose one-time upload failed).
        unsafe {
            let gl = &*self.gl;
            gl.use_program(self.program);
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &vertex_bytes, glow::STREAM_DRAW);
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ebo));
            gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, &index_bytes, glow::STREAM_DRAW);
            // TEXTURE0 is rebound on every draw (entity atlas iff
            // `layer == Entity` and one is set, else block atlas —
            // see `texture0_source`), so entity draws cannot leak
            // into later block draws on either path. TEXTURE1
            // (lightmap) is likewise rebound below, untouched.
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, self.texture0_for_layer(layer));
            gl.active_texture(glow::TEXTURE0 + 1);
            gl.bind_texture(glow::TEXTURE_2D, self.lightmap_texture);
            gl.uniform_1_i32(self.u_atlas.as_ref(), 0);
            gl.uniform_1_i32(self.u_lightmap.as_ref(), 1);
            self.apply_layer_state(layer);
            gl.draw_elements(
                glow::TRIANGLES,
                mesh.indices.len() as i32,
                glow::UNSIGNED_INT,
                0,
            );
            gl.bind_vertex_array(None);
        }
    }

    fn begin_frame(&mut self, cam: &Camera, env: &Environment) {
        self.env = *env;
        let Some(_program) = self.program else {
            return;
        };
        let vp = cam.view_projection_matrix(self.aspect());
        let cam_pos = [
            finite_f32(cam.pos[0]),
            finite_f32(cam.pos[1]),
            finite_f32(cam.pos[2]),
        ];
        // Safety: live context; viewport/clear/program/uniforms only.
        unsafe {
            let gl = &*self.gl;
            if self.width > 0 && self.height > 0 {
                gl.viewport(0, 0, self.width as i32, self.height as i32);
            }
            // Depth mask must be restored BEFORE the clear: the previous
            // frame may have ended with a Translucent draw (mask off), and
            // a masked clear would leave stale depth for this frame's
            // depth tests (fog-colored holes while the camera moves).
            gl.depth_mask(true);
            gl.clear_color(env.fog_color[0], env.fog_color[1], env.fog_color[2], 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LEQUAL);
            gl.disable(glow::BLEND);
            gl.disable(glow::CULL_FACE);
            gl.use_program(self.program);
            gl.uniform_matrix_4_f32_slice(self.u_view_proj.as_ref(), false, &vp);
            gl.uniform_3_f32(self.u_cam_pos.as_ref(), cam_pos[0], cam_pos[1], cam_pos[2]);
            gl.uniform_3_f32(
                self.u_fog_color.as_ref(),
                env.fog_color[0],
                env.fog_color[1],
                env.fog_color[2],
            );
            gl.uniform_1_f32(self.u_fog_start.as_ref(), env.fog_start);
            gl.uniform_1_f32(self.u_fog_end.as_ref(), env.fog_end);
            gl.uniform_1_i32(self.u_atlas.as_ref(), 0);
            gl.uniform_1_i32(self.u_lightmap.as_ref(), 1);
            gl.uniform_1_f32(self.u_alpha_test.as_ref(), 0.0);
        }
    }

    fn present(&mut self) {
        if self.program.is_none() {
            return;
        }
        // Safety: flush on a live context. No swap: eframe presents.
        unsafe {
            self.gl.flush();
        }
    }
}

#[inline]
fn finite_f32(x: f64) -> f32 {
    if x.is_finite() {
        x as f32
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serialize_vertices_layout_and_zero_tail() {
        let v = Vertex::new(
            [1.0, -2.0, 0.5],
            [10, 20, 30, 40],
            [0x1234, 0xABCD],
            [15, 7],
            [0, 127, -128],
        );
        let bytes = serialize_vertices(&[v, v]);
        assert_eq!(bytes.len(), 64);
        // pos @0: three f32 LE.
        assert_eq!(f32::from_le_bytes(bytes[0..4].try_into().unwrap()), 1.0);
        assert_eq!(f32::from_le_bytes(bytes[4..8].try_into().unwrap()), -2.0);
        assert_eq!(f32::from_le_bytes(bytes[8..12].try_into().unwrap()), 0.5);
        // color @12, uv @16 (u16 LE), light @20, normal @22, pad @25.
        assert_eq!(&bytes[12..16], &[10, 20, 30, 40]);
        assert_eq!(
            u16::from_le_bytes(bytes[16..18].try_into().unwrap()),
            0x1234
        );
        assert_eq!(
            u16::from_le_bytes(bytes[18..20].try_into().unwrap()),
            0xABCD
        );
        assert_eq!(&bytes[20..22], &[15, 7]);
        assert_eq!(&bytes[22..25], &[0, 127, 128]);
        assert_eq!(bytes[25], 0);
        assert_eq!(&bytes[26..32], &[0u8; 6], "tail padding zeroed");
        // Second record starts at byte 32.
        assert_eq!(&bytes[32..64], &bytes[0..32]);
        // Empty input -> empty output (no panic).
        assert!(serialize_vertices(&[]).is_empty());
    }

    #[test]
    fn serialize_indices_le() {
        assert_eq!(serialize_indices(&[]), Vec::<u8>::new());
        assert_eq!(
            serialize_indices(&[1, 0xAABB_CCDD]),
            vec![1, 0, 0, 0, 0xDD, 0xCC, 0xBB, 0xAA]
        );
    }

    #[test]
    fn chunk_layer_index_matches_mesher_buckets() {
        // Distinct index counts per bucket so a swapped slot fails.
        let mk = |n: u32| Mesh::new(vec![], vec![n]);
        let meshed = MeshedChunk {
            solid: mk(1),
            cutout_mipped: mk(2),
            cutout: mk(3),
            translucent: mk(4),
        };
        // CHUNK_LAYERS covers each mesher bucket once, in order, and
        // chunk_layer_index agrees with MeshedChunk::layer for it —
        // this pins the PreparedGpu slot <-> bucket correspondence
        // used by prepare_chunk/upload and draw_chunk.
        for (expected_idx, layer) in CHUNK_LAYERS.iter().enumerate() {
            assert_eq!(chunk_layer_index(*layer), expected_idx);
            assert_eq!(meshed.layer(*layer).indices[0] as usize, expected_idx + 1);
        }
        // Entity/Gui alias Solid, matching MeshedChunk::layer.
        assert_eq!(chunk_layer_index(RenderLayer::Entity), 0);
        assert_eq!(chunk_layer_index(RenderLayer::Gui), 0);
        assert_eq!(meshed.layer(RenderLayer::Entity), &meshed.solid);
        assert_eq!(meshed.layer(RenderLayer::Gui), &meshed.solid);
    }

    #[test]
    fn flip_vertical_swaps_rows() {
        // 2x2 RGBA: row0 = red-ish bytes 0..8, row1 = 8..16.
        let pixels: Vec<u8> = (0u8..16).collect();
        let flipped = flip_vertical(2, 2, &pixels);
        assert_eq!(&flipped[0..8], &pixels[8..16]);
        assert_eq!(&flipped[8..16], &pixels[0..8]);
        // 1-row image is unchanged.
        assert_eq!(flip_vertical(2, 1, &pixels[0..8]), pixels[0..8]);
    }

    #[test]
    fn texture0_source_entity_only_when_set() {
        // Entity + entity texture set -> entity atlas (the only
        // case that binds it).
        assert_eq!(
            texture0_source(RenderLayer::Entity, true),
            Texture0Source::EntityAtlas
        );
        // Entity with no entity texture set -> block-atlas fallback
        // (pre-`set_entity_atlas` behaviour, spec §4 "else block
        // atlas").
        assert_eq!(
            texture0_source(RenderLayer::Entity, false),
            Texture0Source::BlockAtlas
        );
        // Every other layer binds the block atlas whether or not an
        // entity texture exists — in particular `CutoutMipped`,
        // whose mipmapped min filter must never reach the
        // no-mipmap entity texture.
        for layer in [
            RenderLayer::Solid,
            RenderLayer::CutoutMipped,
            RenderLayer::Cutout,
            RenderLayer::Translucent,
            RenderLayer::Gui,
        ] {
            assert_eq!(
                texture0_source(layer, true),
                Texture0Source::BlockAtlas,
                "{layer:?} with entity texture set"
            );
            assert_eq!(
                texture0_source(layer, false),
                Texture0Source::BlockAtlas,
                "{layer:?} without entity texture"
            );
        }
    }

    #[test]
    fn texture0_source_chunk_layers_always_block() {
        // `draw_chunk`/`draw_gpu_layer` only ever draw CHUNK_LAYERS
        // (Entity is excluded there; MeshedChunk::layer(Entity)
        // merely aliases the solid bucket), so the persistent-GPU
        // chunk path can never bind the entity texture — binding
        // is re-decided per draw from (layer, has_entity) alone.
        for layer in CHUNK_LAYERS {
            assert_ne!(layer, RenderLayer::Entity);
            assert_eq!(
                texture0_source(layer, true),
                Texture0Source::BlockAtlas,
                "chunk layer {layer:?}"
            );
        }
    }

    #[test]
    fn texture0_source_block_after_entity_sequence() {
        // State-restoration audit, selection level: interleaving
        // entity draws between block draws (the play.rs order:
        // chunk draws, then animal meshes, then next frame's chunk
        // draws / hand mesh) re-selects the block atlas for every
        // block draw — selection carries no state between draws.
        let frame = [
            (RenderLayer::Solid, Texture0Source::BlockAtlas),
            (RenderLayer::CutoutMipped, Texture0Source::BlockAtlas),
            (RenderLayer::Entity, Texture0Source::EntityAtlas),
            (RenderLayer::Entity, Texture0Source::EntityAtlas),
            (RenderLayer::Cutout, Texture0Source::BlockAtlas),
            (RenderLayer::Translucent, Texture0Source::BlockAtlas),
            // Next frame starts again on the block atlas.
            (RenderLayer::Solid, Texture0Source::BlockAtlas),
            (RenderLayer::Entity, Texture0Source::EntityAtlas),
            (RenderLayer::Gui, Texture0Source::BlockAtlas),
        ];
        for (layer, expected) in frame {
            assert_eq!(texture0_source(layer, true), expected, "{layer:?}");
        }
        // Without an entity texture the same sequence is block
        // throughout (Entity draws degrade to the fallback).
        for (layer, _) in frame {
            assert_eq!(
                texture0_source(layer, false),
                Texture0Source::BlockAtlas,
                "{layer:?} (no entity texture)"
            );
        }
    }

    #[test]
    fn min_filter_for_source_is_by_texture() {
        // Block atlas (mipped upload) and entity atlas (no-mip
        // upload) carry distinct upload-time min filters...
        assert_eq!(
            min_filter_for_source(Texture0Source::BlockAtlas),
            glow::LINEAR_MIPMAP_LINEAR
        );
        assert_eq!(
            min_filter_for_source(Texture0Source::EntityAtlas),
            glow::NEAREST
        );
        // ...and the filter follows the *bound texture*, not the
        // layer: every chunk layer resolves to the mipped block
        // filter (the old per-draw switch gave `Solid`/`Cutout`/
        // `Translucent` NEAREST), while an Entity draw with an
        // entity texture bound stays NEAREST.
        for layer in CHUNK_LAYERS {
            let src = texture0_source(layer, true);
            assert_eq!(src, Texture0Source::BlockAtlas, "{layer:?}");
            assert_eq!(
                min_filter_for_source(src),
                glow::LINEAR_MIPMAP_LINEAR,
                "{layer:?} must sample the mipped block atlas"
            );
        }
        assert_eq!(
            min_filter_for_source(texture0_source(RenderLayer::Entity, true)),
            glow::NEAREST
        );
    }

    #[test]
    fn chunk_pass_layers_partition_chunk_layers() {
        // Spec §3 pass definitions, exactly.
        assert_eq!(
            OPAQUE_CHUNK_LAYERS,
            [
                RenderLayer::Solid,
                RenderLayer::CutoutMipped,
                RenderLayer::Cutout
            ]
        );
        assert_eq!(TRANSLUCENT_CHUNK_LAYERS, [RenderLayer::Translucent]);
        // The two passes partition `CHUNK_LAYERS` in painter order:
        // concatenated they reproduce it (so opaque-then-translucent
        // over sorted chunks draws everything `draw_chunk` draws,
        // exactly once), and no layer appears in both passes.
        let mut concat: Vec<RenderLayer> = Vec::new();
        concat.extend_from_slice(&OPAQUE_CHUNK_LAYERS);
        concat.extend_from_slice(&TRANSLUCENT_CHUNK_LAYERS);
        assert_eq!(concat, CHUNK_LAYERS);
        for &layer in &concat {
            assert_eq!(
                concat.iter().filter(|l| **l == layer).count(),
                1,
                "{layer:?} drawn exactly once across passes"
            );
        }
        // `Entity`/`Gui` are in neither pass: they alias the `Solid`
        // slot, so `Solid` already covers them and listing `Entity`
        // would double-draw that slot (spec pass definition governs).
        assert!(!concat.contains(&RenderLayer::Entity));
        assert!(!concat.contains(&RenderLayer::Gui));
        assert_eq!(
            chunk_layer_index(RenderLayer::Entity),
            chunk_layer_index(RenderLayer::Solid)
        );
        assert_eq!(chunk_layer_index(RenderLayer::Solid), 0);
    }
}
