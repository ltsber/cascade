//! Renderer backend selection, creation planning, and dispatch.
//!
//! Selection is a pure function of two raw strings: the persisted
//! `renderer` settings value and the `CASCADE_RENDERER` environment
//! override. The environment value wins when present (non-empty after
//! trimming). An unrecognized value never propagates: selection falls
//! back to [`RendererKind::OpenGl`] and records the offending raw value
//! in [`RendererSelection::invalid`] so the caller can log it.
//!
//! Creation planning ([`plan_create`]) is likewise pure: given the
//! requested kind and which backends could be constructed, it decides
//! whether to build the requested backend, fall back (Vulkan requested
//! but unavailable, OpenGL available), or fail. The factory
//! [`create_backend`] layers runtime construction on top: if Vulkan
//! construction fails after the plan predicted success (device
//! creation error, surface mismatch), it logs and falls back to the
//! glow backend when a glow context was supplied, and only returns the
//! error when no fallback exists. Construction failures are returned
//! as [`RenderError`], never panics, so hosts can degrade to the
//! OpenGL path on machines without a Vulkan adapter.
//!
//! [`BackendRenderer`] is the dispatch enum behind that factory: it
//! implements the frozen [`Renderer`] trait by delegation and mirrors
//! the inherent chunk-draw helpers of [`GlowRenderer`] (and their
//! Vulkan counterparts) so hosts written against the glow API can
//! switch backends without rewriting call sites.

use crate::atlas::AtlasIndex;
use crate::block_models::BlockModelSet;
use crate::mesher::MeshedChunk;
use crate::{
    AtlasImage, Camera, Chunk, ChunkMeshHandle, ChunkPos, Environment, GlowRenderer, Lightmap16,
    Mesh, RenderError, RenderLayer, RenderOpts, Renderer, WorldAccess,
};

/// Which rendering backend a selection names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum RendererKind {
    /// OpenGL via the glow backend (the long-standing default).
    #[default]
    OpenGl,
    /// Vulkan via wgpu restricted to the Vulkan backend. See the
    /// `vulkan_renderer` module (feature `vulkan`).
    Vulkan,
}

impl RendererKind {
    /// Stable string written to the persisted `renderer` settings key:
    /// `"opengl"` or `"vulkan"`.
    pub const fn as_str(self) -> &'static str {
        match self {
            RendererKind::OpenGl => "opengl",
            RendererKind::Vulkan => "vulkan",
        }
    }
}

/// Parse a raw settings/env value into a [`RendererKind`].
///
/// Matching is case-insensitive after trimming surrounding whitespace.
/// Accepted spellings: `opengl`, `gl`, `glow` for OpenGL and `vulkan`,
/// `wgpu` for Vulkan (the Vulkan backend is implemented on wgpu
/// restricted to its Vulkan backend, so `wgpu` names the same path).
/// Anything else — including the empty string — is an error carrying
/// the trimmed input, so callers can log exactly what was rejected;
/// selection treats "no value at all" separately (see
/// [`select_renderer`]).
pub fn parse_renderer_kind(raw: &str) -> Result<RendererKind, String> {
    let trimmed = raw.trim();
    match trimmed.to_ascii_lowercase().as_str() {
        "opengl" | "gl" | "glow" => Ok(RendererKind::OpenGl),
        "vulkan" | "wgpu" => Ok(RendererKind::Vulkan),
        _ => Err(trimmed.to_string()),
    }
}

/// Where a [`RendererSelection`] got its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SelectionSource {
    /// From the persisted settings `renderer` key.
    Settings,
    /// From the `CASCADE_RENDERER` environment variable (wins).
    Env,
    /// Neither source carried a value; the default applies.
    Default,
}

/// Outcome of [`select_renderer`]: the effective kind, where it came
/// from, and — when the winning raw value was unrecognized — the
/// trimmed offending value. When `invalid` is `Some`, `kind` is
/// [`RendererKind::OpenGl`] regardless of what was requested.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RendererSelection {
    pub kind: RendererKind,
    pub source: SelectionSource,
    pub invalid: Option<String>,
}

impl RendererSelection {
    /// Human-readable log line for the invalid-value case, or `None`
    /// when the winning value parsed cleanly (or no value was given).
    /// Callers log this with their own prefix.
    pub fn warning(&self) -> Option<String> {
        self.invalid.as_ref().map(|raw| {
            format!(
                "invalid renderer value {raw:?} (source: {}); falling back to \"opengl\"",
                match self.source {
                    SelectionSource::Settings => "settings",
                    SelectionSource::Env => "CASCADE_RENDERER",
                    SelectionSource::Default => "default",
                }
            )
        })
    }
}

/// Select the effective renderer from the persisted settings value and
/// the environment override. Pure: callers pass the raw strings.
///
/// Precedence: a non-empty (after trimming) `env_raw` wins over a
/// non-empty `settings_raw`, which wins over the default
/// [`RendererKind::OpenGl`]. Empty/whitespace values count as absent.
/// An unrecognized winning value yields OpenGL with `invalid` set —
/// notably an invalid env value does *not* fall through to the
/// settings value: the env override replaces it, garbage included,
/// and the fallback is the safe default.
pub fn select_renderer(settings_raw: Option<&str>, env_raw: Option<&str>) -> RendererSelection {
    fn present(raw: Option<&str>) -> Option<&str> {
        raw.map(str::trim).filter(|v| !v.is_empty())
    }
    let (raw, source) = match (present(env_raw), present(settings_raw)) {
        (Some(v), _) => (v, SelectionSource::Env),
        (None, Some(v)) => (v, SelectionSource::Settings),
        (None, None) => {
            return RendererSelection {
                kind: RendererKind::OpenGl,
                source: SelectionSource::Default,
                invalid: None,
            };
        }
    };
    match parse_renderer_kind(raw) {
        Ok(kind) => RendererSelection {
            kind,
            source,
            invalid: None,
        },
        Err(bad) => RendererSelection {
            kind: RendererKind::OpenGl,
            source,
            invalid: Some(bad),
        },
    }
}

/// [`select_renderer`] with the env value read from
/// `CASCADE_RENDERER` in the current process environment.
pub fn select_renderer_from_env(settings_raw: Option<&str>) -> RendererSelection {
    select_renderer(
        settings_raw,
        std::env::var("CASCADE_RENDERER").ok().as_deref(),
    )
}

/// What a factory call should attempt, decided before any GPU objects
/// exist so the fallback logic is unit-testable without a display.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreatePlan {
    /// Build the glow/OpenGL backend.
    Glow,
    /// Build the Vulkan backend.
    Vulkan,
    /// Vulkan was requested but is unavailable; a glow context exists,
    /// so build OpenGL instead (the factory logs the fallback).
    GlowFallback,
    /// Neither the requested backend nor a fallback is available.
    Error,
}

/// Decide the creation plan purely from availability flags:
/// requesting OpenGL needs a glow context; requesting Vulkan needs a
/// Vulkan surface/adapter, with the glow backend as fallback when a
/// glow context is also present.
pub fn plan_create(kind: RendererKind, glow_available: bool, vulkan_available: bool) -> CreatePlan {
    match kind {
        RendererKind::OpenGl => {
            if glow_available {
                CreatePlan::Glow
            } else {
                CreatePlan::Error
            }
        }
        RendererKind::Vulkan => {
            if vulkan_available {
                CreatePlan::Vulkan
            } else if glow_available {
                CreatePlan::GlowFallback
            } else {
                CreatePlan::Error
            }
        }
    }
}

/// Dispatch enum over the available backends. Implements the frozen
/// [`Renderer`] trait by delegation and mirrors [`GlowRenderer`]'s
/// inherent chunk-draw helpers so a host can hold one of these instead
/// of a concrete glow renderer.
pub enum BackendRenderer {
    // Boxed: both backend structs are large and the enum is held
    // across the app lifetime; boxing keeps the dispatch enum small.
    Glow(Box<GlowRenderer>),
    #[cfg(feature = "vulkan")]
    Vulkan(Box<crate::vulkan_renderer::VulkanRenderer>),
}

impl BackendRenderer {
    /// The backend actually constructed (after any fallback).
    pub const fn active_kind(&self) -> RendererKind {
        match self {
            BackendRenderer::Glow(_) => RendererKind::OpenGl,
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(_) => RendererKind::Vulkan,
        }
    }

    /// Borrow the glow renderer if this dispatch holds one.
    pub fn as_glow(&self) -> Option<&GlowRenderer> {
        match self {
            BackendRenderer::Glow(gl) => Some(gl),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(_) => None,
        }
    }

    /// Draw the stored prepared mesh for `pos` in painter order
    /// (glow delegation; Vulkan records the equivalent draws).
    pub fn draw_chunk(&mut self, pos: ChunkPos) {
        match self {
            BackendRenderer::Glow(gl) => gl.draw_chunk(pos),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(vk) => vk.draw_chunk(pos),
        }
    }

    /// Draw only the opaque chunk layers for `pos`.
    pub fn draw_chunk_opaque(&mut self, pos: ChunkPos) {
        match self {
            BackendRenderer::Glow(gl) => gl.draw_chunk_opaque(pos),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(vk) => vk.draw_chunk_opaque(pos),
        }
    }

    /// Draw only the translucent chunk layer for `pos`.
    pub fn draw_chunk_translucent(&mut self, pos: ChunkPos) {
        match self {
            BackendRenderer::Glow(gl) => gl.draw_chunk_translucent(pos),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(vk) => vk.draw_chunk_translucent(pos),
        }
    }

    /// Draw the opaque layers for every column in `positions` in
    /// layer-major order.
    pub fn draw_chunks_opaque_layered(&mut self, positions: &[ChunkPos]) {
        match self {
            BackendRenderer::Glow(gl) => gl.draw_chunks_opaque_layered(positions),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(vk) => vk.draw_chunks_opaque_layered(positions),
        }
    }

    /// Apply block-atlas mipmap policy (0 = off, 1..=4 = mip levels).
    pub fn set_mipmap_levels(&mut self, levels: u8) {
        match self {
            BackendRenderer::Glow(gl) => gl.set_mipmap_levels(levels),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(vk) => vk.set_mipmap_levels(levels),
        }
    }

    /// Draw a black wireframe selection box around `pos` (vanilla
    /// block-highlight style). No-op when the backend does not
    /// implement it.
    pub fn draw_block_highlight(&mut self, pos: mc189_core::BlockPos) {
        match self {
            BackendRenderer::Glow(gl) => gl.draw_block_highlight(pos),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(vk) => vk.draw_block_highlight(pos),
        }
    }

    /// Draw several same-layer immediate meshes as one submission
    /// (Vulkan records one batched draw per flushable group).
    pub fn draw_meshes(&mut self, meshes: &[&Mesh], layer: RenderLayer) {
        match self {
            BackendRenderer::Glow(gl) => gl.draw_meshes(meshes, layer),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(vk) => vk.draw_meshes(meshes, layer),
        }
    }

    /// Set the sprite UV index used by `prepare_chunk` meshing.
    pub fn set_atlas_index(&mut self, index: AtlasIndex) {
        match self {
            BackendRenderer::Glow(gl) => gl.set_atlas_index(index),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(vk) => vk.set_atlas_index(index),
        }
    }

    /// The sprite UV index currently used by `prepare_chunk`.
    pub fn atlas_index(&self) -> &AtlasIndex {
        match self {
            BackendRenderer::Glow(gl) => gl.atlas_index(),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(vk) => vk.atlas_index(),
        }
    }

    /// Set the real block-model set used by `prepare_chunk` meshing.
    pub fn set_block_models(&mut self, set: Option<BlockModelSet>) {
        match self {
            BackendRenderer::Glow(gl) => gl.set_block_models(set),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(vk) => vk.set_block_models(set),
        }
    }

    /// The block-model set currently used by `prepare_chunk`, if any.
    pub fn block_models(&self) -> Option<&BlockModelSet> {
        match self {
            BackendRenderer::Glow(gl) => gl.block_models(),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(vk) => vk.block_models(),
        }
    }

    /// Set the cloud layer texture (Glow only; Vulkan no-op).
    pub fn set_cloud_texture(&mut self, image: Option<&AtlasImage>) {
        match self {
            BackendRenderer::Glow(gl) => gl.set_cloud_texture(image),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(_vk) => {}
        }
    }

    /// Draw the cloud layer plane after the sky/celestials and before
    /// terrain (Glow only; Vulkan no-op).
    pub fn draw_clouds(
        &mut self,
        view_proj: &[f32; 16],
        cam_pos: [f32; 3],
        cloud_offset: [f32; 2],
        alpha: f32,
        draw: bool,
    ) {
        match self {
            BackendRenderer::Glow(gl) => gl.draw_clouds(
                view_proj,
                cam_pos,
                cloud_offset,
                alpha,
                draw,
            ),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(_vk) => {}
        }
    }

    /// CPU-side meshes currently stored by `prepare_chunk`.
    pub fn mesh_count(&self) -> usize {
        match self {
            BackendRenderer::Glow(gl) => gl.mesh_count(),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(vk) => vk.mesh_count(),
        }
    }

    /// Handle most recently issued for `pos`, if any.
    pub fn chunk_handle(&self, pos: ChunkPos) -> Option<ChunkMeshHandle> {
        match self {
            BackendRenderer::Glow(gl) => gl.chunk_handle(pos),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(vk) => vk.chunk_handle(pos),
        }
    }

    /// CPU-side per-layer meshes stored for `pos`.
    pub fn chunk_meshes(&self, pos: ChunkPos) -> Option<&MeshedChunk> {
        match self {
            BackendRenderer::Glow(gl) => gl.chunk_meshes(pos),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(vk) => vk.chunk_meshes(pos),
        }
    }

    /// CPU-side mesh stored for `pos` in `layer`.
    pub fn chunk_mesh(&self, pos: ChunkPos, layer: RenderLayer) -> Option<&Mesh> {
        match self {
            BackendRenderer::Glow(gl) => gl.chunk_mesh(pos, layer),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(vk) => vk.chunk_mesh(pos, layer),
        }
    }

    /// Whether the backend stores prepared meshes per section (glow
    /// option) or per column (Vulkan always).
    pub fn section_render_enabled(&self) -> bool {
        match self {
            BackendRenderer::Glow(gl) => gl.section_render_enabled(),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(vk) => vk.section_render_enabled(),
        }
    }

    /// Upload an already-meshed column (post-mesh half of
    /// [`Renderer::prepare_chunk`]).
    pub fn upload_meshed_chunk(&mut self, pos: ChunkPos, meshed: MeshedChunk) -> ChunkMeshHandle {
        match self {
            BackendRenderer::Glow(gl) => gl.upload_meshed_chunk(pos, meshed),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(vk) => vk.upload_meshed_chunk(pos, meshed),
        }
    }

    /// Upload an already-meshed section (only produced while
    /// [`Self::section_render_enabled`] is true).
    pub fn upload_meshed_section(
        &mut self,
        pos: ChunkPos,
        section_y: u8,
        meshed: MeshedChunk,
    ) -> ChunkMeshHandle {
        match self {
            BackendRenderer::Glow(gl) => gl.upload_meshed_section(pos, section_y, meshed),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(vk) => vk.upload_meshed_section(pos, section_y, meshed),
        }
    }

    /// Take the paint-callback shape for this frame's recordings, for
    /// backends that paint into the host's render pass (shared-pass
    /// Vulkan under eframe-wgpu). `None` for glow and for Vulkan modes
    /// that own their target (those submit in [`Renderer::present`]).
    /// Add the shape to a background layer after `present`.
    pub fn take_paint_callback(&mut self, rect: eframe::egui::Rect) -> Option<eframe::egui::Shape> {
        match self {
            BackendRenderer::Glow(_) => {
                let _ = rect;
                None
            }
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(vk) => vk.take_paint_callback(rect),
        }
    }

    /// Draw the HUD crosshair through the backend's own pipeline.
    /// The glow path paints it from an `egui_glow` callback in
    /// `hud`, so this is a no-op for OpenGL; the Vulkan backend
    /// records the same NDC quads with an invert-blend pipeline
    /// (egui-wgpu cannot run glow callbacks). `arms` are egui-point
    /// rects, `screen_px` the physical framebuffer size.
    pub fn draw_crosshair(
        &mut self,
        arms: &[eframe::egui::Rect; 2],
        screen_px: [f32; 2],
        pixels_per_point: f32,
    ) {
        match self {
            BackendRenderer::Glow(_) => {
                let _ = (arms, screen_px, pixels_per_point);
            }
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(vk) => {
                let arms = arms.map(|r| [r.min.x, r.min.y, r.max.x, r.max.y]);
                vk.draw_crosshair(&arms, screen_px, pixels_per_point);
            }
        }
    }

    /// Release GPU resources. Idempotent; afterwards the renderer is
    /// inert (draws and uploads become no-ops) but still satisfies
    /// the trait. See each backend's own contract for the exact
    /// lifetime requirements (the glow backend requires this to be
    /// called while its GL context is alive).
    pub fn destroy(&mut self) {
        match self {
            BackendRenderer::Glow(gl) => gl.destroy(),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(vk) => vk.destroy(),
        }
    }
}

impl Renderer for BackendRenderer {
    fn resize(&mut self, w: u32, h: u32) {
        match self {
            BackendRenderer::Glow(gl) => gl.resize(w, h),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(vk) => vk.resize(w, h),
        }
    }

    fn set_atlas(&mut self, atlas: &AtlasImage) {
        match self {
            BackendRenderer::Glow(gl) => gl.set_atlas(atlas),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(vk) => vk.set_atlas(atlas),
        }
    }

    fn set_entity_atlas(&mut self, atlas: &AtlasImage) {
        match self {
            BackendRenderer::Glow(gl) => gl.set_entity_atlas(atlas),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(vk) => vk.set_entity_atlas(atlas),
        }
    }

    fn set_lightmap(&mut self, lightmap: &Lightmap16) {
        match self {
            BackendRenderer::Glow(gl) => gl.set_lightmap(lightmap),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(vk) => vk.set_lightmap(lightmap),
        }
    }

    fn set_sky_textures(&mut self, sun: &AtlasImage, moon: &AtlasImage) {
        match self {
            BackendRenderer::Glow(gl) => gl.set_sky_textures(sun, moon),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(vk) => vk.set_sky_textures(sun, moon),
        }
    }

    fn prepare_chunk(
        &mut self,
        chunk: &Chunk,
        nbrs: &dyn WorldAccess,
        opts: RenderOpts,
    ) -> Result<ChunkMeshHandle, RenderError> {
        match self {
            BackendRenderer::Glow(gl) => gl.prepare_chunk(chunk, nbrs, opts),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(vk) => vk.prepare_chunk(chunk, nbrs, opts),
        }
    }

    fn remove_chunk(&mut self, pos: ChunkPos) {
        match self {
            BackendRenderer::Glow(gl) => gl.remove_chunk(pos),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(vk) => vk.remove_chunk(pos),
        }
    }

    fn draw_mesh(&mut self, mesh: &Mesh, layer: RenderLayer) {
        match self {
            BackendRenderer::Glow(gl) => gl.draw_mesh(mesh, layer),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(vk) => vk.draw_mesh(mesh, layer),
        }
    }

    fn begin_frame(&mut self, cam: &Camera, env: &Environment) {
        match self {
            BackendRenderer::Glow(gl) => gl.begin_frame(cam, env),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(vk) => vk.begin_frame(cam, env),
        }
    }

    fn present(&mut self) {
        match self {
            BackendRenderer::Glow(gl) => gl.present(),
            #[cfg(feature = "vulkan")]
            BackendRenderer::Vulkan(vk) => vk.present(),
        }
    }
}

/// Create the backend named by `kind`.
///
/// `gl` supplies the OpenGL path (glow context, typically from an
/// eframe creation context) and `surface` the windowed Vulkan path.
/// Vulkan counts as available only when a surface is supplied; hosts
/// without a window use the headless constructor on
/// [`crate::vulkan_renderer::VulkanRenderer`] directly. Fallback and
/// error behavior follows [`plan_create`], plus one runtime rule: a
/// Vulkan construction that fails after planning succeeded logs the
/// error and falls back to glow when `gl` is present, returning the
/// Vulkan error only when no fallback exists. The fallback is logged
/// (stderr, `cascade-render:` prefix), never silent.
#[cfg(feature = "vulkan")]
pub fn create_backend(
    kind: RendererKind,
    gl: Option<std::sync::Arc<eframe::glow::Context>>,
    surface: Option<wgpu::Surface<'static>>,
) -> Result<BackendRenderer, RenderError> {
    let plan = plan_create(kind, gl.is_some(), surface.is_some());
    match plan {
        CreatePlan::Glow => match gl {
            Some(gl) => Ok(BackendRenderer::Glow(Box::new(GlowRenderer::new(gl)?))),
            None => Err(RenderError::NoGlContext),
        },
        CreatePlan::Vulkan => {
            let Some(surface) = surface else {
                return Err(RenderError::NoVulkanAdapter);
            };
            match crate::vulkan_renderer::VulkanRenderer::new_with_surface(surface) {
                Ok(vk) => Ok(BackendRenderer::Vulkan(Box::new(vk))),
                Err(e) => match gl {
                    Some(gl) => {
                        eprintln!(
                            "cascade-render: vulkan backend unavailable ({e}); falling back to opengl"
                        );
                        Ok(BackendRenderer::Glow(Box::new(GlowRenderer::new(gl)?)))
                    }
                    None => Err(e),
                },
            }
        }
        CreatePlan::GlowFallback => {
            eprintln!(
                "cascade-render: renderer \"vulkan\" requested but no vulkan surface/adapter was supplied; falling back to opengl"
            );
            match gl {
                Some(gl) => Ok(BackendRenderer::Glow(Box::new(GlowRenderer::new(gl)?))),
                None => Err(RenderError::NoGlContext),
            }
        }
        CreatePlan::Error => Err(match kind {
            RendererKind::OpenGl => RenderError::NoGlContext,
            RendererKind::Vulkan => RenderError::NoVulkanAdapter,
        }),
    }
}

/// Create a backend for eframe's wgpu integration: Vulkan sharing
/// `render_state`'s device/queue when present, else glow from `gl`.
/// The pre-window selection already decided which integration runs, so
/// this only materializes it (no adapter probing here); with neither
/// source it reports [`RenderError::NoGlContext`].
#[cfg(feature = "vulkan")]
pub fn create_shared_backend(
    render_state: Option<&egui_wgpu::RenderState>,
    gl: Option<std::sync::Arc<eframe::glow::Context>>,
) -> Result<BackendRenderer, RenderError> {
    match render_state {
        Some(state) => Ok(BackendRenderer::Vulkan(Box::new(
            crate::vulkan_renderer::VulkanRenderer::from_render_state(state),
        ))),
        None => match gl {
            Some(gl) => Ok(BackendRenderer::Glow(Box::new(GlowRenderer::new(gl)?))),
            None => Err(RenderError::NoGlContext),
        },
    }
}

/// Create the glow backend or report [`RenderError::NoGlContext`].
/// This is the non-Vulkan factory: hosts built without the `vulkan`
/// feature use it, and Vulkan hosts use it as their fallback path.
pub fn create_glow_backend(
    gl: Option<std::sync::Arc<eframe::glow::Context>>,
) -> Result<BackendRenderer, RenderError> {
    let gl = gl.ok_or(RenderError::NoGlContext)?;
    Ok(BackendRenderer::Glow(Box::new(GlowRenderer::new(gl)?)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_canonical_and_aliases() {
        assert_eq!(parse_renderer_kind("opengl"), Ok(RendererKind::OpenGl));
        assert_eq!(parse_renderer_kind("vulkan"), Ok(RendererKind::Vulkan));
        assert_eq!(parse_renderer_kind("gl"), Ok(RendererKind::OpenGl));
        assert_eq!(parse_renderer_kind("glow"), Ok(RendererKind::OpenGl));
        assert_eq!(parse_renderer_kind("wgpu"), Ok(RendererKind::Vulkan));
        // Case and surrounding whitespace are insignificant.
        assert_eq!(parse_renderer_kind("  OpenGL "), Ok(RendererKind::OpenGl));
        assert_eq!(parse_renderer_kind("VULKAN"), Ok(RendererKind::Vulkan));
        assert_eq!(parse_renderer_kind("\tvUlKaN\n"), Ok(RendererKind::Vulkan));
    }

    #[test]
    fn parse_invalid_carries_trimmed_input() {
        assert_eq!(parse_renderer_kind("directx"), Err("directx".to_string()));
        assert_eq!(parse_renderer_kind("  metal "), Err("metal".to_string()));
        assert_eq!(parse_renderer_kind(""), Err(String::new()));
        assert_eq!(parse_renderer_kind("opengl2"), Err("opengl2".to_string()));
    }

    #[test]
    fn as_str_round_trips_through_parse() {
        assert_eq!(RendererKind::OpenGl.as_str(), "opengl");
        assert_eq!(RendererKind::Vulkan.as_str(), "vulkan");
        for kind in [RendererKind::OpenGl, RendererKind::Vulkan] {
            assert_eq!(parse_renderer_kind(kind.as_str()), Ok(kind));
        }
        assert_eq!(RendererKind::default(), RendererKind::OpenGl);
    }

    #[test]
    fn select_env_wins_over_settings() {
        let sel = select_renderer(Some("opengl"), Some("vulkan"));
        assert_eq!(sel.kind, RendererKind::Vulkan);
        assert_eq!(sel.source, SelectionSource::Env);
        assert_eq!(sel.invalid, None);
    }

    #[test]
    fn select_settings_when_env_absent_or_empty() {
        for env in [None, Some(""), Some("   ")] {
            let sel = select_renderer(Some("vulkan"), env);
            assert_eq!(sel.kind, RendererKind::Vulkan, "env={env:?}");
            assert_eq!(sel.source, SelectionSource::Settings);
            assert_eq!(sel.invalid, None);
        }
    }

    #[test]
    fn select_defaults_to_opengl() {
        for (settings, env) in [(None, None), (Some(""), None), (None, Some(" "))] {
            let sel = select_renderer(settings, env);
            assert_eq!(sel.kind, RendererKind::OpenGl);
            assert_eq!(sel.source, SelectionSource::Default);
            assert_eq!(sel.invalid, None);
            assert_eq!(sel.warning(), None);
        }
    }

    #[test]
    fn select_invalid_falls_back_to_opengl_with_warning() {
        // Invalid env value: OpenGL, source Env, and NO fall-through to
        // the (valid) settings value.
        let sel = select_renderer(Some("vulkan"), Some("directx12"));
        assert_eq!(sel.kind, RendererKind::OpenGl);
        assert_eq!(sel.source, SelectionSource::Env);
        assert_eq!(sel.invalid.as_deref(), Some("directx12"));
        let warning = sel.warning().expect("invalid selection must warn");
        assert!(warning.contains("directx12"), "warning: {warning}");
        assert!(warning.contains("opengl"), "warning: {warning}");
        // Invalid settings value behaves the same with source Settings.
        let sel = select_renderer(Some("software"), None);
        assert_eq!(sel.kind, RendererKind::OpenGl);
        assert_eq!(sel.source, SelectionSource::Settings);
        assert_eq!(sel.invalid.as_deref(), Some("software"));
        assert!(sel.warning().is_some());
    }

    #[test]
    fn plan_create_matrix() {
        use CreatePlan::*;
        // OpenGL requested.
        assert_eq!(plan_create(RendererKind::OpenGl, true, true), Glow);
        assert_eq!(plan_create(RendererKind::OpenGl, true, false), Glow);
        assert_eq!(plan_create(RendererKind::OpenGl, false, true), Error);
        assert_eq!(plan_create(RendererKind::OpenGl, false, false), Error);
        // Vulkan requested: build Vulkan when available, else fall
        // back to glow when possible, else error (never a panic).
        assert_eq!(plan_create(RendererKind::Vulkan, true, true), Vulkan);
        assert_eq!(plan_create(RendererKind::Vulkan, false, true), Vulkan);
        assert_eq!(plan_create(RendererKind::Vulkan, true, false), GlowFallback);
        assert_eq!(plan_create(RendererKind::Vulkan, false, false), Error);
    }

    #[test]
    fn create_glow_backend_without_context_is_error_not_panic() {
        assert_eq!(
            create_glow_backend(None).err(),
            Some(RenderError::NoGlContext)
        );
    }
}
