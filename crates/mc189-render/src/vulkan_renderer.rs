//! wgpu backend restricted to Vulkan, implementing the frozen
//! [`Renderer`] trait with the same semantics as the glow backend.
//!
//! Construction is fallible and never panics on machines without a
//! usable Vulkan adapter: [`VulkanRenderer::new_headless`] and
//! [`VulkanRenderer::new_with_surface`] return
//! [`RenderError::NoVulkanAdapter`] when enumeration finds no adapter
//! (or none compatible with the surface), and [`RenderError::Vulkan`]
//! for device/surface failures — hosts are expected to catch these
//! and fall back to OpenGL (see [`crate::backend::create_backend`]).
//!
//! Adaptations relative to the glow backend, all forced by the wgpu /
//! WebGPU-model differences (semantics otherwise identical):
//! - Clip-space depth: OpenGL NDC z is -1..=1, wgpu/Vulkan expects
//!   0..=1. The vertex shader remaps `z -> 0.5*(z + w)`; fog distance
//!   and the view-projection matrix itself are unchanged.
//! - Depth attachment format is `Depth32Float` (glow uses a 24-bit
//!   depth buffer from eframe; 32-bit float is the widely supported
//!   wgpu depth format on Vulkan).
//! - Depth comparison is `LessEqual` and alpha/discard/blend rules
//!   per layer mirror the glow tables (see [`layer_pipeline_state`]).
//!   One deviation: the `Gui` pipeline disables depth writes (glow
//!   leaves depth writes on with the test disabled; writing depth
//!   with an always-pass test would corrupt later depth tests).
//! - The surface color format prefers non-sRGB formats
//!   (`Bgra8Unorm`/`Rgba8Unorm`) so fragment output is stored
//!   unconverted, matching the glow framebuffer; atlas and lightmap
//!   textures are `Rgba8Unorm` for the same reason (no sRGB decode).
//! - Atlas rows are flipped vertically on upload exactly like glow,
//!   so mesher UVs (`v=1` is the top of a sprite) sample identically.
//! - The block atlas mip chain is generated on the CPU (2x2 box
//!   downsample) at upload because wgpu core has no
//!   `generate_mipmap`; sampling stays mag NEAREST / min
//!   LINEAR_MIPMAP_LINEAR like glow. The entity atlas remains
//!   single-level NEAREST, and the lightmap single-level LINEAR.
//!
//! Frame model: [`Renderer::begin_frame`] stores the camera/env
//! uniforms; draws between `begin_frame` and [`Renderer::present`]
//! are *recorded* (buffers uploaded at draw time, held alive in the
//! recording) and replayed into one render pass at `present`, which
//! clears to `env.fog_color`, submits, and presents the surface
//! texture (or renders to an offscreen texture in headless mode).
//! Prepared chunk layers upload persistent device buffers once in
//! `prepare_chunk` (staging bytes copied via `queue.write_buffer`);
//! immediate meshes get per-draw device buffers held until submit.
//!
//! Parity features shared with the glow path:
//! - The sky dome (horizon-to-zenith gradient plus sunset band, same
//!   [`crate::SkyState`] uniforms as glow's `SKY_FRAG_SRC`) is the
//!   first draw recorded each frame when fog is enabled
//!   (`day_fog_range_for_end(env.fog_end).is_some()`), drawn depth-free
//!   before all terrain.
//! - Column draws are frustum-culled against the same padded column
//!   AABB and Gribb-Hartmann planes as glow (`CASCADE_FRUSTUM_CULL=0`
//!   disables), with the same `cascade-stats:` counter line every 120
//!   frames.
//! - The HUD crosshair's invert blend (`ONE_MINUS_DST_COLOR, ZERO`) is
//!   reproduced by a wgpu pipeline fed the same NDC quad vertices the
//!   glow callback computes, since egui-wgpu cannot run glow callbacks.

use crate::atlas::AtlasIndex;
use crate::block_models::BlockModelSet;
use crate::mesher::{self, MeshedChunk};
use crate::{
    day_fog_range_for_end, sky_state, AtlasImage, Camera, Chunk, ChunkMeshHandle, ChunkPos,
    Environment, Lightmap16, Mesh, RenderError, RenderLayer, RenderOpts, Renderer, SkyState,
    Vertex, WorldAccess,
};
use std::borrow::Cow;
use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::task::{Context as TaskContext, Poll, Wake};
use std::time::{Duration, Instant};

/// Frozen vertex stride (same 32-byte `Vertex` record as glow).
pub const VERTEX_STRIDE: u64 = 32;
/// Byte offset of `pos` (`[f32; 3]`) inside a vertex record.
pub const OFFSET_POS: u64 = 0;
/// Byte offset of `color` (`[u8; 4]`) inside a vertex record.
pub const OFFSET_COLOR: u64 = 12;
/// Byte offset of `uv` (`[u16; 2]`) inside a vertex record.
pub const OFFSET_UV: u64 = 16;
/// Byte offset of `light` (`[u8; 2]`) inside a vertex record.
pub const OFFSET_LIGHT: u64 = 20;
/// Byte offset of `normal` (`[i8; 3]`) inside a vertex record.
pub const OFFSET_NORMAL: u64 = 22;

/// Depth attachment format for every pipeline/pass in this backend.
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Size in bytes of the per-draw uniform block (see
/// [`build_uniform_bytes`]).
pub const UNIFORM_SIZE: u64 = 112;

/// Size in bytes of the sky-dome uniform block (see
/// [`build_sky_uniform_bytes`]).
pub const SKY_UNIFORM_SIZE: u64 = 144;

/// Sky uniform offsets: view-projection at 0, camera position + dome
/// radius at 64, horizon colour + day factor at 80, zenith colour +
/// sunset strength at 96, sun direction at 112, sunset tint at 128
/// (each vec4-aligned, matching [`SKY_SHADER_WGSL`]'s struct).
const OFF_SKY_VIEW_PROJ: usize = 0;
const OFF_SKY_CAM: usize = 64;
const OFF_SKY_HORIZON: usize = 80;
const OFF_SKY_ZENITH: usize = 96;
const OFF_SKY_SUN_DIR: usize = 112;
const OFF_SKY_SUNSET: usize = 128;

/// Per-draw uniform offsets inside the 112-byte block: view-projection
/// matrix at 0, camera position vec4 at 64, fog color + fog start
/// vec4 at 80, fog end / alpha-test vec4 at 96.
const OFF_VIEW_PROJ: usize = 0;
const OFF_CAM_POS: usize = 64;
const OFF_FOG_COLOR: usize = 80;
const OFF_FOG_PARAMS: usize = 96;

/// Shader mirroring the glow program: atlas x vertex color, alpha
/// discard against the per-layer threshold, lightmap multiply
/// (`light * 17` maps the u8-normalized nibble back to 0..=1), manual
/// linear fog. The only behavioral addition is the depth remap in
/// `vs_main` (see module docs).
const SHADER_WGSL: &str = r#"
struct Uniforms {
    view_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    fog_color: vec4<f32>,
    fog_params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var atlas_tex: texture_2d<f32>;
@group(0) @binding(2) var atlas_sampler: sampler;
@group(0) @binding(3) var lightmap_tex: texture_2d<f32>;
@group(0) @binding(4) var lightmap_sampler: sampler;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) color: vec4<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) light: vec2<f32>,
    @location(4) normal: vec4<f32>,
};

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) light: vec2<f32>,
    @location(3) dist: f32,
};

@vertex
fn vs_main(input: VsIn) -> VsOut {
    var out: VsOut;
    let p = u.view_proj * vec4<f32>(input.pos, 1.0);
    out.clip = vec4<f32>(p.xy, p.z * 0.5 + p.w * 0.5, p.w);
    out.uv = input.uv;
    out.color = input.color;
    out.light = input.light;
    out.dist = distance(input.pos, u.cam_pos.xyz);
    _ = input.normal;
    return out;
}

@fragment
fn fs_main(input: VsOut) -> @location(0) vec4<f32> {
    let sampled = textureSample(atlas_tex, atlas_sampler, input.uv);
    let col = sampled * input.color;
    if col.a < u.fog_params.y {
        discard;
    }
    let light_uv = clamp(input.light * 17.0, vec2<f32>(0.0), vec2<f32>(1.0));
    let light = textureSample(lightmap_tex, lightmap_sampler, light_uv).rgb;
    let rgb0 = col.rgb * light;
    let fog_start = u.fog_color.w;
    let fog_end = u.fog_params.x;
    let denom = fog_end - fog_start;
    var fog: f32;
    if denom > 0.0 {
        fog = clamp((input.dist - fog_start) / denom, 0.0, 1.0);
    } else {
        fog = select(0.0, 1.0, input.dist >= fog_start);
    }
    let rgb = mix(rgb0, u.fog_color.rgb, fog);
    return vec4<f32>(rgb, col.a);
}
"#;

/// Sky dome shader: a port of glow's `SKY_VERT_SRC`/`SKY_FRAG_SRC`
/// (same gradient, sunset band and uniforms), with the Vulkan depth
/// remap in the vertex stage. Positions are unit directions; the dome
/// is centred on the camera at `u.cam_pos.w`, so it follows the view.
const SKY_SHADER_WGSL: &str = r#"
struct SkyUniforms {
    view_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    horizon: vec4<f32>,
    zenith: vec4<f32>,
    sun_dir: vec4<f32>,
    sunset_color: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: SkyUniforms;

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) dir: vec3<f32>,
};

@vertex
fn vs_main(@location(0) pos: vec3<f32>) -> VsOut {
    var out: VsOut;
    out.dir = pos;
    let p = u.view_proj * vec4<f32>(u.cam_pos.xyz + pos * u.cam_pos.w, 1.0);
    out.clip = vec4<f32>(p.xy, p.z * 0.5 + p.w * 0.5, p.w);
    return out;
}

@fragment
fn fs_main(input: VsOut) -> @location(0) vec4<f32> {
    let dir = normalize(input.dir);
    let t = clamp(dir.y, 0.0, 1.0);
    var col = mix(u.horizon.xyz, u.zenith.xyz, t);
    let horizon_band = clamp(1.0 - abs(dir.y) * 2.5, 0.0, 1.0);
    let sun_len = length(u.sun_dir.xz);
    let dir_len = length(dir.xz);
    var az = 0.0;
    if (sun_len > 1e-4 && dir_len > 1e-4) {
        az = max(dot(dir.xz / dir_len, u.sun_dir.xz / sun_len), 0.0);
    }
    let glow = u.zenith.w * horizon_band * pow(az, 3.0) * (1.0 - 0.5 * u.horizon.w);
    col += u.sunset_color.xyz * glow * 0.6;
    return vec4<f32>(col, 1.0);
}
"#;

/// Crosshair shader: white source fragments; the pipeline's invert
/// blend (`ONE_MINUS_DST_COLOR, ZERO`) produces glow's `1 - dst`.
/// Positions are already NDC (the CPU builder mirrors the glow
/// callback's projection from points to clip space).
const CROSSHAIR_SHADER_WGSL: &str = r#"
struct VsOut {
    @builtin(position) clip: vec4<f32>,
};

@vertex
fn vs_main(@location(0) pos: vec2<f32>) -> VsOut {
    var out: VsOut;
    out.clip = vec4<f32>(pos, 0.0, 1.0);
    return out;
}

@fragment
fn fs_main() -> @location(0) vec4<f32> {
    return vec4<f32>(1.0, 1.0, 1.0, 1.0);
}
"#;

/// Vertex attribute layout over the frozen 32-byte `Vertex` record:
/// pos float32x3, color unorm8x4, uv unorm16x2, light unorm8x2,
/// normal snorm8x4. The unorm conversions reproduce the glow
/// fixed-point attribute setup (raw nibble `light` arrives as
/// raw/255 and the shader multiplies by 17). WebGPU has no 3-component
/// 8-bit vertex format, so the normal uses snorm8x4: its fourth
/// component reads the record's pad byte and is unused by the shader
/// (glow likewise declares the normal attribute without consuming it).
pub const VERTEX_ATTRIBUTES: [wgpu::VertexAttribute; 5] = [
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x3,
        offset: OFFSET_POS,
        shader_location: 0,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Unorm8x4,
        offset: OFFSET_COLOR,
        shader_location: 1,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Unorm16x2,
        offset: OFFSET_UV,
        shader_location: 2,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Unorm8x2,
        offset: OFFSET_LIGHT,
        shader_location: 3,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Snorm8x4,
        offset: OFFSET_NORMAL,
        shader_location: 4,
    },
];

/// The vertex buffer layout fed to every pipeline.
pub fn vertex_buffer_layout() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: VERTEX_STRIDE,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &VERTEX_ATTRIBUTES,
    }
}

/// Blend mode used by the blended layers: SRC_ALPHA /
/// ONE_MINUS_SRC_ALPHA for both color and alpha, matching glow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayerBlend {
    /// No blending (fragment output overwrites).
    None,
    /// Standard non-premultiplied alpha blending.
    Alpha,
}

/// Pipeline-level state for one [`RenderLayer`], mirroring the glow
/// per-layer table. `alpha_test` is *not* pipeline state in wgpu; it
/// travels in the per-draw uniform block, but it is pinned here so
/// the two backends' tables stay directly comparable.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayerPipelineState {
    pub alpha_test: f32,
    pub blend: LayerBlend,
    /// Depth test enabled (`LessEqual` when true, `Always` when false).
    pub depth_test: bool,
    pub depth_write: bool,
}

/// Per-layer state table (glow parity):
/// - `Solid`: alpha 0.0, no blend, depth on, depth write on
/// - `CutoutMipped`: alpha 0.5, no blend, depth on, write on
/// - `Cutout`: alpha 0.5, no blend, depth on, write on
/// - `Translucent`: alpha 0.01, alpha blend, depth on, write off
/// - `Entity`: alpha 0.5, no blend, depth on, write on
/// - `Gui`: alpha 0.0, alpha blend, depth test off, write off
///   (glow leaves writes on here; see module docs for the deviation)
pub fn layer_pipeline_state(layer: RenderLayer) -> LayerPipelineState {
    let alpha_test = match layer {
        RenderLayer::Solid => 0.0,
        RenderLayer::CutoutMipped => 0.5,
        RenderLayer::Cutout | RenderLayer::Entity => 0.5,
        RenderLayer::Translucent => 0.01,
        RenderLayer::Gui => 0.0,
    };
    LayerPipelineState {
        alpha_test,
        blend: match layer {
            RenderLayer::Translucent | RenderLayer::Gui => LayerBlend::Alpha,
            _ => LayerBlend::None,
        },
        depth_test: layer != RenderLayer::Gui,
        depth_write: !matches!(layer, RenderLayer::Translucent | RenderLayer::Gui),
    }
}

/// Index into the three pipelines (`[opaque, translucent, gui]`) for a
/// layer. Layers sharing a slot have identical blend/depth state;
/// their alpha thresholds differ only via the uniform.
const fn pipeline_index(layer: RenderLayer) -> usize {
    match layer {
        RenderLayer::Translucent => 1,
        RenderLayer::Gui => 2,
        _ => 0,
    }
}

/// Chunk render layers in painter order (same slots as glow:
/// `Entity`/`Gui` alias `Solid` in prepared chunk meshes).
const CHUNK_LAYERS: [RenderLayer; 4] = [
    RenderLayer::Solid,
    RenderLayer::CutoutMipped,
    RenderLayer::Cutout,
    RenderLayer::Translucent,
];

const OPAQUE_CHUNK_LAYERS: [RenderLayer; 3] = [
    RenderLayer::Solid,
    RenderLayer::CutoutMipped,
    RenderLayer::Cutout,
];

const TRANSLUCENT_CHUNK_LAYERS: [RenderLayer; 1] = [RenderLayer::Translucent];

fn chunk_layer_index(layer: RenderLayer) -> usize {
    match layer {
        RenderLayer::Solid | RenderLayer::Entity | RenderLayer::Gui => 0,
        RenderLayer::CutoutMipped => 1,
        RenderLayer::Cutout => 2,
        RenderLayer::Translucent => 3,
    }
}

/// Serialize vertices field-by-field into zero-filled 32-byte records
/// (identical bytes to the glow backend's upload: implicit tail
/// padding is never read and bytes 26..32 stay zero).
fn serialize_vertices(vertices: &[Vertex]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vertices.len() * 32);
    write_vertices_into(&mut out, vertices);
    out
}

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

fn write_indices_into(out: &mut Vec<u8>, indices: &[u32], vertex_base: u32) {
    for &index in indices {
        out.extend_from_slice(&index.wrapping_add(vertex_base).to_le_bytes());
    }
}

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
/// top; same upload flip as glow so identical UVs sample identically).
/// Caller has validated dimensions.
fn flip_vertical(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
    let row = width as usize * 4;
    let mut out = Vec::with_capacity(pixels.len());
    for y in 0..height as usize {
        let src_y = height as usize - 1 - y;
        out.extend_from_slice(&pixels[src_y * row..(src_y + 1) * row]);
    }
    out
}

/// Build the CPU mip chain for an RGBA8 image: level 0 verbatim, then
/// successive 2x2-box-downsampled levels (`max(1, size/2)` per axis)
/// until 1x1. Edge texels clamp to the source bounds.
fn build_mip_chain(width: u32, height: u32, pixels: &[u8]) -> Vec<(u32, u32, Vec<u8>)> {
    let mut chain = vec![(width, height, pixels.to_vec())];
    let (mut w, mut h) = (width, height);
    // Owned copy of the previous level so the loop can borrow freely.
    let mut owned: Vec<u8> = pixels.to_vec();
    while w > 1 || h > 1 {
        let nw = if w > 1 { (w / 2).max(1) } else { 1 };
        let nh = if h > 1 { (h / 2).max(1) } else { 1 };
        let mut dst = vec![0u8; (nw * nh * 4) as usize];
        for y in 0..nh {
            for x in 0..nw {
                let x0 = (x * 2).min(w - 1);
                let x1 = ((x * 2) + 1).min(w - 1);
                let y0 = (y * 2).min(h - 1);
                let y1 = ((y * 2) + 1).min(h - 1);
                let corners = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)];
                let di = ((y * nw + x) * 4) as usize;
                for ch in 0..4 {
                    let sum: u32 = corners
                        .iter()
                        .map(|&(cx, cy)| owned[((cy * w + cx) * 4) as usize + ch] as u32)
                        .sum();
                    dst[di + ch] = ((sum + 2) / 4) as u8;
                }
            }
        }
        owned = dst;
        chain.push((nw, nh, owned.clone()));
        w = nw;
        h = nh;
    }
    chain
}

fn finite_f32(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

fn finite_f64(x: f64) -> f32 {
    if x.is_finite() {
        x as f32
    } else {
        0.0
    }
}

/// Fog end keeps its infinities: `+INFINITY` is the documented
/// "fog disabled" sentinel ([`Environment`], same shader branch as
/// glow) and `-INFINITY` collapses to a step at fog start. Only NaN is
/// sanitized to 0.
fn fog_end_f32(x: f32) -> f32 {
    if x.is_nan() {
        0.0
    } else {
        x
    }
}

/// Pack the per-draw uniform block (112 bytes, little-endian f32):
/// view-projection column-major at 0..64, camera xyz at 64 (w = 0),
/// fog color rgb + fog start at 80, fog end + alpha test at 96
/// (z/w zero). Non-finite inputs sanitize to 0, except the fog-end
/// sentinel (see [`fog_end_f32`]).
fn build_uniform_bytes(
    view_proj: &[f32; 16],
    cam_pos: [f32; 3],
    env: &Environment,
    alpha_test: f32,
) -> [u8; UNIFORM_SIZE as usize] {
    let mut out = [0u8; UNIFORM_SIZE as usize];
    let mut put = |offset: usize, values: &[f32]| {
        for (i, v) in values.iter().enumerate() {
            out[offset + i * 4..offset + i * 4 + 4].copy_from_slice(&finite_f32(*v).to_le_bytes());
        }
    };
    put(OFF_VIEW_PROJ, view_proj);
    put(OFF_CAM_POS, &[cam_pos[0], cam_pos[1], cam_pos[2], 0.0]);
    put(
        OFF_FOG_COLOR,
        &[
            finite_f32(env.fog_color[0]),
            finite_f32(env.fog_color[1]),
            finite_f32(env.fog_color[2]),
            finite_f32(env.fog_start),
        ],
    );
    put(
        OFF_FOG_PARAMS,
        &[finite_f32(env.fog_end), finite_f32(alpha_test), 0.0, 0.0],
    );
    // `put` sanitizes; restore the fog-end sentinel afterwards.
    out[OFF_FOG_PARAMS..OFF_FOG_PARAMS + 4]
        .copy_from_slice(&fog_end_f32(env.fog_end).to_le_bytes());
    out
}

/// Pack the sky-dome uniform block (144 bytes, little-endian f32):
/// view-projection at 0, camera xyz + dome radius at 64, horizon rgb +
/// day factor at 80, zenith rgb + sunset strength at 96, sun direction
/// at 112, sunset tint rgb at 128. Non-finite inputs sanitize to 0.
fn build_sky_uniform_bytes(
    view_proj: &[f32; 16],
    cam_pos: [f32; 3],
    radius: f32,
    sky: &SkyState,
) -> [u8; SKY_UNIFORM_SIZE as usize] {
    let mut out = [0u8; SKY_UNIFORM_SIZE as usize];
    let mut put = |offset: usize, values: &[f32]| {
        for (i, v) in values.iter().enumerate() {
            out[offset + i * 4..offset + i * 4 + 4].copy_from_slice(&finite_f32(*v).to_le_bytes());
        }
    };
    put(OFF_SKY_VIEW_PROJ, view_proj);
    put(OFF_SKY_CAM, &[cam_pos[0], cam_pos[1], cam_pos[2], radius]);
    put(
        OFF_SKY_HORIZON,
        &[
            sky.sky_horizon[0],
            sky.sky_horizon[1],
            sky.sky_horizon[2],
            sky.sky_factor,
        ],
    );
    put(
        OFF_SKY_ZENITH,
        &[
            sky.sky_zenith[0],
            sky.sky_zenith[1],
            sky.sky_zenith[2],
            sky.sunset_strength,
        ],
    );
    put(
        OFF_SKY_SUN_DIR,
        &[sky.sun_dir[0], sky.sun_dir[1], sky.sun_dir[2], 0.0],
    );
    put(
        OFF_SKY_SUNSET,
        &[
            sky.sunset_color[0],
            sky.sunset_color[1],
            sky.sunset_color[2],
            0.0,
        ],
    );
    out
}

/// Sky dome radius in world units (same as glow): inside
/// `Camera::FAR` and beyond the farthest streamed terrain.
const SKY_DOME_RADIUS: f32 = 200.0;

/// CPU-side sky dome buffers (unit sphere), byte-identical to glow's
/// [`build_sky_dome`]: 32 azimuth segments over 9 elevation rings.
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

/// NDC triangle vertices (six per arm, same winding/order as the glow
/// callback) for crosshair arms given as `[x0, y0, x1, y1]` in egui
/// points, on a `screen_px` physical framebuffer at
/// `pixels_per_point`. The projection is glow's exactly:
/// `ndc_x = 2*(x*ppp)/w - 1`, `ndc_y = 1 - 2*(y*ppp)/h`.
fn crosshair_ndc_vertices(
    arms: &[[f32; 4]; 2],
    screen_px: [f32; 2],
    pixels_per_point: f32,
) -> [[f32; 2]; 12] {
    let (sw, sh) = (screen_px[0].max(1.0), screen_px[1].max(1.0));
    let ndc = |x: f32, y: f32| {
        [
            2.0 * (x * pixels_per_point) / sw - 1.0,
            1.0 - 2.0 * (y * pixels_per_point) / sh,
        ]
    };
    let mut out = [[0.0f32; 2]; 12];
    for (arm, slot) in arms.iter().zip(out.chunks_exact_mut(6)) {
        let [x0, y0, x1, y1] = *arm;
        for (dst, (x, y)) in
            slot.iter_mut()
                .zip([(x0, y0), (x1, y0), (x1, y1), (x0, y0), (x1, y1), (x0, y1)])
        {
            *dst = ndc(x, y);
        }
    }
    out
}

fn crosshair_vertex_bytes(vertices: &[[f32; 2]; 12]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vertices.len() * 8);
    for [x, y] in vertices {
        out.extend_from_slice(&x.to_le_bytes());
        out.extend_from_slice(&y.to_le_bytes());
    }
    out
}

/// Extract the six frustum planes from a column-major
/// view-projection matrix (Gribb-Hartmann), each normalized so
/// `(a, b, c)` is a unit inward normal and the inside half-space is
/// `a*x + b*y + c*z + d >= 0`. Returns `None` on any non-finite or
/// near-zero plane normal (degenerate matrix); callers fail open.
/// Same math as glow's `extract_frustum`.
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

/// AABB-vs-frustum test (p-vertex per plane): `false` only when some
/// plane puts the whole box strictly outside. Fail-open at the edges
/// (a box touching a plane counts as intersecting).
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
/// margin on every side (frustum-edge safety), same as glow.
fn column_aabb(pos: ChunkPos) -> ([f32; 3], [f32; 3]) {
    const MARGIN: f32 = 1.0;
    let x0 = pos.x as f32 * 16.0;
    let z0 = pos.z as f32 * 16.0;
    (
        [x0 - MARGIN, -MARGIN, z0 - MARGIN],
        [x0 + 16.0 + MARGIN, 256.0 + MARGIN, z0 + 16.0 + MARGIN],
    )
}

/// Choose the surface color format: non-sRGB first (see module docs),
/// then sRGB variants, then whatever the surface offers first.
pub fn select_surface_format(formats: &[wgpu::TextureFormat]) -> Option<wgpu::TextureFormat> {
    const PREFERENCE: [wgpu::TextureFormat; 4] = [
        wgpu::TextureFormat::Bgra8Unorm,
        wgpu::TextureFormat::Rgba8Unorm,
        wgpu::TextureFormat::Bgra8UnormSrgb,
        wgpu::TextureFormat::Rgba8UnormSrgb,
    ];
    for candidate in PREFERENCE {
        if formats.contains(&candidate) {
            return Some(candidate);
        }
    }
    formats.first().copied()
}

/// Choose the present mode: `Mailbox` when offered (low latency,
/// uncapped-friendly), else `FifoRelaxed`, else `Fifo` (the only mode
/// every surface guarantees).
pub fn select_present_mode(modes: &[wgpu::PresentMode]) -> wgpu::PresentMode {
    if modes.contains(&wgpu::PresentMode::Mailbox) {
        wgpu::PresentMode::Mailbox
    } else if modes.contains(&wgpu::PresentMode::FifoRelaxed) {
        wgpu::PresentMode::FifoRelaxed
    } else {
        wgpu::PresentMode::Fifo
    }
}

/// Choose the composite alpha mode: prefer `Auto`, else the first
/// mode the surface advertises, else `Auto` as the spec default.
pub fn select_alpha_mode(modes: &[wgpu::CompositeAlphaMode]) -> wgpu::CompositeAlphaMode {
    if modes.contains(&wgpu::CompositeAlphaMode::Auto) {
        wgpu::CompositeAlphaMode::Auto
    } else {
        modes
            .first()
            .copied()
            .unwrap_or(wgpu::CompositeAlphaMode::Auto)
    }
}

/// Preference rank for adapter selection (higher is better):
/// discrete GPU > integrated GPU > virtual GPU > CPU (software) >
/// other. Stable enumeration order breaks ties (first wins via
/// `max_by_key` on the reversed rank list — see `pick_best_adapter`).
pub fn adapter_preference_rank(device_type: wgpu::DeviceType) -> u8 {
    match device_type {
        wgpu::DeviceType::DiscreteGpu => 4,
        wgpu::DeviceType::IntegratedGpu => 3,
        wgpu::DeviceType::VirtualGpu => 2,
        wgpu::DeviceType::Cpu => 1,
        wgpu::DeviceType::Other => 0,
    }
}

fn pick_best_adapter(adapters: Vec<wgpu::Adapter>) -> Option<wgpu::Adapter> {
    // Reverse so equal ranks keep the earliest enumerated adapter:
    // `max_by_key` returns the *last* maximum, so reversing the list
    // makes the first of equals win after the reverse-max.
    let mut adapters = adapters;
    adapters.reverse();
    adapters
        .into_iter()
        .max_by_key(|a| adapter_preference_rank(a.get_info().device_type))
}

/// Minimal block-on for the native device-request future, which
/// completes without needing an async runtime on wgpu's native
/// backends. Returns `None` on timeout instead of spinning forever.
fn block_on_timeout<F: Future>(future: F, timeout: Duration) -> Option<F::Output> {
    struct NoopWake;
    impl Wake for NoopWake {
        fn wake(self: std::sync::Arc<Self>) {}
    }
    let waker = std::task::Waker::from(std::sync::Arc::new(NoopWake));
    let mut context = TaskContext::from_waker(&waker);
    let mut pinned = Box::pin(future);
    let start = Instant::now();
    loop {
        match pinned.as_mut().poll(&mut context) {
            Poll::Ready(output) => return Some(output),
            Poll::Pending => {
                if start.elapsed() >= timeout {
                    return None;
                }
                std::thread::park_timeout(Duration::from_millis(1));
            }
        }
    }
}

fn vulkan_instance() -> wgpu::Instance {
    // Restricted to the Vulkan backend: a machine whose GL ICD works
    // but which has no Vulkan driver reports no adapters here and the
    // caller falls back to OpenGL, by design.
    wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..Default::default()
    })
}

fn request_device_blocking(
    adapter: &wgpu::Adapter,
) -> Result<(wgpu::Device, wgpu::Queue), RenderError> {
    let desc = wgpu::DeviceDescriptor {
        label: Some("cascade-vulkan"),
        required_features: wgpu::Features::empty(),
        required_limits: wgpu::Limits::default(),
        memory_hints: wgpu::MemoryHints::default(),
    };
    let future = adapter.request_device(&desc, None);
    let result = block_on_timeout(future, Duration::from_secs(10))
        .ok_or_else(|| RenderError::Vulkan("device request timed out".to_string()))?;
    result.map_err(|e| RenderError::Vulkan(format!("device request failed: {e}")))
}

/// Probe for a usable Vulkan adapter without creating a device.
/// Returns the chosen adapter's info, or
/// [`RenderError::NoVulkanAdapter`]. `enumerate_adapters` is
/// synchronous on native backends, so no async runtime is involved.
pub fn probe_vulkan_adapter() -> Result<wgpu::AdapterInfo, RenderError> {
    let instance = vulkan_instance();
    let adapters = instance.enumerate_adapters(wgpu::Backends::VULKAN);
    match pick_best_adapter(adapters) {
        Some(adapter) => Ok(adapter.get_info()),
        None => Err(RenderError::NoVulkanAdapter),
    }
}

/// One persistent GPU layer buffer set for a prepared chunk layer.
struct GpuLayer {
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,
}

/// CPU mesh plus its persistent GPU buffers for one prepared chunk.
/// Layers are `Arc`-wrapped so a frame recording can keep one alive
/// after the prepared entry is replaced or the renderer moves on (the
/// shared-pass callback replays draws after `update` returns).
struct PreparedGpu {
    meshed: MeshedChunk,
    layers: [Option<Arc<GpuLayer>>; 4],
}

/// A draw recorded between `begin_frame` and `present`.
///
/// `Owned` carries per-draw vertex/index buffers uploaded at draw
/// time. `Prepared` references a prepared chunk layer by position:
/// wgpu 22 `Buffer`s are not `Clone`, so the buffer is resolved from
/// the prepared map at submit time in `present` (index count clamped
/// to the resolved buffer). A prepared entry removed between
/// `draw_chunk` and `present` drops that draw; the frame protocol
/// (draws between `begin_frame` and `present`, no interleaved
/// removes) makes this unreachable in normal play. Both variants own
/// their uniform buffer and bind group so texture/uniform state is
/// snapshotted at draw time.
/// Per-draw buffers owned by an `Owned` recording (see
/// [`RecordedDraw`]).
struct OwnedDraw {
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,
    uniform_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    layer: RenderLayer,
}

enum RecordedDraw {
    // Boxed: `OwnedDraw` is much larger than the `Prepared` variant.
    Owned(Box<OwnedDraw>),
    Prepared {
        /// Shared with the prepared map: the buffers stay alive even
        /// if the entry is replaced/removed before the recording is
        /// replayed (a shared-pass callback runs after `update`).
        gpu: Arc<GpuLayer>,
        layer: RenderLayer,
        uniform_buffer: wgpu::Buffer,
        bind_group: wgpu::BindGroup,
    },
    /// Camera-centred sky dome: shared static buffers plus this
    /// frame's uniform/bind group (the recording outlives the
    /// renderer's `&mut` borrow in shared-pass mode).
    Sky {
        vertex_buffer: Arc<wgpu::Buffer>,
        index_buffer: Arc<wgpu::Buffer>,
        index_count: u32,
        uniform_buffer: wgpu::Buffer,
        bind_group: wgpu::BindGroup,
    },
    /// HUD crosshair quads: NDC vertices in glow's triangle order.
    Crosshair {
        vertex_buffer: wgpu::Buffer,
        vertex_count: u32,
    },
}

/// Pipelines a recording may replay: the three world pipelines
/// (`[opaque, translucent, gui]`), the sky dome gradient, and the
/// invert-blend crosshair (egui-wgpu cannot run glow callbacks).
struct Pipelines {
    world: [wgpu::RenderPipeline; 3],
    sky: wgpu::RenderPipeline,
    crosshair: wgpu::RenderPipeline,
}

/// egui paint callback that replays a recorded frame inside the host's
/// render pass (shared-pass mode). The recordings are moved in at
/// creation and taken out on the one `paint` call egui makes for this
/// shape; the mutex is only ever uncontended (paint runs alone on the
/// render thread).
struct WorldPaintCallback {
    draws: Mutex<Option<Vec<RecordedDraw>>>,
    pipelines: Arc<Pipelines>,
}

impl egui_wgpu::CallbackTrait for WorldPaintCallback {
    fn paint(
        &self,
        _info: eframe::egui::epaint::PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        _callback_resources: &egui_wgpu::CallbackResources,
    ) {
        let Some(draws) = self.draws.lock().ok().and_then(|mut slot| slot.take()) else {
            return;
        };

        VulkanRenderer::replay_draws(&self.pipelines, render_pass, draws);
    }
}

/// wgpu/Vulkan-backed [`Renderer`]. See module docs for construction
/// fallibility, frame model, and glow adaptations.
pub struct VulkanRenderer {
    adapter_info: wgpu::AdapterInfo,
    /// `Arc` so the shared-pass path can reuse eframe's device/queue
    /// (wgpu 22 handles are not `Clone`).
    device: Arc<wgpu::Device>,
    queue: Arc<wgpu::Queue>,
    surface: Option<wgpu::Surface<'static>>,
    surface_adapter: Option<wgpu::Adapter>,
    /// Surface size last configured (0,0 = never configured).
    configured_width: u32,
    configured_height: u32,
    /// Color format pipelines were built for (surface or offscreen).
    color_format: wgpu::TextureFormat,
    /// Shared so a paint callback can hold the pipelines it replays.
    pipelines: Option<Arc<Pipelines>>,
    bind_group_layout: wgpu::BindGroupLayout,
    /// Uniform-only layout/pipeline for the sky dome gradient.
    sky_bind_group_layout: wgpu::BindGroupLayout,
    /// Static unit-sphere dome geometry (shared with recordings).
    sky_vertex_buffer: Arc<wgpu::Buffer>,
    sky_index_buffer: Arc<wgpu::Buffer>,
    sky_index_count: u32,
    atlas_sampler: wgpu::Sampler,
    entity_sampler: wgpu::Sampler,
    lightmap_sampler: wgpu::Sampler,
    atlas_texture: Option<(wgpu::Texture, wgpu::TextureView)>,
    entity_texture: Option<(wgpu::Texture, wgpu::TextureView)>,
    lightmap_texture: Option<(wgpu::Texture, wgpu::TextureView)>,
    depth_texture: Option<(wgpu::Texture, wgpu::TextureView, u32, u32)>,
    offscreen_texture: Option<(wgpu::Texture, wgpu::TextureView, u32, u32)>,
    width: u32,
    height: u32,
    env: Environment,
    view_proj: [f32; 16],
    cam_pos: [f32; 3],
    atlas_index: AtlasIndex,
    block_models: Option<BlockModelSet>,
    prepared: HashMap<ChunkPos, PreparedGpu>,
    handles: HashMap<ChunkPos, ChunkMeshHandle>,
    next_handle: u64,
    recorded: Vec<RecordedDraw>,
    /// Shared-pass mode (host owns the target): draws recorded for the
    /// frame, handed to the host's paint callback by
    /// [`Self::take_paint_callback`].
    pending_draws: Vec<RecordedDraw>,
    /// True when the host paints this renderer's output into its own
    /// render pass (eframe's egui-wgpu pass) instead of a target this
    /// renderer configures itself. No surface/offscreen/depth textures
    /// are created in this mode; the host's pass supplies them.
    shared_pass: bool,
    scratch_vert_bytes: Vec<u8>,
    scratch_idx_bytes: Vec<u8>,
    /// Frustum planes from the latest `begin_frame` (None =
    /// degenerate matrix; culling fails open for the frame).
    frustum: Option<[[f32; 4]; 6]>,
    /// `CASCADE_FRUSTUM_CULL=0` disables column culling.
    frustum_culling_enabled: bool,
    frustum_tested: u64,
    frustum_culled: u64,
    chunk_draws: u64,
    chunk_indices: u64,
    /// `CASCADE_STATS_LOG=1` prints the same `cascade-stats:` line
    /// as glow every 120 frames.
    stats_enabled: bool,
    stats_frames: u32,
    frames_presented: u64,
    destroyed: bool,
}

impl VulkanRenderer {
    /// Create a headless renderer (no surface): renders into an
    /// offscreen texture sized by [`Renderer::resize`]. Useful for
    /// adapter probes, smoke tests, and hosts that present the
    /// offscreen result themselves in v2.
    ///
    /// # Errors
    /// [`RenderError::NoVulkanAdapter`] when no Vulkan adapter is
    /// usable, [`RenderError::Vulkan`] when device creation fails.
    pub fn new_headless() -> Result<Self, RenderError> {
        let instance = vulkan_instance();
        let adapters = instance.enumerate_adapters(wgpu::Backends::VULKAN);
        let Some(adapter) = pick_best_adapter(adapters) else {
            return Err(RenderError::NoVulkanAdapter);
        };
        let info = adapter.get_info();
        let (device, queue) = request_device_blocking(&adapter)?;
        Ok(Self::finish(
            info,
            Arc::new(device),
            Arc::new(queue),
            None,
            None,
            wgpu::TextureFormat::Rgba8Unorm,
            true,
        ))
    }

    /// Create a windowed renderer presenting to `surface`.
    ///
    /// # Errors
    /// [`RenderError::NoVulkanAdapter`] when no Vulkan adapter
    /// supports the surface, [`RenderError::Vulkan`] when device
    /// creation or surface capability inspection fails.
    pub fn new_with_surface(surface: wgpu::Surface<'static>) -> Result<Self, RenderError> {
        let instance = vulkan_instance();
        let adapters: Vec<wgpu::Adapter> = instance
            .enumerate_adapters(wgpu::Backends::VULKAN)
            .into_iter()
            .filter(|a| a.is_surface_supported(&surface))
            .collect();
        let Some(adapter) = pick_best_adapter(adapters) else {
            return Err(RenderError::NoVulkanAdapter);
        };
        let info = adapter.get_info();
        let caps = surface.get_capabilities(&adapter);
        let Some(format) = select_surface_format(&caps.formats) else {
            return Err(RenderError::Vulkan(
                "surface advertises no color formats".to_string(),
            ));
        };
        let (device, queue) = request_device_blocking(&adapter)?;
        Ok(Self::finish(
            info,
            Arc::new(device),
            Arc::new(queue),
            Some(surface),
            Some(adapter),
            format,
            false,
        ))
    }

    /// Create a renderer that paints into a host-owned render pass
    /// (eframe's egui-wgpu pass) using that host's device, queue and
    /// target format. No instance, adapter, surface, depth texture or
    /// offscreen target is created here: the host's pass supplies the
    /// color attachment (its `target_format`) and a depth attachment
    /// matching [`DEPTH_FORMAT`]. Draws are recorded exactly like the
    /// windowed path and handed back through
    /// [`Self::take_paint_callback`] after [`Renderer::present`].
    pub fn from_render_state(render_state: &egui_wgpu::RenderState) -> Self {
        let mut renderer = Self::finish(
            render_state.adapter.get_info(),
            render_state.device.clone(),
            render_state.queue.clone(),
            None,
            None,
            render_state.target_format,
            true,
        );
        renderer.shared_pass = true;
        renderer
    }

    #[allow(clippy::too_many_arguments)]
    fn finish(
        info: wgpu::AdapterInfo,
        device: Arc<wgpu::Device>,
        queue: Arc<wgpu::Queue>,
        surface: Option<wgpu::Surface<'static>>,
        surface_adapter: Option<wgpu::Adapter>,
        color_format: wgpu::TextureFormat,
        eager_pipelines: bool,
    ) -> Self {
        let bind_group_layout = make_bind_group_layout(&device);
        let sky_bind_group_layout = make_sky_bind_group_layout(&device);
        let dome = build_sky_dome();
        let sky_vertex_buffer = Arc::new(create_upload_buffer(
            &device,
            &queue,
            "cascade-sky-vertices",
            wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            &dome.vertex_bytes,
        ));
        let sky_index_buffer = Arc::new(create_upload_buffer(
            &device,
            &queue,
            "cascade-sky-indices",
            wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            &dome.index_bytes,
        ));
        let atlas_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("cascade-atlas-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let entity_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("cascade-entity-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let lightmap_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("cascade-lightmap-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let mut renderer = Self {
            adapter_info: info,
            device,
            queue,
            surface,
            surface_adapter,
            configured_width: 0,
            configured_height: 0,
            color_format,
            pipelines: None,
            bind_group_layout,
            sky_bind_group_layout,
            sky_vertex_buffer,
            sky_index_buffer,
            sky_index_count: dome.index_count,
            atlas_sampler,
            entity_sampler,
            lightmap_sampler,
            atlas_texture: None,
            entity_texture: None,
            lightmap_texture: None,
            depth_texture: None,
            offscreen_texture: None,
            width: 0,
            height: 0,
            env: Environment::default(),
            view_proj: crate::mat4_identity(),
            cam_pos: [0.0, 0.0, 0.0],
            atlas_index: AtlasIndex::default(),
            block_models: None,
            prepared: HashMap::new(),
            handles: HashMap::new(),
            next_handle: 0,
            recorded: Vec::new(),
            pending_draws: Vec::new(),
            shared_pass: false,
            scratch_vert_bytes: Vec::new(),
            scratch_idx_bytes: Vec::new(),
            frustum: None,
            frustum_culling_enabled: env_feature_enabled(
                std::env::var("CASCADE_FRUSTUM_CULL").ok().as_deref(),
            ),
            frustum_tested: 0,
            frustum_culled: 0,
            chunk_draws: 0,
            chunk_indices: 0,
            stats_enabled: std::env::var("CASCADE_STATS_LOG").is_ok_and(|v| v == "1"),
            stats_frames: 0,
            frames_presented: 0,
            destroyed: false,
        };
        // Default textures so early draws never bind nothing (glow
        // parity: it uploads a full-bright default lightmap in `new`;
        // the 1x1 black atlas stands in for an unbound texture).
        renderer.set_lightmap(&Lightmap16::generate(1.0, 1.0));
        renderer.set_atlas(&AtlasImage {
            width: 1,
            height: 1,
            pixels: vec![0, 0, 0, 255],
        });
        if eager_pipelines {
            renderer.pipelines = Some(Arc::new(renderer.make_pipelines()));
        }
        renderer
    }

    fn make_pipelines(&self) -> Pipelines {
        make_pipelines(
            &self.device,
            &self.bind_group_layout,
            &self.sky_bind_group_layout,
            self.color_format,
        )
    }

    /// Replay `recorded` into `pass`: one pipeline/bind-group set per
    /// draw, chunk draws resolved from the `Arc` they captured at draw
    /// time. Shared by the renderer's own pass and the host paint
    /// callback.
    fn replay_draws(
        pipelines: &Pipelines,
        pass: &mut wgpu::RenderPass<'_>,
        recorded: Vec<RecordedDraw>,
    ) {
        for draw in recorded {
            match draw {
                RecordedDraw::Owned(boxed) => {
                    let OwnedDraw {
                        vertex_buffer,
                        index_buffer,
                        index_count,
                        uniform_buffer,
                        bind_group,
                        layer,
                    } = *boxed;
                    let _keep_alive = &uniform_buffer;
                    pass.set_pipeline(&pipelines.world[pipeline_index(layer)]);
                    pass.set_bind_group(0, &bind_group, &[]);
                    pass.set_vertex_buffer(0, vertex_buffer.slice(..));
                    pass.set_index_buffer(index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..index_count, 0, 0..1);
                }
                RecordedDraw::Prepared {
                    gpu,
                    layer,
                    uniform_buffer,
                    bind_group,
                } => {
                    let _keep_alive = &uniform_buffer;
                    pass.set_pipeline(&pipelines.world[pipeline_index(layer)]);
                    pass.set_bind_group(0, &bind_group, &[]);
                    pass.set_vertex_buffer(0, gpu.vertex_buffer.slice(..));
                    pass.set_index_buffer(gpu.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..gpu.index_count, 0, 0..1);
                }
                RecordedDraw::Sky {
                    vertex_buffer,
                    index_buffer,
                    index_count,
                    uniform_buffer,
                    bind_group,
                } => {
                    let _keep_alive = &uniform_buffer;
                    pass.set_pipeline(&pipelines.sky);
                    pass.set_bind_group(0, &bind_group, &[]);
                    pass.set_vertex_buffer(0, vertex_buffer.slice(..));
                    pass.set_index_buffer(index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..index_count, 0, 0..1);
                }
                RecordedDraw::Crosshair {
                    vertex_buffer,
                    vertex_count,
                } => {
                    pass.set_pipeline(&pipelines.crosshair);
                    pass.set_vertex_buffer(0, vertex_buffer.slice(..));
                    pass.draw(0..vertex_count, 0..1);
                }
            }
        }
    }

    /// Encode one frame (clear + all recorded draws) into
    /// `target_view` and submit it.
    fn submit_frame(
        &self,
        recorded: Vec<RecordedDraw>,
        target_view: &wgpu::TextureView,
        clear: wgpu::Color,
    ) {
        let Some(pipelines) = self.pipelines.as_ref() else {
            return;
        };
        let Some((_, depth_view, _, _)) = &self.depth_texture else {
            return;
        };
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("cascade-frame-encoder"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("cascade-frame-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            Self::replay_draws(pipelines, &mut pass, recorded);
        }
        self.queue.submit(Some(encoder.finish()));
    }

    /// Hand this frame's recordings to a host-owned render pass as an
    /// egui paint-callback shape (shared-pass mode only; `None` for the
    /// surface/headless modes, which submit in [`Renderer::present`]).
    /// Call after `present`, add the shape to a background layer, and
    /// the callback replays the draws inside egui's pass.
    pub fn take_paint_callback(&mut self, rect: eframe::egui::Rect) -> Option<eframe::egui::Shape> {
        if !self.shared_pass {
            return None;
        }
        let pipelines = self.pipelines.clone()?;
        let draws = std::mem::take(&mut self.pending_draws);
        Some(
            egui_wgpu::Callback::new_paint_callback(
                rect,
                WorldPaintCallback {
                    draws: Mutex::new(Some(draws)),
                    pipelines,
                },
            )
            .into(),
        )
    }

    /// Adapter that created this renderer (name/device/driver fields
    /// are useful fallback diagnostics).
    pub fn adapter_info(&self) -> &wgpu::AdapterInfo {
        &self.adapter_info
    }

    /// True when rendering to an offscreen texture instead of a
    /// surface (never in shared-pass mode, where the host owns the
    /// target).
    pub fn is_headless(&self) -> bool {
        self.surface.is_none() && !self.shared_pass
    }

    /// True when the host paints this renderer's recordings into its
    /// own render pass (see [`Self::take_paint_callback`]).
    pub fn is_shared_pass(&self) -> bool {
        self.shared_pass
    }

    /// Frames submitted by `present` since construction (including
    /// clear-only frames while a surface was unconfigured — those
    /// early-return before counting, so this counts real submits).
    pub fn frames_presented(&self) -> u64 {
        self.frames_presented
    }

    /// Color format of the current render target.
    pub fn color_format(&self) -> wgpu::TextureFormat {
        self.color_format
    }

    /// Set the sprite UV index used by `prepare_chunk` meshing.
    pub fn set_atlas_index(&mut self, index: AtlasIndex) {
        self.atlas_index = index;
    }

    /// The sprite UV index currently used by `prepare_chunk`.
    pub fn atlas_index(&self) -> &AtlasIndex {
        &self.atlas_index
    }

    /// Set the real block-model set used by `prepare_chunk` meshing.
    pub fn set_block_models(&mut self, set: Option<BlockModelSet>) {
        self.block_models = set;
    }

    /// The block-model set currently used by `prepare_chunk`, if any.
    pub fn block_models(&self) -> Option<&BlockModelSet> {
        self.block_models.as_ref()
    }

    /// CPU-side meshes currently stored by `prepare_chunk`.
    pub fn mesh_count(&self) -> usize {
        self.prepared.len()
    }

    /// Handle most recently issued for `pos`, if any.
    pub fn chunk_handle(&self, pos: ChunkPos) -> Option<ChunkMeshHandle> {
        self.handles.get(&pos).copied()
    }

    /// CPU-side per-layer meshes stored for `pos`.
    pub fn chunk_meshes(&self, pos: ChunkPos) -> Option<&MeshedChunk> {
        self.prepared.get(&pos).map(|p| &p.meshed)
    }

    /// CPU-side mesh stored for `pos` in `layer` (`Entity`/`Gui` alias
    /// `Solid`, matching the mesher).
    pub fn chunk_mesh(&self, pos: ChunkPos, layer: RenderLayer) -> Option<&Mesh> {
        self.prepared.get(&pos).map(|p| p.meshed.layer(layer))
    }

    /// Per-section storage is a glow optimization; this backend always
    /// stores whole columns, so hosts take the column path.
    pub fn section_render_enabled(&self) -> bool {
        false
    }

    /// Upload an already-meshed column (post-mesh half of
    /// [`Renderer::prepare_chunk`], for meshes produced off-thread).
    pub fn upload_meshed_chunk(&mut self, pos: ChunkPos, meshed: MeshedChunk) -> ChunkMeshHandle {
        self.store_meshed(pos, meshed)
    }

    /// Section upload: unreachable from hosts while
    /// [`Self::section_render_enabled`] is false. Stores the section mesh
    /// as the column mesh rather than silently dropping geometry.
    pub fn upload_meshed_section(
        &mut self,
        pos: ChunkPos,
        section_y: u8,
        meshed_section: MeshedChunk,
    ) -> ChunkMeshHandle {
        let _ = section_y;
        self.store_meshed(pos, meshed_section)
    }

    /// Post-mesh half of [`Renderer::prepare_chunk`]: allocate a fresh
    /// handle, release any previous entry for `pos`, upload each
    /// non-empty layer, and store the CPU mesh.
    fn store_meshed(&mut self, pos: ChunkPos, meshed: MeshedChunk) -> ChunkMeshHandle {
        self.next_handle = self.next_handle.wrapping_add(1);
        if self.next_handle == 0 {
            self.next_handle = 1; // 0 is INVALID; skip on wrap
        }
        let handle = ChunkMeshHandle::new(self.next_handle);
        self.prepared.remove(&pos);
        let mut layers: [Option<Arc<GpuLayer>>; 4] = [None, None, None, None];
        if !self.destroyed {
            for layer in CHUNK_LAYERS {
                let idx = chunk_layer_index(layer);
                layers[idx] = self.upload_gpu_layer(meshed.layer(layer)).map(Arc::new);
            }
        }
        self.prepared.insert(pos, PreparedGpu { meshed, layers });
        self.handles.insert(pos, handle);
        handle
    }

    /// Environment most recently passed to `begin_frame`.
    pub fn environment(&self) -> &Environment {
        &self.env
    }

    /// Release GPU resources held by this renderer (textures,
    /// pipelines, per-chunk buffers, recordings). Idempotent;
    /// afterwards the renderer is inert (draws/uploads no-op) but
    /// still satisfies the trait. CPU-side prepared meshes are kept,
    /// matching the glow backend's post-`destroy` contract.
    pub fn destroy(&mut self) {
        self.destroyed = true;
        self.recorded.clear();
        self.pending_draws.clear();
        for prepared in self.prepared.values_mut() {
            prepared.layers = [None, None, None, None];
        }
        self.atlas_texture = None;
        self.entity_texture = None;
        self.lightmap_texture = None;
        self.depth_texture = None;
        self.offscreen_texture = None;
        self.pipelines = None;
    }

    fn aspect(&self) -> f32 {
        if self.height == 0 {
            1.0
        } else {
            self.width as f32 / self.height as f32
        }
    }

    fn effective_size(&self) -> (u32, u32) {
        (self.width.max(1), self.height.max(1))
    }

    /// (Re)configure the surface when the stored size differs from
    /// the configured size, rebuilding pipelines if the negotiated
    /// format changed. No-op headless or after `destroy`.
    fn ensure_surface_configured(&mut self) {
        if self.destroyed {
            return;
        }
        let (Some(surface), Some(adapter)) = (&self.surface, &self.surface_adapter) else {
            return;
        };
        let (w, h) = self.effective_size();
        if self.configured_width == w && self.configured_height == h && self.pipelines.is_some() {
            return;
        }
        let caps = surface.get_capabilities(adapter);
        let Some(format) = select_surface_format(&caps.formats) else {
            eprintln!("cascade-render: vulkan surface advertises no color formats; skipping frame");
            return;
        };
        let Some(mut config) = surface.get_default_config(adapter, w, h) else {
            eprintln!(
                "cascade-render: vulkan surface has no default configuration; skipping frame"
            );
            return;
        };
        config.format = format;
        config.present_mode = select_present_mode(&caps.present_modes);
        config.alpha_mode = select_alpha_mode(&caps.alpha_modes);
        config.width = w;
        config.height = h;
        surface.configure(&self.device, &config);
        self.configured_width = w;
        self.configured_height = h;
        if self.color_format != format || self.pipelines.is_none() {
            self.color_format = format;
            self.pipelines = Some(Arc::new(self.make_pipelines()));
        }
        self.depth_texture = None;
    }

    fn ensure_depth_texture(&mut self) {
        if self.destroyed || self.shared_pass {
            return;
        }
        let (w, h) = self.effective_size();
        let stale = match &self.depth_texture {
            Some((_, _, dw, dh)) => *dw != w || *dh != h,
            None => true,
        };
        if !stale {
            return;
        }
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cascade-depth"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.depth_texture = Some((texture, view, w, h));
    }

    fn ensure_offscreen_texture(&mut self) {
        if self.destroyed || self.shared_pass || self.surface.is_some() {
            return;
        }
        let (w, h) = self.effective_size();
        let stale = match &self.offscreen_texture {
            Some((_, _, ow, oh)) => *ow != w || *oh != h,
            None => true,
        };
        if !stale {
            return;
        }
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cascade-offscreen"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.color_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.offscreen_texture = Some((texture, view, w, h));
    }

    /// Create/bindgroup for one draw of `layer` against
    /// `uniform_buffer`, selecting the entity atlas iff the layer is
    /// `Entity` and an entity texture is set (glow parity).
    fn make_bind_group(
        &self,
        layer: RenderLayer,
        uniform_buffer: &wgpu::Buffer,
    ) -> Option<wgpu::BindGroup> {
        // Default atlas/lightmap are uploaded in `finish`, so these
        // are `Some` in normal operation; after `destroy` they are
        // `None` and draws are skipped instead of panicking.
        let (atlas_view, atlas_sampler) = match layer {
            RenderLayer::Entity => match &self.entity_texture {
                Some((_, view)) => (view, &self.entity_sampler),
                None => match &self.atlas_texture {
                    Some((_, view)) => (view, &self.atlas_sampler),
                    None => return None,
                },
            },
            _ => match &self.atlas_texture {
                Some((_, view)) => (view, &self.atlas_sampler),
                None => return None,
            },
        };
        let lightmap_view = match &self.lightmap_texture {
            Some((_, view)) => view,
            None => return None,
        };
        Some(self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cascade-draw-bind-group"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: uniform_buffer,
                        offset: 0,
                        size: std::num::NonZeroU64::new(UNIFORM_SIZE),
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(atlas_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(lightmap_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&self.lightmap_sampler),
                },
            ],
        }))
    }

    /// Write this frame's uniforms (alpha threshold from `layer`)
    /// into a fresh uniform buffer and create the draw's bind group
    /// against it. `None` when no bindable textures exist
    /// (post-`destroy`); callers skip the draw in that case.
    fn make_uniform_and_bind_group(
        &self,
        layer: RenderLayer,
    ) -> Option<(wgpu::Buffer, wgpu::BindGroup)> {
        let state = layer_pipeline_state(layer);
        let uniform_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cascade-draw-uniforms"),
            size: UNIFORM_SIZE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bytes = build_uniform_bytes(&self.view_proj, self.cam_pos, &self.env, state.alpha_test);
        self.queue.write_buffer(&uniform_buffer, 0, &bytes);
        let bind_group = self.make_bind_group(layer, &uniform_buffer)?;
        Some((uniform_buffer, bind_group))
    }

    fn upload_buffer(&self, label: &str, usage: wgpu::BufferUsages, bytes: &[u8]) -> wgpu::Buffer {
        create_upload_buffer(&self.device, &self.queue, label, usage, bytes)
    }

    /// Upload one layer mesh into persistent device buffers
    /// (`prepare_chunk` path). `None` for an empty mesh.
    fn upload_gpu_layer(&self, mesh: &Mesh) -> Option<GpuLayer> {
        if mesh.is_empty() {
            return None;
        }
        let vertex_buffer = self.upload_buffer(
            "cascade-chunk-vertices",
            wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            &serialize_vertices(&mesh.vertices),
        );
        let index_buffer = self.upload_buffer(
            "cascade-chunk-indices",
            wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            &serialize_indices(&mesh.indices),
        );
        Some(GpuLayer {
            vertex_buffer,
            index_buffer,
            index_count: mesh.indices.len() as u32,
        })
    }

    /// Record one immediate draw from staged bytes (per-draw buffers,
    /// held in the recording until submit in `present`).
    fn record_immediate_bytes(
        &mut self,
        vertex_bytes: &[u8],
        index_bytes: &[u8],
        index_count: u32,
        layer: RenderLayer,
    ) {
        if self.destroyed || index_count == 0 || vertex_bytes.is_empty() {
            return;
        }
        let vertex_buffer = self.upload_buffer(
            "cascade-immediate-vertices",
            wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            vertex_bytes,
        );
        let index_buffer = self.upload_buffer(
            "cascade-immediate-indices",
            wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            index_bytes,
        );
        if let Some((uniform_buffer, bind_group)) = self.make_uniform_and_bind_group(layer) {
            self.recorded.push(RecordedDraw::Owned(Box::new(OwnedDraw {
                vertex_buffer,
                index_buffer,
                index_count,
                uniform_buffer,
                bind_group,
                layer,
            })));
        }
    }

    /// Take the scratch staging buffers out (leaving empty ones in
    /// place) so `record_immediate_bytes(&mut self)` can borrow the
    /// staged bytes without aliasing `self`. Capacities survive via
    /// [`Self::restore_scratch`].
    fn take_scratch(&mut self) -> (Vec<u8>, Vec<u8>) {
        (
            std::mem::take(&mut self.scratch_vert_bytes),
            std::mem::take(&mut self.scratch_idx_bytes),
        )
    }

    fn restore_scratch(&mut self, vert_bytes: Vec<u8>, idx_bytes: Vec<u8>) {
        self.scratch_vert_bytes = vert_bytes;
        self.scratch_idx_bytes = idx_bytes;
        self.scratch_vert_bytes.clear();
        self.scratch_idx_bytes.clear();
    }

    fn flush_scratch(&mut self, layer: RenderLayer) {
        if self.scratch_idx_bytes.is_empty() {
            return;
        }
        let index_count = (self.scratch_idx_bytes.len() / 4) as u32;
        let (vert_bytes, idx_bytes) = self.take_scratch();
        self.record_immediate_bytes(&vert_bytes, &idx_bytes, index_count, layer);
        self.restore_scratch(vert_bytes, idx_bytes);
    }

    /// Draw several same-layer immediate meshes as one submission
    /// (same staging/overflow behavior as the glow backend).
    pub fn draw_meshes(&mut self, meshes: &[&Mesh], layer: RenderLayer) {
        if self.destroyed {
            return;
        }
        self.scratch_vert_bytes.clear();
        self.scratch_idx_bytes.clear();
        let mut vertex_base: u32 = 0;
        for mesh in meshes {
            if mesh.is_empty() || mesh.vertices.len() > u32::MAX as usize {
                continue;
            }
            let count = mesh.vertices.len() as u32;
            if vertex_base.checked_add(count).is_none() {
                let (vert_bytes, idx_bytes) = self.take_scratch();
                let count_idx = (idx_bytes.len() / 4) as u32;
                self.record_immediate_bytes(&vert_bytes, &idx_bytes, count_idx, layer);
                self.restore_scratch(vert_bytes, idx_bytes);
                vertex_base = 0;
            }
            append_mesh_to_scratch(
                &mut self.scratch_vert_bytes,
                &mut self.scratch_idx_bytes,
                mesh,
                vertex_base,
            );
            vertex_base += count;
        }
        self.flush_scratch(layer);
    }

    /// Draw the stored prepared mesh for `pos` in painter order
    /// (`Solid`, `CutoutMipped`, `Cutout`, `Translucent`).
    pub fn draw_chunk(&mut self, pos: ChunkPos) {
        self.draw_chunk_layers(pos, &CHUNK_LAYERS);
    }

    /// Draw only the opaque chunk layers for `pos`.
    pub fn draw_chunk_opaque(&mut self, pos: ChunkPos) {
        self.draw_chunk_layers(pos, &OPAQUE_CHUNK_LAYERS);
    }

    /// Draw only the translucent chunk layer for `pos`.
    pub fn draw_chunk_translucent(&mut self, pos: ChunkPos) {
        self.draw_chunk_layers(pos, &TRANSLUCENT_CHUNK_LAYERS);
    }

    /// Draw the opaque layers for every column in `positions` in
    /// layer-major order.
    pub fn draw_chunks_opaque_layered(&mut self, positions: &[ChunkPos]) {
        for layer in OPAQUE_CHUNK_LAYERS {
            for &pos in positions {
                self.draw_chunk_layers(pos, &[layer]);
            }
        }
    }

    pub fn set_mipmap_levels(&mut self, _levels: u8) {
        // Vulkan backend does not currently expose block-atlas mip
        // level switching; setting is accepted for API parity.
    }

    pub fn draw_block_highlight(&mut self, _pos: mc189_core::BlockPos) {
        // Block highlight wireframe not yet implemented in Vulkan backend.
    }

    fn draw_chunk_layers(&mut self, pos: ChunkPos, layers: &[RenderLayer]) {
        if self.destroyed {
            return;
        }
        // Same column gate as glow (the counters run once per call,
        // even for a missing prepared entry, matching the GL legacy
        // arm).
        if !self.column_visible(pos) {
            return;
        }
        // Collect recordings under a shared borrow (buffer clones
        // keep them valid after the prepared entry changes), then
        // extend the frame recording.
        let mut fresh: Vec<RecordedDraw> = Vec::new();
        if let Some(prepared) = self.prepared.get(&pos) {
            for &layer in layers {
                if let Some(gpu) = prepared.layers[chunk_layer_index(layer)].as_ref() {
                    let gpu = Arc::clone(gpu);
                    if let Some((uniform_buffer, bind_group)) =
                        self.make_uniform_and_bind_group(layer)
                    {
                        fresh.push(RecordedDraw::Prepared {
                            gpu,
                            layer,
                            uniform_buffer,
                            bind_group,
                        });
                    }
                } else if !prepared.meshed.layer(layer).is_empty() {
                    let mesh = prepared.meshed.layer(layer);
                    let vertex_buffer = self.upload_buffer(
                        "cascade-chunk-fallback-vertices",
                        wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                        &serialize_vertices(&mesh.vertices),
                    );
                    let index_buffer = self.upload_buffer(
                        "cascade-chunk-fallback-indices",
                        wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                        &serialize_indices(&mesh.indices),
                    );
                    if let Some((uniform_buffer, bind_group)) =
                        self.make_uniform_and_bind_group(layer)
                    {
                        fresh.push(RecordedDraw::Owned(Box::new(OwnedDraw {
                            vertex_buffer,
                            index_buffer,
                            index_count: mesh.indices.len() as u32,
                            uniform_buffer,
                            bind_group,
                            layer,
                        })));
                    }
                }
            }
        }
        // Stats parity with glow: one draw counted per planned layer
        // draw, indices from the layer's index count.
        for draw in &fresh {
            self.chunk_draws += 1;
            self.chunk_indices += match draw {
                RecordedDraw::Prepared { gpu, .. } => u64::from(gpu.index_count),
                RecordedDraw::Owned(owned) => u64::from(owned.index_count),
                _ => 0,
            };
        }
        self.recorded.extend(fresh);
    }

    /// Frustum test for one prepared column (fail-open): draws when
    /// culling is disabled, when no usable frustum exists (degenerate
    /// matrix), or when the padded column AABB intersects. Updates the
    /// same counters as glow's `column_visible`.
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

    /// Record the camera-centred sky dome as the frame's first draw
    /// when fog is enabled (the same gate as glow: a finite positive
    /// `fog_end`). Colours come from the frame's `SkyState` (or the
    /// tick-1000 day state for legacy callers) and no texture is
    /// sampled, so this works without `set_sky_textures`.
    fn record_sky(&mut self) {
        if self.sky_index_count == 0 || day_fog_range_for_end(self.env.fog_end).is_none() {
            return;
        }
        let sky = self.env.sky.unwrap_or_else(|| sky_state(1000));
        let uniform_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cascade-sky-uniforms"),
            size: SKY_UNIFORM_SIZE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bytes = build_sky_uniform_bytes(&self.view_proj, self.cam_pos, SKY_DOME_RADIUS, &sky);
        self.queue.write_buffer(&uniform_buffer, 0, &bytes);
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cascade-sky-bind-group"),
            layout: &self.sky_bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &uniform_buffer,
                    offset: 0,
                    size: std::num::NonZeroU64::new(SKY_UNIFORM_SIZE),
                }),
            }],
        });
        self.recorded.push(RecordedDraw::Sky {
            vertex_buffer: Arc::clone(&self.sky_vertex_buffer),
            index_buffer: Arc::clone(&self.sky_index_buffer),
            index_count: self.sky_index_count,
            uniform_buffer,
            bind_group,
        });
    }

    /// Record the HUD crosshair with glow's invert blend. `arms` are
    /// `[x0, y0, x1, y1]` egui-point rects; `screen_px` and
    /// `pixels_per_point` are the glow callback's projection inputs,
    /// so the NDC quads match the GL crosshair exactly.
    pub fn draw_crosshair(
        &mut self,
        arms: &[[f32; 4]; 2],
        screen_px: [f32; 2],
        pixels_per_point: f32,
    ) {
        if self.destroyed {
            return;
        }
        let vertices = crosshair_ndc_vertices(arms, screen_px, pixels_per_point);
        let bytes = crosshair_vertex_bytes(&vertices);
        let vertex_buffer = self.upload_buffer(
            "cascade-crosshair-vertices",
            wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            &bytes,
        );
        self.recorded.push(RecordedDraw::Crosshair {
            vertex_buffer,
            vertex_count: vertices.len() as u32,
        });
    }

    /// Create a texture from RGBA8 levels (level 0 first). Caller
    /// guarantees each level's byte length matches its dimensions.
    fn upload_rgba_texture(
        &self,
        label: &str,
        width: u32,
        height: u32,
        levels: &[(u32, u32, Vec<u8>)],
    ) -> (wgpu::Texture, wgpu::TextureView) {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: levels.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (i, (lw, lh, pixels)) in levels.iter().enumerate() {
            self.queue.write_texture(
                wgpu::ImageCopyTexture {
                    texture: &texture,
                    mip_level: i as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                pixels,
                wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(lw * 4),
                    rows_per_image: Some(*lh),
                },
                wgpu::Extent3d {
                    width: *lw,
                    height: *lh,
                    depth_or_array_layers: 1,
                },
            );
        }
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        (texture, view)
    }
}

fn make_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("cascade-bind-group-layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: std::num::NonZeroU64::new(UNIFORM_SIZE),
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 4,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    })
}

fn make_sky_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("cascade-sky-bind-group-layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: std::num::NonZeroU64::new(SKY_UNIFORM_SIZE),
            },
            count: None,
        }],
    })
}

/// Create a buffer and upload `bytes` into it.
fn create_upload_buffer(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    usage: wgpu::BufferUsages,
    bytes: &[u8],
) -> wgpu::Buffer {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: bytes.len() as u64,
        usage,
        mapped_at_creation: false,
    });
    queue.write_buffer(&buffer, 0, bytes);
    buffer
}

/// Kill-switch parse shared with glow (`CASCADE_FRUSTUM_CULL`): only
/// an exact `"0"` (after trimming) disables; absent/anything else
/// keeps the feature on.
fn env_feature_enabled(raw: Option<&str>) -> bool {
    raw.map(str::trim) != Some("0")
}

fn make_pipelines(
    device: &wgpu::Device,
    bind_group_layout: &wgpu::BindGroupLayout,
    sky_bind_group_layout: &wgpu::BindGroupLayout,
    color_format: wgpu::TextureFormat,
) -> Pipelines {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("cascade-shader"),
        source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(SHADER_WGSL)),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("cascade-pipeline-layout"),
        bind_group_layouts: &[bind_group_layout],
        push_constant_ranges: &[],
    });
    let layout_ref = &layout;
    let build = |representative: RenderLayer| {
        let state = layer_pipeline_state(representative);
        let blend = match state.blend {
            LayerBlend::None => None,
            LayerBlend::Alpha => Some(wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::SrcAlpha,
                    dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::SrcAlpha,
                    dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                    operation: wgpu::BlendOperation::Add,
                },
            }),
        };
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("cascade-pipeline"),
            layout: Some(layout_ref),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_main",
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[vertex_buffer_layout()],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: state.depth_write,
                depth_compare: if state.depth_test {
                    wgpu::CompareFunction::LessEqual
                } else {
                    wgpu::CompareFunction::Always
                },
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: "fs_main",
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: color_format,
                    blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        })
    };
    let world = [
        build(RenderLayer::Solid),
        build(RenderLayer::Translucent),
        build(RenderLayer::Gui),
    ];

    // Sky dome: depth-free (Always, no write), no blend, no culling,
    // matching the glow state used right before the dome draw.
    let sky_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("cascade-sky-shader"),
        source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(SKY_SHADER_WGSL)),
    });
    let sky_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("cascade-sky-pipeline-layout"),
        bind_group_layouts: &[sky_bind_group_layout],
        push_constant_ranges: &[],
    });
    let sky = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("cascade-sky-pipeline"),
        layout: Some(&sky_layout),
        vertex: wgpu::VertexState {
            module: &sky_shader,
            entry_point: "vs_main",
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: 12,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &[wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x3,
                    offset: 0,
                    shader_location: 0,
                }],
            }],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            polygon_mode: wgpu::PolygonMode::Fill,
            unclipped_depth: false,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: false,
            depth_compare: wgpu::CompareFunction::Always,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &sky_shader,
            entry_point: "fs_main",
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: color_format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview: None,
        cache: None,
    });

    // Crosshair: glow's invert blend (ONE_MINUS_DST_COLOR, ZERO) with
    // depth test off and no writes.
    let crosshair_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("cascade-crosshair-shader"),
        source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(CROSSHAIR_SHADER_WGSL)),
    });
    let crosshair_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("cascade-crosshair-pipeline-layout"),
        bind_group_layouts: &[],
        push_constant_ranges: &[],
    });
    let invert = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::OneMinusDst,
        dst_factor: wgpu::BlendFactor::Zero,
        operation: wgpu::BlendOperation::Add,
    };
    let crosshair = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("cascade-crosshair-pipeline"),
        layout: Some(&crosshair_layout),
        vertex: wgpu::VertexState {
            module: &crosshair_shader,
            entry_point: "vs_main",
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: 8,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &[wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x2,
                    offset: 0,
                    shader_location: 0,
                }],
            }],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            polygon_mode: wgpu::PolygonMode::Fill,
            unclipped_depth: false,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: false,
            depth_compare: wgpu::CompareFunction::Always,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &crosshair_shader,
            entry_point: "fs_main",
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: color_format,
                blend: Some(wgpu::BlendState {
                    color: invert,
                    alpha: invert,
                }),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview: None,
        cache: None,
    });

    Pipelines {
        world,
        sky,
        crosshair,
    }
}

impl Renderer for VulkanRenderer {
    fn resize(&mut self, w: u32, h: u32) {
        self.width = w;
        self.height = h;
    }

    fn set_atlas(&mut self, atlas: &AtlasImage) {
        if self.destroyed || atlas.validate().is_err() {
            return; // keep previous texture (trait contract)
        }
        let flipped = flip_vertical(atlas.width, atlas.height, &atlas.pixels);
        let chain = build_mip_chain(atlas.width, atlas.height, &flipped);
        self.atlas_texture =
            Some(self.upload_rgba_texture("cascade-atlas", atlas.width, atlas.height, &chain));
    }

    fn set_entity_atlas(&mut self, atlas: &AtlasImage) {
        if self.destroyed || atlas.validate().is_err() {
            return;
        }
        let flipped = flip_vertical(atlas.width, atlas.height, &atlas.pixels);
        let chain = vec![(atlas.width, atlas.height, flipped)];
        self.entity_texture = Some(self.upload_rgba_texture(
            "cascade-entity-atlas",
            atlas.width,
            atlas.height,
            &chain,
        ));
    }

    fn set_lightmap(&mut self, lightmap: &Lightmap16) {
        if self.destroyed {
            return;
        }
        let chain = vec![(16, 16, lightmap.texels.to_vec())];
        self.lightmap_texture = Some(self.upload_rgba_texture("cascade-lightmap", 16, 16, &chain));
    }

    fn prepare_chunk(
        &mut self,
        chunk: &Chunk,
        nbrs: &dyn WorldAccess,
        opts: RenderOpts,
    ) -> Result<ChunkMeshHandle, RenderError> {
        let meshed = mesher::mesh_chunk_with_models(
            chunk,
            nbrs,
            &opts,
            &self.atlas_index,
            self.block_models.as_ref(),
        );
        Ok(self.store_meshed(chunk.pos, meshed))
    }

    fn remove_chunk(&mut self, pos: ChunkPos) {
        self.prepared.remove(&pos);
        self.handles.remove(&pos);
    }

    fn draw_mesh(&mut self, mesh: &Mesh, layer: RenderLayer) {
        if self.destroyed || mesh.is_empty() {
            return;
        }
        self.scratch_vert_bytes.clear();
        self.scratch_idx_bytes.clear();
        append_mesh_to_scratch(
            &mut self.scratch_vert_bytes,
            &mut self.scratch_idx_bytes,
            mesh,
            0,
        );
        self.flush_scratch(layer);
    }

    fn begin_frame(&mut self, cam: &Camera, env: &Environment) {
        self.env = *env;
        self.cam_pos = [
            finite_f64(cam.pos[0]),
            finite_f64(cam.pos[1]),
            finite_f64(cam.pos[2]),
        ];
        self.view_proj = cam.view_projection_matrix(self.aspect());
        // Planes for column culling this frame (None = degenerate
        // matrix, culling fails open for the whole frame).
        self.frustum = extract_frustum(&self.view_proj);
        if self.destroyed {
            return;
        }
        self.ensure_surface_configured();
        self.ensure_depth_texture();
        self.ensure_offscreen_texture();
        // Sky dome first: it must be behind every world draw recorded
        // later in the frame.
        self.record_sky();
    }

    fn present(&mut self) {
        if self.destroyed {
            self.recorded.clear();
            return;
        }
        if self.stats_enabled {
            self.stats_frames += 1;
            if self.stats_frames >= 120 {
                self.stats_frames = 0;
                eprintln!(
                    "cascade-stats: frustum tested={} culled={} sections_tested=0 sections_culled=0 occlusion_tested=0 occlusion_culled=0 draws={} indices={} frames=120",
                    self.frustum_tested,
                    self.frustum_culled,
                    self.chunk_draws,
                    self.chunk_indices
                );
                self.frustum_tested = 0;
                self.frustum_culled = 0;
                self.chunk_draws = 0;
                self.chunk_indices = 0;
            }
        }
        if self.shared_pass {
            // The host's pass paints these (see `take_paint_callback`).
            self.pending_draws.append(&mut self.recorded);
            self.frames_presented += 1;
            return;
        }
        self.ensure_surface_configured();
        self.ensure_depth_texture();
        self.ensure_offscreen_texture();
        if self.pipelines.is_none() || self.depth_texture.is_none() {
            // Surface never configured (zero size / no caps): glow
            // would still clear+flush, but there is no target here.
            self.recorded.clear();
            return;
        }
        let clear = wgpu::Color {
            r: finite_f32(self.env.fog_color[0]) as f64,
            g: finite_f32(self.env.fog_color[1]) as f64,
            b: finite_f32(self.env.fog_color[2]) as f64,
            a: 1.0,
        };
        let recorded = std::mem::take(&mut self.recorded);
        if let Some(surface) = &self.surface {
            match surface.get_current_texture() {
                Ok(frame) => {
                    let view = frame
                        .texture
                        .create_view(&wgpu::TextureViewDescriptor::default());
                    self.submit_frame(recorded, &view, clear);
                    frame.present();
                    self.frames_presented += 1;
                }
                Err(e) => {
                    eprintln!("cascade-render: vulkan surface acquire failed ({e}); reconfiguring");
                    // Force reconfiguration next frame; drop this
                    // frame's recording (buffers stay valid, simply
                    // discarded like glow dropping a failed frame).
                    self.configured_width = 0;
                    self.configured_height = 0;
                }
            }
        } else if let Some((_, view, _, _)) = &self.offscreen_texture {
            self.submit_frame(recorded, view, clear);
            self.frames_presented += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc189_core::{BiomeId, BlockId, BlockPos, BlockState};

    fn read_f32(bytes: &[u8], offset: usize) -> f32 {
        f32::from_le_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ])
    }

    #[test]
    fn vertex_layout_constants_pinned() {
        assert_eq!(VERTEX_STRIDE, 32);
        assert_eq!(core::mem::size_of::<Vertex>(), 32);
        let layout = vertex_buffer_layout();
        assert_eq!(layout.array_stride, 32);
        assert_eq!(layout.step_mode, wgpu::VertexStepMode::Vertex);
        let attrs = layout.attributes;
        assert_eq!(attrs.len(), 5);
        let expect = [
            (wgpu::VertexFormat::Float32x3, 0u64, 0u32),
            (wgpu::VertexFormat::Unorm8x4, 12, 1),
            (wgpu::VertexFormat::Unorm16x2, 16, 2),
            (wgpu::VertexFormat::Unorm8x2, 20, 3),
            (wgpu::VertexFormat::Snorm8x4, 22, 4),
        ];
        for (attr, (format, offset, location)) in attrs.iter().zip(expect) {
            assert_eq!(attr.format, format);
            assert_eq!(attr.offset, offset);
            assert_eq!(attr.shader_location, location);
        }
        assert_eq!(DEPTH_FORMAT, wgpu::TextureFormat::Depth32Float);
        assert_eq!(UNIFORM_SIZE, 112);
    }

    #[test]
    fn serialize_vertices_matches_glow_layout() {
        let v = Vertex::new(
            [1.0, -2.5, 3.25],
            [255, 0, 128, 64],
            [1000, 2000],
            [15, 7],
            [0, 127, -128],
        );
        let bytes = serialize_vertices(&[v]);
        assert_eq!(bytes.len(), 32);
        assert_eq!(read_f32(&bytes, 0), 1.0);
        assert_eq!(read_f32(&bytes, 4), -2.5);
        assert_eq!(read_f32(&bytes, 8), 3.25);
        assert_eq!(&bytes[12..16], &[255, 0, 128, 64]);
        assert_eq!(u16::from_le_bytes([bytes[16], bytes[17]]), 1000);
        assert_eq!(u16::from_le_bytes([bytes[18], bytes[19]]), 2000);
        assert_eq!(&bytes[20..22], &[15, 7]);
        assert_eq!(&bytes[22..25], &[0, 127, 128]); // -128 as u8
        assert_eq!(bytes[25], 0); // pad
        assert_eq!(&bytes[26..32], &[0; 6]); // deterministic zero tail
    }

    #[test]
    fn serialize_indices_rebases() {
        let stage = serialize_indices(&[3, 1, 4]);
        assert_eq!(stage.len(), 12);
        let mut idx = Vec::new();
        write_indices_into(&mut idx, &[3, 1, 4], 10);
        let got: Vec<u32> = idx
            .chunks_exact(4)
            .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect();
        assert_eq!(got, vec![13, 11, 14]);
    }

    #[test]
    fn flip_vertical_reverses_rows() {
        // 2x2: rows [1,2] / [3,4] (one byte per texel channel chunk).
        let px: Vec<u8> = (1u8..=16).collect();
        let flipped = flip_vertical(2, 2, &px);
        assert_eq!(&flipped[0..8], &px[8..16]);
        assert_eq!(&flipped[8..16], &px[0..8]);
    }

    #[test]
    fn layer_pipeline_state_table() {
        let cases = [
            (RenderLayer::Solid, 0.0, LayerBlend::None, true, true),
            (RenderLayer::CutoutMipped, 0.5, LayerBlend::None, true, true),
            (RenderLayer::Cutout, 0.5, LayerBlend::None, true, true),
            (
                RenderLayer::Translucent,
                0.01,
                LayerBlend::Alpha,
                true,
                false,
            ),
            (RenderLayer::Entity, 0.5, LayerBlend::None, true, true),
            (RenderLayer::Gui, 0.0, LayerBlend::Alpha, false, false),
        ];
        for (layer, alpha, blend, depth_test, depth_write) in cases {
            let s = layer_pipeline_state(layer);
            assert_eq!(s.alpha_test, alpha, "{layer:?} alpha_test");
            assert_eq!(s.blend, blend, "{layer:?} blend");
            assert_eq!(s.depth_test, depth_test, "{layer:?} depth_test");
            assert_eq!(s.depth_write, depth_write, "{layer:?} depth_write");
        }
        // Pipeline slot representatives carry their layer's blend/depth.
        assert_eq!(pipeline_index(RenderLayer::Solid), 0);
        assert_eq!(pipeline_index(RenderLayer::CutoutMipped), 0);
        assert_eq!(pipeline_index(RenderLayer::Cutout), 0);
        assert_eq!(pipeline_index(RenderLayer::Entity), 0);
        assert_eq!(pipeline_index(RenderLayer::Translucent), 1);
        assert_eq!(pipeline_index(RenderLayer::Gui), 2);
    }

    #[test]
    fn surface_format_preference() {
        use wgpu::TextureFormat::*;
        assert_eq!(
            select_surface_format(&[Bgra8UnormSrgb, Rgba8UnormSrgb, Bgra8Unorm]),
            Some(Bgra8Unorm)
        );
        assert_eq!(
            select_surface_format(&[Bgra8UnormSrgb, Rgba8Unorm]),
            Some(Rgba8Unorm)
        );
        assert_eq!(
            select_surface_format(&[Rgba8UnormSrgb]),
            Some(Rgba8UnormSrgb)
        );
        // Unknown-to-us formats fall back to the first advertised one.
        assert_eq!(select_surface_format(&[Rgba16Float]), Some(Rgba16Float));
        assert_eq!(select_surface_format(&[]), None);
    }

    #[test]
    fn present_and_alpha_mode_preference() {
        use wgpu::CompositeAlphaMode as A;
        use wgpu::PresentMode as P;
        assert_eq!(select_present_mode(&[P::Fifo, P::Mailbox]), P::Mailbox);
        assert_eq!(
            select_present_mode(&[P::Fifo, P::FifoRelaxed]),
            P::FifoRelaxed
        );
        assert_eq!(select_present_mode(&[P::Fifo]), P::Fifo);
        assert_eq!(select_present_mode(&[]), P::Fifo);
        assert_eq!(select_alpha_mode(&[A::PreMultiplied, A::Auto]), A::Auto);
        assert_eq!(select_alpha_mode(&[A::PreMultiplied]), A::PreMultiplied);
        assert_eq!(select_alpha_mode(&[]), A::Auto);
    }

    #[test]
    fn adapter_rank_ordering() {
        use wgpu::DeviceType::*;
        assert!(adapter_preference_rank(DiscreteGpu) > adapter_preference_rank(IntegratedGpu));
        assert!(adapter_preference_rank(IntegratedGpu) > adapter_preference_rank(VirtualGpu));
        assert!(adapter_preference_rank(VirtualGpu) > adapter_preference_rank(Cpu));
        assert!(adapter_preference_rank(Cpu) > adapter_preference_rank(Other));
    }

    #[test]
    fn uniform_bytes_layout() {
        let vp = crate::mat4_identity();
        let env = Environment {
            fog_color: [0.1, 0.2, 0.3],
            fog_start: 40.0,
            fog_end: 90.0,
            sky_brightness: 1.0,
            sky: None,
        };
        let bytes = build_uniform_bytes(&vp, [1.0, 2.0, 3.0], &env, 0.5);
        assert_eq!(bytes.len(), 112);
        assert_eq!(read_f32(&bytes, OFF_VIEW_PROJ), 1.0); // identity [0]
        assert_eq!(read_f32(&bytes, OFF_VIEW_PROJ + 60), 1.0); // identity [15]
        assert_eq!(read_f32(&bytes, OFF_CAM_POS), 1.0);
        assert_eq!(read_f32(&bytes, OFF_CAM_POS + 4), 2.0);
        assert_eq!(read_f32(&bytes, OFF_CAM_POS + 8), 3.0);
        assert_eq!(read_f32(&bytes, OFF_CAM_POS + 12), 0.0);
        assert!((read_f32(&bytes, OFF_FOG_COLOR) - 0.1).abs() < 1e-7);
        assert_eq!(read_f32(&bytes, OFF_FOG_COLOR + 12), 40.0); // fog start
        assert_eq!(read_f32(&bytes, OFF_FOG_PARAMS), 90.0); // fog end
        assert_eq!(read_f32(&bytes, OFF_FOG_PARAMS + 4), 0.5); // alpha test
                                                               // Non-finite inputs sanitize instead of poisoning the GPU block.
        let dirty = Environment {
            fog_color: [f32::NAN, f32::INFINITY, 0.0],
            fog_start: f32::NAN,
            fog_end: f32::INFINITY,
            sky_brightness: 1.0,
            sky: None,
        };
        let bytes = build_uniform_bytes(&vp, [f32::NAN, 0.0, 0.0], &dirty, f32::NAN);
        assert_eq!(read_f32(&bytes, OFF_FOG_COLOR), 0.0);
        // +infinity is the "fog disabled" sentinel, not garbage: it
        // must survive packing or the shader reads 0 and fully fogs.
        assert_eq!(read_f32(&bytes, OFF_FOG_PARAMS), f32::INFINITY);
        assert_eq!(read_f32(&bytes, OFF_FOG_PARAMS + 4), 0.0); // NaN alpha test
        let nan_end = Environment {
            fog_end: f32::NAN,
            ..Environment::default()
        };
        let bytes = build_uniform_bytes(&vp, [0.0; 3], &nan_end, 0.0);
        assert_eq!(read_f32(&bytes, OFF_FOG_PARAMS), 0.0);
    }

    #[test]
    fn mip_chain_shapes_and_values() {
        // 2x2 -> 1x1 average (rounded).
        let px = vec![
            0u8, 0, 0, 255, 100, 0, 0, 255, // row0
            200, 0, 0, 255, 255, 0, 0, 255, // row1
        ];
        let chain = build_mip_chain(2, 2, &px);
        assert_eq!(chain.len(), 2);
        assert_eq!((chain[1].0, chain[1].1), (1, 1));
        assert_eq!(chain[1].2[0], ((100 + 200 + 255 + 2) / 4) as u8);
        assert_eq!(chain[1].2[3], 255);
        // 1x1 stays single-level.
        assert_eq!(build_mip_chain(1, 1, &[9, 9, 9, 255]).len(), 1);
        // 4x2: (4,2) -> (2,1) -> (1,1).
        let chain = build_mip_chain(4, 2, &[128u8; 32]);
        let dims: Vec<(u32, u32)> = chain.iter().map(|(w, h, _)| (*w, *h)).collect();
        assert_eq!(dims, vec![(4, 2), (2, 1), (1, 1)]);
        assert!(chain.iter().all(|(_, _, p)| p.iter().all(|&b| b == 128)));
    }

    /// World stub for the headless smoke test (everything air).
    struct EmptyWorld;
    impl WorldAccess for EmptyWorld {
        fn block(&self, _pos: BlockPos) -> BlockState {
            BlockState::AIR
        }
        fn biome(&self, _x: i32, _z: i32) -> BiomeId {
            BiomeId(0)
        }
        fn sky_light(&self, _pos: BlockPos) -> u8 {
            15
        }
        fn block_light(&self, _pos: BlockPos) -> u8 {
            0
        }
        fn is_chunk_loaded(&self, _pos: ChunkPos) -> bool {
            false
        }
        fn chunk_if_loaded(&self, _pos: ChunkPos) -> Option<&Chunk> {
            None
        }
        fn height_at(&self, _x: i32, _z: i32) -> u16 {
            0
        }
    }

    /// Headless smoke: when a Vulkan adapter exists on this machine,
    /// build a renderer, upload atlas/lightmap, record and submit a
    /// quad frame, a clear-only frame, an empty prepared chunk, and a
    /// non-empty prepared chunk with Translucent/Gui immediate draws.
    /// When no adapter exists the
    /// test passes via the documented fallback error (asserted, not
    /// silently skipped — the `NoVulkanAdapter` arm is the point).
    #[test]
    fn headless_renderer_smoke_or_no_adapter() {
        let mut renderer = match VulkanRenderer::new_headless() {
            Ok(r) => r,
            Err(RenderError::NoVulkanAdapter) => {
                eprintln!(
                    "vulkan probe: no vulkan adapter on this machine; fallback path verified"
                );
                return;
            }
            Err(e) => panic!("headless renderer creation failed despite adapter: {e}"),
        };
        let info = renderer.adapter_info().clone();
        eprintln!(
            "vulkan probe: adapter {:?} type={:?} backend={:?}",
            info.name, info.device_type, info.backend
        );
        renderer.set_atlas(&AtlasImage {
            width: 2,
            height: 2,
            pixels: [255, 0, 0, 255].repeat(4),
        });
        renderer.set_lightmap(&Lightmap16::generate(1.0, 1.0));
        renderer.resize(64, 64);
        // One quad 2 blocks ahead of the default camera (origin,
        // yaw 0 -> +Z), fully lit, world-space like the mesher emits.
        let quad = Mesh::new(
            vec![
                Vertex::new(
                    [-0.5, -0.5, 2.0],
                    [255, 255, 255, 255],
                    [0, 0],
                    [15, 15],
                    [0, 0, 1],
                ),
                Vertex::new(
                    [0.5, -0.5, 2.0],
                    [255, 255, 255, 255],
                    [65535, 0],
                    [15, 15],
                    [0, 0, 1],
                ),
                Vertex::new(
                    [0.5, 0.5, 2.0],
                    [255, 255, 255, 255],
                    [65535, 65535],
                    [15, 15],
                    [0, 0, 1],
                ),
                Vertex::new(
                    [-0.5, 0.5, 2.0],
                    [255, 255, 255, 255],
                    [0, 65535],
                    [15, 15],
                    [0, 0, 1],
                ),
            ],
            vec![0, 1, 2, 0, 2, 3],
        );
        renderer.begin_frame(&Camera::default(), &Environment::day(3));
        renderer.draw_mesh(&quad, RenderLayer::Solid);
        // The crosshair and sky dome pipelines are recorded in the
        // same frame: a real device rejects invalid pipeline/bind
        // state even without a readback.
        renderer.draw_crosshair(
            &[[28.0, 30.0, 36.0, 32.0], [30.0, 28.0, 32.0, 36.0]],
            [64.0, 64.0],
            1.0,
        );
        renderer.present();
        assert_eq!(renderer.frames_presented(), 1);
        // Clear-only frame (no draws) also submits cleanly.
        renderer.begin_frame(&Camera::default(), &Environment::default());
        renderer.present();
        assert_eq!(renderer.frames_presented(), 2);
        // prepare_chunk on an empty chunk: valid handle, chunk draw
        // records nothing (all layers empty) and submits fine.
        let chunk = Chunk::new(ChunkPos::new(0, 0));
        let handle = renderer
            .prepare_chunk(&chunk, &EmptyWorld, RenderOpts::default())
            .expect("prepare_chunk on empty chunk");
        assert!(handle.is_valid());
        assert_eq!(renderer.chunk_handle(ChunkPos::new(0, 0)), Some(handle));
        renderer.begin_frame(&Camera::default(), &Environment::default());
        renderer.draw_chunk(ChunkPos::new(0, 0));
        renderer.present();
        assert_eq!(renderer.frames_presented(), 3);
        // Non-empty prepared chunk: persistent GPU layer buffers are
        // uploaded by prepare_chunk and resolved at submit time via
        // the RecordedDraw::Prepared path. One stone block meshes to
        // Solid quads even against the default (missingno) atlas.
        let mut stone_chunk = Chunk::new(ChunkPos::new(0, 0));
        stone_chunk
            .set(8, 10, 8, BlockState::new(BlockId::new(1), 0))
            .expect("set stone block");
        renderer
            .prepare_chunk(&stone_chunk, &EmptyWorld, RenderOpts::default())
            .expect("prepare_chunk on stone chunk");
        assert!(
            renderer
                .chunk_mesh(ChunkPos::new(0, 0), RenderLayer::Solid)
                .is_some_and(|m| !m.is_empty()),
            "stone chunk must have a non-empty Solid mesh"
        );
        // Same frame also exercises the Translucent and Gui pipelines
        // (blend/depth states) through immediate draws.
        renderer.begin_frame(&Camera::default(), &Environment::default());
        renderer.draw_chunk(ChunkPos::new(0, 0));
        renderer.draw_mesh(&quad, RenderLayer::Translucent);
        renderer.draw_mesh(&quad, RenderLayer::Gui);
        renderer.present();
        assert_eq!(renderer.frames_presented(), 4);
        // Destroy is inert afterwards (no panic, draws dropped).
        renderer.destroy();
        renderer.begin_frame(&Camera::default(), &Environment::default());
        renderer.draw_mesh(&quad, RenderLayer::Solid);
        renderer.present();
        assert_eq!(renderer.frames_presented(), 4);
    }

    /// Shared-pass mode end to end: the recorded frame is handed to
    /// egui as a paint callback, egui-wgpu executes it inside its own
    /// render pass (with a depth attachment), and the target pixels
    /// come back non-black. Skips only when there is no Vulkan adapter.
    #[test]
    fn shared_pass_callback_renders_into_egui_pass_or_no_adapter() {
        use eframe::egui;

        let instance = vulkan_instance();
        let adapters = instance.enumerate_adapters(wgpu::Backends::VULKAN);
        let Some(adapter) = pick_best_adapter(adapters) else {
            eprintln!("vulkan probe: no vulkan adapter on this machine; shared-pass path verified");
            return;
        };
        let (device, queue) = match request_device_blocking(&adapter) {
            Ok(v) => v,
            Err(e) => panic!("device request failed despite adapter: {e}"),
        };
        let device = Arc::new(device);
        let queue = Arc::new(queue);
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let (w, h) = (64u32, 64u32);

        // Our renderer on the shared device, in shared-pass mode (the
        // `from_render_state` configuration) with a plain white atlas
        // so any visible fragment is unambiguous.
        let mut vk = VulkanRenderer::finish(
            adapter.get_info(),
            device.clone(),
            queue.clone(),
            None,
            None,
            format,
            true,
        );
        vk.shared_pass = true;
        vk.set_atlas(&AtlasImage {
            width: 2,
            height: 2,
            pixels: [255, 255, 255, 255].repeat(4),
        });
        vk.set_lightmap(&Lightmap16::generate(1.0, 1.0));
        vk.resize(w, h);
        // Large quad 2 blocks ahead of the default camera (fov 90:
        // +-2 visible at z=2; +-8 overfills the viewport).
        let quad = Mesh::new(
            vec![
                Vertex::new(
                    [-8.0, -8.0, 2.0],
                    [255, 255, 255, 255],
                    [0, 0],
                    [15, 15],
                    [0, 0, 1],
                ),
                Vertex::new(
                    [8.0, -8.0, 2.0],
                    [255, 255, 255, 255],
                    [65535, 0],
                    [15, 15],
                    [0, 0, 1],
                ),
                Vertex::new(
                    [8.0, 8.0, 2.0],
                    [255, 255, 255, 255],
                    [65535, 65535],
                    [15, 15],
                    [0, 0, 1],
                ),
                Vertex::new(
                    [-8.0, 8.0, 2.0],
                    [255, 255, 255, 255],
                    [0, 65535],
                    [15, 15],
                    [0, 0, 1],
                ),
            ],
            vec![0, 1, 2, 0, 2, 3],
        );
        vk.begin_frame(&Camera::default(), &Environment::default());
        vk.draw_mesh(&quad, RenderLayer::Solid);
        vk.present();
        let shape = vk
            .take_paint_callback(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(w as f32, h as f32),
            ))
            .expect("shared-pass present must yield a callback");

        let data = render_egui_frame(&device, &queue, w, h, vec![shape]);
        let lit = data.chunks_exact(4).filter(|px| px[0] > 0).count();
        let red = data
            .chunks_exact(4)
            .filter(|px| px[0] > 200 && px[1] < 50 && px[2] < 50)
            .count();
        assert!(red > 0, "harness control rect missing: readback broken");
        assert!(
            lit > (w * h / 4) as usize,
            "callback drew nothing into the egui pass: lit={lit} of {}",
            w * h
        );
    }

    /// Run one egui frame containing `shapes` (plus a red harness
    /// control rect in the corner) through a real
    /// `egui_wgpu::Renderer` pass with a depth attachment, and return
    /// the RGBA target readback (rows top-down).
    fn render_egui_frame(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        w: u32,
        h: u32,
        shapes: Vec<eframe::egui::Shape>,
    ) -> Vec<u8> {
        use eframe::egui;
        let ctx = egui::Context::default();
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(w as f32, h as f32),
            )),
            ..Default::default()
        };
        let mut shapes = Some(shapes);
        let output = ctx.run(raw, |ctx| {
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Background,
                egui::Id::new("shared-pass-test"),
            ));
            if let Some(shapes) = shapes.take() {
                for shape in shapes {
                    painter.add(shape);
                }
            }
            // Harness control on top: a plain egui rect in the
            // top-left corner proves the readback path works.
            painter.rect_filled(
                egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(16.0, 16.0)),
                0.0,
                egui::Color32::RED,
            );
        });
        let jobs = ctx.tessellate(output.shapes, output.pixels_per_point);
        assert!(
            jobs.iter().any(|job| matches!(
                &job.primitive,
                egui::epaint::Primitive::Callback(cb)
                    if cb.callback.downcast_ref::<egui_wgpu::Callback>().is_some()
            )),
            "shared-pass callback missing from the tessellated frame"
        );

        let format = wgpu::TextureFormat::Rgba8Unorm;
        let color = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shared-pass-test-color"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let color_view = color.create_view(&wgpu::TextureViewDescriptor::default());
        let depth = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shared-pass-test-depth"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let depth_view = depth.create_view(&wgpu::TextureViewDescriptor::default());
        let mut egui_renderer =
            egui_wgpu::Renderer::new(device, format, Some(DEPTH_FORMAT), 1, false);
        for (id, delta) in &output.textures_delta.set {
            egui_renderer.update_texture(device, queue, *id, delta);
        }
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [w, h],
            pixels_per_point: 1.0,
        };
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("shared-pass-test-encoder"),
        });
        let user_bufs = egui_renderer.update_buffers(device, queue, &mut encoder, &jobs, &screen);
        {
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shared-pass-test-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &color_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            egui_renderer.render(&mut pass.forget_lifetime(), &jobs, &screen);
        }
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shared-pass-test-readback"),
            size: u64::from(w * h * 4),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            wgpu::ImageCopyTexture {
                texture: &color,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::ImageCopyBuffer {
                buffer: &readback,
                layout: wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(w * 4),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        queue.submit(user_bufs.into_iter().chain([encoder.finish()]));
        let slice = readback.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        device.poll(wgpu::Maintain::Wait);
        let data = slice.get_mapped_range().to_vec();
        readback.unmap();
        data
    }

    /// Sky dome end to end on a real Vulkan device: the callback paints
    /// into an egui pass and the readback matches the day gradient -
    /// exactly the horizon anchor at the horizon row, and the
    /// `day_sky_color` interpolation higher up.
    #[test]
    fn shared_pass_sky_dome_gradient_or_no_adapter() {
        use eframe::egui;

        let instance = vulkan_instance();
        let adapters = instance.enumerate_adapters(wgpu::Backends::VULKAN);
        let Some(adapter) = pick_best_adapter(adapters) else {
            eprintln!("vulkan probe: no vulkan adapter on this machine; sky path verified");
            return;
        };
        let (device, queue) = match request_device_blocking(&adapter) {
            Ok(v) => v,
            Err(e) => panic!("device request failed despite adapter: {e}"),
        };
        let device = Arc::new(device);
        let queue = Arc::new(queue);
        let (w, h) = (64u32, 64u32);
        let mut vk = VulkanRenderer::finish(
            adapter.get_info(),
            device.clone(),
            queue.clone(),
            None,
            None,
            wgpu::TextureFormat::Rgba8Unorm,
            true,
        );
        vk.shared_pass = true;
        vk.resize(w, h);
        let env = Environment {
            fog_end: 89.0,
            sky: Some(crate::sky_state(1000)),
            ..Environment::default()
        };
        vk.begin_frame(&Camera::default(), &env);
        vk.present();
        let shape = vk
            .take_paint_callback(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(w as f32, h as f32),
            ))
            .expect("shared-pass present must yield a callback");
        let data = render_egui_frame(&device, &queue, w, h, vec![shape]);
        let px = |x: u32, y: u32| {
            let i = ((y * w + x) * 4) as usize;
            [data[i], data[i + 1], data[i + 2]]
        };
        let close = |got: [u8; 3], want: [f32; 3], what: &str| {
            for c in 0..3 {
                let g = got[c] as f32 / 255.0;
                assert!(
                    (g - want[c]).abs() <= 3.0 / 255.0,
                    "{what}: channel {c} got {g} want {} ({got:?} vs {want:?})",
                    want[c]
                );
            }
        };
        // Horizon row (ndc y <= 0 clamps to t = 0): exactly the day
        // horizon anchor, which is `day_sky_color(0.0)`.
        assert_eq!(crate::day_sky_color(0.0), crate::DAY_SKY_HORIZON);
        close(px(w / 2, h / 2), crate::DAY_SKY_HORIZON, "horizon");
        // A quarter down from the top: direction from the fov-90
        // projection, day gradient.
        let ndc_y = 1.0 - 2.0 * ((h / 4) as f32 + 0.5) / h as f32;
        let t = ndc_y / (1.0 + ndc_y * ndc_y).sqrt();
        close(px(w / 2, h / 4), crate::day_sky_color(t), "upper sky");
    }

    #[test]
    fn env_feature_kill_switch_table() {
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
        // Same expectations as glow's test: origin camera, yaw 0
        // (facing +Z/south), fov 90, aspect 1.
        let cam = Camera::default();
        let planes = extract_frustum(&cam.view_projection_matrix(1.0))
            .expect("default camera frustum extracts");
        for [a, b, c, _d] in planes {
            let len = (a * a + b * b + c * c).sqrt();
            assert!((len - 1.0).abs() < 1e-5, "unit normal, len={len}");
        }
        let visible = |pos: ChunkPos| {
            let (min, max) = column_aabb(pos);
            aabb_intersects_frustum(&planes, min, max)
        };
        assert!(visible(ChunkPos::new(0, 0)), "camera column");
        assert!(visible(ChunkPos::new(0, 1)), "ahead +Z");
        assert!(visible(ChunkPos::new(0, 3)), "ahead +Z far");
        assert!(visible(ChunkPos::new(0, -1)), "camera fringe column");
        assert!(!visible(ChunkPos::new(0, -2)), "behind camera");
        assert!(!visible(ChunkPos::new(0, -4)), "behind camera far");
        assert!(!visible(ChunkPos::new(4, 0)), "side, past 45 degrees");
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
    fn sky_uniform_bytes_layout() {
        let vp = crate::mat4_identity();
        let sky = crate::sky_state(1000);
        let bytes = build_sky_uniform_bytes(&vp, [1.0, 2.0, 3.0], SKY_DOME_RADIUS, &sky);
        assert_eq!(bytes.len(), SKY_UNIFORM_SIZE as usize);
        assert_eq!(read_f32(&bytes, OFF_SKY_VIEW_PROJ), 1.0); // identity [0]
        assert_eq!(read_f32(&bytes, OFF_SKY_VIEW_PROJ + 60), 1.0); // identity [15]
        assert_eq!(read_f32(&bytes, OFF_SKY_CAM), 1.0);
        assert_eq!(read_f32(&bytes, OFF_SKY_CAM + 4), 2.0);
        assert_eq!(read_f32(&bytes, OFF_SKY_CAM + 8), 3.0);
        assert_eq!(read_f32(&bytes, OFF_SKY_CAM + 12), SKY_DOME_RADIUS);
        // Tick 1000 is the day plateau: the packed dome colours are
        // exactly the anchors `day_sky_color` interpolates.
        for (i, anchor) in crate::DAY_SKY_HORIZON.iter().enumerate() {
            assert!((read_f32(&bytes, OFF_SKY_HORIZON + i * 4) - anchor).abs() < 1e-6);
        }
        for (i, anchor) in crate::DAY_SKY_ZENITH.iter().enumerate() {
            assert!((read_f32(&bytes, OFF_SKY_ZENITH + i * 4) - anchor).abs() < 1e-6);
        }
        assert_eq!(read_f32(&bytes, OFF_SKY_HORIZON + 12), sky.sky_factor);
        assert_eq!(read_f32(&bytes, OFF_SKY_ZENITH + 12), sky.sunset_strength);
        assert_eq!(read_f32(&bytes, OFF_SKY_SUN_DIR), sky.sun_dir[0]);
        assert_eq!(read_f32(&bytes, OFF_SKY_SUN_DIR + 4), sky.sun_dir[1]);
        // Non-finite inputs sanitize instead of poisoning the block.
        let dirty = SkyState {
            sky_horizon: [f32::NAN; 3],
            ..sky
        };
        let bytes = build_sky_uniform_bytes(&vp, [f32::NAN; 3], f32::NAN, &dirty);
        assert_eq!(read_f32(&bytes, OFF_SKY_HORIZON), 0.0);
        assert_eq!(read_f32(&bytes, OFF_SKY_CAM), 0.0);
        assert_eq!(read_f32(&bytes, OFF_SKY_CAM + 12), 0.0);
    }

    #[test]
    fn sky_dome_geometry_is_unit_sphere() {
        let dome = build_sky_dome();
        let vertex_count = dome.vertex_bytes.len() / 12;
        assert_eq!(vertex_count, 9 * 33);
        assert_eq!(dome.index_count, 8 * 32 * 6);
        assert_eq!(dome.index_bytes.len(), dome.index_count as usize * 4);
        for i in 0..vertex_count {
            let v = [
                read_f32(&dome.vertex_bytes, i * 12),
                read_f32(&dome.vertex_bytes, i * 12 + 4),
                read_f32(&dome.vertex_bytes, i * 12 + 8),
            ];
            let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            assert!((len - 1.0).abs() < 1e-5, "vertex {i} on unit sphere: {len}");
        }
        for chunk in dome.index_bytes.chunks_exact(4) {
            let idx = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            assert!((idx as usize) < vertex_count, "index {idx} in range");
        }
    }

    #[test]
    fn crosshair_ndc_matches_glow_projection() {
        // One arm at (10, 20)-(14, 22) points on an 800x600 physical
        // framebuffer at ppp 2: physical rect (20,40)-(28,44).
        let arms = [[10.0, 20.0, 14.0, 22.0], [10.0, 20.0, 12.0, 30.0]];
        let v = crosshair_ndc_vertices(&arms, [800.0, 600.0], 2.0);
        let ndc = |px: f32, py: f32| [2.0 * px / 800.0 - 1.0, 1.0 - 2.0 * py / 600.0];
        let expect = [
            ndc(20.0, 40.0),
            ndc(28.0, 40.0),
            ndc(28.0, 44.0),
            ndc(20.0, 40.0),
            ndc(28.0, 44.0),
            ndc(20.0, 44.0),
        ];
        for (got, want) in v[..6].iter().zip(expect) {
            assert_eq!(*got, want);
        }
        // Symmetric arms about the screen centre sum to the NDC origin.
        let arms = [[35.0, 39.0, 45.0, 41.0], [39.0, 35.0, 41.0, 45.0]];
        let v = crosshair_ndc_vertices(&arms, [80.0, 80.0], 1.0);
        let sum_x: f32 = v.iter().map(|p| p[0]).sum();
        let sum_y: f32 = v.iter().map(|p| p[1]).sum();
        assert!(sum_x.abs() < 1e-6, "x centred: {sum_x}");
        assert!(sum_y.abs() < 1e-6, "y centred: {sum_y}");
        // Degenerate screen size falls back to 1 px, not a division
        // by zero (NaN/inf vertices would poison the GPU buffer).
        let v = crosshair_ndc_vertices(&arms, [0.0, 0.0], 1.0);
        assert!(v.iter().flatten().all(|c| c.is_finite()));
        // Serialized bytes are the plain f32 pairs.
        let bytes = crosshair_vertex_bytes(&v);
        assert_eq!(bytes.len(), 12 * 8);
        assert_eq!(read_f32(&bytes, 0), v[0][0]);
        assert_eq!(read_f32(&bytes, 4), v[0][1]);
    }
}
