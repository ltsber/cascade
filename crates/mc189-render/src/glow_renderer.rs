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
//!   one is set, else the block atlas; no shader change. Texture
//!   binds are cached per frame (see [`GlStateCache`]): TEXTURE0/
//!   TEXTURE1 are rebound only when the layer's source changes, the
//!   sampler uniforms are set once in `begin_frame`, and the whole
//!   cache resets unconditionally every `begin_frame`, so an entity
//!   draw never leaks into subsequent block draws. Set
//!   `CASCADE_GL_STATE_CACHE=0` to restore unconditional per-draw
//!   setup.
//! - Prepared chunk columns are frustum-culled against planes
//!   extracted from the view-projection matrix in `begin_frame`
//!   (padded column AABB, fail-open on degenerate input); all
//!   layers of a culled column are skipped together.
//!   `CASCADE_FRUSTUM_CULL=0` disables the test.
//!   [`GlowRenderer::draw_meshes`] batches same-layer immediate
//!   meshes into one scratch-buffer draw with rebased indices.
//! - Sky: when the frame environment enables fog (finite
//!   `fog_end`), `begin_frame` derives the day fog colour/range
//!   from that anchor (see `crate::day_fog_range_for_end`) for the
//!   fog uniforms and the clear colour, and draws a camera-centred
//!   vertex-colour sky dome (horizon-to-zenith gradient, no
//!   texture, no fog) before any chunk. `fog_end = INFINITY`
//!   keeps the caller's fog values and draws no dome. Sun, moon
//!   and stars are not drawn.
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
    day_fog_range_for_end, day_sky_color, AtlasImage, Camera, Chunk, ChunkMeshHandle, ChunkPos,
    Environment, Lightmap16, Mesh, RenderError, RenderLayer, RenderOpts, Renderer, Vertex,
    WorldAccess, DAY_FOG_COLOR,
};
use eframe::glow::{self, HasContext};
use std::cell::RefCell;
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

/// Sky dome vertex shader: positions are unit directions; the dome
/// is centred on the camera at `u_radius`, so it follows the view
/// and never scrolls. No fog, no texture, no lightmap.
const SKY_VERT_SRC: &str = r#"#version 330 core
in vec3 a_pos;
in vec4 a_color;
uniform mat4 u_view_proj;
uniform vec3 u_cam_pos;
uniform float u_radius;
out vec4 v_color;
void main() {
    v_color = a_color;
    gl_Position = u_view_proj * vec4(u_cam_pos + a_pos * u_radius, 1.0);
}
"#;

const SKY_FRAG_SRC: &str = r#"#version 330 core
in vec4 v_color;
out vec4 out_color;
void main() {
    out_color = vec4(v_color.rgb, 1.0);
}
"#;

/// Effective per-frame environment: a finite positive `fog_end`
/// anchors the day fog colour/range (see `day_fog_range_for_end`);
/// infinite/non-positive ends keep the caller's values untouched.
fn effective_environment(env: &Environment) -> Environment {
    let mut effective = *env;
    if let Some((fog_start, fog_end)) = day_fog_range_for_end(env.fog_end) {
        effective.fog_color = DAY_FOG_COLOR;
        effective.fog_start = fog_start;
        effective.fog_end = fog_end;
    }
    effective
}

/// Sky dome radius in world units: inside `Camera::FAR` (400) and
/// beyond the farthest streamed terrain at the maximum stream
/// radius (r6 diagonal ~147), so terrain always draws in front.
const SKY_DOME_RADIUS: f32 = 200.0;

/// One sky-dome vertex record: position (3 x f32) + colour
/// (4 x u8), 16 bytes.
const SKY_STRIDE: i32 = 16;

/// CPU-side sky dome buffers (unit sphere, vertex colours from
/// `day_sky_color` by ring elevation). Pure builder so the
/// geometry/gradient are testable without a GL context.
struct SkyDomeMesh {
    vertex_bytes: Vec<u8>,
    index_bytes: Vec<u8>,
    index_count: u32,
}

fn build_sky_dome() -> SkyDomeMesh {
    const SEGMENTS: usize = 32;
    // Ring elevations in degrees, horizon (0) included; colours
    // come from day_sky_color(sin(elevation)), so below-horizon
    // rings take the horizon colour.
    const ELEVATIONS_DEG: [f32; 9] = [-90.0, -45.0, 0.0, 15.0, 30.0, 45.0, 60.0, 75.0, 90.0];
    let mut vertex_bytes = Vec::with_capacity(ELEVATIONS_DEG.len() * (SEGMENTS + 1) * 16);
    for elev_deg in ELEVATIONS_DEG {
        let (sin_el, cos_el) = elev_deg.to_radians().sin_cos();
        let c = day_sky_color(sin_el);
        let rgba = [
            (c[0] * 255.0).round() as u8,
            (c[1] * 255.0).round() as u8,
            (c[2] * 255.0).round() as u8,
            255,
        ];
        for i in 0..=SEGMENTS {
            let az = i as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
            let (sin_az, cos_az) = az.sin_cos();
            let dir = [cos_el * cos_az, sin_el, cos_el * sin_az];
            for component in dir {
                vertex_bytes.extend_from_slice(&component.to_le_bytes());
            }
            vertex_bytes.extend_from_slice(&rgba);
        }
    }
    let ring = (SEGMENTS + 1) as u32;
    let mut index_bytes = Vec::new();
    for r in 0..(ELEVATIONS_DEG.len() as u32 - 1) {
        for s in 0..SEGMENTS as u32 {
            let a = r * ring + s;
            let (b, cc, d) = (a + 1, a + ring, a + ring + 1);
            for idx in [a, b, cc, b, d, cc] {
                index_bytes.extend_from_slice(&idx.to_le_bytes());
            }
        }
    }
    SkyDomeMesh {
        index_count: index_bytes.len() as u32 / 4,
        vertex_bytes,
        index_bytes,
    }
}

/// Compile + link a small two-shader program (sky dome). Failure
/// surfaces exactly like the main program's in `GlowRenderer::new`.
fn link_program(
    gl: &glow::Context,
    vert_src: &str,
    frag_src: &str,
) -> Result<glow::Program, RenderError> {
    // Safety: `gl` is a live context owned by the caller.
    unsafe {
        let vs = compile_shader(gl, glow::VERTEX_SHADER, vert_src)?;
        let fs = compile_shader(gl, glow::FRAGMENT_SHADER, frag_src)?;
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
        Ok(program)
    }
}

/// Serialize vertices field-by-field into zero-filled 32-byte records.
/// (Field-wise, not a raw struct copy: implicit tail padding in
/// `Vertex` is never read, and every uploaded byte is deterministic.)
fn serialize_vertices(vertices: &[Vertex]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vertices.len() * 32);
    write_vertices_into(&mut out, vertices);
    out
}

/// Append field-wise 32-byte vertex records to `out` (zero-filled
/// records first, so tail padding bytes are deterministic). The
/// append-into form lets the immediate draw paths reuse scratch
/// buffers across draws instead of allocating per draw; produced
/// bytes are identical to [`serialize_vertices`] for the appended
/// slice.
fn write_vertices_into(out: &mut Vec<u8>, vertices: &[Vertex]) {
    let start = out.len();
    out.resize(start + vertices.len() * 32, 0);
    for (i, v) in vertices.iter().enumerate() {
        let rec = &mut out[start + i * 32..start + (i + 1) * 32];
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
}

fn serialize_indices(indices: &[u32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(indices.len() * 4);
    write_indices_into(&mut out, indices, 0);
    out
}

/// Append indices (little-endian u32) to `out`, rebased by
/// `vertex_base` (the vertex count already staged before this
/// mesh) so several meshes can share one index buffer.
fn write_indices_into(out: &mut Vec<u8>, indices: &[u32], vertex_base: u32) {
    for &index in indices {
        out.extend_from_slice(&index.wrapping_add(vertex_base).to_le_bytes());
    }
}

/// Append one mesh to staging byte buffers at `vertex_base`:
/// vertices verbatim, indices rebased. Caller guarantees
/// `vertex_base + mesh.vertices.len()` does not overflow `u32`
/// (see the flush guard in [`GlowRenderer::draw_meshes`]).
fn append_mesh_to_scratch(
    vert_bytes: &mut Vec<u8>,
    idx_bytes: &mut Vec<u8>,
    mesh: &Mesh,
    vertex_base: u32,
) {
    write_vertices_into(vert_bytes, &mesh.vertices);
    write_indices_into(idx_bytes, &mesh.indices, vertex_base);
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

/// Opaque pass subset of [`CHUNK_LAYERS`]: drawn by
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

/// Translucent pass subset of [`CHUNK_LAYERS`]: drawn by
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
/// atlas (both draw paths select per draw, rebinding on a source
/// change — see `bind_textures_cached`; nothing needs restoring
/// after an entity draw).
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

/// Upload-time `TEXTURE_MIN_FILTER` for a TEXTURE0 source:
/// filtering is a property of the *texture*, set once at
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

/// Desired per-layer GL state (pure mapping, see
/// [`layer_gl_state`]). `depth_func` is `Some(LEQUAL)` iff the
/// depth test is on; the cached path keys the func write off it.
struct LayerGlState {
    alpha_test: f32,
    blend: bool,
    depth_test: bool,
    depth_mask: bool,
}

/// Per-layer GL state + alpha threshold. Pins the exact values the
/// unconditional path has always issued: thresholds Solid/Gui 0.0,
/// CutoutMipped/Cutout/Entity 0.5, Translucent 0.01; blend on only
/// for Translucent/Gui; depth test off only for Gui; depth writes
/// off only for Translucent. Backface culling stays off for every
/// layer (handled at the call sites).
fn layer_gl_state(layer: RenderLayer) -> LayerGlState {
    let alpha_test = match layer {
        RenderLayer::Solid => 0.0,
        RenderLayer::CutoutMipped => 0.5,
        RenderLayer::Cutout | RenderLayer::Entity => 0.5,
        RenderLayer::Translucent => 0.01,
        RenderLayer::Gui => 0.0,
    };
    LayerGlState {
        alpha_test,
        blend: matches!(layer, RenderLayer::Translucent | RenderLayer::Gui),
        depth_test: layer != RenderLayer::Gui,
        depth_mask: layer != RenderLayer::Translucent,
    }
}

/// Kill-switch parse for the opt-out env vars
/// (`CASCADE_GL_STATE_CACHE=0`, `CASCADE_FRUSTUM_CULL=0`): only an
/// exact `"0"` (after trimming) disables; absent/anything else
/// keeps the feature on.
fn env_feature_enabled(raw: Option<&str>) -> bool {
    raw.map(str::trim) != Some("0")
}

/// GL state already issued by this renderer in the current frame.
/// `None`/`false` means "unknown, re-issue". Reset unconditionally
/// in `begin_frame` (which re-issues the base state itself) and on
/// any texture upload or `destroy`, because egui paints after
/// `present` and may leave arbitrary bindings behind, and the
/// texture setters rebind units themselves. Interior mutability
/// (`RefCell`) keeps the `&self` persistent-draw path borrow-free
/// against `prepared`; the renderer is single-threaded by contract
/// (see the module lifetime docs), so no `Sync` is needed.
#[derive(Clone, Copy, Default)]
struct GlStateCache {
    program_bound: bool,
    tex0_source: Option<Texture0Source>,
    tex1_bound: bool,
    alpha_test: Option<f32>,
    blend: Option<bool>,
    depth_test: Option<bool>,
    depth_func: Option<u32>,
    depth_mask: Option<bool>,
    cull_face: Option<bool>,
}

/// Extract the six frustum planes from a column-major
/// view-projection matrix (Gribb-Hartmann), each normalized so
/// `(a, b, c)` is a unit inward normal and the inside half-space
/// is `a*x + b*y + c*z + d >= 0`. Returns `None` on any
/// non-finite or near-zero plane normal (degenerate matrix);
/// callers fail open (draw) on `None`.
fn extract_frustum(vp: &[f32; 16]) -> Option<[[f32; 4]; 6]> {
    let row = |i: usize| [vp[i], vp[4 + i], vp[8 + i], vp[12 + i]];
    let (r0, r1, r2, r3) = (row(0), row(1), row(2), row(3));
    let add = |a: [f32; 4], b: [f32; 4]| [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]];
    let sub = |a: [f32; 4], b: [f32; 4]| [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]];
    let raw = [
        add(r3, r0),
        sub(r3, r0),
        add(r3, r1),
        sub(r3, r1),
        add(r3, r2),
        sub(r3, r2),
    ];
    let mut planes = [[0.0f32; 4]; 6];
    for (plane, c) in planes.iter_mut().zip(raw) {
        let len = (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt();
        if !len.is_finite() || len < 1e-12 {
            return None;
        }
        *plane = [c[0] / len, c[1] / len, c[2] / len, c[3] / len];
    }
    Some(planes)
}

/// AABB-vs-frustum test (p-vertex per plane): `false` only when
/// some plane puts the whole box strictly outside. Fail-open by
/// construction at the edges (a box touching a plane counts as
/// intersecting, and callers pad + fail open on degenerate input).
fn aabb_intersects_frustum(planes: &[[f32; 4]; 6], min: [f32; 3], max: [f32; 3]) -> bool {
    for [a, b, c, d] in planes {
        let x = if *a >= 0.0 { max[0] } else { min[0] };
        let y = if *b >= 0.0 { max[1] } else { min[1] };
        let z = if *c >= 0.0 { max[2] } else { min[2] };
        if a * x + b * y + c * z + d < 0.0 {
            return false;
        }
    }
    true
}

/// Block-space AABB of one prepared chunk column
/// (`x*16..x*16+16`, `0..256`, `z*16..z*16+16`) grown by a 1-block
/// margin on every side (frustum-edge safety for geometry at the
/// box boundary, in the spirit of the padded section boxes other
/// clients use).
fn column_aabb(pos: ChunkPos) -> ([f32; 3], [f32; 3]) {
    const MARGIN: f32 = 1.0;
    let x0 = pos.x as f32 * 16.0;
    let z0 = pos.z as f32 * 16.0;
    (
        [x0 - MARGIN, -MARGIN, z0 - MARGIN],
        [x0 + 16.0 + MARGIN, 256.0 + MARGIN, z0 + 16.0 + MARGIN],
    )
}

/// One persistent GPU layer buffer set. The VAO captures the VBO/EBO
/// bindings and attribute pointers, so drawing needs no `buffer_data`
/// and no per-draw attrib setup. The handle fields are plain GL
/// names (Copy), so a `GpuLayer` value can be copied into a draw plan
/// without creating or owning a second GL object — deletion still
/// happens only through the owning [`PreparedGpu`] slot.
#[derive(Clone, Copy)]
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

/// Which draw path one chunk layer takes in a draw plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChunkLayerPlanKind {
    /// Persistent GPU buffers exist for the layer.
    Gpu,
    /// No GPU buffers, but the CPU mesh is non-empty: immediate draw.
    Fallback,
}

/// The layers that draw, in slice (painter) order, with their plan
/// kind. `classify` returns `None` for layers that draw nothing
/// (empty mesh, no GPU buffers); those are dropped without
/// disturbing the relative order of the rest — GPU and fallback
/// draws interleave exactly as listed.
fn chunk_layer_plan_kinds(
    layers: &[RenderLayer],
    classify: impl Fn(RenderLayer) -> Option<ChunkLayerPlanKind>,
) -> Vec<(RenderLayer, ChunkLayerPlanKind)> {
    layers
        .iter()
        .filter_map(|&layer| classify(layer).map(|kind| (layer, kind)))
        .collect()
}

/// One planned chunk-layer draw, owned so it can outlive the shared
/// borrow of the prepared-chunk map: a copied GPU descriptor
/// (plain GL names, see [`GpuLayer`]) or a cloned fallback mesh.
enum ChunkLayerDraw {
    Gpu(GpuLayer),
    Fallback(Mesh),
}

/// Assemble the ordered draw plan for `layers` from `prepared`:
/// persistent-GPU layers by copied descriptor, other non-empty
/// layers by cloned mesh, empty layers omitted. The returned order
/// is the input order restricted to drawing layers.
fn build_chunk_layer_plan(
    prepared: &PreparedGpu,
    layers: &[RenderLayer],
) -> Vec<(RenderLayer, ChunkLayerDraw)> {
    let kinds = chunk_layer_plan_kinds(layers, |layer| {
        if prepared.layers[chunk_layer_index(layer)].is_some() {
            Some(ChunkLayerPlanKind::Gpu)
        } else if !prepared.meshed.layer(layer).is_empty() {
            Some(ChunkLayerPlanKind::Fallback)
        } else {
            None
        }
    });
    kinds
        .into_iter()
        .map(|(layer, kind)| {
            let draw = match kind {
                ChunkLayerPlanKind::Gpu => ChunkLayerDraw::Gpu(
                    *prepared.layers[chunk_layer_index(layer)]
                        .as_ref()
                        .expect("Gpu kind classified from this same prepared chunk"),
                ),
                ChunkLayerPlanKind::Fallback => {
                    ChunkLayerDraw::Fallback(prepared.meshed.layer(layer).clone())
                }
            };
            (layer, draw)
        })
        .collect()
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
    /// atlas exactly as before entity support was added.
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
    // Sky dome program + static buffers (see `build_sky_dome`).
    sky_program: Option<glow::Program>,
    sky_vao: Option<glow::VertexArray>,
    sky_vbo: Option<glow::Buffer>,
    sky_ebo: Option<glow::Buffer>,
    sky_index_count: u32,
    u_sky_view_proj: Option<glow::UniformLocation>,
    u_sky_cam_pos: Option<glow::UniformLocation>,
    u_sky_radius: Option<glow::UniformLocation>,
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
    /// Real block models for the mesher: `Some` switches
    /// `prepare_chunk` to `mesher::mesh_chunk_with_models(..,
    /// Some(set))`; `None` (the default) keeps the placeholder
    /// path byte-identical (`mesh_chunk` delegates with `None`).
    /// Set via [`Self::set_block_models`] alongside
    /// [`Self::set_atlas_index`]; no global singleton by design.
    block_models: Option<BlockModelSet>,
    prepared: HashMap<ChunkPos, PreparedGpu>,
    handles: HashMap<ChunkPos, ChunkMeshHandle>,
    next_handle: u64,
    /// Per-frame GL state cache (see [`GlStateCache`]); `RefCell`
    /// because the persistent-draw path is `&self`.
    state_cache: RefCell<GlStateCache>,
    /// `CASCADE_GL_STATE_CACHE=0` disables diffing (every draw
    /// issues the full unconditional setup, the pre-cache
    /// behaviour). Read once at construction.
    gl_state_cache_enabled: bool,
    /// Reused serialization staging for the immediate paths
    /// (`draw_mesh` / `draw_meshes`); `clear()`ed per draw, capacity
    /// retained, so steady-state draws allocate nothing.
    scratch_vert_bytes: Vec<u8>,
    scratch_idx_bytes: Vec<u8>,
    /// Frustum planes from the latest `begin_frame`
    /// view-projection; `None` before the first frame or on a
    /// degenerate matrix (culling fails open then).
    frustum: Option<[[f32; 4]; 6]>,
    /// `CASCADE_FRUSTUM_CULL=0` disables column culling.
    frustum_culling_enabled: bool,
    /// Column cull counters since construction or the last stats
    /// log line (see `present`).
    frustum_tested: u64,
    frustum_culled: u64,
    /// `CASCADE_STATS_LOG=1` or `CASCADE_FPS_LOG=1`: emit a
    /// `cascade-stats:` line every 120 presents.
    stats_enabled: bool,
    stats_frames: u32,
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

        // Sky dome program (own shaders: no fog/lightmap/texture).
        let sky_program = link_program(&gl, SKY_VERT_SRC, SKY_FRAG_SRC)?;

        let (u_sky_view_proj, u_sky_cam_pos, u_sky_radius);
        let (a_sky_pos, a_sky_color);
        let (sky_vao, sky_vbo, sky_ebo, sky_index_count);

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

        // Sky dome buffers: static unit-sphere mesh drawn centred
        // on the camera (see SKY_VERT_SRC), so positions never
        // change with the view.
        let dome = build_sky_dome();
        (sky_vao, sky_vbo, sky_ebo, sky_index_count) = unsafe {
            // Safety: same live-context argument as above.
            u_sky_view_proj = gl.get_uniform_location(sky_program, "u_view_proj");
            u_sky_cam_pos = gl.get_uniform_location(sky_program, "u_cam_pos");
            u_sky_radius = gl.get_uniform_location(sky_program, "u_radius");
            a_sky_pos = gl.get_attrib_location(sky_program, "a_pos");
            a_sky_color = gl.get_attrib_location(sky_program, "a_color");
            let vao = gl.create_vertex_array().map_err(RenderError::Gl)?;
            let vbo = gl.create_buffer().map_err(RenderError::Gl)?;
            let ebo = gl.create_buffer().map_err(RenderError::Gl)?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &dome.vertex_bytes, glow::STATIC_DRAW);
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ebo));
            gl.buffer_data_u8_slice(
                glow::ELEMENT_ARRAY_BUFFER,
                &dome.index_bytes,
                glow::STATIC_DRAW,
            );
            if let Some(loc) = a_sky_pos {
                gl.enable_vertex_attrib_array(loc);
                gl.vertex_attrib_pointer_f32(loc, 3, glow::FLOAT, false, SKY_STRIDE, 0);
            }
            if let Some(loc) = a_sky_color {
                gl.enable_vertex_attrib_array(loc);
                gl.vertex_attrib_pointer_f32(loc, 4, glow::UNSIGNED_BYTE, true, SKY_STRIDE, 12);
            }
            gl.bind_vertex_array(None);
            (Some(vao), Some(vbo), Some(ebo), dome.index_count)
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
            sky_program: Some(sky_program),
            sky_vao,
            sky_vbo,
            sky_ebo,
            sky_index_count,
            u_sky_view_proj,
            u_sky_cam_pos,
            u_sky_radius,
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
            state_cache: RefCell::new(GlStateCache::default()),
            gl_state_cache_enabled: env_feature_enabled(
                std::env::var("CASCADE_GL_STATE_CACHE").ok().as_deref(),
            ),
            scratch_vert_bytes: Vec::new(),
            scratch_idx_bytes: Vec::new(),
            frustum: None,
            frustum_culling_enabled: env_feature_enabled(
                std::env::var("CASCADE_FRUSTUM_CULL").ok().as_deref(),
            ),
            frustum_tested: 0,
            frustum_culled: 0,
            stats_enabled: std::env::var("CASCADE_STATS_LOG").is_ok_and(|v| v == "1")
                || std::env::var("CASCADE_FPS_LOG").is_ok_and(|v| v == "1"),
            stats_frames: 0,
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
    /// the placeholder cube path, byte-identical to the default path.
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

    /// Forget all cached GL state (next draw re-issues everything).
    /// Called on texture uploads (the setters rebind texture units
    /// themselves and replace the handles the cache describes) and
    /// on `destroy`.
    fn invalidate_state_cache(&self) {
        *self.state_cache.borrow_mut() = GlStateCache::default();
    }

    /// Bind the program (validity already checked by callers).
    /// Cached mode: at most once per frame (also (re)sets the
    /// sampler uniforms on the transition, so a stray draw without
    /// `begin_frame` still samples TEXTURE0/TEXTURE1 correctly);
    /// disabled mode: unconditional, exactly as before caching.
    ///
    /// Safety: live-context argument as in `new`.
    unsafe fn bind_program_cached(&self) {
        let gl = &*self.gl;
        if !self.gl_state_cache_enabled {
            gl.use_program(self.program);
            return;
        }
        let mut cache = self.state_cache.borrow_mut();
        if !cache.program_bound {
            gl.use_program(self.program);
            gl.uniform_1_i32(self.u_atlas.as_ref(), 0);
            gl.uniform_1_i32(self.u_lightmap.as_ref(), 1);
            cache.program_bound = true;
        }
    }

    /// Bind TEXTURE0 (per-layer source) + TEXTURE1 (lightmap).
    /// Cached mode binds each unit only when its content last
    /// changed (sampler uniforms are frame state, set in
    /// `begin_frame`); disabled mode rebinds both units and both
    /// sampler uniforms per draw, as before caching.
    ///
    /// Safety: live-context argument as in `new`.
    unsafe fn bind_textures_cached(&self, layer: RenderLayer) {
        let gl = &*self.gl;
        if !self.gl_state_cache_enabled {
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, self.texture0_for_layer(layer));
            gl.active_texture(glow::TEXTURE0 + 1);
            gl.bind_texture(glow::TEXTURE_2D, self.lightmap_texture);
            gl.uniform_1_i32(self.u_atlas.as_ref(), 0);
            gl.uniform_1_i32(self.u_lightmap.as_ref(), 1);
            return;
        }
        let mut cache = self.state_cache.borrow_mut();
        let src = texture0_source(layer, self.entity_texture.is_some());
        if cache.tex0_source != Some(src) {
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, self.texture0_for_layer(layer));
            cache.tex0_source = Some(src);
        }
        if !cache.tex1_bound {
            gl.active_texture(glow::TEXTURE0 + 1);
            gl.bind_texture(glow::TEXTURE_2D, self.lightmap_texture);
            cache.tex1_bound = true;
        }
    }

    /// Frustum test for one prepared column (fail-open): draws
    /// when culling is disabled, when no usable frustum exists
    /// (before the first `begin_frame`, or a degenerate matrix),
    /// or when the padded column AABB intersects. Updates the
    /// cull counters (counted per `draw_chunk_layers` call, so a
    /// layer-major pass over the same column tests it once per
    /// layer drawn).
    fn column_visible(&mut self, pos: ChunkPos) -> bool {
        if !self.frustum_culling_enabled {
            return true;
        }
        let Some(planes) = self.frustum else {
            return true;
        };
        self.frustum_tested += 1;
        let (min, max) = column_aabb(pos);
        let visible = aabb_intersects_frustum(&planes, min, max);
        if !visible {
            self.frustum_culled += 1;
        }
        visible
    }

    /// Columns culled since construction / the last stats log.
    pub fn frustum_culled_columns(&self) -> u64 {
        self.frustum_culled
    }

    /// Column tests since construction / the last stats log.
    pub fn frustum_tested_columns(&self) -> u64 {
        self.frustum_tested
    }

    /// Draw the opaque layers for every column in `positions` in
    /// layer-major order (`Solid` for all, then `CutoutMipped` for
    /// all, then `Cutout` for all), preserving `positions` order
    /// within each layer. Layer-major order is what lets the GL
    /// state cache reuse one setup per layer pass instead of
    /// re-diffing per chunk; for depth-tested, non-blended opaque
    /// layers the rasterized result is identical to per-chunk
    /// interleaving (the depth buffer resolves overlaps, and the
    /// per-layer submission order is unchanged). Frustum-culled
    /// columns are skipped for every layer (see `column_visible`).
    pub fn draw_chunks_opaque_layered(&mut self, positions: &[ChunkPos]) {
        for layer in OPAQUE_CHUNK_LAYERS {
            for &pos in positions {
                self.draw_chunk_layers(pos, &[layer]);
            }
        }
    }

    /// Draw several same-layer immediate meshes as one submission:
    /// vertices/indices are concatenated into the reused scratch
    /// buffers (indices rebased by running vertex offset, order
    /// preserved) and uploaded + drawn once. Empty meshes are
    /// skipped. If the cumulative vertex count would overflow the
    /// `u32` index space the staged batch is flushed as its own
    /// draw first (never happens at realistic entity counts; the
    /// guard keeps rebasing wrap-free by construction). Output is
    /// pixel-identical to drawing the meshes one by one in the
    /// same order: same triangles, same order, same layer state.
    pub fn draw_meshes(&mut self, meshes: &[&Mesh], layer: RenderLayer) {
        let (Some(_program), Some(_vao), Some(_vbo), Some(_ebo)) =
            (self.program, self.vao, self.vbo, self.ebo)
        else {
            return; // destroyed (or never fully constructed)
        };
        self.scratch_vert_bytes.clear();
        self.scratch_idx_bytes.clear();
        let mut vertex_base: u32 = 0;
        let mut staged_indices: u32 = 0;
        for mesh in meshes {
            if mesh.is_empty() || mesh.vertices.len() > u32::MAX as usize {
                continue;
            }
            let count = mesh.vertices.len() as u32;
            if vertex_base.checked_add(count).is_none() {
                self.draw_scratch_immediate(layer);
                self.scratch_vert_bytes.clear();
                self.scratch_idx_bytes.clear();
                vertex_base = 0;
                staged_indices = 0;
            }
            append_mesh_to_scratch(
                &mut self.scratch_vert_bytes,
                &mut self.scratch_idx_bytes,
                mesh,
                vertex_base,
            );
            vertex_base += count;
            staged_indices += mesh.indices.len() as u32;
        }
        if staged_indices > 0 {
            self.draw_scratch_immediate(layer);
        }
    }

    /// Upload the staged scratch buffers and draw them on the
    /// scratch VAO with `layer` state. No-op when destroyed or
    /// when nothing is staged.
    fn draw_scratch_immediate(&mut self, layer: RenderLayer) {
        let (Some(_program), Some(vao), Some(vbo), Some(ebo)) =
            (self.program, self.vao, self.vbo, self.ebo)
        else {
            return; // destroyed (or never fully constructed)
        };
        if self.scratch_idx_bytes.is_empty() {
            return;
        }
        let index_count = (self.scratch_idx_bytes.len() / 4) as i32;
        // Safety: live context; buffers/VAO/program all belong to it.
        // Immediate upload: refill the scratch buffers every draw.
        // Chunk layers normally take the persistent path in
        // `draw_chunk`; this serves arbitrary meshes (and layers
        // whose one-time upload failed).
        unsafe {
            let gl = &*self.gl;
            self.bind_program_cached();
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                &self.scratch_vert_bytes,
                glow::STREAM_DRAW,
            );
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ebo));
            gl.buffer_data_u8_slice(
                glow::ELEMENT_ARRAY_BUFFER,
                &self.scratch_idx_bytes,
                glow::STREAM_DRAW,
            );
            // TEXTURE0 selection per layer lives in
            // `bind_textures_cached` (cached per frame; entity
            // atlas iff `layer == Entity` and one is set, else
            // block atlas — see `texture0_source`), so entity
            // draws cannot leak into later block draws on either
            // path: the next block draw rebinds TEXTURE0 on a
            // source mismatch (and `begin_frame` resets the cache).
            self.bind_textures_cached(layer);
            self.apply_layer_state_cached(layer);
            gl.draw_elements(glow::TRIANGLES, index_count, glow::UNSIGNED_INT, 0);
            gl.bind_vertex_array(None);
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
    /// destroyed. Frustum-culled columns (see `column_visible`)
    /// draw nothing. No-op if no mesh is stored for `pos`. Safe to
    /// call after [`Self::destroy`]: the GPU layers are gone and
    /// `draw_mesh` is a no-op then.
    pub fn draw_chunk(&mut self, pos: ChunkPos) {
        self.draw_chunk_layers(pos, &CHUNK_LAYERS);
    }

    /// Draw only the opaque chunk layers for `pos`
    /// (`Solid`, `CutoutMipped`, `Cutout`, in that order).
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
    /// only). See [`Self::draw_chunk_opaque`] for the
    /// two-pass calling pattern.
    pub fn draw_chunk_translucent(&mut self, pos: ChunkPos) {
        self.draw_chunk_layers(pos, &TRANSLUCENT_CHUNK_LAYERS);
    }

    /// Shared implementation behind [`Self::draw_chunk`],
    /// [`Self::draw_chunk_opaque`], [`Self::draw_chunk_translucent`]
    /// and [`Self::draw_chunks_opaque_layered`]: draws `layers` for
    /// `pos` in slice order (persistent-GPU path where available,
    /// immediate fallback otherwise), exactly as `draw_chunk` did
    /// for all of [`CHUNK_LAYERS`], painter order included. The map
    /// is only borrowed, never removed/re-inserted: an owned plan
    /// (copied GPU descriptors + cloned fallback meshes, see
    /// [`build_chunk_layer_plan`]) is assembled under the shared
    /// borrow and then executed in plan order, so a fallback layer
    /// interleaves between GPU layers exactly where it sits in
    /// `layers` instead of being deferred behind all of them.
    fn draw_chunk_layers(&mut self, pos: ChunkPos, layers: &[RenderLayer]) {
        if !self.column_visible(pos) {
            return;
        }
        let plan = {
            let Some(prepared) = self.prepared.get(&pos) else {
                return;
            };
            build_chunk_layer_plan(prepared, layers)
        };
        for (layer, draw) in &plan {
            match draw {
                ChunkLayerDraw::Gpu(gpu) => self.draw_gpu_layer(gpu, *layer),
                ChunkLayerDraw::Fallback(mesh) => self.draw_mesh(mesh, *layer),
            }
        }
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
            self.bind_program_cached();
            gl.bind_vertex_array(Some(gpu.vao));
            self.bind_textures_cached(layer);
            self.apply_layer_state_cached(layer);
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

    /// Effective environment most recently applied by `begin_frame`
    /// (day fog derived from a finite `fog_end` anchor).
    pub fn environment(&self) -> &Environment {
        &self.env
    }

    /// Release all GL objects (textures, scratch + per-chunk buffers
    /// and VAOs, program).
    /// Idempotent; after `destroy` the renderer is inert (draws and
    /// uploads become no-ops) but still satisfies the trait. Must be
    /// called while the GL context is still alive.
    pub fn destroy(&mut self) {
        self.invalidate_state_cache();
        self.frustum = None;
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
            if let Some(buf) = self.sky_vbo.take() {
                self.gl.delete_buffer(buf);
            }
            if let Some(buf) = self.sky_ebo.take() {
                self.gl.delete_buffer(buf);
            }
            if let Some(vao) = self.sky_vao.take() {
                self.gl.delete_vertex_array(vao);
            }
            if let Some(program) = self.sky_program.take() {
                self.gl.delete_program(program);
            }
            if let Some(program) = self.program.take() {
                self.gl.delete_program(program);
            }
        }
        self.sky_index_count = 0;
    }

    fn aspect(&self) -> f32 {
        if self.height == 0 {
            1.0
        } else {
            self.width as f32 / self.height as f32
        }
    }

    /// Per-layer GL state + alpha uniform, unconditional form
    /// (the `CASCADE_GL_STATE_CACHE=0` path): issued at the top of
    /// every draw so state never leaks between layers/frames.
    /// Values come from [`layer_gl_state`].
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
        let want = layer_gl_state(layer);
        gl.uniform_1_f32(self.u_alpha_test.as_ref(), want.alpha_test);
        if want.blend {
            gl.enable(glow::BLEND);
            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
        } else {
            gl.disable(glow::BLEND);
        }
        if want.depth_test {
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LEQUAL);
        } else {
            gl.disable(glow::DEPTH_TEST);
        }
        // Translucent geometry must not write depth (sort artifacts);
        // every other layer restores writes here, every draw.
        gl.depth_mask(want.depth_mask);
        gl.disable(glow::CULL_FACE);
    }

    /// Cached form of [`Self::apply_layer_state`]: issues only the
    /// calls whose target differs from what this frame already
    /// issued (see [`GlStateCache`]). With the cache disabled this
    /// is exactly the unconditional form. The issued sequence
    /// always ends in the same GL state as the unconditional form
    /// for `layer`.
    ///
    /// Safety: live-context argument as in `new`.
    unsafe fn apply_layer_state_cached(&self, layer: RenderLayer) {
        if !self.gl_state_cache_enabled {
            self.apply_layer_state(layer);
            return;
        }
        let gl = &*self.gl;
        let want = layer_gl_state(layer);
        let mut cache = self.state_cache.borrow_mut();
        if cache.alpha_test != Some(want.alpha_test) {
            gl.uniform_1_f32(self.u_alpha_test.as_ref(), want.alpha_test);
            cache.alpha_test = Some(want.alpha_test);
        }
        if cache.blend != Some(want.blend) {
            if want.blend {
                gl.enable(glow::BLEND);
                gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
            } else {
                gl.disable(glow::BLEND);
            }
            cache.blend = Some(want.blend);
        }
        if cache.depth_test != Some(want.depth_test) {
            if want.depth_test {
                gl.enable(glow::DEPTH_TEST);
            } else {
                gl.disable(glow::DEPTH_TEST);
            }
            cache.depth_test = Some(want.depth_test);
        }
        if want.depth_test && cache.depth_func != Some(glow::LEQUAL) {
            gl.depth_func(glow::LEQUAL);
            cache.depth_func = Some(glow::LEQUAL);
        }
        if cache.depth_mask != Some(want.depth_mask) {
            gl.depth_mask(want.depth_mask);
            cache.depth_mask = Some(want.depth_mask);
        }
        if cache.cull_face != Some(false) {
            gl.disable(glow::CULL_FACE);
            cache.cull_face = Some(false);
        }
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
        self.invalidate_state_cache();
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
        self.invalidate_state_cache();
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
        self.invalidate_state_cache();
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
        let (Some(_program), Some(_vao), Some(_vbo), Some(_ebo)) =
            (self.program, self.vao, self.vbo, self.ebo)
        else {
            return; // destroyed (or never fully constructed)
        };
        if mesh.is_empty() {
            return;
        }
        // Stage into the reused scratch buffers (capacity kept
        // across draws; byte-identical to the former per-call
        // allocations) and submit via the shared immediate path.
        self.scratch_vert_bytes.clear();
        self.scratch_idx_bytes.clear();
        append_mesh_to_scratch(
            &mut self.scratch_vert_bytes,
            &mut self.scratch_idx_bytes,
            mesh,
            0,
        );
        self.draw_scratch_immediate(layer);
    }

    fn begin_frame(&mut self, cam: &Camera, env: &Environment) {
        let env = effective_environment(env);
        self.env = env;
        let Some(_program) = self.program else {
            return;
        };
        let vp = cam.view_projection_matrix(self.aspect());
        // Planes for column culling this frame (None = degenerate
        // matrix, culling fails open for the whole frame).
        self.frustum = extract_frustum(&vp);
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
            // Camera-centred sky dome behind all terrain. Only drawn
            // when the day fog anchor is active (`fog_end` finite);
            // title/other infinite-fog callers keep the plain clear.
            let draw_sky = day_fog_range_for_end(env.fog_end).is_some();
            if draw_sky {
                if let (Some(sky_program), Some(sky_vao)) = (self.sky_program, self.sky_vao) {
                    if self.sky_index_count > 0 {
                        gl.disable(glow::DEPTH_TEST);
                        gl.depth_mask(false);
                        gl.disable(glow::BLEND);
                        gl.disable(glow::CULL_FACE);
                        gl.use_program(Some(sky_program));
                        gl.uniform_matrix_4_f32_slice(self.u_sky_view_proj.as_ref(), false, &vp);
                        gl.uniform_3_f32(
                            self.u_sky_cam_pos.as_ref(),
                            cam_pos[0],
                            cam_pos[1],
                            cam_pos[2],
                        );
                        gl.uniform_1_f32(self.u_sky_radius.as_ref(), SKY_DOME_RADIUS);
                        gl.bind_vertex_array(Some(sky_vao));
                        gl.draw_elements(
                            glow::TRIANGLES,
                            self.sky_index_count as i32,
                            glow::UNSIGNED_INT,
                            0,
                        );
                        gl.bind_vertex_array(None);
                    }
                }
            }
            gl.enable(glow::DEPTH_TEST);
            gl.depth_mask(true);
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
        // Unconditional reset: the cache now describes exactly the
        // state issued above (program bound, samplers set, base
        // blend/depth/alpha state), with both texture units
        // unknown — egui painted after the previous frame's
        // `present` and may have left anything bound, so the first
        // draw of each unit rebinds. This reset (plus the depth
        // mask restore before the clear above) is what makes
        // skipping redundant setup within the frame safe.
        *self.state_cache.borrow_mut() = GlStateCache {
            program_bound: true,
            tex0_source: None,
            tex1_bound: false,
            alpha_test: Some(0.0),
            blend: Some(false),
            depth_test: Some(true),
            depth_func: Some(glow::LEQUAL),
            depth_mask: Some(true),
            cull_face: Some(false),
        };
    }

    fn present(&mut self) {
        if self.program.is_none() {
            return;
        }
        // Safety: flush on a live context. No swap: eframe presents.
        unsafe {
            self.gl.flush();
        }
        if self.stats_enabled {
            self.stats_frames += 1;
            if self.stats_frames >= 120 {
                self.stats_frames = 0;
                eprintln!(
                    "cascade-stats: frustum tested={} culled={} frames=120",
                    self.frustum_tested, self.frustum_culled
                );
                self.frustum_tested = 0;
                self.frustum_culled = 0;
            }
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
        // (pre-`set_entity_atlas` behaviour: "else block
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
        // Pass definitions, exactly.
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
        // would double-draw that slot (pass definition governs).
        assert!(!concat.contains(&RenderLayer::Entity));
        assert!(!concat.contains(&RenderLayer::Gui));
        assert_eq!(
            chunk_layer_index(RenderLayer::Entity),
            chunk_layer_index(RenderLayer::Solid)
        );
        assert_eq!(chunk_layer_index(RenderLayer::Solid), 0);
    }

    #[test]
    fn layer_gl_state_table() {
        // (alpha, blend, depth_test, depth_mask) per layer — the
        // exact values both the unconditional and cached paths
        // issue.
        let table = [
            (RenderLayer::Solid, 0.0, false, true, true),
            (RenderLayer::CutoutMipped, 0.5, false, true, true),
            (RenderLayer::Cutout, 0.5, false, true, true),
            (RenderLayer::Translucent, 0.01, true, true, false),
            (RenderLayer::Entity, 0.5, false, true, true),
            (RenderLayer::Gui, 0.0, true, false, true),
        ];
        for (layer, alpha, blend, depth_test, depth_mask) in table {
            let st = layer_gl_state(layer);
            assert_eq!(st.alpha_test, alpha, "{layer:?} alpha");
            assert_eq!(st.blend, blend, "{layer:?} blend");
            assert_eq!(st.depth_test, depth_test, "{layer:?} depth_test");
            assert_eq!(st.depth_mask, depth_mask, "{layer:?} depth_mask");
        }
    }

    #[test]
    fn env_feature_enabled_table() {
        assert!(env_feature_enabled(None));
        assert!(env_feature_enabled(Some("1")));
        assert!(env_feature_enabled(Some("")));
        assert!(env_feature_enabled(Some("00")));
        assert!(env_feature_enabled(Some("off")));
        assert!(!env_feature_enabled(Some("0")));
        assert!(!env_feature_enabled(Some(" 0 ")));
    }

    #[test]
    fn frustum_extract_and_column_test() {
        // Origin camera, yaw 0 (facing +Z/south), fov 90, aspect 1.
        let cam = Camera::default();
        let planes = extract_frustum(&cam.view_projection_matrix(1.0))
            .expect("default camera frustum extracts");
        // Normalized normals.
        for [a, b, c, _d] in planes {
            let len = (a * a + b * b + c * c).sqrt();
            assert!((len - 1.0).abs() < 1e-5, "unit normal, len={len}");
        }
        let visible = |pos: ChunkPos| {
            let (min, max) = column_aabb(pos);
            aabb_intersects_frustum(&planes, min, max)
        };
        // The camera column and the columns ahead within the
        // 90-degree cone are visible.
        assert!(visible(ChunkPos::new(0, 0)), "camera column");
        assert!(visible(ChunkPos::new(0, 1)), "ahead +Z");
        assert!(visible(ChunkPos::new(0, 3)), "ahead +Z far");
        // Behind the camera (-Z) is fully outside the near plane.
        // (Column (0,-1) still intersects: its padded box reaches
        // z=1, in front of the near plane beside the camera.)
        assert!(visible(ChunkPos::new(0, -1)), "camera fringe column");
        assert!(!visible(ChunkPos::new(0, -2)), "behind camera");
        assert!(!visible(ChunkPos::new(0, -4)), "behind camera far");
        // Far to the side at close range is outside the side planes.
        assert!(!visible(ChunkPos::new(4, 0)), "side, past 45 degrees");
        // The padded AABB corners: the column diagonal ahead-east
        // straddles the right plane, so it stays visible.
        assert!(visible(ChunkPos::new(1, 1)), "diagonal ahead-right");
        // Degenerate matrices fail open at extraction.
        assert_eq!(extract_frustum(&[0.0f32; 16]), None);
        let mut nan_vp = cam.view_projection_matrix(1.0);
        nan_vp[5] = f32::NAN;
        assert_eq!(extract_frustum(&nan_vp), None);
    }

    #[test]
    fn column_aabb_values() {
        let (min, max) = column_aabb(ChunkPos::new(1, -2));
        assert_eq!(min, [15.0, -1.0, -33.0]);
        assert_eq!(max, [33.0, 257.0, -15.0]);
        let (min, max) = column_aabb(ChunkPos::new(0, 0));
        assert_eq!(min, [-1.0, -1.0, -1.0]);
        assert_eq!(max, [17.0, 257.0, 17.0]);
    }

    #[test]
    fn append_mesh_to_scratch_rebases_indices() {
        let v = |x: f32| Vertex::new([x, 0.0, 0.0], [9, 9, 9, 9], [0, 0], [15, 15], [0, 0, 0]);
        let m1 = Mesh::new(vec![v(1.0), v(2.0)], vec![0, 1, 1]);
        let m2 = Mesh::new(vec![v(3.0), v(4.0), v(5.0)], vec![2, 0]);
        let (mut vb, mut ib) = (Vec::new(), Vec::new());
        append_mesh_to_scratch(&mut vb, &mut ib, &m1, 0);
        append_mesh_to_scratch(&mut vb, &mut ib, &m2, 2);
        // Vertex bytes are the plain concatenation of the two
        // serializations (append form == allocate form).
        let mut expect_v = serialize_vertices(&m1.vertices);
        expect_v.extend_from_slice(&serialize_vertices(&m2.vertices));
        assert_eq!(vb, expect_v);
        // Indices: m2's rebased by its vertex base (2).
        let decoded: Vec<u32> = ib
            .chunks_exact(4)
            .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
            .collect();
        assert_eq!(decoded, vec![0, 1, 1, 4, 2]);
        // Appending to non-empty staging keeps the prefix intact.
        let mut vb2 = vec![0xEEu8; 7];
        write_vertices_into(&mut vb2, &m2.vertices);
        assert_eq!(&vb2[..7], &[0xEEu8; 7]);
        assert_eq!(&vb2[7..], serialize_vertices(&m2.vertices).as_slice());
    }

    #[test]
    fn chunk_layer_plan_kinds_interleave_in_painter_order() {
        // Mixed case: one fallback layer (upload failed, CPU mesh
        // present) between GPU layers, plus an empty layer. The
        // plan must keep slice order — Solid (GPU), CutoutMipped
        // (fallback), Translucent (GPU) — so the translucent draw
        // still blends over the cutout instead of being covered by
        // a deferred fallback drawn after it.
        use ChunkLayerPlanKind::{Fallback, Gpu};
        let kinds = chunk_layer_plan_kinds(&CHUNK_LAYERS, |layer| match layer {
            RenderLayer::Solid => Some(Gpu),
            RenderLayer::CutoutMipped => Some(Fallback),
            RenderLayer::Cutout => None,
            RenderLayer::Translucent => Some(Gpu),
            _ => None,
        });
        assert_eq!(
            kinds,
            vec![
                (RenderLayer::Solid, Gpu),
                (RenderLayer::CutoutMipped, Fallback),
                (RenderLayer::Translucent, Gpu),
            ]
        );
        // Uniform kinds keep the input order untouched, and an
        // empty layer list plans nothing.
        let all_gpu = chunk_layer_plan_kinds(&CHUNK_LAYERS, |_| Some(Gpu));
        assert_eq!(
            all_gpu.iter().map(|(layer, _)| *layer).collect::<Vec<_>>(),
            CHUNK_LAYERS
        );
        assert!(chunk_layer_plan_kinds(&[], |_| Some(Gpu)).is_empty());
        assert!(chunk_layer_plan_kinds(&CHUNK_LAYERS, |_| None).is_empty());
    }

    #[test]
    fn build_chunk_layer_plan_clones_fallbacks_and_skips_empty() {
        // No GPU layers at all (every upload missing): non-empty
        // CPU meshes plan as fallbacks in order, empty layers are
        // omitted. A mesh counts only with both vertices and
        // indices (Mesh::is_empty), so give the kept layers both.
        let v = Vertex::new([0.0, 0.0, 0.0], [9, 9, 9, 9], [0, 0], [15, 15], [0, 0, 0]);
        let solid = Mesh::new(vec![v], vec![0]);
        let cutout = Mesh::new(vec![v], vec![0]);
        let prepared = PreparedGpu {
            meshed: MeshedChunk {
                solid: solid.clone(),
                cutout_mipped: Mesh::empty(),
                cutout: cutout.clone(),
                translucent: Mesh::empty(),
            },
            layers: [None, None, None, None],
        };
        let plan = build_chunk_layer_plan(&prepared, &CHUNK_LAYERS);
        assert_eq!(plan.len(), 2);
        assert_eq!(plan[0].0, RenderLayer::Solid);
        match &plan[0].1 {
            ChunkLayerDraw::Fallback(mesh) => assert_eq!(*mesh, solid),
            ChunkLayerDraw::Gpu(_) => panic!("Solid planned as Gpu without GPU buffers"),
        }
        assert_eq!(plan[1].0, RenderLayer::Cutout);
        match &plan[1].1 {
            ChunkLayerDraw::Fallback(mesh) => assert_eq!(*mesh, cutout),
            ChunkLayerDraw::Gpu(_) => panic!("Cutout planned as Gpu without GPU buffers"),
        }
        // Subset passes (opaque / translucent entry points) plan
        // only their own layers, still in slice order.
        let opaque = build_chunk_layer_plan(&prepared, &OPAQUE_CHUNK_LAYERS);
        assert_eq!(
            opaque.iter().map(|(layer, _)| *layer).collect::<Vec<_>>(),
            vec![RenderLayer::Solid, RenderLayer::Cutout]
        );
        assert!(build_chunk_layer_plan(&prepared, &TRANSLUCENT_CHUNK_LAYERS).is_empty());
    }
    #[test]
    fn effective_environment_derives_day_fog_only_for_finite_end() {
        // Legacy hard-coded fog anchor (start 40, end 90) is re-derived
        // as the RD6 day range (69, 89) with the day fog colour.
        let legacy = Environment {
            fog_color: [0.47, 0.65, 1.0],
            fog_start: 40.0,
            fog_end: 90.0,
            sky_brightness: 1.0,
        };
        let eff = effective_environment(&legacy);
        assert_eq!(eff.fog_color, DAY_FOG_COLOR);
        assert_eq!(eff.fog_start, 69.0);
        assert_eq!(eff.fog_end, 89.0);
        assert_eq!(eff.sky_brightness, 1.0);
        // An already-derived day environment passes through unchanged.
        let day = Environment::day(12);
        assert_eq!(effective_environment(&day), day);
        // Title/other infinite or non-positive ends are untouched.
        let title = Environment::default();
        assert_eq!(effective_environment(&title), title);
        let zero = Environment {
            fog_end: 0.0,
            ..title
        };
        assert_eq!(effective_environment(&zero), zero);
    }

    #[test]
    fn sky_dome_mesh_has_unit_sphere_and_day_gradient() {
        let dome = build_sky_dome();
        const SEGMENTS: usize = 32;
        const RINGS: usize = 9;
        let verts = RINGS * (SEGMENTS + 1);
        assert_eq!(dome.vertex_bytes.len(), verts * SKY_STRIDE as usize);
        assert_eq!(dome.index_count as usize, (RINGS - 1) * SEGMENTS * 6);
        assert_eq!(dome.index_bytes.len(), dome.index_count as usize * 4);
        for i in 0..verts {
            let base = i * SKY_STRIDE as usize;
            let pos = [
                f32::from_le_bytes(dome.vertex_bytes[base..base + 4].try_into().unwrap()),
                f32::from_le_bytes(dome.vertex_bytes[base + 4..base + 8].try_into().unwrap()),
                f32::from_le_bytes(dome.vertex_bytes[base + 8..base + 12].try_into().unwrap()),
            ];
            let color = &dome.vertex_bytes[base + 12..base + 16];
            let len = (pos[0] * pos[0] + pos[1] * pos[1] + pos[2] * pos[2]).sqrt();
            assert!((len - 1.0).abs() < 1e-5, "unit sphere vertex: {len}");
            let expect = day_sky_color(pos[1]);
            for c in 0..3 {
                let got = color[c] as f32 / 255.0;
                assert!(
                    (got - expect[c]).abs() <= 1.0 / 255.0 + 1e-6,
                    "vertex {i} channel {c}: {got} vs {}",
                    expect[c]
                );
            }
            assert_eq!(color[3], 255);
        }
        // Indices are in bounds and reference all rings.
        let max_idx = dome
            .index_bytes
            .chunks_exact(4)
            .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
            .max()
            .unwrap();
        assert!(max_idx as usize >= verts - (SEGMENTS + 1));
        // Below-horizon rings share the horizon colour; zenith differs.
        let color_at = |ring: usize, seg: usize| -> [u8; 4] {
            let base = (ring * (SEGMENTS + 1) + seg) * SKY_STRIDE as usize + 12;
            dome.vertex_bytes[base..base + 4].try_into().unwrap()
        };
        assert_eq!(color_at(0, 0), color_at(2, 0));
        assert_eq!(color_at(1, 5), color_at(2, 17));
        assert_ne!(color_at(2, 0), color_at(8, 0));
        for c in 0..3 {
            let want = [
                crate::DAY_SKY_ZENITH[0],
                crate::DAY_SKY_ZENITH[1],
                crate::DAY_SKY_ZENITH[2],
            ][c];
            assert_eq!(color_at(8, 0)[c], (want * 255.0).round() as u8);
        }
    }
}
