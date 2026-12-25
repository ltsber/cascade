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
//! - Chunk columns are stored per 16^3 section (16 sections per
//!   column, own VAO/VBO/EBO per non-empty section layer) since the
//!   section-rendering change; empty sections allocate no GPU
//!   buffers and emit no draws. A column-concatenated CPU mesh is
//!   maintained alongside the sections (section meshes are spliced
//!   into it at upload), so [`GlowRenderer::chunk_meshes`] keeps
//!   returning exactly the column mesh the old storage returned —
//!   per-section concatenation is bit-identical to the column mesh
//!   (see `mesher::mesh_chunk_sections`). [`Renderer::prepare_chunk`]
//!   delegates to the per-section path; `CASCADE_SECTION_RENDER=0`
//!   restores the single-buffer-per-layer column storage for that
//!   entry point (explicit per-section uploads are unaffected).
//!   A mesh uploaded whole via [`GlowRenderer::upload_meshed_chunk`]
//!   has no section split, so it is stored in the column form and
//!   drawn exactly as before.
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
//!   layers of a culled column are skipped together. Columns
//!   stored per section are culled per section instead (padded
//!   section AABB, same fail-open rules): a section outside the
//!   frustum draws none of its layers, a column draws only its
//!   visible sections.
//!   `CASCADE_FRUSTUM_CULL=0` disables the test.
//!   Per-section storage is additionally occlusion-culled with a
//!   Sodium-style section graph: the mesher carries each section's
//!   opaque occupancy and packed 6×6 directional face-visibility rows
//!   (`SectionOcclusion`) beside the mesh; once per frame a flood from
//!   the camera section (plus its 3×3×3 neighbourhood, which is always
//!   visible) propagates entry-face masks through those rows over a
//!   bounded dense grid of the prepared columns, and a section that
//!   passed the frustum test, has geometry and known occupancy
//!   metadata is skipped when the flood never reached it. Missing
//!   columns/sections, column-form entries and sections without
//!   metadata are transparent and fail open, so the flood can only
//!   under-approximate reachability (never cull visible geometry).
//!   `CASCADE_OCCLUSION=0` disables the occlusion pass (frustum-only).
//!   [`GlowRenderer::draw_meshes`] batches same-layer immediate
//!   meshes into one scratch-buffer draw with rebased indices.
//! - Sky: when the frame environment enables fog (finite
//!   `fog_end`), `begin_frame` derives the day fog range from that
//!   anchor (see `crate::day_fog_range_for_end`) for the fog
//!   uniforms and the clear colour, and draws a camera-centred sky
//!   dome before any chunk. The dome fragment shader computes the
//!   horizon-to-zenith gradient from per-frame uniforms (sky
//!   colours, sun direction, day factor, sunset tint) taken from
//!   the environment's `sky` state (`crate::sky_state`), falling
//!   back to the fixed tick-1000 day state when `sky` is `None`
//!   (legacy day look, exact). Sun, moon and stars are drawn
//!   additively in the same rotated celestial frame from static
//!   quad/star buffers: textured sun/moon quads (textures via
//!   [`Renderer::set_sky_textures`], procedural discs until then)
//!   and 1500 procedural star quads faded by star brightness.
//!   `fog_end = INFINITY` keeps the caller's fog values and draws
//!   no dome. When the environment carries a `sky` state, the
//!   caller's time fog colour is kept (only the range is derived);
//!   without one, the day fog colour derivation applies as before.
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
use crate::mesher::{
    self, vis_opposite_face, MeshedChunk, SectionOcclusion, VIS_ALL_FACES, VIS_FACE_COUNT,
};
use crate::{
    day_fog_range_for_end, sky_state, AtlasImage, Camera, Chunk, ChunkMeshHandle, ChunkPos,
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
    float fog;
    if (u_fog_start < 0.0) {
        // Dense media (underwater/lava): a negative start encodes
        // exponential fog with density -start, vanilla GL_EXP
        // `1 - exp(-density * distance)`.
        fog = 1.0 - exp(u_fog_start * v_dist);
    } else {
        float denom = u_fog_end - u_fog_start;
        fog = denom > 0.0
            ? clamp((v_dist - u_fog_start) / denom, 0.0, 1.0)
            : step(u_fog_start, v_dist);
    }
    rgb = mix(rgb, u_fog_color, fog);
    out_color = vec4(rgb, col.a);
}
"#;

/// Sky dome vertex shader: positions are unit directions; the dome
/// is centred on the camera at `u_radius`, so it follows the view
/// and never scrolls. No fog, no texture, no lightmap.
const SKY_VERT_SRC: &str = r#"#version 330 core
in vec3 a_pos;
uniform mat4 u_view_proj;
uniform vec3 u_cam_pos;
uniform float u_radius;
out vec3 v_dir;
void main() {
    v_dir = a_pos;
    gl_Position = u_view_proj * vec4(u_cam_pos + a_pos * u_radius, 1.0);
}
"#;

/// Sky dome fragment shader: horizon-to-zenith gradient linear in
/// direction.y (identical to the former vertex-colour gradient,
/// which was linear in sin(elevation)), plus a sunset glow band
/// near the horizon toward the sun azimuth. All colours are
/// per-frame uniforms from `crate::sky_state`; at the day plateau
/// (sunset strength 0) the output is exactly the day gradient.
const SKY_FRAG_SRC: &str = r#"#version 330 core
uniform vec3 u_horizon_color;
uniform vec3 u_zenith_color;
uniform vec3 u_sun_dir;
uniform vec3 u_sunset_color;
uniform float u_sunset_strength;
uniform float u_day_factor;
in vec3 v_dir;
out vec4 out_color;
void main() {
    vec3 dir = normalize(v_dir);
    float t = clamp(dir.y, 0.0, 1.0);
    vec3 col = mix(u_horizon_color, u_zenith_color, t);
    float horizon_band = clamp(1.0 - abs(dir.y) * 2.5, 0.0, 1.0);
    float sun_len = length(u_sun_dir.xz);
    float dir_len = length(dir.xz);
    float az = 0.0;
    if (sun_len > 1e-4 && dir_len > 1e-4) {
        az = max(dot(dir.xz / dir_len, u_sun_dir.xz / sun_len), 0.0);
    }
    float glow = u_sunset_strength * horizon_band * pow(az, 3.0)
        * (1.0 - 0.5 * u_day_factor);
    col += u_sunset_color * glow * 0.6;
    out_color = vec4(col, 1.0);
}
"#;

/// Celestial (sun/moon/stars) vertex shader: positions are in the
/// local celestial frame (sun at +Y, moon at -Y, stars on the unit
/// sphere); `u_celestial_rot` (rotation about world Z by
/// `2*pi*angle`) carries them to world directions, matching
/// `crate::sun_direction`.
const CELESTIAL_VERT_SRC: &str = r#"#version 330 core
in vec3 a_pos;
in vec4 a_color;
in vec2 a_uv;
uniform mat4 u_view_proj;
uniform vec3 u_cam_pos;
uniform float u_radius;
uniform mat3 u_celestial_rot;
out vec4 v_color;
out vec2 v_uv;
void main() {
    v_color = a_color;
    v_uv = a_uv;
    vec3 dir = u_celestial_rot * a_pos;
    gl_Position = u_view_proj * vec4(u_cam_pos + dir * u_radius, 1.0);
}
"#;

const CELESTIAL_FRAG_SRC: &str = r#"#version 330 core
uniform sampler2D u_texture;
uniform vec4 u_tint;
uniform vec2 u_uv_offset;
uniform vec2 u_uv_scale;
in vec4 v_color;
in vec2 v_uv;
out vec4 out_color;
void main() {
    vec4 tex = texture(u_texture, u_uv_offset + v_uv * u_uv_scale);
    vec4 col = tex * v_color * u_tint;
    out_color = vec4(col.rgb, col.a);
}
"#;

/// Dense-media fog density encoded as a negative `fog_start`
/// (`fog_start = -density`): the fragment shader then applies the
/// vanilla GL_EXP curve `1 - exp(-density * distance)` instead of the
/// linear ramp, and the day sky dome is suppressed (the sky is fully
/// fogged out at these densities anyway).
fn dense_media_fog_density(env: &Environment) -> Option<f32> {
    (env.fog_start.is_finite() && env.fog_start < 0.0).then_some(-env.fog_start)
}

/// Whether the day sky dome (and its celestials) is drawn for this
/// environment: only when fog is enabled by a finite `fog_end` anchor
/// and the fog is not dense-media (underwater/lava), where the sky is
/// fully fogged out.
fn draws_sky(env: &Environment) -> bool {
    dense_media_fog_density(env).is_none() && day_fog_range_for_end(env.fog_end).is_some()
}

/// Effective per-frame environment: a finite positive `fog_end`
/// anchors the day fog range (see `day_fog_range_for_end`). The
/// day fog colour is only derived when the caller carries no
/// time-of-day state; with `sky` set, the caller's (time) fog
/// colour passes through. Infinite/non-positive ends keep the
/// caller's values untouched, and dense-media fog (negative
/// `fog_start`, see [`dense_media_fog_density`]) passes through
/// unchanged: its `fog_end` is a far cutoff, not a render-distance
/// anchor.
fn effective_environment(env: &Environment) -> Environment {
    let mut effective = *env;
    if dense_media_fog_density(env).is_some() {
        return effective;
    }
    if let Some((fog_start, fog_end)) = day_fog_range_for_end(env.fog_end) {
        if env.sky.is_none() {
            effective.fog_color = DAY_FOG_COLOR;
        }
        effective.fog_start = fog_start;
        effective.fog_end = fog_end;
    }
    effective
}

/// Sky dome radius in world units: inside `Camera::FAR` (400) and
/// beyond the farthest streamed terrain at the maximum stream
/// radius (r6 diagonal ~147), so terrain always draws in front.
const SKY_DOME_RADIUS: f32 = 200.0;

/// One sky-dome vertex record: position only (3 x f32), 12 bytes.
/// The gradient is computed in the fragment shader from uniforms.
const SKY_STRIDE: i32 = 12;

/// CPU-side sky dome buffers (unit sphere). Pure builder so the
/// geometry is testable without a GL context.
struct SkyDomeMesh {
    vertex_bytes: Vec<u8>,
    index_bytes: Vec<u8>,
    index_count: u32,
}

fn build_sky_dome() -> SkyDomeMesh {
    const SEGMENTS: usize = 32;
    const ELEVATIONS_DEG: [f32; 9] = [-90.0, -45.0, 0.0, 15.0, 30.0, 45.0, 60.0, 75.0, 90.0];
    let mut vertex_bytes = Vec::with_capacity(ELEVATIONS_DEG.len() * (SEGMENTS + 1) * 12);
    for elev_deg in ELEVATIONS_DEG {
        let (sin_el, cos_el) = elev_deg.to_radians().sin_cos();
        for i in 0..=SEGMENTS {
            let az = i as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
            let (sin_az, cos_az) = az.sin_cos();
            let dir = [cos_el * cos_az, sin_el, cos_el * sin_az];
            for component in dir {
                vertex_bytes.extend_from_slice(&component.to_le_bytes());
            }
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

/// Celestial draw radius (world units): inside the dome radius
/// (200) and `Camera::FAR` (400), beyond streamed terrain.
const CELESTIAL_RADIUS: f32 = 190.0;
/// Sun quad half-size in local celestial units: vanilla draws a
/// 60x60 quad at radius 100 (half 30); scaled to our radius.
const SUN_HALF_LOCAL: f32 = 30.0 / CELESTIAL_RADIUS;
/// Moon quad half-size in local units: vanilla 40x40 at radius
/// 100 (half 20), scaled likewise.
const MOON_HALF_LOCAL: f32 = 20.0 / CELESTIAL_RADIUS;
/// Procedural star count (vanilla `RenderGlobal` star buffer).
const STAR_COUNT: usize = 1500;
/// Vanilla star seed.
const STAR_SEED: u64 = 10842;
/// One celestial vertex record: position (3 x f32) + colour
/// (4 x u8) + uv (2 x f32), 24 bytes.
const CELESTIAL_STRIDE: i32 = 24;

/// CPU-side celestial buffers (local celestial frame).
struct CelestialMesh {
    vertex_bytes: Vec<u8>,
    index_bytes: Vec<u8>,
    index_count: u32,
}

fn push_celestial_vertex(out: &mut Vec<u8>, pos: [f32; 3], color: [u8; 4], uv: [f32; 2]) {
    for component in pos {
        out.extend_from_slice(&component.to_le_bytes());
    }
    out.extend_from_slice(&color);
    for component in uv {
        out.extend_from_slice(&component.to_le_bytes());
    }
}

fn celestial_quad(
    centre: [f32; 3],
    axis_u: [f32; 3],
    axis_v: [f32; 3],
    half_u: f32,
    half_v: f32,
    uv_flipped_u: bool,
) -> CelestialMesh {
    let corners = [
        (
            [-half_u, -half_v],
            if uv_flipped_u { [1.0, 0.0] } else { [0.0, 0.0] },
        ),
        (
            [half_u, -half_v],
            if uv_flipped_u { [0.0, 0.0] } else { [1.0, 0.0] },
        ),
        (
            [half_u, half_v],
            [if uv_flipped_u { 0.0 } else { 1.0 }, 1.0],
        ),
        (
            [-half_u, half_v],
            [if uv_flipped_u { 1.0 } else { 0.0 }, 1.0],
        ),
    ];
    let mut vertex_bytes = Vec::with_capacity(4 * CELESTIAL_STRIDE as usize);
    for ([u, v], uv) in corners {
        let pos = [
            centre[0] + axis_u[0] * u + axis_v[0] * v,
            centre[1] + axis_u[1] * u + axis_v[1] * v,
            centre[2] + axis_u[2] * u + axis_v[2] * v,
        ];
        push_celestial_vertex(&mut vertex_bytes, pos, [255, 255, 255, 255], uv);
    }
    let mut index_bytes = Vec::new();
    for idx in [0u32, 1, 2, 0, 2, 3] {
        index_bytes.extend_from_slice(&idx.to_le_bytes());
    }
    CelestialMesh {
        index_count: 6,
        vertex_bytes,
        index_bytes,
    }
}

/// Sun quad in the local celestial frame: centre +Y (the local sun
/// direction), tangent plane spanned by local X/Z.
fn build_sun_quad() -> CelestialMesh {
    celestial_quad(
        [0.0, 1.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        SUN_HALF_LOCAL,
        SUN_HALF_LOCAL,
        false,
    )
}

/// Moon quad: centre -Y (opposite the sun), flipped U like vanilla.
fn build_moon_quad() -> CelestialMesh {
    celestial_quad(
        [0.0, -1.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        MOON_HALF_LOCAL,
        MOON_HALF_LOCAL,
        true,
    )
}

/// `java.util.Random` LCG (48-bit) for the vanilla star field:
/// same scramble/multiplier as the JDK, `nextFloat` over 24 bits.
/// Only the star builder consumes it (seed 10842).
struct StarRandom {
    state: u64,
}

impl StarRandom {
    fn new(seed: u64) -> Self {
        Self {
            state: (seed ^ 0x5DEE_CE66D) & ((1u64 << 48) - 1),
        }
    }

    fn next_float(&mut self) -> f32 {
        self.state = self.state.wrapping_mul(0x5DEE_CE66D).wrapping_add(0xB) & ((1u64 << 48) - 1);
        ((self.state >> 24) as u32) as f32 / (1u32 << 24) as f32
    }
}

fn cross3f(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// 1500 procedural star quads (vanilla count/seed): rejection-
/// sampled directions on the unit sphere, quad sizes 0.15..0.25
/// mapped to local half-extents `size * 0.01` (~0.6..1.0 world
/// units wide at the celestial radius). Pure builder.
fn build_star_mesh() -> CelestialMesh {
    let mut rng = StarRandom::new(STAR_SEED);
    let mut vertex_bytes = Vec::with_capacity(STAR_COUNT * 4 * CELESTIAL_STRIDE as usize);
    let mut index_bytes = Vec::with_capacity(STAR_COUNT * 6 * 4);
    let mut placed = 0usize;
    while placed < STAR_COUNT {
        let x = rng.next_float() * 2.0 - 1.0;
        let y = rng.next_float() * 2.0 - 1.0;
        let z = rng.next_float() * 2.0 - 1.0;
        let len2 = x * x + y * y + z * z;
        if !(0.01..=1.0).contains(&len2) {
            continue;
        }
        let inv_len = 1.0 / len2.sqrt();
        let dir = [x * inv_len, y * inv_len, z * inv_len];
        let size = 0.15 + rng.next_float() * 0.10;
        let half = size * 0.01;
        let helper = if dir[1].abs() < 0.9 {
            [0.0, 1.0, 0.0]
        } else {
            [1.0, 0.0, 0.0]
        };
        let t1_raw = cross3f(dir, helper);
        let t1_len = (t1_raw[0] * t1_raw[0] + t1_raw[1] * t1_raw[1] + t1_raw[2] * t1_raw[2]).sqrt();
        let t1 = [t1_raw[0] / t1_len, t1_raw[1] / t1_len, t1_raw[2] / t1_len];
        let t2 = cross3f(dir, t1);
        let base = (placed * 4) as u32;
        for (su, sv) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let pos = [
                dir[0] + (t1[0] * su + t2[0] * sv) * half,
                dir[1] + (t1[1] * su + t2[1] * sv) * half,
                dir[2] + (t1[2] * su + t2[2] * sv) * half,
            ];
            push_celestial_vertex(&mut vertex_bytes, pos, [255, 255, 255, 255], [0.0, 0.0]);
        }
        for idx in [base, base + 1, base + 2, base, base + 2, base + 3] {
            index_bytes.extend_from_slice(&idx.to_le_bytes());
        }
        placed += 1;
    }
    CelestialMesh {
        index_count: (STAR_COUNT * 6) as u32,
        vertex_bytes,
        index_bytes,
    }
}

/// Cloud layer plane: a flat grid on the XZ plane at `CLOUD_LAYER_Y`,
/// centred on the origin, subdivided so the Fancy pass can alpha-blend
/// per-quad. Vertices use the celestial 24-byte stride (pos+color+uv).
const CLOUD_LAYER_Y: f32 = 128.0;
const CLOUD_GRID: usize = 8; // quads per axis (8x8 = 64 quads)
const CLOUD_SIZE: f32 = CELESTIAL_RADIUS; // covers the visible sky

fn build_cloud_plane() -> CelestialMesh {
    let step = CLOUD_SIZE * 2.0 / CLOUD_GRID as f32;
    let half = CLOUD_SIZE;
    let mut vertex_bytes = Vec::with_capacity(((CLOUD_GRID + 1) * (CLOUD_GRID + 1)) * CELESTIAL_STRIDE as usize);
    let mut index_bytes = Vec::new();
    for gy in 0..=CLOUD_GRID {
        let v = -half + gy as f32 * step;
        for gx in 0..=CLOUD_GRID {
            let u = -half + gx as f32 * step;
            push_celestial_vertex(
                &mut vertex_bytes,
                [u, CLOUD_LAYER_Y, v],
                [255, 255, 255, 255],
                [
                    u / (CLOUD_SIZE * 2.0) + 0.5,
                    v / (CLOUD_SIZE * 2.0) + 0.5,
                ],
            );
        }
    }
    for gy in 0..CLOUD_GRID {
        for gx in 0..CLOUD_GRID {
            let a = (gy * (CLOUD_GRID + 1) + gx) as u32;
            let b = a + 1;
            let c = a + (CLOUD_GRID + 1) as u32;
            let d = c + 1;
            for idx in [a, b, d, a, d, c] {
                index_bytes.extend_from_slice(&idx.to_le_bytes());
            }
        }
    }
    CelestialMesh {
        index_count: index_bytes.len() as u32 / 4,
        vertex_bytes,
        index_bytes,
    }
}

/// Column-major rotation about world Z by `2*pi*angle`: maps the
/// local sun direction +Y to `crate::sun_direction(angle)`.
fn celestial_rotation(angle: f32) -> [f32; 9] {
    let wrapped = if angle.is_finite() {
        angle.rem_euclid(1.0)
    } else {
        0.0
    };
    let (sin_phi, cos_phi) = (wrapped * std::f32::consts::TAU).sin_cos();
    [
        cos_phi, sin_phi, 0.0, // local X axis in world
        -sin_phi, cos_phi, 0.0, // local Y (sun) axis in world
        0.0, 0.0, 1.0, // local Z axis in world
    ]
}

/// Smoothstep fade for a body direction's elevation component:
/// 0 at/below `lo`, 1 at/above `hi` (a step when `hi <= lo`).
fn elevation_fade(y: f32, lo: f32, hi: f32) -> f32 {
    if hi.partial_cmp(&lo) != Some(std::cmp::Ordering::Greater) {
        return if y >= hi { 1.0 } else { 0.0 };
    }
    let t = ((y - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Moon sheet UV rect for a phase (128x64 sheet, 4x2 cells of
/// 32x32; textures upload row-flipped, so sheet row 0 (top) is
/// the upper half in GL v). Returns (offset, scale).
fn moon_uv_rect(phase: u32) -> ([f32; 2], [f32; 2]) {
    let col = (phase % 4) as f32;
    let row = (phase / 4) % 2;
    let offset_y = if row == 0 { 0.5 } else { 0.0 };
    ([col * 0.25, offset_y], [0.25, 0.5])
}

/// Procedural sun/moon fallback disc (used until real sky textures
/// are uploaded, and when the asset files are absent): radial
/// gradient disc, opaque inside `radius`, alpha falling to 0 at
/// `radius + 0.08` (premultiplied-looking soft edge for additive
/// blending). Pure builder so the fallback is testable.
fn procedural_disc_image(size: u32, radius: f32, inner: [u8; 3], edge: [u8; 3]) -> AtlasImage {
    let size = size.max(1);
    let mut pixels = vec![0u8; (size * size * 4) as usize];
    for ty in 0..size {
        for tx in 0..size {
            let nx = ((tx as f32 + 0.5) / size as f32) * 2.0 - 1.0;
            let ny = ((ty as f32 + 0.5) / size as f32) * 2.0 - 1.0;
            let r = (nx * nx + ny * ny).sqrt();
            let t = (r / radius.max(0.01)).clamp(0.0, 1.0);
            let alpha = ((radius + 0.08 - r) / 0.16).clamp(0.0, 1.0);
            let i = ((ty * size + tx) * 4) as usize;
            for c in 0..3 {
                pixels[i + c] = (f32::from(inner[c])
                    + (f32::from(edge[c]) - f32::from(inner[c])) * t)
                    .round() as u8;
            }
            pixels[i + 3] = (alpha * 255.0).round() as u8;
        }
    }
    AtlasImage {
        width: size,
        height: size,
        pixels,
    }
}

/// Upload an RGBA8 image as a LINEAR/CLAMP texture on TEXTURE2
/// (row-flipped like the atlases). Returns `None` (keeping the
/// caller's previous texture) for an invalid image or GL failure.
///
/// Safety: `gl` is a live context.
unsafe fn upload_sky_texture(gl: &glow::Context, image: &AtlasImage) -> Option<glow::Texture> {
    if image.validate().is_err() {
        return None;
    }
    let texture = gl.create_texture().ok()?;
    let flipped = flip_vertical(image.width, image.height, &image.pixels);
    gl.active_texture(glow::TEXTURE0 + 2);
    gl.bind_texture(glow::TEXTURE_2D, Some(texture));
    gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
    gl.tex_image_2d(
        glow::TEXTURE_2D,
        0,
        glow::RGBA as i32,
        image.width as i32,
        image.height as i32,
        0,
        glow::RGBA,
        glow::UNSIGNED_BYTE,
        Some(&flipped),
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
    Some(texture)
}

/// Create the VAO/VBO/EBO triple for one celestial mesh on
/// `program` (static draw). Returns None-valued handles never; on
/// failure the `Err` propagates like the other `new` setup.
///
/// Safety: `gl` is a live context.
unsafe fn build_celestial_buffers(
    gl: &glow::Context,
    program: glow::Program,
    mesh: &CelestialMesh,
) -> Result<(glow::VertexArray, glow::Buffer, glow::Buffer), RenderError> {
    let vao = gl.create_vertex_array().map_err(RenderError::Gl)?;
    let vbo = gl.create_buffer().map_err(RenderError::Gl)?;
    let ebo = gl.create_buffer().map_err(RenderError::Gl)?;
    gl.bind_vertex_array(Some(vao));
    gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
    gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &mesh.vertex_bytes, glow::STATIC_DRAW);
    gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ebo));
    gl.buffer_data_u8_slice(
        glow::ELEMENT_ARRAY_BUFFER,
        &mesh.index_bytes,
        glow::STATIC_DRAW,
    );
    if let Some(loc) = gl.get_attrib_location(program, "a_pos") {
        gl.enable_vertex_attrib_array(loc);
        gl.vertex_attrib_pointer_f32(loc, 3, glow::FLOAT, false, CELESTIAL_STRIDE, 0);
    }
    if let Some(loc) = gl.get_attrib_location(program, "a_color") {
        gl.enable_vertex_attrib_array(loc);
        gl.vertex_attrib_pointer_f32(loc, 4, glow::UNSIGNED_BYTE, true, CELESTIAL_STRIDE, 12);
    }
    if let Some(loc) = gl.get_attrib_location(program, "a_uv") {
        gl.enable_vertex_attrib_array(loc);
        gl.vertex_attrib_pointer_f32(loc, 2, glow::FLOAT, false, CELESTIAL_STRIDE, 16);
    }
    gl.bind_vertex_array(None);
    Ok((vao, vbo, ebo))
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
/// Test-only reference for the append-into writer production uses.
#[cfg(test)]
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

#[cfg(test)]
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

/// Sections per chunk column (16^3 each, y 0..256).
const SECTION_COUNT: usize = 16;

/// Block-space AABB of one 16^3 section of a column
/// (`section_y * 16 .. +16` in y), grown by the same 1-block
/// margin as [`column_aabb`]. `section_y` must be < 16.
fn section_aabb(pos: ChunkPos, section_y: u8) -> ([f32; 3], [f32; 3]) {
    const MARGIN: f32 = 1.0;
    let x0 = pos.x as f32 * 16.0;
    let y0 = section_y as f32 * 16.0;
    let z0 = pos.z as f32 * 16.0;
    (
        [x0 - MARGIN, y0 - MARGIN, z0 - MARGIN],
        [x0 + 16.0 + MARGIN, y0 + 16.0 + MARGIN, z0 + 16.0 + MARGIN],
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

/// Where one section layer's vertices/indices sit inside the
/// matching layer of a [`PreparedSections`] column concatenation:
/// `[vert_start, vert_start + vert_len)` and
/// `[idx_start, idx_start + idx_len)`. Indices stored in the
/// concatenation are rebased by `vert_start` (column-global), so
/// the section's own mesh is recovered by slicing and subtracting
/// `vert_start` (see [`reconstruct_section_layer`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct SectionLayerRange {
    vert_start: u32,
    vert_len: u32,
    idx_start: u32,
    idx_len: u32,
}

impl SectionLayerRange {
    /// Non-empty in the [`Mesh::is_empty`] sense (both parts
    /// present); empty ranges draw nothing.
    fn is_non_empty(self) -> bool {
        self.vert_len > 0 && self.idx_len > 0
    }
}

/// Persistent GPU buffers plus concatenation ranges for one 16^3
/// section. `layers[i]` is `Some` iff that section layer was
/// non-empty (and the upload succeeded) at upload time; `None`
/// layers with a non-empty range fall back to the immediate
/// `draw_mesh` path, reconstructed from the concatenation.
struct PreparedSection {
    layers: [Option<GpuLayer>; 4],
    ranges: [SectionLayerRange; 4],
    /// Opaque occupancy / directional visibility graph captured by the
    /// mesher for this section; `None` (hand-built or legacy meshes,
    /// or a column-form upload) fails open: the section is never
    /// occlusion-culled and acts as transparent in the flood.
    ///
    /// The Empty/Full/Partial occupancy class is encoded in `vis`:
    /// all-air sections have every row open (`ALL_ROWS`), a section is
    /// Full only when every one of its 4096 cells is opaque (no
    /// non-opaque cells, hence `vis == 0`), and Partial sections keep
    /// only the face connections proven through non-opaque cells. The
    /// mesher derives it from the same `is_opaque_cube_opts` predicate
    /// face culling uses, so a cell that can emit a face is never
    /// classified opaque.
    occlusion: Option<SectionOcclusion>,
}

/// Per-section storage for one prepared column: up to 16 sections
/// with their own GPU buffers, plus `concat`, the column mesh
/// built by splicing each section's meshes in ascending section
/// order (indices rebased). `concat` is exactly the meshed column
/// when all 16 sections are present, and the concatenation of the
/// present sections otherwise, which keeps
/// [`GlowRenderer::chunk_meshes`] returning the same column view
/// the single-buffer storage returned.
struct PreparedSections {
    sections: [Option<PreparedSection>; SECTION_COUNT],
    concat: MeshedChunk,
}

impl PreparedSections {
    fn new() -> Self {
        Self {
            sections: std::array::from_fn(|_| None),
            concat: MeshedChunk::empty(),
        }
    }

    /// Sections currently stored (present, empty or not; absent
    /// sections are the ones never uploaded).
    fn present_count(&self) -> usize {
        self.sections.iter().filter(|s| s.is_some()).count()
    }

    /// Persistent GPU layer buffer sets held across all sections
    /// (one per `Some` slot; each owns a VAO/VBO/EBO triple).
    fn gpu_layer_count(&self) -> usize {
        self.sections
            .iter()
            .filter_map(|s| s.as_ref())
            .map(|s| s.layers.iter().filter(|l| l.is_some()).count())
            .sum()
    }

    /// Layer slots the delete traversal visits for this entry:
    /// present sections x 4. The delete path iterates exactly
    /// these slots.
    #[cfg(test)]
    fn slot_count(&self) -> usize {
        self.present_count() * 4
    }

    fn has_section(&self, section_y: usize) -> bool {
        self.sections.get(section_y).is_some_and(|s| s.is_some())
    }

    /// Vertex/index insertion point for an absent section: the end
    /// of the last present section below it (per layer), which is
    /// also the start of the next present section above it when
    /// one exists. `(0, 0)` when no lower section is present.
    fn insertion_point(&self, section_y: usize, layer_idx: usize) -> (u32, u32) {
        let mut point = (0u32, 0u32);
        for sec in self.sections[..section_y].iter().flatten() {
            let r = sec.ranges[layer_idx];
            point = (r.vert_start + r.vert_len, r.idx_start + r.idx_len);
        }
        point
    }

    /// Store `meshed` as section `section_y` (replacing any
    /// previous section mesh there; its GPU slots must already
    /// have been released by the caller, who passes the new
    /// slots in `layers`): splice the section's layer meshes
    /// into `concat` at the section's ranges, shifting later
    /// sections' ranges and rebasing their stored indices, then
    /// record the new ranges. Out-of-order and repeated uploads
    /// keep `concat` equal to the concatenation of the present
    /// section meshes in ascending order.
    fn insert_section(
        &mut self,
        section_y: usize,
        meshed: &MeshedChunk,
        layers: [Option<GpuLayer>; 4],
    ) {
        debug_assert!(section_y < SECTION_COUNT);
        let mut new_ranges = [SectionLayerRange::default(); 4];
        for (idx, layer) in CHUNK_LAYERS.iter().enumerate() {
            let new_mesh = meshed.layer(*layer);
            let (vert_start, idx_start, old_vert_len, old_idx_len) = match &self.sections[section_y]
            {
                Some(sec) => {
                    let r = sec.ranges[idx];
                    (r.vert_start, r.idx_start, r.vert_len, r.idx_len)
                }
                None => {
                    let (v, i) = self.insertion_point(section_y, idx);
                    (v, i, 0, 0)
                }
            };
            let delta_vert = new_mesh.vertices.len() as i64 - old_vert_len as i64;
            let delta_idx = new_mesh.indices.len() as i64 - old_idx_len as i64;
            // Ranges of later present sections in this layer,
            // captured before the splice moves their data.
            let later: Vec<(usize, SectionLayerRange)> = (section_y + 1..SECTION_COUNT)
                .filter_map(|s| self.sections[s].as_ref().map(|sec| (s, sec.ranges[idx])))
                .collect();
            {
                let concat_mesh = self.concat.layer_mut(*layer);
                let v_range = vert_start as usize..(vert_start + old_vert_len) as usize;
                concat_mesh
                    .vertices
                    .splice(v_range, new_mesh.vertices.iter().copied());
                let i_range = idx_start as usize..(idx_start + old_idx_len) as usize;
                concat_mesh
                    .indices
                    .splice(i_range, new_mesh.indices.iter().map(|&ix| ix + vert_start));
            }
            if delta_vert != 0 || delta_idx != 0 {
                if delta_vert != 0 {
                    // Stored indices of later sections are
                    // column-global; shift them by the vertex
                    // delta at their new positions.
                    let concat_mesh = self.concat.layer_mut(*layer);
                    for &(_, r) in &later {
                        let start = (r.idx_start as i64 + delta_idx) as usize;
                        let end = start + r.idx_len as usize;
                        for ix in &mut concat_mesh.indices[start..end] {
                            *ix = (*ix as i64 + delta_vert) as u32;
                        }
                    }
                }
                for (s, r) in &later {
                    let range = &mut self.sections[*s].as_mut().expect("present").ranges[idx];
                    range.vert_start = (r.vert_start as i64 + delta_vert) as u32;
                    range.idx_start = (r.idx_start as i64 + delta_idx) as u32;
                }
            }
            new_ranges[idx] = SectionLayerRange {
                vert_start,
                vert_len: new_mesh.vertices.len() as u32,
                idx_start,
                idx_len: new_mesh.indices.len() as u32,
            };
        }
        self.sections[section_y] = Some(PreparedSection {
            layers,
            ranges: new_ranges,
            occlusion: meshed.occlusion,
        });
    }

    /// The section's own mesh for `layer`, reconstructed from
    /// `concat` (owned; `Some(empty)` for a present-but-empty
    /// section layer, `None` only when the section is absent).
    fn section_mesh(&self, section_y: usize, layer: RenderLayer) -> Option<Mesh> {
        let sec = self.sections.get(section_y)?.as_ref()?;
        let range = sec.ranges[chunk_layer_index(layer)];
        Some(reconstruct_section_layer(self.concat.layer(layer), range))
    }
}

/// Recover one section layer's mesh from the column concatenation
/// slice `range` in `concat_layer` (indices rebased back to
/// section-local). Panics-free on the ranges `insert_section`
/// maintains; out-of-range input yields clamped/empty output via
/// `get` instead of a panic on externally crafted ranges.
fn reconstruct_section_layer(concat_layer: &Mesh, range: SectionLayerRange) -> Mesh {
    let v_start = range.vert_start as usize;
    let v_end = v_start + range.vert_len as usize;
    let i_start = range.idx_start as usize;
    let i_end = i_start + range.idx_len as usize;
    let vertices: Vec<Vertex> = concat_layer
        .vertices
        .get(v_start..v_end)
        .map(|s| s.to_vec())
        .unwrap_or_default();
    let indices: Vec<u32> = concat_layer
        .indices
        .get(i_start..i_end)
        .map(|s| {
            s.iter()
                .map(|&ix| ix.saturating_sub(range.vert_start))
                .collect()
        })
        .unwrap_or_default();
    Mesh::new(vertices, indices)
}

/// What one prepared entry holds: a whole-column mesh uploaded as
/// one (`upload_meshed_chunk`, drawn exactly as the single-buffer
/// storage always drew it), or per-section meshes with their own
/// buffers (`prepare_chunk` delegation and the section upload
/// entry points).
enum PreparedEntry {
    Column(Box<PreparedGpu>),
    Sections(Box<PreparedSections>),
}

impl PreparedEntry {
    /// Column-concatenated CPU mesh (the stored column mesh, or
    /// the sections' concatenation).
    fn meshed(&self) -> &MeshedChunk {
        match self {
            PreparedEntry::Column(p) => &p.meshed,
            PreparedEntry::Sections(s) => &s.concat,
        }
    }

    /// Persistent GPU layer buffer sets held (VAO/VBO/EBO triples).
    fn gpu_layer_count(&self) -> usize {
        match self {
            PreparedEntry::Column(p) => p.layers.iter().filter(|l| l.is_some()).count(),
            PreparedEntry::Sections(s) => s.gpu_layer_count(),
        }
    }

    /// Layer slots the delete traversal visits for this entry
    /// (column: 4; sections: present sections x 4).
    #[cfg(test)]
    fn slot_count(&self) -> usize {
        match self {
            PreparedEntry::Column(_) => 4,
            PreparedEntry::Sections(s) => s.slot_count(),
        }
    }

    /// Stored per-section entries (0 for a column entry, which
    /// has no section split).
    fn section_count(&self) -> usize {
        match self {
            PreparedEntry::Column(_) => 0,
            PreparedEntry::Sections(s) => s.present_count(),
        }
    }

    fn has_section(&self, section_y: u8) -> bool {
        match self {
            PreparedEntry::Column(_) => false,
            PreparedEntry::Sections(s) => s.has_section(section_y as usize),
        }
    }

    /// One section layer's mesh (column entries have no sections).
    fn section_mesh(&self, section_y: u8, layer: RenderLayer) -> Option<Mesh> {
        match self {
            PreparedEntry::Column(_) => None,
            PreparedEntry::Sections(s) => s.section_mesh(section_y as usize, layer),
        }
    }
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

/// Whether section `section_y` would draw anything for any of
/// `layers` (a GPU layer present, or a non-empty range): the
/// per-section analogue of a non-empty column layer. Absent
/// sections and present-but-empty sections have no geometry.
fn section_has_geometry(
    prepared: &PreparedSections,
    section_y: usize,
    layers: &[RenderLayer],
) -> bool {
    let Some(sec) = prepared.sections.get(section_y).and_then(|s| s.as_ref()) else {
        return false;
    };
    layers.iter().any(|&layer| {
        let idx = chunk_layer_index(layer);
        sec.layers[idx].is_some() || sec.ranges[idx].is_non_empty()
    })
}

/// Assemble the ordered draw plan for `layers` from per-section
/// storage: layer-major (the order `layers` lists), sections
/// ascending within each layer, invisible sections (per
/// `section_visible`) and empty/absent sections skipped. With
/// every populated section visible this submits the same
/// triangles in the same order as the column plan from
/// [`build_chunk_layer_plan`] on the concatenation — the only
/// difference is one draw call per populated section layer
/// instead of one per layer — and each invisible section
/// removes exactly its draws.
fn build_section_layer_plan(
    prepared: &PreparedSections,
    layers: &[RenderLayer],
    section_visible: &[bool; SECTION_COUNT],
) -> Vec<(RenderLayer, u8, ChunkLayerDraw)> {
    let mut plan = Vec::new();
    for &layer in layers {
        let idx = chunk_layer_index(layer);
        for (sy, slot) in prepared.sections.iter().enumerate() {
            if !section_visible[sy] {
                continue;
            }
            let Some(sec) = slot.as_ref() else {
                continue;
            };
            if let Some(gpu) = sec.layers[idx] {
                plan.push((layer, sy as u8, ChunkLayerDraw::Gpu(gpu)));
            } else if sec.ranges[idx].is_non_empty() {
                let mesh = reconstruct_section_layer(prepared.concat.layer(layer), sec.ranges[idx]);
                if !mesh.is_empty() {
                    plan.push((layer, sy as u8, ChunkLayerDraw::Fallback(mesh)));
                }
            }
        }
    }
    plan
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
    /// Mipmap levels for the block atlas (0 = no mipmaps, NEAREST min;
    /// 1..=4 = generated mip chain with LINEAR_MIPMAP_LINEAR min and
    /// TEXTURE_MAX_LEVEL clamped). Applied at `set_atlas` and when
    /// `set_mipmap_levels` is called.
    block_mipmap_levels: u8,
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
    u_sky_horizon: Option<glow::UniformLocation>,
    u_sky_zenith: Option<glow::UniformLocation>,
    u_sky_sun_dir: Option<glow::UniformLocation>,
    u_sky_sunset_color: Option<glow::UniformLocation>,
    u_sky_sunset_strength: Option<glow::UniformLocation>,
    u_sky_day_factor: Option<glow::UniformLocation>,
    // Celestial program (sun/moon quads + star field) and its
    // static buffers (see `build_sun_quad`/`build_star_mesh`).
    celestial_program: Option<glow::Program>,
    star_vao: Option<glow::VertexArray>,
    star_vbo: Option<glow::Buffer>,
    star_ebo: Option<glow::Buffer>,
    star_index_count: u32,
    sun_vao: Option<glow::VertexArray>,
    sun_vbo: Option<glow::Buffer>,
    sun_ebo: Option<glow::Buffer>,
    sun_index_count: u32,
    moon_vao: Option<glow::VertexArray>,
    moon_vbo: Option<glow::Buffer>,
    moon_ebo: Option<glow::Buffer>,
    moon_index_count: u32,
    /// Cloud layer plane (flat, TEXTURE2 clouds.png when set, else
    /// procedural white). Drawn after the sky dome/celestials and
    /// before terrain when `settings.clouds != Off`.
    cloud_vao: Option<glow::VertexArray>,
    cloud_vbo: Option<glow::Buffer>,
    cloud_ebo: Option<glow::Buffer>,
    cloud_index_count: u32,
    cloud_texture: Option<glow::Texture>,
    u_cel_view_proj: Option<glow::UniformLocation>,
    u_cel_cam_pos: Option<glow::UniformLocation>,
    u_cel_radius: Option<glow::UniformLocation>,
    u_cel_rot: Option<glow::UniformLocation>,
    u_cel_texture: Option<glow::UniformLocation>,
    u_cel_tint: Option<glow::UniformLocation>,
    u_cel_uv_offset: Option<glow::UniformLocation>,
    u_cel_uv_scale: Option<glow::UniformLocation>,
    /// Sky textures for the celestial draws (TEXTURE2): sun disc,
    /// moon sheet, and a 1x1 white texel for the stars. Procedural
    /// discs until `set_sky_textures` replaces them.
    sun_texture: Option<glow::Texture>,
    moon_texture: Option<glow::Texture>,
    white_texture: Option<glow::Texture>,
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
    prepared: HashMap<ChunkPos, PreparedEntry>,
    /// `CASCADE_SECTION_RENDER=0` keeps `prepare_chunk` on the
    /// single-buffer column storage; explicit per-section uploads
    /// are stored per section regardless. Read once at construction.
    section_render_enabled: bool,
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
    /// Per-section cull counters (same window). Only sections
    /// with geometry in the drawn layers are tested.
    section_frustum_tested: u64,
    section_frustum_culled: u64,
    /// `CASCADE_OCCLUSION=0` disables graph occlusion culling
    /// (frustum-only path). Read once at construction.
    occlusion_enabled: bool,
    /// Section containing the camera (`floor(cam_pos / 16)`), from the
    /// latest `begin_frame`; `None` before the first frame.
    camera_section: Option<[i32; 3]>,
    /// Lazily computed per-frame occlusion flood result (invalidated
    /// in `begin_frame` and on any prepared-map mutation).
    occlusion_frame: OcclusionFrame,
    /// Reused dense-grid buffers for the per-frame occlusion flood
    /// (allocated once, refilled per frame).
    occlusion_scratch: OcclusionScratch,
    /// Sections checked against / culled by the occlusion graph since
    /// construction or the last stats log line (same window).
    occlusion_tested: u64,
    occlusion_culled: u64,
    /// Chunk-terrain draw calls / indices actually submitted since
    /// construction or the last stats log line (the plan entries
    /// executed by `draw_chunk_layers`, occlusion-culled sections
    /// excluded).
    chunk_draws: u64,
    chunk_indices: u64,
    /// `CASCADE_STATS_LOG=1` or `CASCADE_FPS_LOG=1`: emit a
    /// `cascade-stats:` line every 120 presents.
    stats_enabled: bool,
    stats_frames: u32,
}

/// Per-frame occlusion flood state. `Pending` means the graph has not
/// been evaluated for this frame's camera yet; `FailOpen` means the
/// graph is unusable/disabled and every section stays visible;
/// `Visible` holds, per prepared column, the bitmask of section rows
/// reached by the flood (unreached sections with known occupancy are
/// occluded).
enum OcclusionFrame {
    Pending,
    FailOpen,
    Visible(HashMap<ChunkPos, u16>),
}

/// Camera eye to section coordinate: `floor(world / 16)` on each axis.
fn camera_section_coord(pos: [f64; 3]) -> [i32; 3] {
    let axis = |v: f64| {
        if v.is_finite() {
            (v / 16.0).floor() as i32
        } else {
            0
        }
    };
    [axis(pos[0]), axis(pos[1]), axis(pos[2])]
}

/// Apply the per-frame occlusion flood to one column's sections.
///
/// Returns `(culled, tested, culled_count)`: `culled[sy]` is true
/// only for a section that has geometry in the requested layers,
/// passed the frustum test, carries valid occupancy metadata, and
/// was not reached by the flood. Disabled occlusion, a pending/fail-
/// open frame, or unknown metadata returns no culls (fail-open).
fn occlusion_cull_flags(
    occlusion_enabled: bool,
    frame: &OcclusionFrame,
    pos: ChunkPos,
    geo_flags: &[bool; SECTION_COUNT],
    frustum_visible: &[bool; SECTION_COUNT],
    occlusion_known: &[bool; SECTION_COUNT],
) -> ([bool; SECTION_COUNT], u64, u64) {
    let mut culled = [false; SECTION_COUNT];
    if !occlusion_enabled {
        return (culled, 0, 0);
    }
    let OcclusionFrame::Visible(map) = frame else {
        return (culled, 0, 0);
    };
    let bits = map.get(&pos).copied().unwrap_or(0);
    let mut tested = 0u64;
    let mut culled_count = 0u64;
    for sy in 0..SECTION_COUNT {
        if !geo_flags[sy] || !frustum_visible[sy] || !occlusion_known[sy] {
            continue;
        }
        tested += 1;
        if bits & (1u16 << sy) == 0 {
            culled[sy] = true;
            culled_count += 1;
        }
    }
    (culled, tested, culled_count)
}

/// Exit-face mask reachable from entry-face mask `incoming`
/// through one section's packed visibility rows (bit
/// `from * VIS_FACE_COUNT + to` = enter through `from`, leave
/// through `to`).
#[inline]
fn vis_rows_exit_mask(vis: u64, incoming: u8) -> u8 {
    let mut exits = 0u8;
    let mut faces = incoming & VIS_ALL_FACES;
    while faces != 0 {
        let from = faces.trailing_zeros() as usize;
        faces &= faces - 1;
        exits |= ((vis >> (from * VIS_FACE_COUNT)) & u64::from(VIS_ALL_FACES)) as u8;
    }
    exits
}

/// Mark one flood cell reached from all six entry faces (camera
/// seed / unknown-metadata seed), queuing it when that added at
/// least one new entry bit.
#[inline]
fn occlusion_seed_cell(cell: usize, incoming: &mut [u8], queue: &mut Vec<u32>) {
    let slot = &mut incoming[cell];
    let new_bits = VIS_ALL_FACES & !*slot;
    if new_bits != 0 {
        *slot |= new_bits;
        queue.push(cell as u32);
    }
}

/// Reusable storage for the per-frame occlusion flood. The flood
/// runs over a dense grid covering the bounded section volume
/// (x/z = prepared columns ±1, y = present sections ±1, always
/// including the camera section) instead of hash maps, so the
/// buffers are allocated once per renderer and only cleared /
/// refilled each frame; `map` is the per-column visible-section
/// bitmask handed to the draw pass.
#[derive(Default)]
struct OcclusionScratch {
    /// Per cell: packed visibility rows (`ALL_ROWS` = transparent,
    /// unknown metadata or an absent section/column).
    vis: Vec<u64>,
    /// Per cell: accumulated entry-face bitmask; 0 = unreached.
    incoming: Vec<u8>,
    /// Per cell: entry-face bits whose visibility rows were already
    /// propagated, so a re-queued cell only expands newly gained
    /// faces (union of rows is order-independent).
    propagated: Vec<u8>,
    /// Per cell: `(x, y, z)` packed as `x | y << 21 | z << 42`, so the
    /// BFS needs no integer divisions to recover coordinates.
    coords: Vec<u64>,
    /// Grid dimensions `coords` was built for. The cell count alone is
    /// not a shape key: two frames can have the same volume with
    /// different `nx/ny/nz`, and reusing a stale coordinate table then
    /// decodes indices outside the new grid.
    dims: [usize; 3],
    /// Cells to visit (monotone head index; a cell is re-queued
    /// each time it gains an entry bit).
    queue: Vec<u32>,
    /// Section cells with unknown (missing) occupancy metadata,
    /// seeded visible and transparent like the camera neighbourhood.
    seeds: Vec<u32>,
    /// Reached sections per prepared column, as a per-`sy` bitmask.
    map: HashMap<ChunkPos, u16>,
}

/// Run the per-frame section-graph occlusion flood into
/// `scratch.map`, returning `false` when the flood must fail open
/// (camera outside the world-height section range, or a bounded
/// volume above `MAX_FLOOD_VOLUME` cells); on `false` the caller
/// keeps every section visible.
///
/// Each cell carries the packed 6×6 directional visibility rows of
/// its section's [`SectionOcclusion`] (`ALL_ROWS` for absent
/// columns/sections and for sections whose occupancy metadata is
/// unknown, so missing data can never block the flood). The camera
/// section and its 3×3×3 neighbourhood are seeded visible with all
/// entry faces (Sodium's nearby-section seeding), as are sections
/// with unknown metadata; the BFS propagates entry-plane masks
/// across faces through the rows, so a section is reached iff some
/// path of non-opaque cells from the camera reaches it. Reachable
/// sections are the frame's visible set; unreached sections with
/// known metadata are occluded.
fn build_occlusion_frame_into(
    prepared: &HashMap<ChunkPos, PreparedEntry>,
    camera_section: [i32; 3],
    scratch: &mut OcclusionScratch,
) -> bool {
    const MAX_FLOOD_VOLUME: i64 = 200_000;
    /// Bits per axis in the packed coordinate table (see
    /// [`OcclusionScratch::coords`]): 21 bits hold any axis of a
    /// bounded grid.
    const COORD_BITS: u64 = 21;
    const COORD_MASK: u64 = (1 << COORD_BITS) - 1;
    /// All 36 direction-pair bits set: transparent cell rows.
    const ALL_ROWS: u64 = (1u64 << (VIS_FACE_COUNT * VIS_FACE_COUNT)) - 1;
    scratch.map.clear();
    scratch.seeds.clear();
    if prepared.is_empty() {
        return true;
    }
    // Camera outside the world-height section range: fail open (the
    // flood has no meaningful in-world origin; Sodium's
    // `initOutsideWorldHeight` likewise marks everything visible).
    if !(0..=15).contains(&camera_section[1]) {
        return false;
    }
    let (mut min_cx, mut max_cx) = (i32::MAX, i32::MIN);
    let (mut min_cz, mut max_cz) = (i32::MAX, i32::MIN);
    let (mut min_sy, mut max_sy) = (i32::MAX, i32::MIN);
    for (&pos, entry) in prepared {
        min_cx = min_cx.min(pos.x);
        max_cx = max_cx.max(pos.x);
        min_cz = min_cz.min(pos.z);
        max_cz = max_cz.max(pos.z);
        match entry {
            PreparedEntry::Column(_) => {
                min_sy = min_sy.min(0);
                max_sy = max_sy.max(15);
            }
            PreparedEntry::Sections(sections) => {
                for (sy, slot) in sections.sections.iter().enumerate() {
                    if slot.is_some() {
                        min_sy = min_sy.min(sy as i32);
                        max_sy = max_sy.max(sy as i32);
                    }
                }
            }
        }
    }
    if min_sy > max_sy {
        min_sy = 0;
        max_sy = 0;
    }
    let mut min = [
        min_cx.saturating_sub(1),
        (min_sy - 1).max(0),
        min_cz.saturating_sub(1),
    ];
    let mut max = [
        max_cx.saturating_add(1),
        (max_sy + 1).min(15),
        max_cz.saturating_add(1),
    ];
    for axis in 0..3 {
        min[axis] = min[axis].min(camera_section[axis]);
        max[axis] = max[axis].max(camera_section[axis]);
    }
    let dims = [
        i64::from(max[0]) - i64::from(min[0]) + 1,
        i64::from(max[1]) - i64::from(min[1]) + 1,
        i64::from(max[2]) - i64::from(min[2]) + 1,
    ];
    if dims.iter().any(|&d| d <= 0) {
        return true;
    }
    // The packed coordinate table reserves COORD_BITS per axis. The
    // volume bound below keeps every axis far smaller, but fail open
    // explicitly instead of letting a future cap change silently
    // alias axes through the mask.
    if dims.iter().any(|&d| d >= 1 << COORD_BITS) {
        return false;
    }
    if dims[0].saturating_mul(dims[1]).saturating_mul(dims[2]) > MAX_FLOOD_VOLUME {
        return false;
    }
    let nx = dims[0] as usize;
    let ny = dims[1] as usize;
    let nz = dims[2] as usize;
    let total = nx * ny * nz;
    if scratch.vis.len() != total || scratch.dims != [nx, ny, nz] {
        scratch.vis.resize(total, ALL_ROWS);
        scratch.incoming.resize(total, 0);
        scratch.propagated.resize(total, 0);
        scratch.coords.resize(total, 0);
        // Packed coordinates are dimension-only, so build them once
        // per grid shape (21 bits per axis: a bounded grid is at most
        // MAX_FLOOD_VOLUME cells, well below 2^21 per axis). Keyed on
        // the shape, not just the cell count: equal-volume frames with
        // different dimensions must not reuse the old table.
        for y in 0..ny {
            for z in 0..nz {
                for x in 0..nx {
                    scratch.coords[(y * nz + z) * nx + x] =
                        (x as u64) | ((y as u64) << COORD_BITS) | ((z as u64) << (2 * COORD_BITS));
                }
            }
        }
        scratch.dims = [nx, ny, nz];
    }
    scratch.vis.fill(ALL_ROWS);
    scratch.incoming.fill(0);
    scratch.propagated.fill(0);

    // Per-section visibility rows; sections with unknown metadata
    // stay transparent (ALL_ROWS) and are seeded visible below.
    for (&pos, entry) in prepared {
        let PreparedEntry::Sections(sections) = entry else {
            continue;
        };
        let lx = (i64::from(pos.x) - i64::from(min[0])) as usize;
        let lz = (i64::from(pos.z) - i64::from(min[2])) as usize;
        if lx >= nx || lz >= nz {
            continue;
        }
        for (sy, slot) in sections.sections.iter().enumerate() {
            let Some(section) = slot.as_ref() else {
                continue;
            };
            let ly = sy as i64 - i64::from(min[1]);
            if ly < 0 || ly as usize >= ny {
                continue;
            }
            let cell = (ly as usize * nz + lz) * nx + lx;
            match section.occlusion.as_ref() {
                Some(occ) => scratch.vis[cell] = occ.vis,
                None => {
                    scratch.vis[cell] = ALL_ROWS;
                    scratch.seeds.push(cell as u32);
                }
            }
        }
    }

    scratch.queue.clear();
    {
        let incoming = &mut scratch.incoming;
        let queue = &mut scratch.queue;
        for dy in -1..=1 {
            for dz in -1..=1 {
                for dx in -1..=1 {
                    let x = camera_section[0].saturating_add(dx);
                    let y = camera_section[1] + dy;
                    let z = camera_section[2].saturating_add(dz);
                    if x < min[0]
                        || x > max[0]
                        || y < min[1]
                        || y > max[1]
                        || z < min[2]
                        || z > max[2]
                    {
                        continue;
                    }
                    let cell = ((y - min[1]) as usize * nz + (z - min[2]) as usize) * nx
                        + (x - min[0]) as usize;
                    occlusion_seed_cell(cell, incoming, queue);
                }
            }
        }
        for &cell in &scratch.seeds {
            occlusion_seed_cell(cell as usize, incoming, queue);
        }
    }

    let y_stride = nx * nz;
    let mut head = 0usize;
    while head < scratch.queue.len() {
        let cell = scratch.queue[head] as usize;
        head += 1;
        // Only faces that arrived since the last visit can open new
        // exits (the row union is order-independent), so a cell is
        // expanded at most once per entry face.
        let fresh = scratch.incoming[cell] & !scratch.propagated[cell];
        if fresh == 0 {
            continue;
        }
        scratch.propagated[cell] |= fresh;
        let exits = vis_rows_exit_mask(scratch.vis[cell], fresh);
        if exits == 0 {
            continue;
        }
        let packed = scratch.coords[cell];
        let x = (packed & COORD_MASK) as usize;
        let y = ((packed >> COORD_BITS) & COORD_MASK) as usize;
        let z = (packed >> (2 * COORD_BITS)) as usize;
        let mut dirs = exits & VIS_ALL_FACES;
        while dirs != 0 {
            let dir = dirs.trailing_zeros() as usize;
            dirs &= dirs - 1;
            // The decoded coordinates index the current grid, so the
            // guarded step stays inside it by construction. Keep the
            // arithmetic checked anyway (and re-check the result): any
            // future coordinate inconsistency skips one expansion
            // direction instead of panicking mid-stream.
            let neighbor = match dir {
                0 if x > 0 => cell.checked_sub(1),
                1 if x + 1 < nx => cell.checked_add(1),
                2 if y > 0 => cell.checked_sub(y_stride),
                3 if y + 1 < ny => cell.checked_add(y_stride),
                4 if z > 0 => cell.checked_sub(nx),
                5 if z + 1 < nz => cell.checked_add(nx),
                _ => None,
            };
            let Some(neighbor) = neighbor else {
                continue;
            };
            if neighbor >= total {
                continue;
            }
            let entry_bit = 1u8 << vis_opposite_face(dir);
            let slot = &mut scratch.incoming[neighbor];
            if *slot & entry_bit == 0 {
                *slot |= entry_bit;
                scratch.queue.push(neighbor as u32);
            }
        }
    }

    for &pos in prepared.keys() {
        let lx = (i64::from(pos.x) - i64::from(min[0])) as usize;
        let lz = (i64::from(pos.z) - i64::from(min[2])) as usize;
        if lx >= nx || lz >= nz {
            continue;
        }
        let mut bits = 0u16;
        for sy in 0..16usize {
            let ly = sy as i64 - i64::from(min[1]);
            if ly < 0 || ly as usize >= ny {
                continue;
            }
            let cell = (ly as usize * nz + lz) * nx + lx;
            if scratch.incoming[cell] != 0 {
                bits |= 1u16 << sy;
            }
        }
        if bits != 0 {
            scratch.map.insert(pos, bits);
        }
    }
    true
}

/// Standalone form of [`build_occlusion_frame_into`] with a fresh
/// scratch buffer: `Some(map)` on a bounded flood, `None` when the
/// flood fails open.
#[cfg(test)]
fn build_occlusion_frame(
    prepared: &HashMap<ChunkPos, PreparedEntry>,
    camera_section: [i32; 3],
) -> Option<HashMap<ChunkPos, u16>> {
    let mut scratch = OcclusionScratch::default();
    if build_occlusion_frame_into(prepared, camera_section, &mut scratch) {
        Some(scratch.map)
    } else {
        None
    }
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
        // Celestial program (sun/moon/stars; additive, textured).
        let celestial_program = link_program(&gl, CELESTIAL_VERT_SRC, CELESTIAL_FRAG_SRC)?;

        let (u_sky_view_proj, u_sky_cam_pos, u_sky_radius);
        let (
            u_sky_horizon,
            u_sky_zenith,
            u_sky_sun_dir,
            u_sky_sunset_color,
            u_sky_sunset_strength,
            u_sky_day_factor,
        );
        let a_sky_pos;
        let (sky_vao, sky_vbo, sky_ebo, sky_index_count);
        let (
            u_cel_view_proj,
            u_cel_cam_pos,
            u_cel_radius,
            u_cel_rot,
            u_cel_texture,
            u_cel_tint,
            u_cel_uv_offset,
            u_cel_uv_scale,
        );
        let (star_vao, star_vbo, star_ebo, star_index_count);
        let (sun_vao, sun_vbo, sun_ebo, sun_index_count);
        let (moon_vao, moon_vbo, moon_ebo, moon_index_count);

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
            u_sky_horizon = gl.get_uniform_location(sky_program, "u_horizon_color");
            u_sky_zenith = gl.get_uniform_location(sky_program, "u_zenith_color");
            u_sky_sun_dir = gl.get_uniform_location(sky_program, "u_sun_dir");
            u_sky_sunset_color = gl.get_uniform_location(sky_program, "u_sunset_color");
            u_sky_sunset_strength = gl.get_uniform_location(sky_program, "u_sunset_strength");
            u_sky_day_factor = gl.get_uniform_location(sky_program, "u_day_factor");
            a_sky_pos = gl.get_attrib_location(sky_program, "a_pos");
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
            gl.bind_vertex_array(None);
            (Some(vao), Some(vbo), Some(ebo), dome.index_count)
        };

        // Celestial buffers: static star field + sun/moon quads in
        // the local celestial frame (rotated per frame by uniform).
        let stars = build_star_mesh();
        let sun_quad = build_sun_quad();
        let moon_quad = build_moon_quad();
        (star_vao, star_vbo, star_ebo, star_index_count) = unsafe {
            // Safety: same live-context argument as above.
            u_cel_view_proj = gl.get_uniform_location(celestial_program, "u_view_proj");
            u_cel_cam_pos = gl.get_uniform_location(celestial_program, "u_cam_pos");
            u_cel_radius = gl.get_uniform_location(celestial_program, "u_radius");
            u_cel_rot = gl.get_uniform_location(celestial_program, "u_celestial_rot");
            u_cel_texture = gl.get_uniform_location(celestial_program, "u_texture");
            u_cel_tint = gl.get_uniform_location(celestial_program, "u_tint");
            u_cel_uv_offset = gl.get_uniform_location(celestial_program, "u_uv_offset");
            u_cel_uv_scale = gl.get_uniform_location(celestial_program, "u_uv_scale");
            let (vao, vbo, ebo) = build_celestial_buffers(&gl, celestial_program, &stars)?;
            (Some(vao), Some(vbo), Some(ebo), stars.index_count)
        };
        (sun_vao, sun_vbo, sun_ebo, sun_index_count) = unsafe {
            // Safety: same live-context argument as above.
            let (vao, vbo, ebo) = build_celestial_buffers(&gl, celestial_program, &sun_quad)?;
            (Some(vao), Some(vbo), Some(ebo), sun_quad.index_count)
        };
        (moon_vao, moon_vbo, moon_ebo, moon_index_count) = unsafe {
            // Safety: same live-context argument as above.
            let (vao, vbo, ebo) = build_celestial_buffers(&gl, celestial_program, &moon_quad)?;
            (Some(vao), Some(vbo), Some(ebo), moon_quad.index_count)
        };
        // Cloud layer plane (procedural grid; TEXTURE2 bound at draw time).
        let cloud_plane = build_cloud_plane();
        let (cloud_vao, cloud_vbo, cloud_ebo) = unsafe {
            let (vao, vbo, ebo) = build_celestial_buffers(&gl, celestial_program, &cloud_plane)?;
            (Some(vao), Some(vbo), Some(ebo))
        };
        let cloud_index_count = cloud_plane.index_count;

        let mut renderer = Self {
            gl,
            program: Some(program),
            vao: Some(vao),
            vbo: Some(vbo),
            ebo: Some(ebo),
            atlas_texture: None,
            block_mipmap_levels: 4,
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
            u_sky_horizon,
            u_sky_zenith,
            u_sky_sun_dir,
            u_sky_sunset_color,
            u_sky_sunset_strength,
            u_sky_day_factor,
            celestial_program: Some(celestial_program),
            star_vao,
            star_vbo,
            star_ebo,
            star_index_count,
            sun_vao,
            sun_vbo,
            sun_ebo,
            sun_index_count,
            moon_vao,
            moon_vbo,
            moon_ebo,
            moon_index_count,
            cloud_vao,
            cloud_vbo,
            cloud_ebo,
            cloud_index_count,
            u_cel_view_proj,
            u_cel_cam_pos,
            u_cel_radius,
            u_cel_rot,
            u_cel_texture,
            u_cel_tint,
            u_cel_uv_offset,
            u_cel_uv_scale,
            sun_texture: None,
            moon_texture: None,
            cloud_texture: None,
            white_texture: None,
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
            section_render_enabled: env_feature_enabled(
                std::env::var("CASCADE_SECTION_RENDER").ok().as_deref(),
            ),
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
            section_frustum_tested: 0,
            section_frustum_culled: 0,
            occlusion_enabled: env_feature_enabled(
                std::env::var("CASCADE_OCCLUSION").ok().as_deref(),
            ),
            camera_section: None,
            occlusion_frame: OcclusionFrame::Pending,
            occlusion_scratch: OcclusionScratch::default(),
            occlusion_tested: 0,
            occlusion_culled: 0,
            chunk_draws: 0,
            chunk_indices: 0,
            stats_enabled: std::env::var("CASCADE_STATS_LOG").is_ok_and(|v| v == "1")
                || std::env::var("CASCADE_FPS_LOG").is_ok_and(|v| v == "1"),
            stats_frames: 0,
        };
        renderer.set_lightmap(&Lightmap16::generate(1.0, 1.0));
        // Procedural sky fallbacks until real textures are set:
        // warm sun disc, pale moon disc, 1x1 white for the stars.
        // Safety: live context (Arc held by renderer).
        unsafe {
            let gl = &*renderer.gl;
            renderer.sun_texture = upload_sky_texture(
                gl,
                &procedural_disc_image(32, 0.42, [255, 250, 215], [255, 214, 110]),
            );
            renderer.moon_texture = upload_sky_texture(
                gl,
                &procedural_disc_image(32, 0.40, [225, 230, 240], [170, 180, 200]),
            );
            renderer.white_texture = upload_sky_texture(
                gl,
                &AtlasImage {
                    width: 1,
                    height: 1,
                    pixels: vec![255, 255, 255, 255],
                },
            );
        }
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

    /// Create on an already-created glow context (single-window
    /// app-state swaps construct renderers mid-session).
    pub fn new_with_context(gl: Arc<glow::Context>) -> Result<Self, RenderError> {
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

    /// Set block-atlas mipmap policy (0 = no mipmaps/NEAREST min,
    /// 1..=4 = mip chain with LINEAR_MIPMAP_LINEAR min and MAX_LEVEL).
    /// Updates the live atlas texture when already uploaded.
    pub fn set_mipmap_levels(&mut self, levels: u8) {
        let levels = levels.min(4);
        if self.block_mipmap_levels == levels {
            return;
        }
        self.block_mipmap_levels = levels;
        let Some(texture) = self.atlas_texture else {
            return;
        };
        unsafe {
            let gl = &*self.gl;
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            let min_filter = if levels == 0 {
                glow::NEAREST
            } else {
                glow::LINEAR_MIPMAP_LINEAR
            };
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MIN_FILTER,
                min_filter as i32,
            );
            if levels == 0 {
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAX_LEVEL, 0);
            } else {
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAX_LEVEL, i32::from(levels));
                gl.generate_mipmap(glow::TEXTURE_2D);
            }
            gl.bind_texture(glow::TEXTURE_2D, None);
        }
        self.invalidate_state_cache();
    }

    /// Draw a black wireframe selection box around `pos` (vanilla
    /// block-highlight). Uses the existing textured shader with a 1x1
    /// white texture so vertex color (black, alpha 0.4) comes through.
    pub fn draw_block_highlight(&mut self, pos: mc189_core::BlockPos) {
        let (Some(_program), Some(vao), Some(vbo), Some(ebo)) =
            (self.program, self.vao, self.vbo, self.ebo)
        else {
            return;
        };
        let Some(white) = self.white_texture else {
            return;
        };
        let e = 0.002_f32;
        let x0 = pos.x as f32 - e;
        let y0 = pos.y as f32 - e;
        let z0 = pos.z as f32 - e;
        let x1 = pos.x as f32 + 1.0 + e;
        let y1 = pos.y as f32 + 1.0 + e;
        let z1 = pos.z as f32 + 1.0 + e;
        let c = [0u8, 0u8, 0u8, 102u8];
        let uv = [0u16, 0u16];
        let light = [15u8, 15u8];
        let n = [0i8, 1, 0];
        let vtx = |p: [f32; 3]| Vertex::new(p, c, uv, light, n);
        let edges: [[Vertex; 2]; 12] = [
            [vtx([x0, y0, z0]), vtx([x1, y0, z0])],
            [vtx([x1, y0, z0]), vtx([x1, y0, z1])],
            [vtx([x1, y0, z1]), vtx([x0, y0, z1])],
            [vtx([x0, y0, z1]), vtx([x0, y0, z0])],
            [vtx([x0, y1, z0]), vtx([x1, y1, z0])],
            [vtx([x1, y1, z0]), vtx([x1, y1, z1])],
            [vtx([x1, y1, z1]), vtx([x0, y1, z1])],
            [vtx([x0, y1, z1]), vtx([x0, y1, z0])],
            [vtx([x0, y0, z0]), vtx([x0, y1, z0])],
            [vtx([x1, y0, z0]), vtx([x1, y1, z0])],
            [vtx([x1, y0, z1]), vtx([x1, y1, z1])],
            [vtx([x0, y0, z1]), vtx([x0, y1, z1])],
        ];
        self.scratch_vert_bytes.clear();
        self.scratch_idx_bytes.clear();
        let mut mesh = Mesh::empty();
        for edge in &edges {
            let base = mesh.vertices.len() as u32;
            mesh.vertices.push(edge[0]);
            mesh.vertices.push(edge[1]);
            mesh.indices.extend_from_slice(&[base, base + 1]);
        }
        append_mesh_to_scratch(
            &mut self.scratch_vert_bytes,
            &mut self.scratch_idx_bytes,
            &mesh,
            0,
        );
        let index_count = (self.scratch_idx_bytes.len() / 4) as i32;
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
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(white));
            gl.active_texture(glow::TEXTURE0);
            gl.uniform_1_f32(self.u_alpha_test.as_ref(), 0.0);
            gl.enable(glow::BLEND);
            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LEQUAL);
            gl.depth_mask(false);
            gl.disable(glow::CULL_FACE);
            gl.line_width(2.0);
            gl.draw_elements(glow::LINES, index_count, glow::UNSIGNED_INT, 0);
            gl.line_width(1.0);
            gl.bind_vertex_array(None);
        }
        self.invalidate_state_cache();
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

    /// Set the cloud layer texture (TEXTURE2). `None` keeps any
    /// current cloud texture; invalid input keeps the previous one.
    pub fn set_cloud_texture(&mut self, image: Option<&AtlasImage>) {
        // Safety: live context; upload_sky_texture validates internally.
        if let Some(image) = image {
            unsafe {
                let gl = &*self.gl;
                if let Some(texture) = upload_sky_texture(gl, image) {
                    if let Some(old) = self.cloud_texture.replace(texture) {
                        gl.delete_texture(old);
                    }
                }
            }
        }
        self.invalidate_state_cache();
    }

    /// Draw the cloud layer plane at [`CLOUD_LAYER_Y`] after the sky
    /// dome/celestials and before terrain. Skipped when `draw` is
    /// false.
    pub fn draw_clouds(
        &mut self,
        view_proj: &[f32; 16],
        cam_pos: [f32; 3],
        cloud_offset: [f32; 2],
        alpha: f32,
        draw: bool,
    ) {
        if !draw {
            return;
        }
        let (Some(vao), Some(vbo), Some(ebo), Some(program)) =
            (self.cloud_vao, self.cloud_vbo, self.cloud_ebo, self.celestial_program)
        else {
            return;
        };
        // Safety: live context; celestial program binds TEXTURE2.
        unsafe {
            let gl = &*self.gl;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ebo));
            gl.use_program(Some(program));
            gl.uniform_matrix_4_f32_slice(self.u_cel_view_proj.as_ref(), false, view_proj);
            gl.uniform_3_f32(self.u_cel_cam_pos.as_ref(), cam_pos[0], cam_pos[1], cam_pos[2]);
            gl.uniform_1_f32(self.u_cel_radius.as_ref(), CELESTIAL_RADIUS);
            gl.uniform_matrix_3_f32_slice(self.u_cel_rot.as_ref(), false, &celestial_rotation(0.0));
            gl.uniform_1_i32(self.u_cel_texture.as_ref(), 2);
            gl.active_texture(glow::TEXTURE0 + 2);
            gl.bind_texture(glow::TEXTURE_2D, self.cloud_texture);
            gl.uniform_4_f32(
                self.u_cel_tint.as_ref(),
                1.0,
                1.0,
                1.0,
                alpha.clamp(0.0, 1.0),
            );
            gl.uniform_2_f32(self.u_cel_uv_offset.as_ref(), cloud_offset[0], cloud_offset[1]);
            gl.uniform_2_f32(self.u_cel_uv_scale.as_ref(), 1.0, 1.0);
            gl.enable(glow::BLEND);
            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
            gl.disable(glow::DEPTH_TEST);
            gl.depth_mask(false);
            gl.disable(glow::CULL_FACE);
            gl.draw_elements(
                glow::TRIANGLES,
                self.cloud_index_count as i32,
                glow::UNSIGNED_INT,
                0,
            );
            gl.bind_vertex_array(None);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.disable(glow::BLEND);
            gl.enable(glow::DEPTH_TEST);
            gl.depth_mask(true);
        }
    }

    /// CPU-side per-layer meshes stored for `pos`: for a
    /// per-section column, the concatenation of the present
    /// sections in ascending order (exactly the column mesh when
    /// all 16 sections are present).
    pub fn chunk_meshes(&self, pos: ChunkPos) -> Option<&MeshedChunk> {
        self.prepared.get(&pos).map(|p| p.meshed())
    }

    /// CPU-side mesh stored for `pos` in `layer` (`Entity`/`Gui` alias
    /// `Solid` via `MeshedChunk::layer`, matching the mesher).
    pub fn chunk_mesh(&self, pos: ChunkPos, layer: RenderLayer) -> Option<&Mesh> {
        self.prepared.get(&pos).map(|p| p.meshed().layer(layer))
    }

    /// Whether `prepare_chunk` delegates to per-section storage
    /// (`CASCADE_SECTION_RENDER` unset/anything but `"0"`).
    pub fn section_render_enabled(&self) -> bool {
        self.section_render_enabled
    }

    /// Whether section `section_y` (0..16) of `pos` is stored
    /// (present-but-empty counts; column-stored columns and
    /// absent sections do not).
    pub fn has_section(&self, pos: ChunkPos, section_y: u8) -> bool {
        self.prepared
            .get(&pos)
            .is_some_and(|e| e.has_section(section_y))
    }

    /// Number of stored sections for `pos` (0 for column-stored
    /// or absent columns).
    pub fn section_count(&self, pos: ChunkPos) -> usize {
        self.prepared.get(&pos).map_or(0, |e| e.section_count())
    }

    /// One section layer's mesh for `pos`, reconstructed from the
    /// column concatenation (owned). `Some(empty)` for a
    /// present-but-empty section layer; `None` when the section
    /// is absent, the column is column-stored, or `section_y`
    /// is >= 16.
    pub fn chunk_section_mesh(
        &self,
        pos: ChunkPos,
        section_y: u8,
        layer: RenderLayer,
    ) -> Option<Mesh> {
        if section_y as usize >= SECTION_COUNT {
            return None;
        }
        self.prepared.get(&pos)?.section_mesh(section_y, layer)
    }

    /// Persistent GPU layer buffer sets currently held across all
    /// prepared columns (each set is one VAO/VBO/EBO triple;
    /// empty layers hold none). Returns to its previous value
    /// when columns are removed, the leak check for eviction.
    pub fn gpu_layer_count(&self) -> usize {
        self.prepared.values().map(|e| e.gpu_layer_count()).sum()
    }

    /// Upload an already-meshed chunk column for `pos`: allocate a
    /// fresh handle (skipping 0 on wrap), release any previous GPU
    /// buffers for `pos`, upload each non-empty layer when a program
    /// is live, and store the CPU-side mesh. This is the post-mesh
    /// half of `prepare_chunk`, split out so a mesh produced off the
    /// caller thread can be uploaded unchanged on the caller thread.
    pub fn upload_meshed_chunk(&mut self, pos: ChunkPos, meshed: MeshedChunk) -> ChunkMeshHandle {
        let handle = self.alloc_handle();
        if let Some(mut old) = self.prepared.remove(&pos) {
            self.delete_prepared_entry(&mut old);
        }
        let layers = self.upload_gpu_layers_for(&meshed);
        // Destroyed (`program` None): keep the CPU mesh exactly as
        // `prepare_chunk` did, with no GPU buffers and no GL calls.
        self.prepared.insert(
            pos,
            PreparedEntry::Column(Box::new(PreparedGpu { meshed, layers })),
        );
        self.handles.insert(pos, handle);
        self.invalidate_occlusion_frame();
        handle
    }

    /// Allocate the next handle (monotonic, skipping 0 on wrap).
    fn alloc_handle(&mut self) -> ChunkMeshHandle {
        self.next_handle = self.next_handle.wrapping_add(1);
        if self.next_handle == 0 {
            self.next_handle = 1; // 0 is INVALID; skip on wrap
        }
        ChunkMeshHandle::new(self.next_handle)
    }

    /// Upload every non-empty layer of `meshed` (all `None` with
    /// no GL calls when destroyed, `program` `None`).
    fn upload_gpu_layers_for(&mut self, meshed: &MeshedChunk) -> [Option<GpuLayer>; 4] {
        let mut layers: [Option<GpuLayer>; 4] = [None, None, None, None];
        if self.program.is_some() {
            for layer in CHUNK_LAYERS {
                let idx = chunk_layer_index(layer);
                layers[idx] = self.upload_gpu_layer(meshed.layer(layer));
            }
        }
        layers
    }

    /// Remove the prepared entry for `pos` and return its per-section
    /// storage for in-place updates: a sections-form entry is kept
    /// (its other sections survive), a column-form entry is released
    /// whole and replaced by fresh sections storage, and a missing
    /// entry yields fresh storage.
    fn take_prepared_sections_for_update(&mut self, pos: ChunkPos) -> Box<PreparedSections> {
        match self.prepared.remove(&pos) {
            Some(PreparedEntry::Sections(s)) => s,
            Some(mut entry) => {
                self.delete_prepared_entry(&mut entry);
                Box::new(PreparedSections::new())
            }
            None => Box::new(PreparedSections::new()),
        }
    }

    /// Store one section mesh into `sections` without touching the
    /// `prepared` map: release the previous section's GPU buffers,
    /// upload the new section's layers, and splice its CPU mesh into
    /// the column concatenation.
    fn store_section_into(
        &mut self,
        sections: &mut PreparedSections,
        section_y: usize,
        meshed: MeshedChunk,
    ) {
        if let Some(old) = sections.sections[section_y].as_mut() {
            for slot in old.layers.iter_mut() {
                self.delete_gpu_layer(slot);
            }
        }
        let layers = self.upload_gpu_layers_for(&meshed);
        sections.insert_section(section_y, &meshed, layers);
    }

    /// Upload an already-meshed single section for `pos`
    /// (`section_y` 0..16, the post-mesh half of
    /// [`Self::prepare_section`]): release the section's previous
    /// GPU buffers, upload each non-empty layer, splice the CPU
    /// mesh into the column concatenation, and return a fresh
    /// handle (also recorded for `pos`). Other sections of the
    /// column are kept. `section_y` >= 16 changes nothing and
    /// returns the current handle (or `INVALID`).
    ///
    /// Handle contract: every call that stores a section allocates
    /// a fresh column handle, so consumers comparing handles see a
    /// change after any edit. Callers updating several sections of
    /// one column together should use [`Self::upload_meshed_section_batch`]
    /// so the column is rewritten once under a single fresh handle.
    pub fn upload_meshed_section(
        &mut self,
        pos: ChunkPos,
        section_y: u8,
        meshed_section: MeshedChunk,
    ) -> ChunkMeshHandle {
        if section_y as usize >= SECTION_COUNT {
            return self.chunk_handle(pos).unwrap_or(ChunkMeshHandle::INVALID);
        }
        self.upload_meshed_section_batch(pos, [(section_y, meshed_section)])
    }

    /// Upload several already-meshed sections of one column in a
    /// single prepared-map update under one fresh column handle
    /// (the batched form of [`Self::upload_meshed_section`]).
    /// Pairs with `section_y >= 16` are skipped; if no valid pair
    /// remains the call is a no-op returning the current handle
    /// (or `INVALID`). Other sections of the column are kept.
    pub fn upload_meshed_section_batch(
        &mut self,
        pos: ChunkPos,
        updates: impl IntoIterator<Item = (u8, MeshedChunk)>,
    ) -> ChunkMeshHandle {
        let valid: Vec<(usize, MeshedChunk)> = updates
            .into_iter()
            .filter(|(sy, _)| usize::from(*sy) < SECTION_COUNT)
            .map(|(sy, meshed)| (usize::from(sy), meshed))
            .collect();
        if valid.is_empty() {
            return self.chunk_handle(pos).unwrap_or(ChunkMeshHandle::INVALID);
        }
        let handle = self.alloc_handle();
        let mut sections = self.take_prepared_sections_for_update(pos);
        for (sy, meshed) in valid {
            self.store_section_into(&mut sections, sy, meshed);
        }
        self.prepared.insert(pos, PreparedEntry::Sections(sections));
        self.handles.insert(pos, handle);
        self.invalidate_occlusion_frame();
        handle
    }

    /// Upload entry point named for the section of a column:
    /// identical to [`Self::upload_meshed_section`].
    pub fn prepare_chunk_section(
        &mut self,
        pos: ChunkPos,
        section_y: u8,
        meshed_section: MeshedChunk,
    ) -> ChunkMeshHandle {
        self.upload_meshed_section(pos, section_y, meshed_section)
    }

    /// Upload all 16 sections of a column at once (one fresh
    /// handle for the column): each section replaces its previous
    /// buffers independently, with a single prepared-map
    /// remove/reinsert for the whole batch. The batch form of
    /// [`Self::upload_meshed_section`],
    /// [`Renderer::prepare_chunk`]: the sections' concatenation
    /// is the column mesh.
    pub fn upload_meshed_sections(
        &mut self,
        pos: ChunkPos,
        sections: [MeshedChunk; SECTION_COUNT],
    ) -> ChunkMeshHandle {
        let handle = self.alloc_handle();
        let mut stored = self.take_prepared_sections_for_update(pos);
        for (sy, meshed) in sections.into_iter().enumerate() {
            self.store_section_into(&mut stored, sy, meshed);
        }
        self.prepared.insert(pos, PreparedEntry::Sections(stored));
        self.handles.insert(pos, handle);
        self.invalidate_occlusion_frame();
        handle
    }

    /// Mesh and upload one section of `chunk`, mirroring
    /// [`Renderer::prepare_chunk`]'s signature plus `section_y`:
    /// `mesher::mesh_section` on this thread, then
    /// [`Self::upload_meshed_section`] (one fresh handle).
    /// `section_y` >= 16 is an error and stores nothing.
    pub fn prepare_section(
        &mut self,
        chunk: &Chunk,
        nbrs: &dyn WorldAccess,
        section_y: u8,
        opts: RenderOpts,
    ) -> Result<ChunkMeshHandle, RenderError> {
        if section_y as usize >= SECTION_COUNT {
            return Err(RenderError::Gl(format!(
                "section_y {section_y} out of range (0..{SECTION_COUNT})"
            )));
        }
        let meshed = mesher::mesh_section(
            chunk,
            nbrs,
            section_y,
            &opts,
            &self.atlas_index,
            self.block_models.as_ref(),
        );
        Ok(self.upload_meshed_section(chunk.pos, section_y, meshed))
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

    /// Frustum test for one populated section (fail-open, same
    /// rules as [`Self::column_visible`]): padded section AABB,
    /// section cull counters updated.
    fn section_visible(&mut self, pos: ChunkPos, section_y: u8) -> bool {
        if !self.frustum_culling_enabled {
            return true;
        }
        let Some(planes) = self.frustum else {
            return true;
        };
        self.section_frustum_tested += 1;
        let (min, max) = section_aabb(pos, section_y);
        let visible = aabb_intersects_frustum(&planes, min, max);
        if !visible {
            self.section_frustum_culled += 1;
        }
        visible
    }

    /// Drop the cached per-frame occlusion result, returning the
    /// visible-map allocation to the flood scratch for reuse in the
    /// next frame (called from `begin_frame` and every prepared-map
    /// mutation).
    fn invalidate_occlusion_frame(&mut self) {
        if let OcclusionFrame::Visible(map) = &mut self.occlusion_frame {
            self.occlusion_scratch.map = std::mem::take(map);
        }
        self.occlusion_frame = OcclusionFrame::Pending;
    }

    /// Compute the per-frame occlusion flood once on first use
    /// (`&mut self` because it caches the result). Fail-open (`FailOpen`)
    /// when occlusion is disabled, there is no live frustum/camera
    /// section yet, or the bounded flood volume is too large.
    fn ensure_occlusion_frame(&mut self) {
        if !matches!(self.occlusion_frame, OcclusionFrame::Pending) {
            return;
        }
        let Some(camera_section) = self.camera_section else {
            self.occlusion_frame = OcclusionFrame::FailOpen;
            return;
        };
        if self.frustum.is_none() {
            self.occlusion_frame = OcclusionFrame::FailOpen;
            return;
        }
        if build_occlusion_frame_into(&self.prepared, camera_section, &mut self.occlusion_scratch) {
            let map = std::mem::take(&mut self.occlusion_scratch.map);
            self.occlusion_frame = OcclusionFrame::Visible(map);
        } else {
            self.occlusion_frame = OcclusionFrame::FailOpen;
        }
    }

    /// Sections tested by the occlusion flood since construction /
    /// the last stats log line (frustum-visible populated sections
    /// with known occupancy).
    pub fn occlusion_tested_sections(&self) -> u64 {
        self.occlusion_tested
    }

    /// Sections culled by the occlusion flood since construction /
    /// the last stats log line.
    pub fn occlusion_culled_sections(&self) -> u64 {
        self.occlusion_culled
    }

    /// Columns culled since construction / the last stats log.
    /// For per-section columns this counts calls in which every
    /// populated section was culled.
    pub fn frustum_culled_columns(&self) -> u64 {
        self.frustum_culled
    }

    /// Column tests since construction / the last stats log.
    pub fn frustum_tested_columns(&self) -> u64 {
        self.frustum_tested
    }

    /// Sections culled since construction / the last stats log.
    pub fn frustum_culled_sections(&self) -> u64 {
        self.section_frustum_culled
    }

    /// Section tests since construction / the last stats log
    /// (populated sections only).
    pub fn frustum_tested_sections(&self) -> u64 {
        self.section_frustum_tested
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
        enum Kind {
            Missing,
            Column,
            Sections,
        }
        let kind = match self.prepared.get(&pos) {
            None => Kind::Missing,
            Some(PreparedEntry::Column(_)) => Kind::Column,
            Some(PreparedEntry::Sections(_)) => Kind::Sections,
        };
        let plan: Vec<(RenderLayer, ChunkLayerDraw)> = match kind {
            // Legacy behaviour: the column test (and its counters)
            // runs even when nothing is stored for `pos`.
            Kind::Missing => {
                self.column_visible(pos);
                Vec::new()
            }
            Kind::Column => {
                if !self.column_visible(pos) {
                    return;
                }
                let Some(PreparedEntry::Column(prepared)) = self.prepared.get(&pos) else {
                    return;
                };
                build_chunk_layer_plan(prepared, layers)
            }
            Kind::Sections => {
                let (geo_flags, has_geo, occlusion_known) = {
                    let Some(PreparedEntry::Sections(prepared)) = self.prepared.get(&pos) else {
                        return;
                    };
                    let mut flags = [false; SECTION_COUNT];
                    let mut known = [false; SECTION_COUNT];
                    for (sy, flag) in flags.iter_mut().enumerate() {
                        *flag = section_has_geometry(prepared, sy, layers);
                        known[sy] = prepared.sections[sy]
                            .as_ref()
                            .is_some_and(|sec| sec.occlusion.is_some());
                    }
                    (flags, flags.iter().any(|f| *f), known)
                };
                let culling_active = self.frustum_culling_enabled && self.frustum.is_some();
                if culling_active {
                    self.frustum_tested += 1;
                }
                let mut visible = [false; SECTION_COUNT];
                for (sy, flag) in visible.iter_mut().enumerate() {
                    if geo_flags[sy] {
                        *flag = if culling_active {
                            self.section_visible(pos, sy as u8)
                        } else {
                            true
                        };
                    }
                }
                if culling_active {
                    let culled = if has_geo {
                        !visible.iter().any(|v| *v)
                    } else if let Some(planes) = self.frustum {
                        // No populated sections for these layers:
                        // mirror the column form's single column-AABB
                        // test so empty columns count in
                        // `frustum_culled` like column entries do.
                        let (min, max) = column_aabb(pos);
                        !aabb_intersects_frustum(&planes, min, max)
                    } else {
                        false
                    };
                    if culled {
                        self.frustum_culled += 1;
                    }
                }
                // Section graph occlusion pass: only sections that
                // passed the frustum and carry occupancy metadata are
                // tested; missing metadata fails open. This runs after
                // the frustum counters so those still describe the
                // frustum-only result (`CASCADE_OCCLUSION=0`).
                if self.occlusion_enabled && self.frustum.is_some() {
                    self.ensure_occlusion_frame();
                }
                let (occlusion_culled_flags, tested, culled) = occlusion_cull_flags(
                    self.occlusion_enabled && self.frustum.is_some(),
                    &self.occlusion_frame,
                    pos,
                    &geo_flags,
                    &visible,
                    &occlusion_known,
                );
                self.occlusion_tested += tested;
                self.occlusion_culled += culled;
                for sy in 0..SECTION_COUNT {
                    if occlusion_culled_flags[sy] {
                        visible[sy] = false;
                    }
                }
                let Some(PreparedEntry::Sections(prepared)) = self.prepared.get(&pos) else {
                    return;
                };
                build_section_layer_plan(prepared, layers, &visible)
                    .into_iter()
                    .map(|(layer, _sy, draw)| (layer, draw))
                    .collect()
            }
        };
        for (layer, draw) in &plan {
            self.chunk_draws += 1;
            self.chunk_indices += match draw {
                ChunkLayerDraw::Gpu(gpu) => u64::from(gpu.index_count),
                ChunkLayerDraw::Fallback(mesh) => mesh.indices.len() as u64,
            };
            match draw {
                ChunkLayerDraw::Gpu(gpu) => self.draw_gpu_layer(gpu, *layer),
                ChunkLayerDraw::Fallback(mesh) => self.draw_mesh(mesh, *layer),
            }
        }
    }

    /// Upload one layer mesh into a fresh persistent VAO/VBO/EBO
    /// (`STATIC_DRAW`), staging the serialized bytes in the reused
    /// scratch buffers (cleared per upload, capacity retained;
    /// bytes identical to the allocating serialization: same
    /// field-wise writer, vertex base 0). Returns `None` for an
    /// empty mesh or if any GL object creation fails (partially
    /// created objects are deleted), leaving the caller to fall
    /// back to the immediate path.
    fn upload_gpu_layer(&mut self, mesh: &Mesh) -> Option<GpuLayer> {
        if mesh.is_empty() {
            return None;
        }
        self.scratch_vert_bytes.clear();
        self.scratch_idx_bytes.clear();
        append_mesh_to_scratch(
            &mut self.scratch_vert_bytes,
            &mut self.scratch_idx_bytes,
            mesh,
            0,
        );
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
            gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                &self.scratch_vert_bytes,
                glow::STATIC_DRAW,
            );
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ebo));
            gl.buffer_data_u8_slice(
                glow::ELEMENT_ARRAY_BUFFER,
                &self.scratch_idx_bytes,
                glow::STATIC_DRAW,
            );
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

    /// Delete every GPU buffer set held by one prepared entry:
    /// the column's four layer slots, or every present section's
    /// four layer slots in per-section storage. This is the
    /// single traversal behind re-prepare, `remove_chunk`
    /// (eviction) and `destroy`, so no section buffer outlives
    /// its entry.
    fn delete_prepared_entry(&self, entry: &mut PreparedEntry) {
        match entry {
            PreparedEntry::Column(prepared) => self.delete_prepared_gpu(prepared),
            PreparedEntry::Sections(sections) => {
                for sec in sections.sections.iter_mut().flatten() {
                    for slot in sec.layers.iter_mut() {
                        self.delete_gpu_layer(slot);
                    }
                }
            }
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
            self.delete_prepared_entry(prepared);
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
            if let Some(tex) = self.sun_texture.take() {
                self.gl.delete_texture(tex);
            }
            if let Some(tex) = self.moon_texture.take() {
                self.gl.delete_texture(tex);
            }
            if let Some(tex) = self.white_texture.take() {
                self.gl.delete_texture(tex);
            }
            for (vao, vbo, ebo) in [
                (&mut self.star_vao, &mut self.star_vbo, &mut self.star_ebo),
                (&mut self.sun_vao, &mut self.sun_vbo, &mut self.sun_ebo),
                (&mut self.moon_vao, &mut self.moon_vbo, &mut self.moon_ebo),
            ] {
                if let Some(v) = vbo.take() {
                    self.gl.delete_buffer(v);
                }
                if let Some(v) = ebo.take() {
                    self.gl.delete_buffer(v);
                }
                if let Some(v) = vao.take() {
                    self.gl.delete_vertex_array(v);
                }
            }
            if let Some(program) = self.celestial_program.take() {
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
            // Filter-by-texture (see `min_filter_for_source`): block
            // atlas mip policy follows `block_mipmap_levels` (0 = no
            // mip chain, NEAREST min; 1..=4 = generated mip chain with
            // LINEAR_MIPMAP_LINEAR min and MAX_LEVEL clamped). Entity
            // atlas stays NEAREST/no-mip.
            let levels = self.block_mipmap_levels.min(4);
            let min_filter = if levels == 0 {
                glow::NEAREST
            } else {
                glow::LINEAR_MIPMAP_LINEAR
            };
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MIN_FILTER,
                min_filter as i32,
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
            if levels == 0 {
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAX_LEVEL, 0);
            } else {
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAX_LEVEL, i32::from(levels));
                gl.generate_mipmap(glow::TEXTURE_2D);
            }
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

    fn set_sky_textures(&mut self, sun: &AtlasImage, moon: &AtlasImage) {
        // Per-texture keep-previous rule (trait returns `()`):
        // each image is validated inside `upload_sky_texture`, so
        // an invalid sun leaves the current sun disc in place
        // while a valid moon still uploads (and vice versa).
        // Safety: live context; failure keeps the old texture.
        unsafe {
            let gl = &*self.gl;
            if let Some(texture) = upload_sky_texture(gl, sun) {
                if let Some(old) = self.sun_texture.replace(texture) {
                    gl.delete_texture(old);
                }
            }
            if let Some(texture) = upload_sky_texture(gl, moon) {
                if let Some(old) = self.moon_texture.replace(texture) {
                    gl.delete_texture(old);
                }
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
        // The atlas UV index comes from `set_atlas_index` and the
        // block models from `set_block_models` (trait has no such
        // params); `None` models = placeholder path, identical to
        // the old `mesh_chunk` call (which delegates with `None`).
        // Per-section storage (default): one shared mesher run
        // produces the 16 section meshes whose concatenation is
        // the column mesh, uploaded as per-section buffers.
        // `CASCADE_SECTION_RENDER=0` keeps the single-buffer
        // column storage below.
        if self.section_render_enabled {
            let sections = mesher::mesh_chunk_sections(
                chunk,
                nbrs,
                &opts,
                &self.atlas_index,
                self.block_models.as_ref(),
            );
            return Ok(self.upload_meshed_sections(chunk.pos, sections));
        }
        let meshed = mesher::mesh_chunk_with_models(
            chunk,
            nbrs,
            &opts,
            &self.atlas_index,
            self.block_models.as_ref(),
        );
        Ok(self.upload_meshed_chunk(chunk.pos, meshed))
    }

    fn remove_chunk(&mut self, pos: ChunkPos) {
        if let Some(mut prepared) = self.prepared.remove(&pos) {
            self.delete_prepared_entry(&mut prepared);
            self.invalidate_occlusion_frame();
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
        self.camera_section = Some(camera_section_coord(cam.pos));
        self.invalidate_occlusion_frame();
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
            // Camera-centred sky dome behind all terrain (see
            // `draws_sky`): finite fog anchor, suppressed underwater.
            let draw_sky = draws_sky(&env);
            if draw_sky {
                // Time-of-day state for the dome/celestials: the
                // caller's state when carried, else the fixed
                // tick-1000 day state (legacy look, exact anchors).
                let sky = env.sky.unwrap_or_else(|| sky_state(1000));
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
                        gl.uniform_3_f32(
                            self.u_sky_horizon.as_ref(),
                            sky.sky_horizon[0],
                            sky.sky_horizon[1],
                            sky.sky_horizon[2],
                        );
                        gl.uniform_3_f32(
                            self.u_sky_zenith.as_ref(),
                            sky.sky_zenith[0],
                            sky.sky_zenith[1],
                            sky.sky_zenith[2],
                        );
                        gl.uniform_3_f32(
                            self.u_sky_sun_dir.as_ref(),
                            sky.sun_dir[0],
                            sky.sun_dir[1],
                            sky.sun_dir[2],
                        );
                        gl.uniform_3_f32(
                            self.u_sky_sunset_color.as_ref(),
                            sky.sunset_color[0],
                            sky.sunset_color[1],
                            sky.sunset_color[2],
                        );
                        gl.uniform_1_f32(self.u_sky_sunset_strength.as_ref(), sky.sunset_strength);
                        gl.uniform_1_f32(self.u_sky_day_factor.as_ref(), sky.sky_factor);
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
                // Celestials (additive, after the dome, still
                // depth-free so terrain drawn next occludes them
                // where terrain exists): stars, moon, then sun.
                if let Some(cel_program) = self.celestial_program {
                    let rot = celestial_rotation(sky.angle);
                    gl.enable(glow::BLEND);
                    gl.blend_func(glow::SRC_ALPHA, glow::ONE);
                    gl.use_program(Some(cel_program));
                    gl.uniform_matrix_4_f32_slice(self.u_cel_view_proj.as_ref(), false, &vp);
                    gl.uniform_3_f32(
                        self.u_cel_cam_pos.as_ref(),
                        cam_pos[0],
                        cam_pos[1],
                        cam_pos[2],
                    );
                    gl.uniform_1_f32(self.u_cel_radius.as_ref(), CELESTIAL_RADIUS);
                    gl.uniform_matrix_3_f32_slice(self.u_cel_rot.as_ref(), false, &rot);
                    gl.uniform_1_i32(self.u_cel_texture.as_ref(), 2);
                    gl.active_texture(glow::TEXTURE0 + 2);
                    let draw_celestial =
                        |vao: Option<glow::VertexArray>,
                         count: u32,
                         texture: Option<glow::Texture>,
                         tint: [f32; 4],
                         uv_offset: [f32; 2],
                         uv_scale: [f32; 2]| {
                            if let (Some(vao), Some(texture)) = (vao, texture) {
                                if count > 0 {
                                    gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                                    gl.uniform_4_f32(
                                        self.u_cel_tint.as_ref(),
                                        tint[0],
                                        tint[1],
                                        tint[2],
                                        tint[3],
                                    );
                                    gl.uniform_2_f32(
                                        self.u_cel_uv_offset.as_ref(),
                                        uv_offset[0],
                                        uv_offset[1],
                                    );
                                    gl.uniform_2_f32(
                                        self.u_cel_uv_scale.as_ref(),
                                        uv_scale[0],
                                        uv_scale[1],
                                    );
                                    gl.bind_vertex_array(Some(vao));
                                    gl.draw_elements(
                                        glow::TRIANGLES,
                                        count as i32,
                                        glow::UNSIGNED_INT,
                                        0,
                                    );
                                    gl.bind_vertex_array(None);
                                }
                            }
                        };
                    if sky.star_brightness > 0.001 {
                        let a = (sky.star_brightness * 2.0).min(1.0);
                        draw_celestial(
                            self.star_vao,
                            self.star_index_count,
                            self.white_texture,
                            [1.0, 1.0, 1.0, a],
                            [0.0, 0.0],
                            [1.0, 1.0],
                        );
                    }
                    let moon_alpha = elevation_fade(-sky.sun_dir[1], -0.08, 0.08)
                        * (0.35 + 0.65 * sky.moon_factor);
                    if moon_alpha > 0.001 {
                        let (uv_offset, uv_scale) = moon_uv_rect(sky.moon_phase);
                        draw_celestial(
                            self.moon_vao,
                            self.moon_index_count,
                            self.moon_texture,
                            [1.0, 1.0, 1.0, moon_alpha],
                            uv_offset,
                            uv_scale,
                        );
                    }
                    let sun_alpha = elevation_fade(sky.sun_dir[1], -0.12, 0.02);
                    if sun_alpha > 0.001 {
                        draw_celestial(
                            self.sun_vao,
                            self.sun_index_count,
                            self.sun_texture,
                            [1.0, 1.0, 1.0, sun_alpha],
                            [0.0, 0.0],
                            [1.0, 1.0],
                        );
                    }
                    gl.bind_texture(glow::TEXTURE_2D, None);
                    gl.disable(glow::BLEND);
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
                    "cascade-stats: frustum tested={} culled={} sections_tested={} sections_culled={} occlusion_tested={} occlusion_culled={} draws={} indices={} frames=120",
                    self.frustum_tested,
                    self.frustum_culled,
                    self.section_frustum_tested,
                    self.section_frustum_culled,
                    self.occlusion_tested,
                    self.occlusion_culled,
                    self.chunk_draws,
                    self.chunk_indices
                );
                self.frustum_tested = 0;
                self.frustum_culled = 0;
                self.section_frustum_tested = 0;
                self.section_frustum_culled = 0;
                self.occlusion_tested = 0;
                self.occlusion_culled = 0;
                self.chunk_draws = 0;
                self.chunk_indices = 0;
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
            occlusion: None,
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
                occlusion: None,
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
            sky: None,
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
        // With a time-of-day state the caller's fog colour is kept
        // (only the range is derived): night fog survives.
        let night = Environment::at_world_time(6, 18000);
        let eff_night = effective_environment(&night);
        assert_eq!(eff_night.fog_color, night.fog_color);
        assert_eq!((eff_night.fog_start, eff_night.fog_end), (69.0, 89.0));
        assert_eq!(eff_night.sky, night.sky);

        // Dense-media fog (negative start = -density) passes through
        // unchanged: its finite end is a far cutoff, not an anchor.
        let underwater = Environment {
            fog_color: [0.02, 0.02, 0.2],
            fog_start: -0.1,
            fog_end: 46.0,
            sky_brightness: 1.0,
            sky: Some(sky_state(1000)),
        };
        assert_eq!(effective_environment(&underwater), underwater);
        assert_eq!(dense_media_fog_density(&underwater), Some(0.1));
        assert_eq!(dense_media_fog_density(&Environment::day(6)), None);
        assert_eq!(dense_media_fog_density(&Environment::default()), None);
        // The dome draws for air fog but never for dense media, even
        // though the far cutoff is finite.
        assert!(draws_sky(&Environment::day(6)));
        assert!(!draws_sky(&underwater));
        assert!(!draws_sky(&Environment::default()));
    }

    #[test]
    fn sky_dome_mesh_has_unit_sphere() {
        let dome = build_sky_dome();
        const SEGMENTS: usize = 32;
        const RINGS: usize = 9;
        let verts = RINGS * (SEGMENTS + 1);
        assert_eq!(SKY_STRIDE, 12);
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
            let len = (pos[0] * pos[0] + pos[1] * pos[1] + pos[2] * pos[2]).sqrt();
            assert!((len - 1.0).abs() < 1e-5, "unit sphere vertex: {len}");
        }
        // First ring is the south pole, last ring the north pole.
        let first_y = f32::from_le_bytes(dome.vertex_bytes[4..8].try_into().unwrap());
        assert!((first_y + 1.0).abs() < 1e-6, "south pole first: {first_y}");
        let last_base = (verts - 1) * SKY_STRIDE as usize;
        let last_y = f32::from_le_bytes(
            dome.vertex_bytes[last_base + 4..last_base + 8]
                .try_into()
                .unwrap(),
        );
        assert!((last_y - 1.0).abs() < 1e-6, "north pole last: {last_y}");
        // Indices are in bounds and reference all rings.
        let max_idx = dome
            .index_bytes
            .chunks_exact(4)
            .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
            .max()
            .unwrap();
        assert!(max_idx as usize >= verts - (SEGMENTS + 1));
        assert!((max_idx as usize) < verts);
        // The fragment shader computes the gradient from the
        // day-cycle uniforms (sun dir / day factor / sunset).
        for needle in [
            "u_horizon_color",
            "u_zenith_color",
            "u_sun_dir",
            "u_sunset_color",
            "u_sunset_strength",
            "u_day_factor",
        ] {
            assert!(SKY_FRAG_SRC.contains(needle), "sky frag has {needle}");
        }
    }

    fn celestial_vertex(bytes: &[u8], i: usize) -> ([f32; 3], [u8; 4], [f32; 2]) {
        let base = i * CELESTIAL_STRIDE as usize;
        let pos = [
            f32::from_le_bytes(bytes[base..base + 4].try_into().unwrap()),
            f32::from_le_bytes(bytes[base + 4..base + 8].try_into().unwrap()),
            f32::from_le_bytes(bytes[base + 8..base + 12].try_into().unwrap()),
        ];
        let color = bytes[base + 12..base + 16].try_into().unwrap();
        let uv = [
            f32::from_le_bytes(bytes[base + 16..base + 20].try_into().unwrap()),
            f32::from_le_bytes(bytes[base + 20..base + 24].try_into().unwrap()),
        ];
        (pos, color, uv)
    }

    #[test]
    fn celestial_rotation_maps_local_sun_to_sun_direction() {
        // Columns are the images of the local axes; local +Y (sun)
        // must land exactly on `crate::sun_direction(angle)`, and
        // local -Y (moon) on its negation.
        for angle in [0.0f32, 0.215482, 0.5, 0.784518, 0.826670] {
            let m = celestial_rotation(angle);
            let images = [[m[0], m[1], m[2]], [m[3], m[4], m[5]], [m[6], m[7], m[8]]];
            let sun = crate::sun_direction(angle);
            for c in 0..3 {
                assert!(
                    (images[1][c] - sun[c]).abs() < 1e-6,
                    "angle {angle} sun axis channel {c}"
                );
                assert!(
                    (images[2][c] - [0.0, 0.0, 1.0][c]).abs() < 1e-6,
                    "angle {angle} z axis channel {c}"
                );
            }
        }
        assert_eq!(celestial_rotation(f32::NAN), celestial_rotation(0.0));
    }

    #[test]
    fn star_mesh_count_determinism_and_geometry() {
        let mesh = build_star_mesh();
        let again = build_star_mesh();
        assert_eq!(
            mesh.vertex_bytes, again.vertex_bytes,
            "deterministic (seed 10842)"
        );
        assert_eq!(mesh.index_bytes, again.index_bytes);
        assert_eq!(mesh.index_count as usize, STAR_COUNT * 6);
        assert_eq!(
            mesh.vertex_bytes.len(),
            STAR_COUNT * 4 * CELESTIAL_STRIDE as usize
        );
        // Every quad centre lies on the unit sphere; corners stay
        // near it (quad half-extent <= 0.0025 local units).
        for s in 0..STAR_COUNT {
            let mut centre = [0.0f32; 3];
            for k in 0..4 {
                let (pos, color, _) = celestial_vertex(&mesh.vertex_bytes, s * 4 + k);
                assert_eq!(color, [255, 255, 255, 255]);
                for c in 0..3 {
                    centre[c] += pos[c] / 4.0;
                }
            }
            let len =
                (centre[0] * centre[0] + centre[1] * centre[1] + centre[2] * centre[2]).sqrt();
            assert!((len - 1.0).abs() < 0.01, "star {s} centre on sphere: {len}");
        }
        // Indices in bounds.
        let max_idx = mesh
            .index_bytes
            .chunks_exact(4)
            .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
            .max()
            .unwrap();
        assert_eq!(max_idx as usize, STAR_COUNT * 4 - 1);
    }

    #[test]
    fn sun_and_moon_quads_local_frame() {
        let sun = build_sun_quad();
        assert_eq!(sun.index_count, 6);
        let mut centre = [0.0f32; 3];
        for k in 0..4 {
            let (pos, _, uv) = celestial_vertex(&sun.vertex_bytes, k);
            assert!((pos[1] - 1.0).abs() < 1e-6, "sun corner on local +Y plane");
            assert!(pos[0].abs() <= SUN_HALF_LOCAL + 1e-6);
            assert!(pos[2].abs() <= SUN_HALF_LOCAL + 1e-6);
            assert!((0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1]));
            for c in 0..3 {
                centre[c] += pos[c] / 4.0;
            }
        }
        assert!(centre[1] > 0.99 && centre[0].abs() < 1e-6 && centre[2].abs() < 1e-6);
        let moon = build_moon_quad();
        let mut mcentre = [0.0f32; 3];
        for k in 0..4 {
            let (pos, _, _) = celestial_vertex(&moon.vertex_bytes, k);
            assert!((pos[1] + 1.0).abs() < 1e-6, "moon corner on local -Y plane");
            for c in 0..3 {
                mcentre[c] += pos[c] / 4.0;
            }
        }
        assert!(mcentre[1] < -0.99);
        // Moon UVs are U-flipped relative to the sun quad.
        let (_, _, sun_uv0) = celestial_vertex(&sun.vertex_bytes, 0);
        let (_, _, moon_uv0) = celestial_vertex(&moon.vertex_bytes, 0);
        assert_eq!(sun_uv0[0], 0.0);
        assert_eq!(moon_uv0[0], 1.0);
    }

    #[test]
    fn elevation_fade_and_moon_uv_rect() {
        assert_eq!(elevation_fade(-0.5, -0.12, 0.02), 0.0);
        assert_eq!(elevation_fade(0.5, -0.12, 0.02), 1.0);
        assert!((elevation_fade(-0.05, -0.12, 0.02) - 0.5).abs() < 1e-6);
        assert_eq!(elevation_fade(0.0, 0.0, 0.0), 1.0, "degenerate band steps");
        assert_eq!(elevation_fade(-0.1, 0.0, 0.0), 0.0);
        // Phase cells: col = phase % 4, sheet rows top-first.
        assert_eq!(moon_uv_rect(0), ([0.0, 0.5], [0.25, 0.5]));
        assert_eq!(moon_uv_rect(3), ([0.75, 0.5], [0.25, 0.5]));
        assert_eq!(moon_uv_rect(4), ([0.0, 0.0], [0.25, 0.5]));
        assert_eq!(moon_uv_rect(7), ([0.75, 0.0], [0.25, 0.5]));
        assert_eq!(moon_uv_rect(8), moon_uv_rect(0), "phase wraps");
    }

    #[test]
    fn procedural_disc_fallback_shape() {
        let disc = procedural_disc_image(32, 0.42, [255, 250, 215], [255, 214, 110]);
        assert_eq!((disc.width, disc.height), (32, 32));
        assert!(disc.validate().is_ok());
        let px = |x: usize, y: usize| -> [u8; 4] {
            let i = (y * 32 + x) * 4;
            disc.pixels[i..i + 4].try_into().unwrap()
        };
        // Centre opaque, corners transparent, edge texel faded.
        assert_eq!(px(16, 16)[3], 255);
        assert_eq!(px(0, 0)[3], 0);
        assert!(
            px(16, 9)[3] < 255 && px(16, 9)[3] > 0,
            "soft edge: {:?}",
            px(16, 9)
        );
        // Centre colour is near the inner colour (small radius
        // still lerps a little toward the edge colour).
        let centre = px(16, 16);
        assert_eq!(centre[0], 255);
        assert!(
            centre[1] > 240 && centre[2] > 190,
            "centre near inner: {centre:?}"
        );
    }

    fn section_test_mesh(nverts: usize, xbase: f32) -> Mesh {
        let vertices = (0..nverts)
            .map(|i| {
                Vertex::new(
                    [xbase + i as f32, 0.0, 0.0],
                    [9, 9, 9, 9],
                    [0, 0],
                    [15, 15],
                    [0, 0, 0],
                )
            })
            .collect::<Vec<_>>();
        let indices = (0..nverts).map(|i| i as u32).collect();
        Mesh::new(vertices, indices)
    }

    fn section_test_meshed(solid_n: usize, translucent_n: usize, tag: f32) -> MeshedChunk {
        MeshedChunk {
            solid: section_test_mesh(solid_n, tag),
            translucent: section_test_mesh(translucent_n, tag + 100.0),
            ..MeshedChunk::empty()
        }
    }

    /// Reference concatenation of present sections (ascending,
    /// indices rebased), computed independently of the splice.
    fn section_ref_concat(present: &[Option<MeshedChunk>; SECTION_COUNT]) -> MeshedChunk {
        let mut out = MeshedChunk::empty();
        for part in present.iter().flatten() {
            for layer in CHUNK_LAYERS {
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
    fn section_splice_concat_and_reconstruction() {
        let mut prepared = PreparedSections::new();
        let mut reference: [Option<MeshedChunk>; SECTION_COUNT] = std::array::from_fn(|_| None);
        let ops: [(usize, MeshedChunk); 6] = [
            (5, section_test_meshed(4, 3, 50.0)),
            (2, section_test_meshed(2, 0, 20.0)),
            (15, section_test_meshed(1, 1, 150.0)),
            (0, MeshedChunk::empty()),
            (2, section_test_meshed(7, 2, 21.0)), // replace sy2
            (5, MeshedChunk::empty()),            // replace sy5 with empty
        ];
        for (sy, meshed) in &ops {
            prepared.insert_section(*sy, meshed, [None, None, None, None]);
            reference[*sy] = Some(meshed.clone());
            assert_eq!(
                prepared.concat,
                section_ref_concat(&reference),
                "concat after inserting section {sy}"
            );
            for (s, part) in reference.iter().enumerate() {
                let Some(part) = part else { continue };
                assert!(prepared.has_section(s), "has_section {s}");
                for layer in CHUNK_LAYERS {
                    assert_eq!(
                        prepared.section_mesh(s, layer),
                        Some(part.layer(layer).clone()),
                        "section {s} layer {layer:?} reconstruction"
                    );
                }
            }
            assert_eq!(
                prepared.present_count(),
                reference.iter().filter(|p| p.is_some()).count()
            );
            assert_eq!(prepared.slot_count(), prepared.present_count() * 4);
            assert_eq!(
                prepared.gpu_layer_count(),
                0,
                "no GPU slots in pure storage"
            );
        }
        // Absent sections stay absent.
        assert!(!prepared.has_section(1));
        assert_eq!(prepared.section_mesh(1, RenderLayer::Solid), None);
    }

    #[test]
    fn section_plan_layer_major_parity_and_culling_reduction() {
        let mut prepared = PreparedSections::new();
        prepared.insert_section(
            1,
            &section_test_meshed(3, 2, 10.0),
            [None, None, None, None],
        );
        prepared.insert_section(
            3,
            &section_test_meshed(4, 0, 30.0),
            [None, None, None, None],
        );
        prepared.insert_section(4, &MeshedChunk::empty(), [None, None, None, None]);

        let all_visible = [true; SECTION_COUNT];
        let plan = build_section_layer_plan(&prepared, &CHUNK_LAYERS, &all_visible);
        // Layer-major, sections ascending; the present-but-empty
        // sy4 section emits no draws.
        let shape: Vec<(RenderLayer, u8)> = plan.iter().map(|(l, sy, _)| (*l, *sy)).collect();
        assert_eq!(
            shape,
            vec![
                (RenderLayer::Solid, 1),
                (RenderLayer::Solid, 3),
                (RenderLayer::Translucent, 1),
            ]
        );
        assert!(plan
            .iter()
            .all(|(_, _, d)| matches!(d, ChunkLayerDraw::Fallback(_))));

        // Parity with the column plan over the concatenation: same
        // layers, same total index count, and joining each
        // layer's section fallbacks (rebased) reproduces the
        // column layer mesh exactly (same triangles, same order).
        let column = PreparedGpu {
            meshed: prepared.concat.clone(),
            layers: [None, None, None, None],
        };
        let column_plan = build_chunk_layer_plan(&column, &CHUNK_LAYERS);
        assert_eq!(column_plan.len(), 2, "one draw per non-empty column layer");
        for layer in CHUNK_LAYERS {
            let mut joined = Mesh::empty();
            for (l, _, draw) in &plan {
                if *l != layer {
                    continue;
                }
                let ChunkLayerDraw::Fallback(m) = draw else {
                    panic!("expected fallback draw");
                };
                let base = joined.vertices.len() as u32;
                joined.vertices.extend_from_slice(&m.vertices);
                joined.indices.extend(m.indices.iter().map(|i| base + i));
            }
            assert_eq!(joined, prepared.concat.layer(layer).clone(), "{layer:?}");
        }
        let total_indices = |p: &[(RenderLayer, ChunkLayerDraw)]| {
            p.iter()
                .map(|(_, d)| match d {
                    ChunkLayerDraw::Fallback(m) => m.indices.len(),
                    ChunkLayerDraw::Gpu(_) => 0,
                })
                .sum::<usize>()
        };
        let section_indices: usize = plan
            .iter()
            .map(|(_, _, d)| match d {
                ChunkLayerDraw::Fallback(m) => m.indices.len(),
                ChunkLayerDraw::Gpu(_) => 0,
            })
            .sum();
        assert_eq!(section_indices, total_indices(&column_plan));

        // Culling sy1 removes exactly its two section-layer draws
        // (3 -> 1); culling everything removes all draws, where
        // the column plan still submits its 2 draws whenever the
        // column AABB intersects.
        let mut visible = all_visible;
        visible[1] = false;
        let culled = build_section_layer_plan(&prepared, &CHUNK_LAYERS, &visible);
        assert_eq!(culled.len(), 1);
        assert_eq!(culled[0].0, RenderLayer::Solid);
        assert_eq!(culled[0].1, 3);
        let none_visible =
            build_section_layer_plan(&prepared, &CHUNK_LAYERS, &[false; SECTION_COUNT]);
        assert!(none_visible.is_empty());

        // Opaque subset pass plans only opaque layers.
        let opaque = build_section_layer_plan(&prepared, &OPAQUE_CHUNK_LAYERS, &all_visible);
        assert_eq!(opaque.len(), 2);
        assert!(opaque
            .iter()
            .all(|(l, _, _)| *l != RenderLayer::Translucent));

        // Geometry flags: sy1/sy3 have geometry, sy4 (present,
        // empty) and absent sy2 do not.
        assert!(section_has_geometry(&prepared, 1, &CHUNK_LAYERS));
        assert!(section_has_geometry(&prepared, 3, &[RenderLayer::Solid]));
        assert!(!section_has_geometry(
            &prepared,
            3,
            &[RenderLayer::Translucent]
        ));
        assert!(!section_has_geometry(&prepared, 4, &CHUNK_LAYERS));
        assert!(!section_has_geometry(&prepared, 2, &CHUNK_LAYERS));
    }

    #[test]
    fn section_aabb_values_and_frustum_vs_column() {
        let (min, max) = section_aabb(ChunkPos::new(1, -2), 3);
        assert_eq!(min, [15.0, 47.0, -33.0]);
        assert_eq!(max, [33.0, 65.0, -15.0]);
        let (min, max) = section_aabb(ChunkPos::new(0, 0), 0);
        assert_eq!(min, [-1.0, -1.0, -1.0]);
        assert_eq!(max, [17.0, 17.0, 17.0]);

        let cam = Camera::default();
        let planes = extract_frustum(&cam.view_projection_matrix(1.0)).expect("frustum extracts");
        let section_visible = |pos: ChunkPos, sy: u8| {
            let (min, max) = section_aabb(pos, sy);
            aabb_intersects_frustum(&planes, min, max)
        };
        // Camera column, lowest section: visible.
        assert!(section_visible(ChunkPos::new(0, 0), 0));
        // Top section of the camera column sits above the 45-degree
        // top plane, while the full column AABB still intersects
        // (its lower reaches are in view): per-section culling
        // removes draws the column test submits.
        assert!(!section_visible(ChunkPos::new(0, 0), 15));
        let (cmin, cmax) = column_aabb(ChunkPos::new(0, 0));
        assert!(aabb_intersects_frustum(&planes, cmin, cmax));
    }

    #[test]
    fn prepared_entry_accounting() {
        let column = PreparedEntry::Column(Box::new(PreparedGpu {
            meshed: section_test_meshed(2, 1, 0.0),
            layers: [None, None, None, None],
        }));
        assert_eq!(column.section_count(), 0);
        assert!(!column.has_section(0));
        assert_eq!(column.section_mesh(0, RenderLayer::Solid), None);
        assert_eq!(column.slot_count(), 4);
        assert_eq!(column.gpu_layer_count(), 0);
        assert_eq!(column.meshed(), &section_test_meshed(2, 1, 0.0));

        let empty = MeshedChunk::empty();
        let mut sections = PreparedSections::new();
        sections.insert_section(0, &empty, [None, None, None, None]);
        sections.insert_section(
            7,
            &section_test_meshed(3, 0, 70.0),
            [None, None, None, None],
        );
        let entry = PreparedEntry::Sections(Box::new(sections));
        assert_eq!(entry.section_count(), 2);
        assert!(entry.has_section(0), "present-but-empty counts as stored");
        assert!(!entry.has_section(1));
        assert_eq!(
            entry.section_mesh(0, RenderLayer::Solid),
            Some(Mesh::empty())
        );
        assert_eq!(entry.section_mesh(1, RenderLayer::Solid), None);
        assert_eq!(entry.slot_count(), 8);
        assert_eq!(entry.gpu_layer_count(), 0);
        assert_eq!(entry.meshed().solid.vertices.len(), 3);
    }

    struct TerrainMeasureWorld {
        chunk: Chunk,
    }

    impl WorldAccess for TerrainMeasureWorld {
        fn block(&self, pos: mc189_core::BlockPos) -> mc189_core::BlockState {
            // Procedural terrain everywhere (same height formula as
            // the meshed chunk), so border faces below the surface
            // are culled against solid neighbours as loaded terrain
            // would, instead of emitting against stub air.
            if !(0..256).contains(&pos.y) {
                return mc189_core::BlockState::AIR;
            }
            let h = 62 + (pos.x * 3 + pos.z).rem_euclid(7);
            let id = if pos.y < h - 3 {
                1
            } else if pos.y < h - 1 {
                3
            } else if pos.y == h - 1 {
                let lx = pos.x & 15;
                let lz = pos.z & 15;
                if pos.chunk_pos() == self.chunk.pos && lx >= 12 && lz >= 12 {
                    8
                } else {
                    2
                }
            } else {
                return mc189_core::BlockState::AIR;
            };
            mc189_core::BlockState::new(mc189_core::BlockId::new(id), 0)
        }
        fn biome(&self, _x: i32, _z: i32) -> mc189_core::BiomeId {
            mc189_core::BiomeId(1)
        }
        fn sky_light(&self, _pos: mc189_core::BlockPos) -> u8 {
            15
        }
        fn block_light(&self, _pos: mc189_core::BlockPos) -> u8 {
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

    #[test]
    fn section_draw_counts_on_terrain_chunk() {
        use mc189_core::{BlockId, BlockState};
        let mut chunk = Chunk::new(ChunkPos::new(0, 0));
        for x in 0..16u8 {
            for z in 0..16u8 {
                let h = 62 + ((x as usize * 3 + z as usize) % 7) as u16;
                for y in 0..h.saturating_sub(3) {
                    chunk
                        .set(x, y, z, BlockState::new(BlockId::new(1), 0))
                        .unwrap();
                }
                for y in h.saturating_sub(3)..h.saturating_sub(1) {
                    chunk
                        .set(x, y, z, BlockState::new(BlockId::new(3), 0))
                        .unwrap();
                }
                chunk
                    .set(x, h - 1, z, BlockState::new(BlockId::new(2), 0))
                    .unwrap();
                if x >= 12 && z >= 12 {
                    chunk
                        .set(x, h - 1, z, BlockState::new(BlockId::new(8), 0))
                        .unwrap();
                }
            }
        }
        let world = TerrainMeasureWorld {
            chunk: chunk.clone(),
        };
        let opts = RenderOpts::default();
        let atlas = AtlasIndex::default();
        let sections = mesher::mesh_chunk_sections(&chunk, &world, &opts, &atlas, None);
        let column_mesh = mesher::mesh_chunk_with_models(&chunk, &world, &opts, &atlas, None);
        let mut prepared = PreparedSections::new();
        for (sy, meshed) in sections.iter().enumerate() {
            prepared.insert_section(sy, meshed, [None, None, None, None]);
        }
        assert_eq!(prepared.concat, column_mesh, "section concatenation parity");
        let populated: Vec<u8> = (0..SECTION_COUNT as u8)
            .filter(|&sy| section_has_geometry(&prepared, sy as usize, &CHUNK_LAYERS))
            .collect();
        assert!(!populated.is_empty(), "terrain chunk must mesh");
        eprintln!(
            "section-measure: populated_sections={populated:?} column_indices={}",
            CHUNK_LAYERS
                .iter()
                .map(|&l| column_mesh.layer(l).indices.len())
                .sum::<usize>()
        );
        let poses: [(&str, Camera); 5] = [
            (
                "surface-horizon",
                Camera {
                    pos: [8.0, 66.0, 8.0],
                    yaw: 0.0,
                    pitch: 0.0,
                    fov: 90.0,
                },
            ),
            (
                "approach-horizon",
                Camera {
                    pos: [8.0, 66.0, -20.0],
                    yaw: 0.0,
                    pitch: 0.0,
                    fov: 90.0,
                },
            ),
            (
                "pitch+60",
                Camera {
                    pos: [8.0, 66.0, -20.0],
                    yaw: 0.0,
                    pitch: 60.0,
                    fov: 90.0,
                },
            ),
            (
                "pitch-60",
                Camera {
                    pos: [8.0, 66.0, -20.0],
                    yaw: 0.0,
                    pitch: -60.0,
                    fov: 90.0,
                },
            ),
            (
                "looking-away",
                Camera {
                    pos: [8.0, 66.0, -20.0],
                    yaw: 180.0,
                    pitch: 0.0,
                    fov: 90.0,
                },
            ),
        ];
        for (name, cam) in &poses {
            let planes =
                extract_frustum(&cam.view_projection_matrix(1.0)).expect("pose frustum extracts");
            let (cmin, cmax) = column_aabb(ChunkPos::new(0, 0));
            let column_visible = aabb_intersects_frustum(&planes, cmin, cmax);
            let column_indices: usize = if column_visible {
                CHUNK_LAYERS
                    .iter()
                    .map(|&l| column_mesh.layer(l).indices.len())
                    .sum()
            } else {
                0
            };
            let column_draws = if column_visible {
                CHUNK_LAYERS
                    .iter()
                    .filter(|&&l| !column_mesh.layer(l).is_empty())
                    .count()
            } else {
                0
            };
            let mut visible = [false; SECTION_COUNT];
            for (sy, flag) in visible.iter_mut().enumerate() {
                let (smin, smax) = section_aabb(ChunkPos::new(0, 0), sy as u8);
                *flag = aabb_intersects_frustum(&planes, smin, smax);
            }
            let plan = build_section_layer_plan(&prepared, &CHUNK_LAYERS, &visible);
            let section_indices: usize = plan
                .iter()
                .map(|(_, _, d)| match d {
                    ChunkLayerDraw::Fallback(m) => m.indices.len(),
                    ChunkLayerDraw::Gpu(_) => 0,
                })
                .sum();
            eprintln!(
                "section-measure: pose={name} column_visible={column_visible} column_draws={column_draws} column_indices={column_indices} section_draws={} section_indices={section_indices}",
                plan.len()
            );
            assert!(
                section_indices <= column_indices,
                "pose {name}: section indices never exceed column submission"
            );
        }
    }

    fn occlusion_test_column(sections: &[(u8, Option<SectionOcclusion>)]) -> PreparedEntry {
        let mut prepared = PreparedSections::new();
        for &(sy, occlusion) in sections {
            let mut meshed = section_test_meshed(2, 0, f32::from(sy));
            meshed.occlusion = occlusion;
            prepared.insert_section(sy as usize, &meshed, [None; 4]);
        }
        PreparedEntry::Sections(Box::new(prepared))
    }

    fn opaque_section() -> SectionOcclusion {
        SectionOcclusion::from_opaque_mask(|_, _, _| true)
    }

    /// Camera column at chunk (0,0) sy1, sealed opaque shell around
    /// target section [2,1,0] (column (2,0) sy1), optional opening on
    /// the camera-facing (-X) side.
    fn occlusion_box_fixture(
        open_left: bool,
        target_occlusion: Option<SectionOcclusion>,
        shell_occlusion: SectionOcclusion,
    ) -> HashMap<ChunkPos, PreparedEntry> {
        let air = SectionOcclusion::all_air();
        let mut prepared = HashMap::new();
        prepared.insert(
            ChunkPos::new(0, 0),
            occlusion_test_column(&[(1, Some(air))]),
        );
        if !open_left {
            prepared.insert(
                ChunkPos::new(1, 0),
                occlusion_test_column(&[(1, Some(shell_occlusion))]),
            );
        }
        prepared.insert(
            ChunkPos::new(2, -1),
            occlusion_test_column(&[(1, Some(shell_occlusion))]),
        );
        prepared.insert(
            ChunkPos::new(2, 1),
            occlusion_test_column(&[(1, Some(shell_occlusion))]),
        );
        prepared.insert(
            ChunkPos::new(3, 0),
            occlusion_test_column(&[(1, Some(shell_occlusion))]),
        );
        prepared.insert(
            ChunkPos::new(2, 0),
            occlusion_test_column(&[
                (0, Some(shell_occlusion)),
                (1, target_occlusion),
                (2, Some(shell_occlusion)),
            ]),
        );
        prepared
    }

    fn target_bit(map: &HashMap<ChunkPos, u16>, col: ChunkPos, sy: u32) -> bool {
        map.get(&col).copied().unwrap_or(0) & (1u16 << sy) != 0
    }

    #[test]
    fn occlusion_flood_enclosed_u_shape_camera_inside_and_all_air() {
        let opaque = opaque_section();
        let target_col = ChunkPos::new(2, 0);
        let camera = [0, 1, 0];

        // Fully enclosed target section (its own occupancy opaque, all
        // six face neighbours opaque): culled by the graph flood.
        let prepared = occlusion_box_fixture(false, Some(opaque), opaque);
        let map = build_occlusion_frame(&prepared, camera).expect("bounded flood");
        assert!(
            target_bit(&map, ChunkPos::new(0, 0), 1),
            "camera section visible"
        );
        assert!(
            target_bit(&map, ChunkPos::new(1, 0), 1),
            "front shell wall visible"
        );
        assert!(
            !target_bit(&map, target_col, 1),
            "enclosed target must be occluded (culled)"
        );
        assert!(
            target_bit(&map, ChunkPos::new(2, 0), 0),
            "lower shell section visible"
        );
        assert!(
            target_bit(&map, ChunkPos::new(2, 0), 2),
            "upper shell section visible"
        );

        // U-shape opening on the camera side: the interior target is
        // reachable through the open (-X) face and stays visible.
        let opened = occlusion_box_fixture(true, Some(opaque), opaque);
        let map = build_occlusion_frame(&opened, camera).expect("bounded flood");
        assert!(
            target_bit(&map, target_col, 1),
            "U-shape leak: target reached through opening"
        );

        // Camera inside the target section (even though opaque and
        // boxed): seeded visible, never pops.
        let inside = build_occlusion_frame(&prepared, [2, 1, 0]).expect("bounded flood");
        assert!(
            target_bit(&inside, target_col, 1),
            "camera-inside section must be visible"
        );

        // All-air world: every prepared section stays visible.
        let air = SectionOcclusion::all_air();
        let all_air = occlusion_box_fixture(false, Some(air), air);
        let map = build_occlusion_frame(&all_air, camera).expect("bounded flood");
        for (&pos, entry) in &all_air {
            let PreparedEntry::Sections(secs) = entry else {
                unreachable!()
            };
            for (sy, slot) in secs.sections.iter().enumerate() {
                if slot.is_some() {
                    assert!(
                        target_bit(&map, pos, sy as u32),
                        "all-air column {pos:?} sy{sy} visible"
                    );
                }
            }
        }
    }

    #[test]
    fn occlusion_flood_fails_open_without_metadata_or_inside_bounds() {
        let opaque = opaque_section();
        let air = SectionOcclusion::all_air();
        let camera = [0, 1, 0];
        let target_col = ChunkPos::new(2, 0);

        // Missing occupancy metadata on the target section: seeded
        // visible and transparent (never culled).
        let missing_target = occlusion_box_fixture(false, None, opaque);
        let map = build_occlusion_frame(&missing_target, camera).expect("bounded flood");
        assert!(
            target_bit(&map, target_col, 1),
            "unknown target metadata fails open"
        );

        // Missing metadata on a wall section: treated as transparent,
        // so the target behind it is still reached/visible.
        let mut missing_wall = occlusion_box_fixture(false, Some(opaque), opaque);
        if let Some(PreparedEntry::Sections(secs)) = missing_wall.get_mut(&ChunkPos::new(1, 0)) {
            secs.sections[1].as_mut().unwrap().occlusion = None;
        }
        let map = build_occlusion_frame(&missing_wall, camera).expect("bounded flood");
        assert!(
            target_bit(&map, target_col, 1),
            "unknown wall metadata fails open"
        );

        // Camera above/below the build-height section range: fail open.
        let prepared = occlusion_box_fixture(false, Some(opaque), opaque);
        assert!(build_occlusion_frame(&prepared, [0, 16, 0]).is_none());
        assert!(build_occlusion_frame(&prepared, [0, -1, 0]).is_none());

        // Flood bbox too large to bound: fail open instead of exploring.
        let mut far = HashMap::new();
        far.insert(
            ChunkPos::new(0, 0),
            occlusion_test_column(&[(1, Some(air))]),
        );
        far.insert(
            ChunkPos::new(300, 300),
            occlusion_test_column(&[(1, Some(air))]),
        );
        assert!(
            build_occlusion_frame(&far, camera).is_none(),
            "oversized flood volume fails open"
        );

        // Unprepared/missing sections between camera and target are
        // treated as transparent air: removing the shell exposes the
        // target rather than hiding it.
        let mut sparse = HashMap::new();
        sparse.insert(
            ChunkPos::new(0, 0),
            occlusion_test_column(&[(1, Some(air))]),
        );
        sparse.insert(target_col, occlusion_test_column(&[(1, Some(opaque))]));
        let map = build_occlusion_frame(&sparse, camera).expect("bounded flood");
        assert!(
            target_bit(&map, target_col, 1),
            "missing neighbours never block the flood"
        );
    }

    /// Regression: the flood's packed-coordinate table is
    /// shape-dependent, but scratch reuse was keyed only on the cell
    /// count. Two frames with the same cell count but different grid
    /// dimensions left stale coordinates behind, so a decoded `y`
    /// outside the new grid made `cell - y_stride` underflow (debug)
    /// or index out of bounds (release) while expanding neighbours.
    #[test]
    fn occlusion_flood_rebuilds_coords_when_reused_scratch_changes_shape() {
        let air = SectionOcclusion::all_air();
        let mut scratch = OcclusionScratch::default();
        // Shape A: one column with sections sy0..=2 → grid 3×4×3 = 36.
        let mut a = HashMap::new();
        a.insert(
            ChunkPos::new(0, 0),
            occlusion_test_column(&[(0, Some(air)), (1, Some(air)), (2, Some(air))]),
        );
        assert!(build_occlusion_frame_into(&a, [0, 1, 0], &mut scratch));
        // Shape B: four columns in x with only sy0 → grid 6×2×3 = 36,
        // the same cell count with different dimensions.
        let mut b = HashMap::new();
        for x in 0..4 {
            b.insert(
                ChunkPos::new(x, 0),
                occlusion_test_column(&[(0, Some(air))]),
            );
        }
        assert!(build_occlusion_frame_into(&b, [0, 1, 0], &mut scratch));
        for x in 0..4 {
            assert!(
                target_bit(&scratch.map, ChunkPos::new(x, 0), 0),
                "all-air column {x} sy0 must stay visible after the shape change"
            );
        }
    }

    #[test]
    fn occlusion_flags_and_kill_switch_remove_only_unreached_draws() {
        let opaque = opaque_section();
        let camera = [0, 1, 0];
        let target_col = ChunkPos::new(2, 0);
        let prepared = occlusion_box_fixture(false, Some(opaque), opaque);
        let map = build_occlusion_frame(&prepared, camera).expect("bounded flood");
        let Some(PreparedEntry::Sections(target_ps)) = prepared.get(&target_col) else {
            panic!("target column stored as sections");
        };
        let geo: [bool; SECTION_COUNT] =
            std::array::from_fn(|sy| section_has_geometry(target_ps, sy, &OPAQUE_CHUNK_LAYERS));
        assert_eq!([geo[0], geo[1], geo[2]], [true, true, true]);
        let known: [bool; SECTION_COUNT] = std::array::from_fn(|sy| {
            target_ps.sections[sy]
                .as_ref()
                .is_some_and(|s| s.occlusion.is_some())
        });
        let frustum_visible = [true; SECTION_COUNT];
        let frame = OcclusionFrame::Visible(map);

        let (culled, tested, culled_count) =
            occlusion_cull_flags(true, &frame, target_col, &geo, &frustum_visible, &known);
        assert_eq!(tested, 3);
        assert_eq!(culled_count, 1);
        assert!(
            !culled[0] && culled[1] && !culled[2],
            "only enclosed sy1 culled"
        );

        let mut section_visible = [true; SECTION_COUNT];
        for sy in 0..SECTION_COUNT {
            if culled[sy] {
                section_visible[sy] = false;
            }
        }
        let plan_occ = build_section_layer_plan(target_ps, &OPAQUE_CHUNK_LAYERS, &section_visible);
        let plan_full = build_section_layer_plan(target_ps, &OPAQUE_CHUNK_LAYERS, &frustum_visible);
        assert!(plan_full.iter().any(|(_, sy, _)| *sy == 1));
        assert!(!plan_occ.iter().any(|(_, sy, _)| *sy == 1));
        assert_eq!(
            plan_full.len() - plan_occ.len(),
            1,
            "one draw removed (Solid sy1)"
        );
        let indices = |plan: &[(RenderLayer, u8, ChunkLayerDraw)]| -> usize {
            plan.iter()
                .map(|(_, _, d)| match d {
                    ChunkLayerDraw::Fallback(m) => m.indices.len(),
                    ChunkLayerDraw::Gpu(_) => 0,
                })
                .sum()
        };
        assert!(indices(&plan_occ) < indices(&plan_full));

        // `CASCADE_OCCLUSION=0`: occlusion pass contributes nothing,
        // leaving the exact frustum-only visible mask/draw plan.
        let (culled_off, tested_off, count_off) =
            occlusion_cull_flags(false, &frame, target_col, &geo, &frustum_visible, &known);
        assert_eq!((tested_off, count_off), (0, 0));
        assert_eq!(culled_off, [false; SECTION_COUNT]);
        let mut visible_off = frustum_visible;
        for sy in 0..SECTION_COUNT {
            if culled_off[sy] {
                visible_off[sy] = false;
            }
        }
        let plan_off = build_section_layer_plan(target_ps, &OPAQUE_CHUNK_LAYERS, &visible_off);
        let shape = |p: &[(RenderLayer, u8, ChunkLayerDraw)]| -> Vec<(RenderLayer, u8)> {
            p.iter().map(|(l, sy, _)| (*l, *sy)).collect()
        };
        assert_eq!(shape(&plan_off), shape(&plan_full));
        assert_eq!(indices(&plan_off), indices(&plan_full));

        // Fail-open frame (e.g. oversized graph) and missing metadata:
        // no section is culled or tested.
        let (culled_fail, tested_fail, count_fail) = occlusion_cull_flags(
            true,
            &OcclusionFrame::FailOpen,
            target_col,
            &geo,
            &frustum_visible,
            &known,
        );
        assert_eq!((tested_fail, count_fail), (0, 0));
        assert_eq!(culled_fail, [false; SECTION_COUNT]);
        let mut unknown = known;
        unknown[1] = false;
        let (culled_unknown, tested_unknown, count_unknown) = occlusion_cull_flags(
            true,
            &OcclusionFrame::Visible(build_occlusion_frame(&prepared, camera).unwrap()),
            target_col,
            &geo,
            &frustum_visible,
            &unknown,
        );
        assert!(!culled_unknown[1], "unknown metadata never culls");
        assert_eq!(tested_unknown, 2);
        assert_eq!(count_unknown, 0, "sy0/sy2 reached, sy1 untested");

        // Frustum-culled sections are not occlusion-tested.
        let mut in_frustum = frustum_visible;
        in_frustum[2] = false;
        let (_, tested_frustum, count_frustum) =
            occlusion_cull_flags(true, &frame, target_col, &geo, &in_frustum, &known);
        assert_eq!(tested_frustum, 2);
        assert_eq!(count_frustum, 1);
    }

    #[test]
    #[ignore]
    fn bench_occlusion_flood() {
        use std::time::Instant;
        let air = SectionOcclusion::all_air();
        let solid = SectionOcclusion::from_opaque_mask(|_, _, _| true);
        // All-air (worst-case propagation: every cell reachable) and a
        // flat terrain (solid below sy4, air above) where opaque
        // sections stop the flood.
        let all_air: Vec<(u8, Option<SectionOcclusion>)> =
            (0..16).map(|sy| (sy, Some(air))).collect();
        let terrain: Vec<(u8, Option<SectionOcclusion>)> = (0..16)
            .map(|sy| (sy, Some(if sy < 4 { solid } else { air })))
            .collect();
        for (name, secs) in [("all-air", &all_air), ("terrain", &terrain)] {
            let mut prepared = HashMap::new();
            for cx in -6..=6 {
                for cz in -6..=6 {
                    prepared.insert(ChunkPos::new(cx, cz), occlusion_test_column(secs));
                }
            }
            let iters = 200u32;
            let mut total = 0u64;
            // Reuse one scratch buffer exactly like the renderer does.
            let mut scratch = OcclusionScratch::default();
            let t0 = Instant::now();
            for _ in 0..iters {
                assert!(build_occlusion_frame_into(
                    &prepared,
                    [0, 4, 0],
                    &mut scratch
                ));
                total += scratch.map.len() as u64;
            }
            let dt = t0.elapsed();
            eprintln!(
                "bench flood {name}: {} iters, {:.2} us/iter, cols={} per-iter avg={}",
                iters,
                dt.as_nanos() as f64 / iters as f64 / 1000.0,
                prepared.len(),
                total / iters as u64
            );
        }
    }
}
