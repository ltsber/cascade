//! Renderer facade (frozen trait) + glow backend.
//!
//! The [`Renderer`] trait in this module is deliberately glow-free: no
//! `glow`, `eframe`, or GL types appear in any trait signature, so the
//! game/mesher crates can depend on this crate's types without pulling a
//! GL context. The single glow-aware backend is [`GlowRenderer`] in
//! [`glow_renderer`], which owns an `Arc<glow::Context>` (obtained from
//! eframe's `CreationContext`, see [`GlowRenderer::new_from_eframe`]).
//!
//! Ownership splits (frozen here just enough for parallel development):
//! - atlas stitching (producing an [`AtlasImage`] pixel buffer) is owned
//!   by `atlas.rs` — this crate only consumes pixels;
//! - chunk meshing ([`mesher::mesh_chunk`]) is owned by `mesher.rs`,
//!   returning per-layer `MeshedChunk` buckets; the glow
//!   backend feeds it a stored [`atlas::AtlasIndex`] (set via
//!   `GlowRenderer::set_atlas_index`) because the frozen
//!   `prepare_chunk` signature has no atlas parameter;
//! - this file owns the trait + shared value types + camera math +
//!   the parametric lightmap generator and the day sky/fog helpers.
//!
//! Coordinate conventions (v1, frozen for consumers of this crate):
//! - World space is Minecraft space: X east, Y up, Z south, right-handed.
//! - [`Mesh`] vertices are in *world* space (chunk-relative offsetting is
//!   a later optimisation; the glow backend draws immediate-mode style).
//! - [`Camera::yaw`]/[`Camera::pitch`] are *degrees* in Minecraft
//!   convention: yaw 0 faces south (+Z), 90 faces west (-X), 180 north,
//!   -90/270 east; pitch +90 looks straight down, -90 straight up.
//!   [`Camera::fov`] is the *vertical* field of view in degrees.
//! - [`AtlasImage::pixels`] are RGBA8, row-major, first row is the TOP
//!   row of the image. UV `v` follows OpenGL convention after the glow
//!   backend's vertical flip on upload: v=1 is the top of a sprite, so
//!   the mesher must emit sprite UVs accordingly.
//! - [`Vertex::light`] is `[block_light, sky_light]`, each 0..=15.
//!   [`Lightmap16`] texel `(block, sky)` lives at texel index
//!   `sky*16 + block`; texel row 0 (sky=0) is uploaded first (GL v=0).

pub mod atlas;
pub mod backend;
pub mod block_models;
pub mod glow_renderer;
pub mod mesh_workers;
pub mod mesher;
pub mod model;
pub mod model_cow_chicken;
pub mod model_horse_wolf_ocelot;
pub mod model_mooshroom;
pub mod model_pig_sheep;
pub mod model_rabbit_squid_bat;

#[cfg(feature = "vulkan")]
pub mod vulkan_renderer;

pub use backend::{
    plan_create, select_renderer, select_renderer_from_env, BackendRenderer, CreatePlan,
    RendererKind, RendererSelection, SelectionSource,
};
pub use glow_renderer::GlowRenderer;
pub use mc189_core::ChunkPos;
pub use mc189_world::{Chunk, WorldAccess};
pub use mesh_workers::{
    default_worker_count, optimal_worker_count, GenerationToken, JobId, MeshContext, MeshJobKey,
    MeshWorkerPool, PoolStats,
};
#[cfg(feature = "vulkan")]
pub use vulkan_renderer::VulkanRenderer;

use std::fmt;

/// Opaque handle returned by [`Renderer::prepare_chunk`].
///
/// Handles are allocated by the backend implementation (monotonically
/// increasing per renderer instance, 0 reserved as [`Self::INVALID`]).
/// Callers must not interpret the numeric id beyond identity/equality;
/// a handle for a chunk position is superseded when the same chunk is
/// re-prepared, and becomes meaningless after
/// [`Renderer::remove_chunk`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ChunkMeshHandle(u64);

impl ChunkMeshHandle {
    pub const INVALID: Self = Self(0);

    #[inline]
    pub const fn new(id: u64) -> Self {
        Self(id)
    }

    #[inline]
    pub const fn id(self) -> u64 {
        self.0
    }

    #[inline]
    pub const fn is_valid(self) -> bool {
        self.0 != 0
    }
}

/// Errors returned by renderer construction / chunk preparation.
///
/// Texture uploads (`set_atlas`/`set_lightmap`) cannot fail through the
/// frozen trait (they return `()`), so invalid inputs there are ignored
/// by implementations, keeping the previously uploaded texture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderError {
    /// Vertex/fragment shader failed to compile; payload is the GL info log.
    ShaderCompile(String),
    /// Shader program failed to link; payload is the GL info log.
    ShaderLink(String),
    /// A glow call that returns `Result<_, String>` failed.
    Gl(String),
    /// `new_from_eframe` was called but the eframe app was not created
    /// with the glow renderer (`cc.gl` was `None`).
    NoGlContext,
    /// Atlas pixel buffer does not match `width * height * 4` (RGBA8),
    /// or a dimension is zero.
    InvalidAtlas {
        width: u32,
        height: u32,
        expected: usize,
        actual: usize,
    },
    /// Vulkan was requested but no usable Vulkan adapter exists on
    /// this machine (no Vulkan ICD/driver, or none compatible with
    /// the target surface). Hosts should fall back to the glow
    /// backend instead of treating this as fatal.
    NoVulkanAdapter,
    /// A wgpu/Vulkan construction step failed (instance, adapter
    /// probe, device request, surface configuration); payload is a
    /// human-readable description of the failing step.
    Vulkan(String),
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RenderError::ShaderCompile(log) => write!(f, "shader compile failed: {log}"),
            RenderError::ShaderLink(log) => write!(f, "shader link failed: {log}"),
            RenderError::Gl(msg) => write!(f, "glow error: {msg}"),
            RenderError::NoGlContext => {
                write!(f, "no glow context (eframe app not using Renderer::Glow?)")
            }
            RenderError::InvalidAtlas {
                width,
                height,
                expected,
                actual,
            } => write!(
                f,
                "invalid atlas {width}x{height}: expected {expected} RGBA bytes, got {actual}"
            ),
            RenderError::NoVulkanAdapter => {
                write!(f, "no usable vulkan adapter on this machine")
            }
            RenderError::Vulkan(msg) => write!(f, "vulkan backend error: {msg}"),
        }
    }
}

impl std::error::Error for RenderError {}

/// An RGBA8 atlas pixel buffer. Stitching (which sprite goes where) is
/// owned by the atlas module; the renderer-facing contract
/// is pixels only. Row-major, first row = top of image (see crate docs).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AtlasImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl AtlasImage {
    /// Validate dimensions/pixel count for an RGBA8 upload.
    pub fn validate(&self) -> Result<(), RenderError> {
        let expected = (self.width as usize)
            .checked_mul(self.height as usize)
            .and_then(|n| n.checked_mul(4))
            .unwrap_or(usize::MAX);
        if self.width == 0 || self.height == 0 || self.pixels.len() != expected {
            return Err(RenderError::InvalidAtlas {
                width: self.width,
                height: self.height,
                expected,
                actual: self.pixels.len(),
            });
        }
        Ok(())
    }

    #[inline]
    pub fn is_valid(&self) -> bool {
        self.validate().is_ok()
    }
}

/// 16x16 lightmap texture: texel `(block, sky)` at index `sky*16+block`,
/// RGBA8. Sampled with light coordinates `(block/15, sky/15)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lightmap16 {
    pub texels: [u8; 16 * 16 * 4],
}

impl Lightmap16 {
    /// Texel for `(block_light, sky_light)`, each clamped into 0..=15
    /// by masking (callers pass nibble values; masking is defensive).
    #[inline]
    pub fn texel(&self, block: u8, sky: u8) -> [u8; 4] {
        let i = ((sky & 15) as usize * 16 + (block & 15) as usize) * 4;
        [
            self.texels[i],
            self.texels[i + 1],
            self.texels[i + 2],
            self.texels[i + 3],
        ]
    }

    /// Lightmap built from the vanilla per-level brightness curve,
    /// a screen blend of the sky and block terms, and the display
    /// gamma for the brightness setting. Monotonic in both light
    /// levels and in both parameters, with exact endpoints:
    /// - texel(0,0) is always pure black (0,0,0,255);
    /// - texel(15,15) at `sky_brightness=1` is pure white
    ///   (255,255,255,255) at any brightness setting.
    ///
    /// Formula (all terms in 0..=1):
    /// - per-level curve: [`light_brightness`]
    ///   `(L/15) / ((1-L/15)*3 + 1)` (vanilla light table, ambient 0)
    /// - sky term: `light_brightness(sky) * clamp01(sky_brightness)`
    ///   (`sky_brightness` carries the sun factor: 1 at day)
    /// - block term: `light_brightness(block)`
    /// - combined: screen blend `1-(1-block)(1-sky)`
    /// - gamma: vanilla 1.8.9 gamma lift
    ///   `mix(combined, 1-(1-combined)^4, clamp01(brightness_option))`,
    ///   where `brightness_option` is the settings brightness
    ///   (0 = Moody … 1 = Bright; 0 passes the table through
    ///   unchanged). Endpoints 0 and 1 are gamma-invariant.
    ///
    /// NaN inputs sanitize to 0.0; infinities clamp to the range.
    /// Alpha is always 255. Simplifications vs vanilla
    /// `EntityRenderer.updateLightmap`: the sky and block terms are
    /// screen-blended instead of summed with the warm block-light
    /// RGB curves, and torch flicker, sunset tint, night-vision and
    /// dimension overrides are not modelled: texels are neutral grey.
    pub fn generate(sky_brightness: f32, brightness_option: f32) -> Self {
        fn clamp01(x: f32) -> f32 {
            if x.is_nan() {
                0.0
            } else {
                x.clamp(0.0, 1.0)
            }
        }
        let sky_b = clamp01(sky_brightness);
        let bright = clamp01(brightness_option);
        let mut texels = [0u8; 16 * 16 * 4];
        for sky in 0..16u8 {
            for block in 0..16u8 {
                let block_c = light_brightness(block);
                let sky_c = light_brightness(sky) * sky_b;
                let combined = 1.0 - (1.0 - block_c) * (1.0 - sky_c);
                // Vanilla gamma curve: 1-(1-x)^4, blended by the
                // brightness slider value.
                let inv = 1.0 - combined;
                let lifted = 1.0 - inv * inv * inv * inv;
                let lit = (combined * (1.0 - bright) + lifted * bright).clamp(0.0, 1.0);
                let v = (lit * 255.0).round() as u8;
                let i = (sky as usize * 16 + block as usize) * 4;
                texels[i] = v;
                texels[i + 1] = v;
                texels[i + 2] = v;
                texels[i + 3] = 255;
            }
        }
        Self { texels }
    }
}

/// Vanilla per-level brightness curve (light table with ambient 0):
/// `(L/15) / ((1 - L/15) * 3 + 1)` for a light level `L` in 0..=15
/// (levels above 15 clamp). 0 at level 0, 1 at level 15, strictly
/// increasing between (12 -> 0.5, 7 -> ~0.1795, 1 -> ~0.0175).
fn light_brightness(level: u8) -> f32 {
    let x = level.min(15) as f32 / 15.0;
    x / ((1.0 - x) * 3.0 + 1.0)
}

/// Vanilla graphics mode toggle (affects mipmap use / transparency
/// handling in the mesher and backend; see [`RenderLayer`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GraphicsMode {
    Fast,
    #[default]
    Fancy,
}

/// Options fed to the mesher per chunk preparation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderOpts {
    pub graphics: GraphicsMode,
    pub smooth_lighting: bool,
    pub mipmap_levels: u8,
}

impl Default for RenderOpts {
    fn default() -> Self {
        Self {
            graphics: GraphicsMode::Fancy,
            smooth_lighting: true,
            mipmap_levels: 4,
        }
    }
}

/// Draw layer. Declaration order is the intended painter's order for a
/// frame: opaque layers first, translucent/entity/gui last.
///
/// Backend state mapping (glow v1; `alpha_test` is the fragment
/// discard threshold compared against `tex.a * vcolor.a`):
/// min filtering is by *texture*, not layer: the block
/// atlas is uploaded `LINEAR_MIPMAP_LINEAR` with generated mipmaps
/// and sampled mipped on every block layer; the entity atlas is
/// `NEAREST` with no mipmaps whenever bound (see `Entity` below).
/// Layers differ only in the state listed here:
/// - `Solid`: depth test on, no blend, alpha_test 0.0
/// - `CutoutMipped`: depth on, no blend, alpha_test 0.5 (historical
///   name; the block atlas is mipped-filtered for all block layers)
/// - `Cutout`: depth on, no blend, alpha_test 0.5
/// - `Translucent`: depth on, blend SRC_ALPHA/ONE_MINUS_SRC_ALPHA,
///   alpha_test 0.01, depth writes off
/// - `Entity`: depth on, no blend, alpha_test 0.5 (entities use cutout
///   sprites in vanilla); backends that support
///   [`Renderer::set_entity_atlas`] bind the entity atlas on TEXTURE0
///   for this layer (NEAREST, no mipmaps), falling back to the block
///   atlas when no entity atlas has been set
/// - `Gui`: depth test off, blend on, alpha_test 0.0, drawn with the
///   current camera (callers wanting screen-space GUI must pass an
///   orthographic-equivalent camera — v1 stub limitation)
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum RenderLayer {
    #[default]
    Solid,
    CutoutMipped,
    Cutout,
    Translucent,
    Entity,
    Gui,
}

/// One interleaved vertex, exactly 32 bytes (frozen stride).
///
/// Field offsets (repr(C) order): pos 0..12, color 12..16, uv 16..20,
/// light 20..22, normal 22..25, pad 25, tail padding 26..32.
/// The declared fields sum to 26 bytes, so `align(8)` is used to round
/// the size up to the frozen 32-byte stride; the tail padding bytes are
/// never read by shaders. The glow backend serializes vertices
/// field-by-field into zero-filled 32-byte records, so tail bytes are
/// deterministic (zero) on upload regardless of padding garbage.
///
/// - `color`: RGBA8 vertex colour (usually white; biome tint / face
///   shading multipliers baked by the mesher, vanilla-style).
/// - `uv`: atlas UVs as u16 normalized 0..=65535 -> 0.0..=1.0.
/// - `light`: `[block_light, sky_light]`, each 0..=15 (raw nibble).
/// - `normal`: signed unit-ish direction components (i8, normalized
///   -128..127 -> -1..1); reserved — lighting is baked into
///   color/light in v1, the glow shader does not consume normals.
#[repr(C, align(8))]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub color: [u8; 4],
    pub uv: [u16; 2],
    pub light: [u8; 2],
    pub normal: [i8; 3],
    pub pad: u8,
}

// Frozen 32-byte stride (compile-time proof; also asserted in tests).
const _: () = assert!(core::mem::size_of::<Vertex>() == 32);

impl Vertex {
    /// Construct with `pad` zeroed (tail padding is implicit).
    #[inline]
    pub const fn new(
        pos: [f32; 3],
        color: [u8; 4],
        uv: [u16; 2],
        light: [u8; 2],
        normal: [i8; 3],
    ) -> Self {
        Self {
            pos,
            color,
            uv,
            light,
            normal,
            pad: 0,
        }
    }
}

/// An indexed triangle mesh. Vertices are world-space (see crate docs).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

impl Mesh {
    #[inline]
    pub fn new(vertices: Vec<Vertex>, indices: Vec<u32>) -> Self {
        Self { vertices, indices }
    }

    #[inline]
    pub fn empty() -> Self {
        Self::default()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.vertices.is_empty() || self.indices.is_empty()
    }
}

/// Camera in Minecraft convention (see crate docs): position in world
/// coordinates (f64 for far-from-origin precision), yaw/pitch/fov in
/// degrees as `f32`. Matrices are computed in `f32`, so positions far
/// from the origin lose sub-block precision in the view matrix — a
/// documented v1 limitation (camera-relative rendering comes later).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub pos: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub fov: f32,
}

impl Camera {
    /// Near plane for [`Camera::projection_matrix`] (v1 constant).
    /// Stays 0.1: replication of `hand_pose`
    /// shows the swing-peak held item reaches ≈0.06 min-forward
    /// (≈0.26 for the arm), so raising NEAR to 0.2–0.3 would clip
    /// the hand; the depth-precision win comes from `FAR` instead.
    pub const NEAR: f32 = 0.1;
    /// Far plane for [`Camera::projection_matrix`] (v1 constant).
    /// 400.0 (was 1000.0) for depth precision.
    /// Coupling: raising `MAX_STREAM_RADIUS` (play.rs, currently 6)
    /// must revisit this value — 400 > worst r6 in-frustum ≈245.
    pub const FAR: f32 = 400.0;

    /// Unit forward vector in Minecraft convention:
    /// `(-sin(yaw)cos(pitch), -sin(pitch), cos(yaw)cos(pitch))`
    /// with yaw/pitch converted from degrees to radians. Non-finite
    /// angles sanitize to 0 degrees.
    pub fn forward(&self) -> [f32; 3] {
        let yaw = sanitize_deg(self.yaw).to_radians();
        let pitch = sanitize_deg(self.pitch).to_radians();
        let (sy, cy) = yaw.sin_cos();
        let (sp, cp) = pitch.sin_cos();
        [-sy * cp, -sp, cy * cp]
    }

    /// Orthonormal camera basis `(right, up, backward)` where
    /// `backward = -forward`. Right is derived from the horizontal
    /// forward so pitch = ±90 (looking straight up/down) stays
    /// well-defined: right = `(-cos(yaw), 0, -sin(yaw))`.
    fn basis(&self) -> ([f32; 3], [f32; 3], [f32; 3]) {
        let yaw = sanitize_deg(self.yaw).to_radians();
        let (sy, cy) = yaw.sin_cos();
        let fwd = self.forward();
        let right = [-cy, 0.0, -sy];
        let backward = [-fwd[0], -fwd[1], -fwd[2]];
        let up = cross3(backward, right);
        (right, up, backward)
    }

    /// View matrix (world -> view), column-major `[f32; 16]` suitable
    /// for `uniform_matrix_4_f32_slice(.., false, &m)` as-is.
    /// Rows: right / up / backward basis with `-dot(basis, pos)` in the
    /// translation column; view space looks down -Z.
    pub fn view_matrix(&self) -> [f32; 16] {
        let (right, up, backward) = self.basis();
        let p = [
            finite_or(self.pos[0], 0.0),
            finite_or(self.pos[1], 0.0),
            finite_or(self.pos[2], 0.0),
        ];
        let mut m = mat4_identity();
        // Column-major: m[col*4+row]; row 0 = right basis, etc.
        m[0] = right[0];
        m[1] = up[0];
        m[2] = backward[0];
        m[4] = right[1];
        m[5] = up[1];
        m[6] = backward[1];
        m[8] = right[2];
        m[9] = up[2];
        m[10] = backward[2];
        m[12] = -(right[0] * p[0] + right[1] * p[1] + right[2] * p[2]);
        m[13] = -(up[0] * p[0] + up[1] * p[1] + up[2] * p[2]);
        m[14] = -(backward[0] * p[0] + backward[1] * p[1] + backward[2] * p[2]);
        m
    }

    /// Perspective projection matrix, column-major `[f32; 16]`.
    /// Standard OpenGL clip space (z in -1..=1). `aspect` is width /
    /// height; non-finite or <= 0 aspect sanitizes to 1.0. `fov` is
    /// vertical, degrees, clamped to 1..=179 (non-finite -> 90).
    /// Near/far are [`Camera::NEAR`]/[`Camera::FAR`].
    pub fn projection_matrix(&self, aspect: f32) -> [f32; 16] {
        let aspect = if aspect.is_finite() && aspect > 0.0 {
            aspect
        } else {
            1.0
        };
        let fov_deg = sanitize_deg(self.fov).clamp(1.0, 179.0);
        // sanitize_deg maps non-finite to 0; fov 0 would clamp to 1, so
        // special-case: a non-finite fov means "unspecified" -> 90.
        let fov_deg = if self.fov.is_finite() { fov_deg } else { 90.0 };
        let f = 1.0 / (fov_deg * 0.5).to_radians().tan();
        let (near, far) = (Self::NEAR, Self::FAR);
        let mut m = [0.0f32; 16];
        m[0] = f / aspect;
        m[5] = f;
        m[10] = (far + near) / (near - far);
        m[11] = -1.0;
        m[14] = 2.0 * far * near / (near - far);
        m
    }

    /// `projection * view` (apply view first), column-major.
    pub fn view_projection_matrix(&self, aspect: f32) -> [f32; 16] {
        mat4_mul(&self.projection_matrix(aspect), &self.view_matrix())
    }
}

impl Default for Camera {
    /// Origin, yaw 0 (facing south/+Z), pitch 0, fov 90.
    fn default() -> Self {
        Self {
            pos: [0.0, 0.0, 0.0],
            yaw: 0.0,
            pitch: 0.0,
            fov: 90.0,
        }
    }
}

/// Per-frame environment fed to [`Renderer::begin_frame`].
///
/// `fog_color` doubles as the clear colour. Fog is linear between
/// `fog_start` and `fog_end` world units from the camera; the glow
/// backend clamps the factor, so `fog_end <= fog_start` collapses to a
/// step at `fog_start` and `fog_end = INFINITY` disables fog.
/// `sky_brightness` is informational for backends that regenerate the
/// lightmap per frame (the glow backend does not; callers pass a fresh
/// [`Lightmap16`] via `set_lightmap` when it changes).
///
/// Day scenes: callers that want the standard day fog/sky pass
/// [`Environment::day`] with their render distance. The glow backend
/// additionally derives the day fog range from any finite
/// `fog_end` (see [`day_fog_range_for_end`]) and draws its sky dome
/// whenever fog is enabled, so a legacy hard-coded `fog_end` still
/// renders with the day range and colours; `fog_end = INFINITY`
/// keeps the caller's values untouched and draws no dome.
///
/// Time-of-day scenes: callers that want the sky/fog driven by the
/// world tick pass [`Environment::at_world_time`], which carries a
/// [`SkyState`] in `sky`. When `sky` is `Some`, the glow backend
/// keeps the caller's `fog_color` (already the time colour) and
/// draws the dome gradient, sunset glow, sun, moon and stars from
/// the state; when it is `None`, the legacy day derivation above
/// applies unchanged.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Environment {
    pub fog_color: [f32; 3],
    pub fog_start: f32,
    pub fog_end: f32,
    pub sky_brightness: f32,
    /// Time-of-day state for this frame (see [`sky_state`]), or
    /// `None` for the legacy fixed-day behaviour.
    pub sky: Option<SkyState>,
}

impl Default for Environment {
    /// Black clear colour, fog disabled (`fog_end = INFINITY`),
    /// `sky_brightness = 1`, no time-of-day state. Callers override
    /// every field they rely on.
    fn default() -> Self {
        Self {
            fog_color: [0.0, 0.0, 0.0],
            fog_start: 0.0,
            fog_end: f32::INFINITY,
            sky_brightness: 1.0,
            sky: None,
        }
    }
}

/// Day fog colour (#B2CDFF), also the colour fully-fogged terrain
/// melts into at the horizon.
pub const DAY_FOG_COLOR: [f32; 3] = [178.0 / 255.0, 205.0 / 255.0, 1.0];

/// Day sky colour at the horizon (#B1CEFF; one count off
/// [`DAY_FOG_COLOR`] per channel, rounding-level).
pub const DAY_SKY_HORIZON: [f32; 3] = [177.0 / 255.0, 206.0 / 255.0, 1.0];

/// Day sky colour at the zenith (#78A6FF).
pub const DAY_SKY_ZENITH: [f32; 3] = [120.0 / 255.0, 166.0 / 255.0, 1.0];

/// Width (world units) of the day fog ramp.
pub const DAY_FOG_WIDTH: f32 = 20.0;

/// Day fog `(start, end)` in world units for a render distance in
/// chunks: `end = (rd - 1) * 16 + 9`, `start = end - DAY_FOG_WIDTH`
/// clamped at 0. Anchors: RD 6 -> (69, 89), RD 12 -> (165, 185),
/// RD 2 -> (5, 25), RD 1 -> (0, 9). `rd = 0` clamps to 1.
pub fn fog_range_for_render_distance(render_distance_chunks: u32) -> (f32, f32) {
    let rd = render_distance_chunks.max(1);
    let end = (rd - 1) as f32 * 16.0 + 9.0;
    let start = (end - DAY_FOG_WIDTH).max(0.0);
    (start, end)
}

/// Day fog range for a caller-supplied finite `fog_end` anchor: the
/// render distance is recovered by inverting
/// [`fog_range_for_render_distance`] (rounded), so the result passes
/// through unchanged when the caller already used that formula
/// (e.g. end 89 or 90 both give the RD 6 range (69, 89)). Returns
/// `None` for non-finite or non-positive ends, signalling "fog
/// disabled / caller range as-is".
pub fn day_fog_range_for_end(fog_end: f32) -> Option<(f32, f32)> {
    if !fog_end.is_finite() || fog_end <= 0.0 {
        return None;
    }
    let rd = (((fog_end - 9.0) / 16.0).round().max(0.0) as u32).saturating_add(1);
    Some(fog_range_for_render_distance(rd))
}

/// Day sky colour for a view ray with the given sine of elevation
/// (`sin_elevation` in -1..=1; NaN reads as 0): horizon colour at or
/// below the horizon, zenith at the top, linear in between. At
/// +17 degrees (sin ~0.292) this gives ~(160, 194, 255).
pub fn day_sky_color(sin_elevation: f32) -> [f32; 3] {
    let t = if sin_elevation.is_nan() {
        0.0
    } else {
        sin_elevation.clamp(0.0, 1.0)
    };
    [
        DAY_SKY_HORIZON[0] + (DAY_SKY_ZENITH[0] - DAY_SKY_HORIZON[0]) * t,
        DAY_SKY_HORIZON[1] + (DAY_SKY_ZENITH[1] - DAY_SKY_HORIZON[1]) * t,
        DAY_SKY_HORIZON[2] + (DAY_SKY_ZENITH[2] - DAY_SKY_HORIZON[2]) * t,
    ]
}

// ---------------------------------------------------------------------------
// Time of day (vanilla 1.8.9 WorldProvider / World formulas)
// ---------------------------------------------------------------------------

/// Ticks per full day cycle (24000 ticks = 20 minutes at 20 Hz).
pub const DAY_TICKS: u64 = 24000;

/// Night fog colour from the vanilla provider formula at factor 0:
/// `(192, 216, 255) * (0.06, 0.06, 0.09)` (~ `(12, 13, 23)`).
const NIGHT_FOG_COLOR: [f32; 3] = [192.0 / 255.0 * 0.06, 216.0 / 255.0 * 0.06, 0.09];

/// Complete time-of-day state for one world tick (vanilla 1.8.9
/// formulas; see each field's fn). Colours are linear 0..=1 RGB.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkyState {
    /// Celestial angle in `[0, 1)` (0 = noon at tick 6000).
    pub angle: f32,
    /// Unit direction toward the sun (east-up-west plane, `z = 0`):
    /// sunrise `(1, 0, 0)`-ish, noon `(0, 1, 0)`, sunset `(-1, 0, 0)`.
    pub sun_dir: [f32; 3],
    /// Vanilla sun brightness 0.2..=1.0 (lightmap sky factor input).
    pub sun_brightness: f32,
    /// Vanilla star brightness 0..=0.5 (0 by day, 0.5 at midnight).
    pub star_brightness: f32,
    /// Shared day factor `clamp(cos(2*pi*angle)*2 + 0.5, 0, 1)`.
    pub sky_factor: f32,
    /// Effective fog colour for the tick (day anchor preserved).
    pub fog_color: [f32; 3],
    /// Sky colour at/below the horizon for the tick.
    pub sky_horizon: [f32; 3],
    /// Sky colour at the zenith for the tick.
    pub sky_zenith: [f32; 3],
    /// Sunrise/sunset tint RGB (meaningful only with `sunset_strength`).
    pub sunset_color: [f32; 3],
    /// Sunrise/sunset tint strength 0..=1 (0 outside the dawn/dusk band).
    pub sunset_strength: f32,
    /// Moon phase 0..=7 for the tick.
    pub moon_phase: u32,
    /// Illumination factor for `moon_phase` (0 = new .. 1 = full).
    pub moon_factor: f32,
}

fn wrap01(x: f32) -> f32 {
    if x.is_finite() {
        x.rem_euclid(1.0)
    } else {
        0.0
    }
}

fn cos_of_angle(angle: f32) -> f32 {
    (wrap01(angle) * std::f32::consts::TAU).cos()
}

/// Vanilla `calculateCelestialAngle` for a world tick:
/// `f = (t % 24000)/24000 - 0.25` wrapped to `[0, 1)`, then blended
/// toward `f1 = 1 - (cos(f*pi) + 1)/2` by a third. Anchors: tick
/// 6000 -> 0 (noon), 12000 -> ~0.2155 (sunset), 18000 -> 0.5
/// (midnight), 0 -> ~0.7845 (sunrise), 1000 -> ~0.82667 (morning,
/// sun elevation ~27.6 degrees).
pub fn celestial_angle(world_time: u64) -> f32 {
    let f = (((world_time % DAY_TICKS) as f32) / DAY_TICKS as f32 - 0.25).rem_euclid(1.0);
    let f1 = 1.0 - ((f * std::f32::consts::PI).cos() + 1.0) / 2.0;
    f + (f1 - f) / 3.0
}

/// Unit direction toward the sun for a celestial angle: the sun
/// travels the east-up-west plane (`z = 0`), east at sunrise, to
/// the zenith at noon (angle 0), west at sunset, and below the
/// horizon at night (moon is the opposite direction). Non-finite
/// angles sanitize to 0 (noon).
pub fn sun_direction(angle: f32) -> [f32; 3] {
    let phi = wrap01(angle) * std::f32::consts::TAU;
    let (sin_phi, cos_phi) = phi.sin_cos();
    [-sin_phi, cos_phi, 0.0]
}

/// Vanilla `getSunBrightness`: `1 - clamp(1 - (2*cos + 0.2))`
/// scaled to 0.2..=1.0. Plateau 1.0 while `cos >= 0.4` (the whole
/// morning anchor at tick 1000 included), floor 0.2 at midnight.
pub fn sun_brightness(angle: f32) -> f32 {
    let cos = cos_of_angle(angle);
    let f1 = (1.0 - (cos * 2.0 + 0.2)).clamp(0.0, 1.0);
    (1.0 - f1) * 0.8 + 0.2
}

/// Vanilla `getStarBrightness`: `clamp(1 - (2*cos + 0.25))^2 * 0.5`.
/// 0 by day, 0.5 at midnight.
pub fn star_brightness(angle: f32) -> f32 {
    let cos = cos_of_angle(angle);
    let f1 = (1.0 - (cos * 2.0 + 0.25)).clamp(0.0, 1.0);
    f1 * f1 * 0.5
}

/// Shared day factor `clamp(cos(2*pi*angle)*2 + 0.5, 0, 1)`: 1 on
/// the day plateau, 0 at midnight, ~0.93 at ticks 0 and 12000.
pub fn sky_day_factor(angle: f32) -> f32 {
    (cos_of_angle(angle) * 2.0 + 0.5).clamp(0.0, 1.0)
}

/// Effective fog colour for a celestial angle. The vanilla provider
/// fog `(192, 216, 255) * (f*0.94+0.06, f*0.94+0.06, f*0.91+0.09)`
/// lerped toward the sky colour by the renderer produces the
/// measured day anchor [`DAY_FOG_COLOR`]; this folds that lerp in
/// as a straight interpolation from the night provider colour to
/// the day anchor by the day factor, so both endpoints are exact:
/// day `(178, 205, 255)`, night `~(12, 13, 23)`.
pub fn fog_color_for_angle(angle: f32) -> [f32; 3] {
    let f = sky_day_factor(angle);
    [
        NIGHT_FOG_COLOR[0] + (DAY_FOG_COLOR[0] - NIGHT_FOG_COLOR[0]) * f,
        NIGHT_FOG_COLOR[1] + (DAY_FOG_COLOR[1] - NIGHT_FOG_COLOR[1]) * f,
        NIGHT_FOG_COLOR[2] + (DAY_FOG_COLOR[2] - NIGHT_FOG_COLOR[2]) * f,
    ]
}

/// Vanilla `calcSunriseSunsetColors` reduced to (tint, strength):
/// only inside `|cos| <= 0.4`, with `f3 = cos/0.4*0.5 + 0.5`,
/// `a = f3^2`, rgb `(f3*0.3+0.7, a*0.7+0.2, 0.2)` and strength
/// `(1 - (1 - sin(f3*pi))*0.99)^2`. Outside the band the strength
/// is 0 (tint reads `[0, 0, 0]`).
pub fn sunrise_sunset_colors(angle: f32) -> ([f32; 3], f32) {
    let cos = cos_of_angle(angle);
    if cos.abs() > 0.4 {
        return ([0.0; 3], 0.0);
    }
    let f3 = cos / 0.4 * 0.5 + 0.5;
    let a = f3 * f3;
    let strength = 1.0 - (1.0 - (f3 * std::f32::consts::PI).sin()) * 0.99;
    ([f3 * 0.3 + 0.7, a * 0.7 + 0.2, 0.2], strength * strength)
}

/// Vanilla moon phase for a world tick: `(t / 24000) % 8`.
pub fn moon_phase(world_time: u64) -> u32 {
    ((world_time / DAY_TICKS) % 8) as u32
}

/// Illumination factor per moon phase (index 0..=7):
/// `{1, .75, .5, .25, 0, .25, .5, .75}` (wrapped input masked).
pub fn moon_phase_factor(phase: u32) -> f32 {
    const FACTORS: [f32; 8] = [1.0, 0.75, 0.5, 0.25, 0.0, 0.25, 0.5, 0.75];
    FACTORS[(phase % 8) as usize]
}

/// Full time-of-day state for a world tick. The colour anchors at
/// the tick-1000 plateau are exact by construction: fog
/// [`DAY_FOG_COLOR`], horizon [`DAY_SKY_HORIZON`], zenith
/// [`DAY_SKY_ZENITH`], sun brightness 1.0.
pub fn sky_state(world_time: u64) -> SkyState {
    let angle = celestial_angle(world_time);
    let factor = sky_day_factor(angle);
    let fog_color = fog_color_for_angle(angle);
    let sky_horizon = [
        fog_color[0] + (DAY_SKY_HORIZON[0] - fog_color[0]) * factor,
        fog_color[1] + (DAY_SKY_HORIZON[1] - fog_color[1]) * factor,
        fog_color[2] + (DAY_SKY_HORIZON[2] - fog_color[2]) * factor,
    ];
    let sky_zenith = [
        DAY_SKY_ZENITH[0] * factor,
        DAY_SKY_ZENITH[1] * factor,
        DAY_SKY_ZENITH[2] * factor,
    ];
    let (sunset_color, sunset_strength) = sunrise_sunset_colors(angle);
    let phase = moon_phase(world_time);
    SkyState {
        angle,
        sun_dir: sun_direction(angle),
        sun_brightness: sun_brightness(angle),
        star_brightness: star_brightness(angle),
        sky_factor: factor,
        fog_color,
        sky_horizon,
        sky_zenith,
        sunset_color,
        sunset_strength,
        moon_phase: phase,
        moon_factor: moon_phase_factor(phase),
    }
}

/// Quantized lightmap bucket for a sky brightness: `round(x * 16)`
/// clamped to 0..=16 (NaN reads as 0). Callers regenerate the
/// lightmap only when the bucket changes, so a full day cycle
/// costs 17 uploads instead of one per tick.
pub fn lightmap_bucket(sky_brightness: f32) -> u8 {
    if sky_brightness.is_nan() {
        return 0;
    }
    (sky_brightness.clamp(0.0, 1.0) * 16.0).round() as u8
}

/// Sky brightness represented by a [`lightmap_bucket`]:
/// `min(bucket, 16) / 16`.
pub fn quantized_sky_brightness(bucket: u8) -> f32 {
    f32::from(bucket.min(16)) / 16.0
}

impl Environment {
    /// Standard day environment for a render distance in chunks:
    /// [`DAY_FOG_COLOR`] with [`fog_range_for_render_distance`] and
    /// no time-of-day state (legacy fixed-day rendering).
    pub fn day(render_distance_chunks: u32) -> Self {
        let (fog_start, fog_end) = fog_range_for_render_distance(render_distance_chunks);
        Self {
            fog_color: DAY_FOG_COLOR,
            fog_start,
            fog_end,
            sky_brightness: 1.0,
            sky: None,
        }
    }

    /// Time-of-day environment for a render distance in chunks and
    /// a world tick: fog colour / sun brightness from
    /// [`sky_state`], day fog range, and the state carried in `sky`
    /// for the dome/celestial draws.
    pub fn at_world_time(render_distance_chunks: u32, world_time: u64) -> Self {
        let state = sky_state(world_time);
        let (fog_start, fog_end) = fog_range_for_render_distance(render_distance_chunks);
        Self {
            fog_color: state.fog_color,
            fog_start,
            fog_end,
            sky_brightness: state.sun_brightness,
            sky: Some(state),
        }
    }
}

/// Column-major 4x4 identity.
#[inline]
pub fn mat4_identity() -> [f32; 16] {
    let mut m = [0.0f32; 16];
    m[0] = 1.0;
    m[5] = 1.0;
    m[10] = 1.0;
    m[15] = 1.0;
    m
}

/// Hand-coded 4x4 multiply for column-major matrices: returns `a * b`
/// (apply `b` first, then `a`), in the same column-major layout.
/// `c[col*4+row] = sum_k a[k*4+row] * b[col*4+k]`.
pub fn mat4_mul(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
    let mut c = [0.0f32; 16];
    for col in 0..4 {
        for row in 0..4 {
            let mut sum = 0.0f32;
            for k in 0..4 {
                sum += a[k * 4 + row] * b[col * 4 + k];
            }
            c[col * 4 + row] = sum;
        }
    }
    c
}

#[inline]
fn sanitize_deg(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

#[inline]
fn finite_or(x: f64, fallback: f64) -> f32 {
    if x.is_finite() {
        x as f32
    } else {
        fallback as f32
    }
}

#[inline]
fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Frozen renderer trait. Implementations are used
/// single-threaded on the GL/eframe UI thread; `&mut self` receivers
/// encode that. Frame protocol: [`Renderer::resize`] (on size change)
/// -> [`Renderer::begin_frame`] -> any number of
/// [`Renderer::draw_mesh`] -> [`Renderer::present`]. `set_atlas` /
/// `set_lightmap` / `prepare_chunk` / `remove_chunk` may be called
/// outside the frame protocol.
pub trait Renderer {
    /// Record the new drawable size in pixels (for viewport/aspect).
    /// Zero width or height is legal to store (no viewport is set);
    /// eframe owns the actual framebuffer size and swap.
    fn resize(&mut self, w: u32, h: u32);

    /// Upload a new atlas texture, replacing any previous one. Invalid
    /// images (see [`AtlasImage::validate`]) are ignored, keeping the
    /// previous texture. Pixel rows are flipped on upload (trait
    /// contract: first row is the top of the image).
    fn set_atlas(&mut self, atlas: &AtlasImage);

    /// Upload a new entity atlas texture, replacing any previous one.
    /// `draw_mesh` calls with [`RenderLayer::Entity`] sample this
    /// texture instead of the block atlas while one is set; every
    /// other layer (and Entity draws when none is set) samples the
    /// block atlas. The glow backend uploads it `NEAREST` min/mag
    /// with no mipmaps (entity textures are small and sampled
    /// nearest in vanilla), flips rows on upload like `set_atlas`,
    /// and ignores invalid images (see [`AtlasImage::validate`]),
    /// keeping the previous entity texture.
    ///
    /// Default impl is a no-op so existing backends compile and
    /// behave exactly as before (Entity draws fall back to the
    /// block atlas there).
    fn set_entity_atlas(&mut self, _atlas: &AtlasImage) {}

    /// Upload the sun and moon-phase-sheet textures used by the sky
    /// dome celestial draws. `sun` is the 32x32 sun sprite; `moon`
    /// is the 128x64 moon-phase sheet (4x2 cells). Invalid images
    /// (see [`AtlasImage::validate`]) are ignored per texture,
    /// keeping the previous texture (backends without celestial
    /// draws upload procedural fallback discs at construction).
    ///
    /// Default impl is a no-op so existing backends compile and
    /// behave exactly as before.
    fn set_sky_textures(&mut self, _sun: &AtlasImage, _moon: &AtlasImage) {}

    /// Upload a new 16x16 lightmap, replacing any previous one.
    fn set_lightmap(&mut self, lightmap: &Lightmap16);

    /// Mesh `chunk` (using `nbrs` for border blocks/light) and store
    /// the result, replacing any mesh previously prepared for the same
    /// chunk position. Returns a fresh handle; any earlier handle for
    /// this position is superseded. Implementations keep the CPU-side
    /// [`Mesh`] for v1 (GPU residency policy is backend-specific).
    fn prepare_chunk(
        &mut self,
        chunk: &Chunk,
        nbrs: &dyn WorldAccess,
        opts: RenderOpts,
    ) -> Result<ChunkMeshHandle, RenderError>;

    /// Drop any mesh prepared for `pos`. Unknown positions are a no-op.
    fn remove_chunk(&mut self, pos: ChunkPos);

    /// Draw `mesh` now, in the current frame (after `begin_frame`,
    /// before `present`), applying `layer` state. The glow backend
    /// uploads vertex/index buffers immediately on every call (v1).
    fn draw_mesh(&mut self, mesh: &Mesh, layer: RenderLayer);

    /// Start a frame: set viewport from the last `resize`, clear to
    /// the effective fog colour (the glow backend derives the day
    /// fog colour/range from a finite `env.fog_end`; see
    /// [`Environment`]), compute `cam`'s view-projection for the
    /// current aspect, and upload fog/camera uniforms.
    fn begin_frame(&mut self, cam: &Camera, env: &Environment);

    /// Finish the frame. For eframe/glow this is a flush only — eframe
    /// owns buffer swapping/presentation of the window framebuffer.
    fn present(&mut self);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(m: &[f32; 16], p: [f32; 4]) -> [f32; 4] {
        let mut out = [0.0f32; 4];
        for row in 0..4 {
            let mut s = 0.0f32;
            for col in 0..4 {
                s += m[col * 4 + row] * p[col];
            }
            out[row] = s;
        }
        out
    }

    fn assert_near(a: f32, b: f32, eps: f32, what: &str) {
        assert!((a - b).abs() <= eps, "{what}: {a} vs {b} (eps {eps})");
    }

    #[test]
    fn vertex_is_32_bytes() {
        assert_eq!(core::mem::size_of::<Vertex>(), 32);
        // Stride equality is the compile-time assert too; field offsets
        // are proven against the serialized layout in glow_renderer.
        let v = Vertex::new(
            [1.0, 2.0, 3.0],
            [255, 0, 128, 64],
            [1000, 2000],
            [15, 7],
            [0, 127, -128],
        );
        assert_eq!(v.pos, [1.0, 2.0, 3.0]);
        assert_eq!(v.pad, 0);
    }

    #[test]
    fn camera_default_known_yaw_view() {
        // yaw 0 faces +Z (south). Origin camera: a point 1 block ahead
        // (+Z) lands on view -Z; the right-hand side when facing south
        // is -X (west), which must land on view +X.
        let cam = Camera::default();
        assert_eq!(cam.forward(), [0.0, 0.0, 1.0]);
        let v = cam.view_matrix();
        let ahead = apply(&v, [0.0, 0.0, 1.0, 1.0]);
        assert_near(ahead[0], 0.0, 1e-6, "ahead x");
        assert_near(ahead[1], 0.0, 1e-6, "ahead y");
        assert_near(ahead[2], -1.0, 1e-6, "ahead z");
        assert_near(ahead[3], 1.0, 1e-6, "ahead w");
        let right = apply(&v, [-1.0, 0.0, 0.0, 1.0]);
        assert_near(right[0], 1.0, 1e-6, "right x");
        assert_near(right[2], 0.0, 1e-6, "right z");
        // Camera position maps to the view origin.
        let at_cam = apply(&v, [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(at_cam, [0.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn camera_yaw90_and_offset_position() {
        // yaw 90 faces west (-X).
        let cam = Camera {
            pos: [10.0, 64.0, -5.0],
            yaw: 90.0,
            pitch: 0.0,
            fov: 90.0,
        };
        let fwd = cam.forward();
        assert_near(fwd[0], -1.0, 1e-6, "yaw90 fwd x");
        assert_near(fwd[1], 0.0, 1e-6, "yaw90 fwd y");
        assert_near(fwd[2], 0.0, 1e-6, "yaw90 fwd z");
        let v = cam.view_matrix();
        // One block west of the camera is straight ahead.
        let ahead = apply(&v, [9.0, 64.0, -5.0, 1.0]);
        assert_near(ahead[0], 0.0, 1e-5, "offset ahead x");
        assert_near(ahead[1], 0.0, 1e-5, "offset ahead y");
        assert_near(ahead[2], -1.0, 1e-5, "offset ahead z");
        // Facing west, right hand side is north (-Z): view +X.
        let right = apply(&v, [10.0, 64.0, -6.0, 1.0]);
        assert_near(right[0], 1.0, 1e-5, "offset right x");
        assert_near(right[2], 0.0, 1e-5, "offset right z");
    }

    #[test]
    fn camera_pitch_extremes_are_well_defined() {
        // pitch -90 looks straight up; basis must not degenerate (NaN).
        let up_cam = Camera {
            pos: [0.0, 0.0, 0.0],
            yaw: 0.0,
            pitch: -90.0,
            fov: 90.0,
        };
        let fwd = up_cam.forward();
        assert_near(fwd[1], 1.0, 1e-6, "pitch-up fwd y");
        let v = up_cam.view_matrix();
        let ahead = apply(&v, [0.0, 1.0, 0.0, 1.0]);
        assert!(
            ahead.iter().all(|x| x.is_finite()),
            "view finite: {ahead:?}"
        );
        assert_near(ahead[2], -1.0, 1e-5, "pitch-up ahead z");
        // pitch +90 looks straight down.
        let down_cam = Camera {
            pitch: 90.0,
            ..up_cam
        };
        assert_near(down_cam.forward()[1], -1.0, 1e-6, "pitch-down fwd y");
    }

    #[test]
    fn camera_projection_near_far_and_identity_mul() {
        let cam = Camera::default(); // fov 90
        let p = cam.projection_matrix(1.0);
        // Near plane point in view space -> NDC z = -1; far -> +1.
        let near_pt = apply(&p, [0.0, 0.0, -Camera::NEAR, 1.0]);
        assert_near(near_pt[2] / near_pt[3], -1.0, 1e-5, "near NDC z");
        let far_pt = apply(&p, [0.0, 0.0, -Camera::FAR, 1.0]);
        assert_near(far_pt[2] / far_pt[3], 1.0, 1e-3, "far NDC z");
        // fov 90, aspect 1: a point at 45 degrees (x == -z) sits on the
        // right frustum edge -> NDC x = 1.
        let edge = apply(&p, [1.0, 0.0, -1.0, 1.0]);
        assert_near(edge[0] / edge[3], 1.0, 1e-5, "edge NDC x");
        // mat4_mul with identity is a no-op on both sides.
        let id = mat4_identity();
        assert_eq!(mat4_mul(&p, &id), p);
        assert_eq!(mat4_mul(&id, &p), p);
        // view_projection = proj * view: origin camera looking +Z,
        // point 1 ahead is inside the frustum (NDC z in -1..1, x=y=0).
        let vp = cam.view_projection_matrix(1.0);
        let c = apply(&vp, [0.0, 0.0, 1.0, 1.0]);
        assert_near(c[0] / c[3], 0.0, 1e-5, "vp x");
        assert_near(c[1] / c[3], 0.0, 1e-5, "vp y");
        assert!((-1.0..1.0).contains(&(c[2] / c[3])), "vp z in range");
    }

    #[test]
    fn lightmap_generate_endpoints() {
        // Darkest corner is black at any settings.
        let dark = Lightmap16::generate(0.0, 0.0);
        assert_eq!(dark.texel(0, 0), [0, 0, 0, 255]);
        assert_eq!(dark.texel(0, 15), [0, 0, 0, 255], "sky=0 kills sky term");
        // Full bright: brightest corner saturates high (exact endpoint).
        let bright = Lightmap16::generate(1.0, 1.0);
        assert_eq!(bright.texel(15, 15), [255, 255, 255, 255]);
        assert_eq!(bright.texel(0, 0), [0, 0, 0, 255]);
        // Monotonicity along both axes at full settings.
        let mid = bright.texel(7, 7)[0];
        let hi = bright.texel(15, 15)[0];
        assert!(mid > 0 && mid < hi, "mid {mid} strictly between");
        assert!(bright.texel(15, 0)[0] > bright.texel(0, 0)[0]);
        assert!(bright.texel(0, 15)[0] > bright.texel(0, 0)[0]);
        // Alpha is always opaque.
        assert!(bright.texels.iter().skip(3).step_by(4).all(|&a| a == 255));
        // NaN sanitizes like 0 (no panic, no NaN-derived garbage).
        let nan = Lightmap16::generate(f32::NAN, f32::NAN);
        assert_eq!(nan.texel(0, 0), [0, 0, 0, 255]);
        assert_eq!(nan, Lightmap16::generate(0.0, 0.0));
    }

    #[test]
    fn lightmap_vanilla_table_values_and_gamma() {
        // Brightness 0 (Moody) passes the table through unchanged,
        // so a pure sky texel is exactly round(light_brightness(sky)
        // * 255): table 1 -> ~0.0175 (4), 7 -> ~0.1795 (46),
        // 12 -> 0.5 (128).
        let lm = Lightmap16::generate(1.0, 0.0);
        assert_eq!(lm.texel(0, 1)[0], 4, "sky 1");
        assert_eq!(lm.texel(0, 7)[0], 46, "sky 7");
        assert_eq!(lm.texel(0, 12)[0], 128, "sky 12");
        assert_eq!(lm.texel(0, 15)[0], 255, "sky 15");
        // Block axis reads the same table.
        assert_eq!(lm.texel(7, 0)[0], 46, "block 7");
        assert_eq!(lm.texel(12, 0)[0], 128, "block 12");
        // Vanilla gamma lift 1-(1-x)^4 at brightness 1: 1 -> 0.0678
        // (17), 7 -> ~0.546 (139), 12 -> 0.9375 (239); endpoints stay.
        let bright = Lightmap16::generate(1.0, 1.0);
        assert_eq!(bright.texel(0, 1)[0], 17, "sky 1 lifted");
        assert_eq!(bright.texel(0, 7)[0], 139, "sky 7 lifted");
        assert_eq!(bright.texel(0, 12)[0], 239, "sky 12 lifted");
        assert_eq!(bright.texel(15, 15), [255, 255, 255, 255]);
        // Brightness 0.5 blends table and lifted value.
        let half = Lightmap16::generate(1.0, 0.5);
        assert_eq!(half.texel(0, 7)[0], 93, "sky 7 mid gamma");
        assert_eq!(light_brightness(0), 0.0);
        assert_eq!(light_brightness(15), 1.0);
        assert!((light_brightness(12) - 0.5).abs() < 1e-6);
        assert!((light_brightness(7) - 0.1794872).abs() < 1e-6);
        assert!(light_brightness(99) == 1.0, "levels clamp at 15");
    }

    #[test]
    fn lightmap_monotonic_in_levels_and_brightness() {
        for bright in [0.0f32, 0.5, 1.0] {
            let lm = Lightmap16::generate(1.0, bright);
            for sky in 0..15u8 {
                assert!(
                    lm.texel(3, sky)[0] <= lm.texel(3, sky + 1)[0],
                    "sky monotonic at bright={bright}"
                );
                assert!(
                    lm.texel(sky, 3)[0] <= lm.texel(sky + 1, 3)[0],
                    "block monotonic at bright={bright}"
                );
            }
        }
        // Brightness lifts mid-tones (endpoints are invariant).
        let moody = Lightmap16::generate(1.0, 0.0);
        let mid = Lightmap16::generate(1.0, 0.5);
        let bright = Lightmap16::generate(1.0, 1.0);
        assert!(moody.texel(0, 7)[0] < mid.texel(0, 7)[0]);
        assert!(mid.texel(0, 7)[0] < bright.texel(0, 7)[0]);
        assert_eq!(moody.texel(15, 15), bright.texel(15, 15));
        assert_eq!(moody.texel(0, 0), bright.texel(0, 0));
    }

    #[test]
    fn day_fog_range_formula_anchors() {
        assert_eq!(fog_range_for_render_distance(6), (69.0, 89.0));
        assert_eq!(fog_range_for_render_distance(12), (165.0, 185.0));
        assert_eq!(fog_range_for_render_distance(2), (5.0, 25.0));
        assert_eq!(fog_range_for_render_distance(1), (0.0, 9.0));
        assert_eq!(fog_range_for_render_distance(0), (0.0, 9.0));
        // End-anchor inversion: measured-style anchors round-trip.
        assert_eq!(day_fog_range_for_end(89.0), Some((69.0, 89.0)));
        assert_eq!(day_fog_range_for_end(90.0), Some((69.0, 89.0)));
        assert_eq!(day_fog_range_for_end(185.0), Some((165.0, 185.0)));
        assert_eq!(day_fog_range_for_end(f32::INFINITY), None);
        assert_eq!(day_fog_range_for_end(f32::NAN), None);
        assert_eq!(day_fog_range_for_end(0.0), None);
        assert_eq!(day_fog_range_for_end(-3.0), None);
        let env = Environment::day(6);
        assert_eq!(env.fog_color, DAY_FOG_COLOR);
        assert_eq!((env.fog_start, env.fog_end), (69.0, 89.0));
        assert_eq!(env.sky_brightness, 1.0);
    }

    #[test]
    fn day_sky_color_gradient() {
        assert_eq!(day_sky_color(0.0), DAY_SKY_HORIZON);
        assert_eq!(day_sky_color(-0.5), DAY_SKY_HORIZON);
        assert_eq!(day_sky_color(1.0), DAY_SKY_ZENITH);
        assert_eq!(day_sky_color(f32::NAN), DAY_SKY_HORIZON);
        // +17 degrees: sin = 0.2924 -> ~(160, 194, 255) in 0..255.
        let c = day_sky_color(17.0f32.to_radians().sin());
        let to8 = |v: f32| (v * 255.0).round() as i32;
        assert!((to8(c[0]) - 160).abs() <= 2, "R at +17deg: {}", to8(c[0]));
        assert!((to8(c[1]) - 194).abs() <= 2, "G at +17deg: {}", to8(c[1]));
        assert_eq!(to8(c[2]), 255);
        // Monotonic darkening of R/G with elevation.
        let mut prev = day_sky_color(0.0);
        for t in [0.25f32, 0.5, 0.75, 1.0] {
            let c = day_sky_color(t);
            assert!(c[0] <= prev[0] && c[1] <= prev[1], "t={t}");
            prev = c;
        }
    }

    #[test]
    fn celestial_angle_keyframes() {
        // Vanilla anchors (tick -> angle): noon 6000 -> 0, sunset
        // 12000 -> ~0.2155, midnight 18000 -> 0.5, sunrise 0 ->
        // ~0.7845, morning 1000 -> ~0.82667.
        assert_near(celestial_angle(6000), 0.0, 1e-6, "noon");
        assert_near(celestial_angle(12000), 0.215482, 1e-4, "sunset");
        assert_near(celestial_angle(18000), 0.5, 1e-6, "midnight");
        assert_near(celestial_angle(0), 0.784518, 1e-4, "sunrise");
        assert_near(celestial_angle(1000), 0.826670, 1e-4, "tick 1000");
        // Whole days wrap; angle stays in [0, 1).
        assert_near(
            celestial_angle(1000 + DAY_TICKS),
            celestial_angle(1000),
            1e-6,
            "day wrap",
        );
        for t in [0u64, 1, 999, 5999, 12345, 23999] {
            let a = celestial_angle(t);
            assert!((0.0..1.0).contains(&a), "angle in range at {t}: {a}");
        }
    }

    #[test]
    fn sun_direction_trig_keyframes() {
        // Angle 0 (noon): sun at the zenith.
        let noon = sun_direction(0.0);
        assert_near(noon[0], 0.0, 1e-6, "noon x");
        assert_near(noon[1], 1.0, 1e-6, "noon y");
        assert_near(noon[2], 0.0, 1e-6, "noon z");
        // Angle 0.25 (sunset side): due west; 0.75: due east.
        let west = sun_direction(0.25);
        assert_near(west[0], -1.0, 1e-6, "west x");
        assert_near(west[1], 0.0, 1e-6, "west y");
        let east = sun_direction(0.75);
        assert_near(east[0], 1.0, 1e-6, "east x");
        assert_near(east[1], 0.0, 1e-6, "east y");
        // Midnight angle: sun opposite the zenith.
        let mid = sun_direction(0.5);
        assert_near(mid[1], -1.0, 1e-6, "midnight y");
        // Tick 1000: morning sun east, elevation ~27.6 degrees.
        let morning = sun_direction(celestial_angle(1000));
        assert!(morning[0] > 0.85, "morning sun east: {morning:?}");
        let elev = morning[1].asin().to_degrees();
        assert_near(elev, 27.6, 0.2, "tick-1000 elevation");
        // Unit length everywhere; NaN sanitizes to angle 0; angles
        // wrap (1.25 == 0.25).
        for a in [0.0f32, 0.13, 0.37, 0.62, 0.99] {
            let d = sun_direction(a);
            let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            assert_near(len, 1.0, 1e-6, "unit length");
        }
        assert_eq!(sun_direction(f32::NAN), sun_direction(0.0));
        assert_eq!(sun_direction(1.25), sun_direction(0.25));
    }

    #[test]
    fn sky_state_day_anchors_at_tick_1000() {
        // The time-1000 plateau preserves the exact pre-existing
        // day anchors.
        let s = sky_state(1000);
        for c in 0..3 {
            assert_near(s.fog_color[c], DAY_FOG_COLOR[c], 1e-6, "day fog");
            assert_near(s.sky_horizon[c], DAY_SKY_HORIZON[c], 1e-6, "day horizon");
            assert_near(s.sky_zenith[c], DAY_SKY_ZENITH[c], 1e-6, "day zenith");
        }
        assert_eq!(s.sky_factor, 1.0);
        assert_eq!(s.sun_brightness, 1.0);
        assert_eq!(s.star_brightness, 0.0);
        assert_eq!(s.sunset_strength, 0.0);
        assert_eq!(s.moon_phase, 0);
        assert_eq!(s.moon_factor, 1.0);
        // Noon shares the same plateau anchors.
        let noon = sky_state(6000);
        assert_eq!(noon.fog_color, s.fog_color);
        assert_eq!(noon.sky_zenith, s.sky_zenith);
    }

    #[test]
    fn sky_state_sunset_and_sunrise_keyframes() {
        for t in [0u64, 12000] {
            let s = sky_state(t);
            assert_near(s.sky_factor, 0.9304, 1e-3, "dawn/dusk factor");
            assert_near(s.sun_brightness, 0.7043, 1e-3, "dawn/dusk sun brightness");
            assert!(
                s.star_brightness > 0.04 && s.star_brightness < 0.07,
                "stars faint: {}",
                s.star_brightness
            );
            // Sunset tint: strong orange, blue pinned at 0.2.
            assert!(
                s.sunset_strength > 0.4,
                "tint strength at {t}: {}",
                s.sunset_strength
            );
            assert_near(s.sunset_strength, 0.445, 0.01, "tint strength value");
            assert_near(s.sunset_color[0], 0.9307, 1e-3, "tint r");
            assert_near(s.sunset_color[1], 0.6139, 1e-3, "tint g");
            assert_near(s.sunset_color[2], 0.2, 1e-6, "tint b");
            // Fog still near day but pulled toward night.
            assert!(
                s.fog_color[0] < DAY_FOG_COLOR[0] && s.fog_color[0] > 0.6,
                "fog r at {t}: {}",
                s.fog_color[0]
            );
            // Sun near the horizon (elev ~12.4 deg), east at dawn,
            // west at dusk.
            assert_near(s.sun_dir[1], 0.2152, 1e-3, "dawn/dusk sun y");
            if t == 0 {
                assert!(s.sun_dir[0] > 0.9, "sunrise sun in east: {:?}", s.sun_dir);
            } else {
                assert!(s.sun_dir[0] < -0.9, "sunset sun in west: {:?}", s.sun_dir);
            }
        }
        // Outside the |cos| <= 0.4 band there is no tint at all.
        assert_eq!(sunrise_sunset_colors(0.0), ([0.0; 3], 0.0));
        assert_eq!(sunrise_sunset_colors(0.5), ([0.0; 3], 0.0));
    }

    #[test]
    fn sky_state_night_keyframes() {
        let s = sky_state(18000);
        assert_eq!(s.sky_factor, 0.0);
        assert_eq!(s.sun_brightness, 0.2);
        assert_eq!(s.star_brightness, 0.5);
        assert_eq!(s.sky_zenith, [0.0; 3]);
        assert_near(s.sun_dir[1], -1.0, 1e-6, "midnight sun below");
        // Night fog ~(12, 13, 23) in 0..255; horizon follows fog.
        let to8 = |v: f32| (v * 255.0).round() as i32;
        assert!(
            (to8(s.fog_color[0]) - 12).abs() <= 1,
            "night fog r {}",
            to8(s.fog_color[0])
        );
        assert!(
            (to8(s.fog_color[1]) - 13).abs() <= 1,
            "night fog g {}",
            to8(s.fog_color[1])
        );
        assert!(
            (to8(s.fog_color[2]) - 23).abs() <= 1,
            "night fog b {}",
            to8(s.fog_color[2])
        );
        assert_eq!(s.sky_horizon, s.fog_color);
        assert_eq!(s.sunset_strength, 0.0);
        // Star brightness rises through the evening and falls back.
        assert!(star_brightness(celestial_angle(12000)) < s.star_brightness);
        assert!(star_brightness(celestial_angle(6000)) < s.star_brightness);
    }

    #[test]
    fn moon_phase_cycle_and_factors() {
        assert_eq!(moon_phase(0), 0);
        assert_eq!(moon_phase(DAY_TICKS), 1);
        assert_eq!(moon_phase(7 * DAY_TICKS), 7);
        assert_eq!(moon_phase(8 * DAY_TICKS), 0);
        assert_eq!(moon_phase(8 * DAY_TICKS + 1000), 0);
        let factors = [1.0f32, 0.75, 0.5, 0.25, 0.0, 0.25, 0.5, 0.75];
        for (i, &want) in factors.iter().enumerate() {
            assert_eq!(moon_phase_factor(i as u32), want);
        }
        assert_eq!(moon_phase_factor(8), 1.0, "phase wraps");
        assert_eq!(
            sky_state(4 * DAY_TICKS + 18000).moon_factor,
            0.0,
            "new moon"
        );
    }

    #[test]
    fn lightmap_bucket_quantization_and_cache() {
        assert_eq!(lightmap_bucket(1.0), 16);
        assert_eq!(lightmap_bucket(0.0), 0);
        assert_eq!(lightmap_bucket(f32::NAN), 0);
        assert_eq!(lightmap_bucket(-0.5), 0);
        assert_eq!(lightmap_bucket(2.0), 16);
        // Night sun brightness 0.2 lands in bucket 3 (0.1875).
        assert_eq!(lightmap_bucket(0.2), 3);
        assert_eq!(quantized_sky_brightness(3), 0.1875);
        assert_eq!(quantized_sky_brightness(16), 1.0);
        assert_eq!(quantized_sky_brightness(99), 1.0, "bucket clamps");
        // Cache semantics: nearby brightnesses in one bucket need
        // no regeneration; crossing a boundary does.
        assert_eq!(lightmap_bucket(0.70), lightmap_bucket(0.715));
        assert_ne!(lightmap_bucket(0.70), lightmap_bucket(0.75));
        // Bucket is monotonic over the whole day cycle and the day
        // plateau stays at full brightness.
        let mut prev = 0u8;
        for t in (0..DAY_TICKS).step_by(37) {
            let b = lightmap_bucket(sky_state(t).sun_brightness);
            assert!(b <= 16);
            prev = b.max(prev);
        }
        assert_eq!(prev, 16);
        assert_eq!(lightmap_bucket(sky_state(1000).sun_brightness), 16);
        assert_eq!(lightmap_bucket(sky_state(18000).sun_brightness), 3);
    }

    #[test]
    fn environment_at_world_time_carries_state() {
        let env = Environment::at_world_time(6, 18000);
        let state = sky_state(18000);
        assert_eq!(env.sky, Some(state));
        assert_eq!(env.fog_color, state.fog_color);
        assert_eq!(env.sky_brightness, 0.2);
        assert_eq!((env.fog_start, env.fog_end), (69.0, 89.0));
        // Tick 1000 reproduces the legacy day environment exactly,
        // plus the carried state.
        let day = Environment::at_world_time(6, 1000);
        let legacy = Environment::day(6);
        assert_eq!(day.fog_color, legacy.fog_color);
        assert_eq!(
            (day.fog_start, day.fog_end),
            (legacy.fog_start, legacy.fog_end)
        );
        assert_eq!(day.sky_brightness, legacy.sky_brightness);
        assert_eq!(legacy.sky, None);
    }

    #[test]
    fn atlas_validate() {
        let ok = AtlasImage {
            width: 2,
            height: 1,
            pixels: vec![0u8; 8],
        };
        assert!(ok.validate().is_ok());
        let bad = AtlasImage {
            width: 2,
            height: 1,
            pixels: vec![0u8; 7],
        };
        assert_eq!(
            bad.validate(),
            Err(RenderError::InvalidAtlas {
                width: 2,
                height: 1,
                expected: 8,
                actual: 7,
            })
        );
        assert!(AtlasImage {
            width: 0,
            height: 4,
            pixels: Vec::new()
        }
        .validate()
        .is_err());
    }

    /// Minimal backend implementing only the required trait methods:
    /// `set_entity_atlas` must come from the default no-op, so this
    /// impl compiles (and the call is harmless) without opting in.
    struct MinimalRenderer;

    impl Renderer for MinimalRenderer {
        fn resize(&mut self, _w: u32, _h: u32) {}
        fn set_atlas(&mut self, _atlas: &AtlasImage) {}
        fn set_lightmap(&mut self, _lightmap: &Lightmap16) {}
        fn prepare_chunk(
            &mut self,
            _chunk: &Chunk,
            _nbrs: &dyn WorldAccess,
            _opts: RenderOpts,
        ) -> Result<ChunkMeshHandle, RenderError> {
            Ok(ChunkMeshHandle::INVALID)
        }
        fn remove_chunk(&mut self, _pos: ChunkPos) {}
        fn draw_mesh(&mut self, _mesh: &Mesh, _layer: RenderLayer) {}
        fn begin_frame(&mut self, _cam: &Camera, _env: &Environment) {}
        fn present(&mut self) {}
    }

    #[test]
    fn renderer_set_entity_atlas_default_is_noop() {
        let mut renderer = MinimalRenderer;
        // Valid and invalid images alike: the default impl ignores
        // both without panicking (no GL, no state to corrupt).
        renderer.set_entity_atlas(&AtlasImage {
            width: 1,
            height: 1,
            pixels: vec![0u8; 4],
        });
        renderer.set_entity_atlas(&AtlasImage {
            width: 2,
            height: 1,
            pixels: Vec::new(),
        });
        // Same default-noop contract for the sky textures.
        renderer.set_sky_textures(
            &AtlasImage {
                width: 1,
                height: 1,
                pixels: vec![0u8; 4],
            },
            &AtlasImage {
                width: 2,
                height: 1,
                pixels: Vec::new(),
            },
        );
    }
}
