//! Block break particles + crack (destroy-stage) overlay.
//!
//! Two vanilla 1.8.9 render features, built as ordinary world-space
//! [`Mesh`]es for the existing `Renderer::draw_mesh` path (the same
//! approach as `hand.rs`):
//!
//! 1. **Crack overlay** ([`build_crack_overlay_mesh`]): while a block is
//!    being damaged in survival, vanilla draws a cube textured with
//!    `blocks/destroy_stage_N` (N = 0..9) slightly larger than the block
//!    (expansion 0.001 per side, extent 1.002 — MEDIUM-HIGH confidence
//!    from the 1.8.9 `RenderGlobal.drawBlockDamageTexture` /
//!    `EntityRenderer.renderBlockDamage` shape) with depth testing on.
//!    Stage mapping is
//!    `floor(progress * 10).clamp(0, 9)` ([`crack_stage`], HIGH),
//!    delegated to `mc189_sim::breaking::crack_stage` (the sim
//!    owns breaking progress; this module only renders it).
//!    The `destroy_stage_0..9` sprites are regular `blocks/` category
//!    files, so the production atlas collector (`collect_category` in
//!    `mc189-render::atlas`) already packs them; the overlay builder
//!    returns an empty mesh when the sprite is absent (e.g. the
//!    procedural fallback atlas, which has no destroy-stage tiles)
//!    instead of drawing the `missingno` checker as a fake crack cube.
//!    Drawn on [`CRACK_LAYER`] (`Translucent`: blend on, depth test on,
//!    depth writes off in the glow backend) after the opaque chunks.
//!
//! 2. **Break particles** ([`ParticleSystem`]): on break completion
//!    vanilla spawns a burst of small textured quads
//!    (`EffectRenderer.addBlockDestroyEffects` / `EntityBlockDustFX` in
//!    1.8.9). The exact per-tick constants of that path are MEDIUM
//!    confidence from memory (no decompile in this session); the
//!    observable contract replicated here is: ~24 quads (range
//!    20..30), each sampling a small random texel sub-rect of the
//!    broken block's texture, random small velocity with an upward
//!    bias, gravity + drag, life 0.5..1.0 s, shrinking and fading over
//!    the life, rendered as camera-facing billboard quads
//!    (`build_mesh` takes the camera right/up basis; vanilla particles
//!    are billboarded the same way). Deliberate deviations from the
//!    recalled vanilla path, documented: no ground collision/bounce
//!    (particles fall through the floor of the hole), velocity/gravity
//!    are per-second constants tuned to the same observable burst
//!    spread (~0.5 block) rather than transcribed per-tick values, and
//!    the hit-puff particles vanilla emits while damaging a block are
//!    not spawned (only the completion burst).

use mc189_core::{BlockPos, BlockState};
use mc189_java_math::JavaRandom;
use mc189_registry::blocks::{
    DropMetaRule as RegistryDropMetaRule, HarvestTool as RegistryHarvestTool, BLOCK_PROPERTIES,
};
use mc189_render::atlas::{decode_png, AtlasIndex, DecodedPng};
use mc189_render::mesher::{texture_name_for, FaceDir, CUBE_FACES};
use mc189_render::{AtlasImage, Camera, Mesh, RenderLayer, Vertex};
use mc189_sim::breaking::{
    BlockSurface, BreakingBlockInfo, DropMetaRule as SimDropMetaRule, DropSpec, ToolKind,
};
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// Crack overlay
// ---------------------------------------------------------------------------

/// Cube extent multiplier for the crack overlay relative to the block
/// (vanilla expands the box by ~0.001 per side; see module docs).
pub const CRACK_EXPAND: f32 = 1.002;

/// Draw layer for the crack overlay: translucent blending with depth
/// testing (the glow backend also disables depth writes for this
/// layer, matching vanilla's overlay pass).
pub const CRACK_LAYER: RenderLayer = RenderLayer::Translucent;

/// Draw layer for break particles (same translucent state).
pub const PARTICLE_LAYER: RenderLayer = RenderLayer::Translucent;

const CRACK_TEXTURE_NAMES: [&str; 10] = [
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
];

/// Destroy-stage index for damage progress `progress` (0 = untouched,
/// 1 = complete): `floor(progress * 10)` clamped to 0..=9. Delegates
/// to `mc189_sim::breaking::crack_stage` so the sim and this
/// overlay can never disagree on the mapping (NaN/negative -> 0,
/// >= 1 including +infinity -> 9 there).
pub fn crack_stage(progress: f32) -> u8 {
    mc189_sim::breaking::crack_stage(progress)
}

/// Atlas sprite name for a destroy stage (stage clamped to 0..=9).
pub fn crack_texture_name(stage: u8) -> &'static str {
    CRACK_TEXTURE_NAMES[usize::from(stage.min(9))]
}

fn norm_u16(x: f32) -> u16 {
    (x.clamp(0.0, 1.0) * 65535.0).round() as u16
}

/// Vertex UV for unit-quad coords (`cu`, `cv`, cv=0 at sprite bottom)
/// inside pixel rect `[x, y, w, h]`. Mirrors `mesher::sprite_uv` /
/// `hand.rs::uv_in_rect`: half-texel inset, v flipped for the glow
/// backend's vertical upload flip.
fn uv_in_rect(rect: [u16; 4], aw: u32, ah: u32, cu: f32, cv: f32) -> [u16; 2] {
    let aw = aw.max(1) as f32;
    let ah = ah.max(1) as f32;
    let (x, y, w, h) = (
        f32::from(rect[0]),
        f32::from(rect[1]),
        f32::from(rect[2]).max(1.0),
        f32::from(rect[3]).max(1.0),
    );
    let u0 = (x + 0.5) / aw;
    let u1 = (x + w - 0.5) / aw;
    let v0 = (y + 0.5) / ah;
    let v1 = (y + h - 0.5) / ah;
    let u = u0 + cu * (u1 - u0);
    let v_pixel = v1 - cv * (v1 - v0);
    [norm_u16(u), norm_u16(1.0 - v_pixel)]
}

/// Build the crack-overlay cube for the block at `pos` at damage
/// `progress`: the placeholder cube faces expanded by
/// ([`CRACK_EXPAND`] - 1) / 2 per side (extent 1.002), every face
/// textured with the full `destroy_stage_N` sprite for
/// `N = crack_stage(progress)`, full-bright light `[15, 15]` (the
/// crack texture is black-on-transparent, so lighting would only
/// darken the cracks). Returns an empty mesh when the atlas carries
/// no sprite for the stage (procedural fallback atlas) or has zero
/// dimensions — never the `missingno` checker.
pub fn build_crack_overlay_mesh(pos: BlockPos, progress: f32, atlas: &AtlasIndex) -> Mesh {
    if atlas.width == 0 || atlas.height == 0 {
        return Mesh::empty();
    }
    let Some(rect) = atlas.get(crack_texture_name(crack_stage(progress))) else {
        return Mesh::empty();
    };
    let pad = (CRACK_EXPAND - 1.0) * 0.5;
    let lo = [pos.x as f32 - pad, pos.y as f32 - pad, pos.z as f32 - pad];
    let hi = [
        pos.x as f32 + 1.0 + pad,
        pos.y as f32 + 1.0 + pad,
        pos.z as f32 + 1.0 + pad,
    ];
    let mut mesh = Mesh::empty();
    for face in &CUBE_FACES {
        let base = mesh.vertices.len() as u32;
        for (corner, uv) in face.corners.iter().zip(face.uvs.iter()) {
            mesh.vertices.push(Vertex::new(
                [
                    lo[0] + corner[0] * (hi[0] - lo[0]),
                    lo[1] + corner[1] * (hi[1] - lo[1]),
                    lo[2] + corner[2] * (hi[2] - lo[2]),
                ],
                [255, 255, 255, 255],
                uv_in_rect(rect, atlas.width, atlas.height, uv[0], uv[1]),
                [15, 15],
                face.dir.normal_i8(),
            ));
        }
        mesh.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    mesh
}

// ---------------------------------------------------------------------------
// Breaking info from registry properties
// ---------------------------------------------------------------------------
//
// `mc189-registry` owns the per-block data (`BLOCK_PROPERTIES`:
// hardness, required/effective tool, harvest level, drop rows);
// `mc189-sim::breaking::BreakingBlockInfo` is the input shape the
// break tick consumes. [`breaking_info_from_registry`] converts one
// registry row into sim terms:
//
// - hardness: registry milli-hardness as float (`-1.0` stays
//   unbreakable outside creative);
// - required tool: registry `None` becomes `Hand` (any held tool
//   harvests at level 0), the other classes map one-to-one, and the
//   registry harvest level is copied to `min_level`;
// - effective tool becomes `speed_tool` (`None` becomes `Hand`, i.e.
//   no speed bonus);
// - surface: cobweb (30) is `Web`, leaves (18, 161) are `Leaves`,
//   wool (35) and carpet (171) are `Cloth`, everything else is
//   `Normal` (sword/shears speeds key off the surface);
// - drops: item id and count range are copied, `chance_milli / 1000`
//   becomes the drop probability, and the registry fortune flag
//   becomes `fortune_applies`;
// - a registry Silk Touch drop, when present, becomes `silk_drop`.
//   Silk Touch is not reachable through held items today (held tools
//   are built from item ids only, with no enchantment source, so the
//   silk flag is always off), but the mapping carries the row so an
//   enchantment source needs no table change here.
//
// The converted rows are owned (`Vec<DropSpec>`) because the sim drop
// shape differs from the registry row shape; borrow them through
// [`RegistryBreakingInfo::breaking_info`] for as long as the owned
// value lives.
//
// Approximations at this seam, all consequences of the sim drop
// shape:
// - the registry `shears_drop` has no counterpart in the sim roller,
//   so it is not wired: leaves broken with shears roll the normal
//   sapling entry instead of dropping leaves;
// - mutually exclusive registry entries (gravel: gravel or flint)
//   have no exclusivity flag in the sim shape, so both roll
//   independently and gravel can drop both or neither;
// - count ranges roll uniformly, so registry rows whose real count
//   derives from block state (snow layers, double slabs) are plain
//   ranges here.
//
// Block ids with no registry row (198 and above) use a defined
// fallback row: hardness 1.0, hand-harvested, no drops. Air and the
// fluid ids have registry rows, but the break tick refuses those
// targets before progress and the aiming raycast excludes them.

/// Owned sim breaking input for one block, converted from its
/// registry properties row. See the section notes above for the
/// mapping and its approximations.
#[derive(Debug, Clone, PartialEq)]
pub struct RegistryBreakingInfo {
    pub hardness: f32,
    pub tool: ToolKind,
    pub min_level: u8,
    pub speed_tool: ToolKind,
    pub surface: BlockSurface,
    pub drops: Vec<DropSpec>,
    pub silk_drop: Option<DropSpec>,
}

impl RegistryBreakingInfo {
    /// Borrow this owned value as the sim input shape. The borrow
    /// lasts as long as `self`.
    pub fn breaking_info(&self) -> BreakingBlockInfo<'_> {
        let mut info =
            BreakingBlockInfo::new(self.hardness, self.tool, self.min_level, &self.drops);
        info.speed_tool = self.speed_tool;
        info.surface = self.surface;
        info.silk_drop = self.silk_drop.as_ref();
        info
    }
}

fn tool_kind(tool: RegistryHarvestTool) -> ToolKind {
    match tool {
        RegistryHarvestTool::None => ToolKind::Hand,
        RegistryHarvestTool::Pickaxe => ToolKind::Pickaxe,
        RegistryHarvestTool::Axe => ToolKind::Axe,
        RegistryHarvestTool::Shovel => ToolKind::Shovel,
        RegistryHarvestTool::Sword => ToolKind::Sword,
        RegistryHarvestTool::Shears => ToolKind::Shears,
    }
}

fn surface_for(id: u8) -> BlockSurface {
    match id {
        30 => BlockSurface::Web,
        18 | 161 => BlockSurface::Leaves,
        35 | 171 => BlockSurface::Cloth,
        _ => BlockSurface::Normal,
    }
}

/// Convert a registry drop meta rule to the sim shape. Rules the sim
/// shape cannot express are approximated by a fixed value and lose
/// the state-derived part: a mossy cobblestone wall reads as the
/// plain wall, a dark-oak leaves sapling reads as the acacia
/// sapling, and a damaged anvil reads as a pristine one.
fn sim_meta_rule(rule: RegistryDropMetaRule) -> SimDropMetaRule {
    match rule {
        RegistryDropMetaRule::Zero => SimDropMetaRule::Fixed(0),
        RegistryDropMetaRule::BlockMeta => SimDropMetaRule::BlockMeta,
        RegistryDropMetaRule::SpeciesMask3 => SimDropMetaRule::BlockMetaMasked(3),
        RegistryDropMetaRule::SpeciesMask7 => SimDropMetaRule::BlockMetaMasked(7),
        RegistryDropMetaRule::Fixed(meta) => SimDropMetaRule::Fixed(u16::from(meta)),
        RegistryDropMetaRule::WallMossy => SimDropMetaRule::Fixed(0),
        RegistryDropMetaRule::Leaves2Sapling => SimDropMetaRule::Fixed(4),
        RegistryDropMetaRule::AnvilDamage => SimDropMetaRule::Fixed(0),
    }
}

fn drop_spec(entry: &mc189_registry::blocks::DropEntry) -> DropSpec {
    DropSpec {
        item_id: entry.item.get(),
        meta_rule: sim_meta_rule(entry.meta_rule),
        count_min: entry.min_count,
        count_max: entry.max_count,
        chance: f32::from(entry.chance_milli) / 1000.0,
        fortune_applies: entry.fortune_multiplier,
    }
}

/// Breaking input for `state`, converted from its registry
/// properties row. Ids without a registry row use the fallback row
/// described in the section notes (hardness 1.0, hand, no drops).
pub fn breaking_info_from_registry(state: BlockState) -> RegistryBreakingInfo {
    let id = state.id().get();
    let Some(props) = BLOCK_PROPERTIES.get(usize::from(id)) else {
        return RegistryBreakingInfo {
            hardness: 1.0,
            tool: ToolKind::Hand,
            min_level: 0,
            speed_tool: ToolKind::Hand,
            surface: BlockSurface::Normal,
            drops: Vec::new(),
            silk_drop: None,
        };
    };
    RegistryBreakingInfo {
        hardness: props.hardness(),
        tool: tool_kind(props.required_tool),
        min_level: props.harvest_level,
        speed_tool: tool_kind(props.effective_tool),
        surface: surface_for(id),
        drops: props.drops.iter().map(drop_spec).collect(),
        silk_drop: props.silk_touch_drop.as_ref().map(drop_spec),
    }
}

// ---------------------------------------------------------------------------
// Break particles
// ---------------------------------------------------------------------------

/// Particles spawned per completed break (range 20..30;
/// vanilla's exact count is MEDIUM confidence, see module docs).
pub const BURST_COUNT: usize = 24;

/// Hard cap on live particles; oldest are dropped past this when a
/// burst would exceed it (creative spam-clicking bound).
pub const MAX_PARTICLES: usize = 1024;

/// Gravity for burst particles, blocks/s^2 (per-second tuning of the
/// vanilla per-tick particle gravity; see module docs).
pub const PARTICLE_GRAVITY: f32 = -3.0;

/// Exponential velocity drag rate, 1/s (`vel *= exp(-DRAG * dt)`).
pub const PARTICLE_DRAG: f32 = 2.0;

/// One burst particle. `size` is the full quad width in blocks at
/// spawn; the rendered size shrinks with age (see
/// [`Particle::scale_factor`]). `subrect` is an absolute atlas texel
/// rect `[x, y, w, h]` sampling a small patch of the broken block's
/// texture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Particle {
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub age: f32,
    pub life: f32,
    pub size: f32,
    pub angle: f32,
    pub angle_vel: f32,
    pub subrect: [u16; 4],
    pub light: [u8; 2],
}

impl Particle {
    /// Remaining life fraction: 1 at spawn, 0 at expiry (0 when the
    /// stored life is degenerate).
    pub fn remaining_frac(&self) -> f32 {
        if self.life.is_finite() && self.life > 0.0 {
            (1.0 - self.age / self.life).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// Rendered size multiplier: 1.0 at spawn decaying to 0.35 at
    /// expiry (vanilla BlockDust shrinks its scale every tick; this
    /// is the per-second rendering of that decay).
    pub fn scale_factor(&self) -> f32 {
        0.35 + 0.65 * self.remaining_frac()
    }

    /// Vertex alpha: opaque until the last 35% of life, then fading
    /// linearly to 0 at expiry.
    pub fn alpha(&self) -> u8 {
        let remaining = self.remaining_frac();
        let fade = (remaining / 0.35).clamp(0.0, 1.0);
        (fade * 255.0).round() as u8
    }
}

/// Camera-facing break-particle system. Owns its deterministic RNG
/// (seeded by the caller, e.g. from the world seed) so bursts are
/// reproducible in tests; no world access — the caller samples the
/// broken cell's light and passes it to [`spawn_burst`].
///
/// [`spawn_burst`]: ParticleSystem::spawn_burst
pub struct ParticleSystem {
    particles: Vec<Particle>,
    rng: JavaRandom,
}

impl ParticleSystem {
    pub fn new(seed: i64) -> Self {
        Self {
            particles: Vec::new(),
            rng: JavaRandom::new(seed),
        }
    }

    /// Live particle count.
    pub fn len(&self) -> usize {
        self.particles.len()
    }

    pub fn is_empty(&self) -> bool {
        self.particles.is_empty()
    }

    /// Spawn a [`BURST_COUNT`] burst for the block `state` just broken
    /// at `pos`, sampling texel sub-rects of its side-face texture
    /// (`texture_name_for(state, FaceDir::South)`, `missingno`
    /// fallback) and stamping every particle with `light` (the broken
    /// cell's `[block_light, sky_light]`). Velocities: horizontal
    /// uniform in ±0.5 blocks/s, vertical up-bias uniform in
    /// 0.25..1.0 blocks/s; positions uniform inside the block inset
    /// by 0.1; life uniform in 0.5..1.0 s; quad size uniform in
    /// 0.02..0.05 blocks. Returns the number spawned (0 for air, and
    /// the count actually retained after the [`MAX_PARTICLES`] cap).
    pub fn spawn_burst(
        &mut self,
        pos: BlockPos,
        state: BlockState,
        atlas: &AtlasIndex,
        light: [u8; 2],
    ) -> usize {
        if state.is_air() {
            return 0;
        }
        let rect = atlas
            .get(texture_name_for(state, FaceDir::South))
            .or_else(|| atlas.get("missingno"))
            .unwrap_or([0, 0, 16, 16]);
        let before = self.particles.len();
        for _ in 0..BURST_COUNT {
            let subrect = self.sample_subrect(rect);
            let particle = Particle {
                pos: [
                    pos.x as f32 + 0.1 + 0.8 * self.rng.next_float(),
                    pos.y as f32 + 0.1 + 0.8 * self.rng.next_float(),
                    pos.z as f32 + 0.1 + 0.8 * self.rng.next_float(),
                ],
                vel: [
                    (self.rng.next_float() - 0.5) * 1.0,
                    0.25 + 0.75 * self.rng.next_float(),
                    (self.rng.next_float() - 0.5) * 1.0,
                ],
                age: 0.0,
                life: 0.5 + 0.5 * self.rng.next_float(),
                size: 0.02 + 0.03 * self.rng.next_float(),
                angle: self.rng.next_float() * core::f32::consts::TAU,
                angle_vel: (self.rng.next_float() - 0.5) * 4.0,
                subrect,
                light,
            };
            self.particles.push(particle);
        }
        let mut spawned = BURST_COUNT;
        if self.particles.len() > MAX_PARTICLES {
            let excess = self.particles.len() - MAX_PARTICLES;
            self.particles.drain(..excess);
            // Oldest particles drop first; only an overflow larger
            // than the pre-burst population eats into this burst.
            spawned = BURST_COUNT - excess.saturating_sub(before).min(BURST_COUNT);
        }
        spawned
    }

    /// Random 3x3-texel (clamped to the sprite) sub-rect of `rect`.
    fn sample_subrect(&mut self, rect: [u16; 4]) -> [u16; 4] {
        let w = rect[2].max(1);
        let h = rect[3].max(1);
        let sw = w.min(3);
        let sh = h.min(3);
        let off = |rng: &mut JavaRandom, max: u16| -> u16 {
            if max == 0 {
                0
            } else {
                rng.next_int_bound(i32::from(max) + 1) as u16
            }
        };
        let ox = off(&mut self.rng, w - sw);
        let oy = off(&mut self.rng, h - sh);
        [rect[0] + ox, rect[1] + oy, sw, sh]
    }

    /// Small particle puff while a block is being mined (vanilla
    /// block-hit particles). Spawns a few small fragments.
    pub fn spawn_hit_puff(
        &mut self,
        pos: BlockPos,
        state: BlockState,
        atlas: &AtlasIndex,
        light: [u8; 2],
    ) -> usize {
        if state.is_air() {
            return 0;
        }
        let rect = atlas
            .get(texture_name_for(state, FaceDir::South))
            .or_else(|| atlas.get("missingno"))
            .unwrap_or([0, 0, 16, 16]);
        let before = self.particles.len();
        let count = 2usize;
        for _ in 0..count {
            let subrect = self.sample_subrect(rect);
            let particle = Particle {
                pos: [
                    pos.x as f32 + 0.1 + 0.8 * self.rng.next_float(),
                    pos.y as f32 + 0.1 + 0.8 * self.rng.next_float(),
                    pos.z as f32 + 0.1 + 0.8 * self.rng.next_float(),
                ],
                vel: [
                    (self.rng.next_float() - 0.5) * 0.35,
                    0.05 + 0.15 * self.rng.next_float(),
                    (self.rng.next_float() - 0.5) * 0.35,
                ],
                age: 0.0,
                life: 0.2 + 0.2 * self.rng.next_float(),
                size: 0.015 + 0.02 * self.rng.next_float(),
                angle: self.rng.next_float() * core::f32::consts::TAU,
                angle_vel: (self.rng.next_float() - 0.5) * 4.0,
                subrect,
                light,
            };
            self.particles.push(particle);
        }
        let mut spawned = count;
        if self.particles.len() > MAX_PARTICLES {
            let excess = self.particles.len() - MAX_PARTICLES;
            self.particles.drain(..excess);
            spawned = count - excess.saturating_sub(before).min(count);
        }
        spawned
    }

    /// Advance all particles by `dt` seconds: gravity, exponential
    /// drag, position/angle integration, then expiry (`age >= life`
    /// removes). Non-finite or non-positive `dt` is a no-op.
    pub fn update(&mut self, dt: f32) {
        if !dt.is_finite() || dt <= 0.0 || self.particles.is_empty() {
            return;
        }
        let drag = (-PARTICLE_DRAG * dt).exp();
        for p in &mut self.particles {
            p.vel[1] += PARTICLE_GRAVITY * dt;
            p.vel = [p.vel[0] * drag, p.vel[1] * drag, p.vel[2] * drag];
            p.pos = [
                p.pos[0] + p.vel[0] * dt,
                p.pos[1] + p.vel[1] * dt,
                p.pos[2] + p.vel[2] * dt,
            ];
            p.age += dt;
            p.angle += p.angle_vel * dt;
        }
        self.particles.retain(|p| p.age < p.life);
    }

    /// Build camera-facing billboard quads for the live particles.
    /// `cam_right`/`cam_up` are the camera basis in world space (any
    /// non-degenerate pair; they are normalised and re-orthogonalised
    /// here). Each quad lies in the right/up plane through the
    /// particle centre (spin-rotated in-plane), so its normal is
    /// `cross(right, up)` — facing the camera for a right-handed
    /// basis. Returns an empty mesh for an empty system, a degenerate
    /// basis, or a zero-dimension atlas index.
    pub fn build_mesh(&self, cam_right: [f32; 3], cam_up: [f32; 3], atlas: &AtlasIndex) -> Mesh {
        if self.particles.is_empty() || atlas.width == 0 || atlas.height == 0 {
            return Mesh::empty();
        }
        let Some((right, up)) = orthonormal_basis(cam_right, cam_up) else {
            return Mesh::empty();
        };
        let normal = cross(right, up);
        let normal_i8 = [
            (normal[0].clamp(-1.0, 1.0) * 127.0).round() as i8,
            (normal[1].clamp(-1.0, 1.0) * 127.0).round() as i8,
            (normal[2].clamp(-1.0, 1.0) * 127.0).round() as i8,
        ];
        let mut mesh = Mesh::empty();
        for p in &self.particles {
            let (s, c) = p.angle.sin_cos();
            // In-plane rotated axes (spin): still perpendicular to view.
            let axis_r = [
                right[0] * c + up[0] * s,
                right[1] * c + up[1] * s,
                right[2] * c + up[2] * s,
            ];
            let axis_u = [
                -right[0] * s + up[0] * c,
                -right[1] * s + up[1] * c,
                -right[2] * s + up[2] * c,
            ];
            let half = p.size * 0.5 * p.scale_factor();
            let alpha = p.alpha();
            let base = mesh.vertices.len() as u32;
            for (sr, su, cu, cv) in [
                (-1.0f32, -1.0f32, 0.0f32, 0.0f32),
                (1.0, -1.0, 1.0, 0.0),
                (1.0, 1.0, 1.0, 1.0),
                (-1.0, 1.0, 0.0, 1.0),
            ] {
                mesh.vertices.push(Vertex::new(
                    [
                        p.pos[0] + axis_r[0] * sr * half + axis_u[0] * su * half,
                        p.pos[1] + axis_r[1] * sr * half + axis_u[1] * su * half,
                        p.pos[2] + axis_r[2] * sr * half + axis_u[2] * su * half,
                    ],
                    [255, 255, 255, alpha],
                    uv_in_rect(p.subrect, atlas.width, atlas.height, cu, cv),
                    p.light,
                    normal_i8,
                ));
            }
            mesh.indices
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        mesh
    }

    /// [`build_mesh`](ParticleSystem::build_mesh) with the basis of a
    /// render [`Camera`] (degrees), via `hand::camera_basis` (the
    /// same right/up derivation the glow backend's view matrix uses).
    pub fn build_mesh_for_camera(&self, cam: &Camera, atlas: &AtlasIndex) -> Mesh {
        let yaw = if cam.yaw.is_finite() {
            cam.yaw.to_radians()
        } else {
            0.0
        };
        let pitch = if cam.pitch.is_finite() {
            cam.pitch.to_radians()
        } else {
            0.0
        };
        let (right, up, _forward) = crate::hand::camera_basis(yaw, pitch);
        self.build_mesh(right, up, atlas)
    }
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Normalise `right`, then the component of `up` orthogonal to it.
/// `None` when either vector is non-finite or (near-)zero/parallel.
fn orthonormal_basis(right: [f32; 3], up: [f32; 3]) -> Option<([f32; 3], [f32; 3])> {
    let cleaned = |v: [f32; 3]| -> Option<[f32; 3]> {
        if v.iter().all(|x| x.is_finite()) {
            Some(v)
        } else {
            None
        }
    };
    let right = cleaned(right)?;
    let up = cleaned(up)?;
    let rl = dot(right, right).sqrt();
    if rl <= 1e-6 || !rl.is_finite() {
        return None;
    }
    let right = [right[0] / rl, right[1] / rl, right[2] / rl];
    let d = dot(up, right);
    let ortho = [
        up[0] - right[0] * d,
        up[1] - right[1] * d,
        up[2] - right[2] * d,
    ];
    let ul = dot(ortho, ortho).sqrt();
    if ul <= 1e-6 || !ul.is_finite() {
        return None;
    }
    Some((right, [ortho[0] / ul, ortho[1] / ul, ortho[2] / ul]))
}

// ---------------------------------------------------------------------------
// Crit particles (EntityCrit2FX / EntityParticleEmitter) + sprite injection
// ---------------------------------------------------------------------------
//
// Vanilla 1.8.9 crits are emitted by an `EntityParticleEmitter`
// attached to the victim for 3 ticks: each tick makes 16 rejection
// samples `d in [-1,1]^3` (accepted when `d0^2+d1^2+d2^2 <= 1`, so
// ~8.4 pass per tick, ~25 total), positioned inside the victim box
// and launched with velocity `0.04 * (d0, d1+0.2, d2)` blocks/tick.
// Each `EntityCrit2FX` particle has gray tint `g in [0.6,0.9]` (same
// every channel; the magic variant scales to `(0.3g, 0.8g, g)`),
// life `int(6 / (rand*0.8+0.6))` ticks (4..=10), and per tick:
// `pos += vel; vel *= 0.7; vel.y -= 0.02; green *= 0.96; blue *= 0.9`.
// Quad half-extent is `0.1 * particleScale` blocks (base scale 0.75).
//
// The sprites live in `particle/particles.png` (128x128 sheet):
// CRIT is cell index 65 = pixel rect [8,32,8,8], CRIT_MAGIC index 66
// = [16,32,8,8]. There is no particle atlas in this renderer, so the
// two sprites are copied into free space of the entity atlas at load
// ([`inject_crit_sprites`]) and drawn on [`CRIT_LAYER`]
// (`RenderLayer::Entity`, NEAREST, alpha-test 0.5) with the tint as
// vertex colour. When injection failed (no sheet / no free space)
// the mesh builder emits nothing — never the `missingno` checker.

/// Source pixel rect of the CRIT sprite in the 128px particle sheet.
pub const CRIT_RECT_SRC: [u16; 4] = [8, 32, 8, 8];
/// Source pixel rect of the CRIT_MAGIC sprite in the sheet.
pub const CRIT_MAGIC_RECT_SRC: [u16; 4] = [16, 32, 8, 8];
/// Entity-atlas sprite name for CRIT after injection.
pub const CRIT_ATLAS_NAME: &str = "particle/crit";
/// Entity-atlas sprite name for CRIT_MAGIC after injection.
pub const CRIT_MAGIC_ATLAS_NAME: &str = "particle/crit_magic";
/// Draw layer for crit particles (the entity atlas texture).
pub const CRIT_LAYER: RenderLayer = RenderLayer::Entity;
/// Emitter lifetime in ticks (spawn passes).
pub const CRIT_EMITTER_TICKS: u32 = 3;
/// Rejection samples per emitter pass.
pub const CRIT_EMITTER_SAMPLES: usize = 16;
/// Particles per death puff (approximation; see [`CritParticleSystem::spawn_puff`]).
pub const PUFF_COUNT: usize = 20;

const TICK_SECS_F: f32 = 0.05;

/// First free `w`x`h` texel block in the atlas image (row-major scan,
/// 1px safety gap around every registered rect). `None` when no
/// block fits. Uses a prefix-sum occupancy grid, exact for any
/// rect set in `index`.
pub fn find_free_area(index: &AtlasIndex, aw: u32, ah: u32, w: u32, h: u32) -> Option<(u32, u32)> {
    if aw == 0 || ah == 0 || w == 0 || h == 0 || w > aw || h > ah {
        return None;
    }
    let (aw, ah, w, h) = (aw as usize, ah as usize, w as usize, h as usize);
    let mut cells = vec![0u32; aw * ah];
    for rect in index.rects.values() {
        let x0 = (rect[0] as usize).saturating_sub(1);
        let y0 = (rect[1] as usize).saturating_sub(1);
        let x1 = ((rect[0] + rect[2]) as usize + 1).min(aw);
        let y1 = ((rect[1] + rect[3]) as usize + 1).min(ah);
        for y in y0..y1 {
            for x in x0..x1 {
                cells[y * aw + x] = 1;
            }
        }
    }
    // Integral image: pref[(y+1)*(aw+1) + (x+1)] = occupied in [0,x]x[0,y].
    let mut pref = vec![0u32; (aw + 1) * (ah + 1)];
    for y in 0..ah {
        let mut row_sum = 0u32;
        for x in 0..aw {
            row_sum += cells[y * aw + x];
            pref[(y + 1) * (aw + 1) + x + 1] = pref[y * (aw + 1) + x + 1] + row_sum;
        }
    }
    let occupied = |x: usize, y: usize| -> u32 {
        let (x2, y2) = (x + w, y + h);
        pref[y2 * (aw + 1) + x2] - pref[y * (aw + 1) + x2] - pref[y2 * (aw + 1) + x]
            + pref[y * (aw + 1) + x]
    };
    for y in 0..=(ah - h) {
        for x in 0..=(aw - w) {
            if occupied(x, y) == 0 {
                return Some((x as u32, y as u32));
            }
        }
    }
    None
}

fn copy_sheet_sprite(sheet: &DecodedPng, src: [u16; 4], image: &mut AtlasImage, dx: u32, dy: u32) {
    let sw = sheet.width as usize;
    let dw = image.width as usize;
    for row in 0..src[3] as usize {
        let s = ((src[1] as usize + row) * sw + src[0] as usize) * 4;
        let d = ((dy as usize + row) * dw + dx as usize) * 4;
        let n = src[2] as usize * 4;
        image.pixels[d..d + n].copy_from_slice(&sheet.pixels[s..s + n]);
    }
}

/// Copy the CRIT / CRIT_MAGIC sprites from a decoded particle sheet
/// into free space of the entity atlas `image`, registering
/// [`CRIT_ATLAS_NAME`] / [`CRIT_MAGIC_ATLAS_NAME`] in `index`.
/// Returns false (no partial writes to `index`) when the sheet is
/// too small, the image buffer is inconsistent, or no free 16x8
/// block exists. Idempotent: already-registered names return true.
pub fn inject_crit_sprites_from_sheet(
    sheet: &DecodedPng,
    image: &mut AtlasImage,
    index: &mut AtlasIndex,
) -> bool {
    if sheet.width < 24 || sheet.height < 40 {
        return false;
    }
    if image.width == 0
        || image.height == 0
        || image.pixels.len() != (image.width as usize) * (image.height as usize) * 4
        || sheet.pixels.len() != (sheet.width as usize) * (sheet.height as usize) * 4
    {
        return false;
    }
    if index.get(CRIT_ATLAS_NAME).is_some() && index.get(CRIT_MAGIC_ATLAS_NAME).is_some() {
        return true;
    }
    let Some((fx, fy)) = find_free_area(index, image.width, image.height, 16, 8) else {
        return false;
    };
    copy_sheet_sprite(sheet, CRIT_RECT_SRC, image, fx, fy);
    copy_sheet_sprite(sheet, CRIT_MAGIC_RECT_SRC, image, fx + 8, fy);
    index
        .rects
        .insert(CRIT_ATLAS_NAME.to_string(), [fx as u16, fy as u16, 8, 8]);
    index.rects.insert(
        CRIT_MAGIC_ATLAS_NAME.to_string(),
        [fx as u16 + 8, fy as u16, 8, 8],
    );
    true
}

fn find_particles_sheet(prepared: &Path) -> Option<PathBuf> {
    let direct = [
        prepared.join("assets/minecraft/textures/particle/particles.png"),
        prepared.join("minecraft/textures/particle/particles.png"),
        prepared.join("textures/particle/particles.png"),
        prepared.join("particle/particles.png"),
    ];
    for p in &direct {
        if p.is_file() {
            return Some(p.clone());
        }
    }
    for base in [prepared.to_path_buf(), prepared.join("assets")] {
        let Ok(entries) = std::fs::read_dir(&base) else {
            continue;
        };
        let mut dirs: Vec<PathBuf> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        dirs.sort();
        for dir in dirs {
            let p = dir.join("textures/particle/particles.png");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// Locate `particle/particles.png` under a prepared-assets root (the
/// same roots [`load_entity_atlas`] accepts), decode it, and inject
/// the crit sprites (see [`inject_crit_sprites_from_sheet`]). False
/// when the sheet is absent/undecodable or no atlas space is free.
pub fn inject_crit_sprites(
    prepared: &std::path::Path,
    image: &mut AtlasImage,
    index: &mut AtlasIndex,
) -> bool {
    let Some(path) = find_particles_sheet(prepared) else {
        return false;
    };
    let Ok(bytes) = std::fs::read(&path) else {
        return false;
    };
    let Ok(sheet) = decode_png(&bytes) else {
        return false;
    };
    inject_crit_sprites_from_sheet(&sheet, image, index)
}

/// One crit particle. `vel` is blocks/tick (vanilla per-tick motion);
/// `tint` decays per tick (green x0.96, blue x0.9). `scale` is the
/// vanilla particle scale (0.75 base): quad half-extent in blocks is
/// `0.1 * scale * scale_factor()`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CritParticle {
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub age_ticks: f32,
    pub max_age_ticks: u32,
    pub tint: [f32; 3],
    pub magic: bool,
    pub light: [u8; 2],
    pub scale: f32,
}

impl CritParticle {
    /// Render-scale multiplier: vanilla grows the quad by
    /// `(age + partial) / maxAge * 32` clamped to 0..=1 (reached
    /// within the first tick for lives of 4..=10 ticks).
    pub fn scale_factor(&self) -> f32 {
        ((self.age_ticks + 0.5) / (self.max_age_ticks.max(1) as f32) * 32.0).clamp(0.0, 1.0)
    }

    /// Vertex colour: tint x255, opaque (the sheet alpha carries
    /// the star shape; the Entity layer alpha-tests at 0.5).
    pub fn vertex_color(&self) -> [u8; 4] {
        [
            (self.tint[0].clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.tint[1].clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.tint[2].clamp(0.0, 1.0) * 255.0).round() as u8,
            255,
        ]
    }
}

#[derive(Clone, Copy)]
struct CritEmitter {
    pos: [f32; 3],
    width: f32,
    height: f32,
    light: [u8; 2],
    magic: bool,
    passes_left: u32,
}

/// Crit emitter/particle system on the vanilla 20 Hz tick clock.
/// Owns a deterministic RNG (seeded by the caller). Emitters run
/// for [`CRIT_EMITTER_TICKS`] passes (the first pass fires inside
/// [`spawn_crit`](CritParticleSystem::spawn_crit), matching the
/// vanilla emitter's construction-tick pass).
pub struct CritParticleSystem {
    particles: Vec<CritParticle>,
    emitters: Vec<CritEmitter>,
    rng: JavaRandom,
    acc: f32,
}

impl CritParticleSystem {
    pub fn new(seed: i64) -> Self {
        Self {
            particles: Vec::new(),
            emitters: Vec::new(),
            rng: JavaRandom::new(seed),
            acc: 0.0,
        }
    }

    #[allow(dead_code)] // exercised by tests below
    pub fn len(&self) -> usize {
        self.particles.len()
    }

    pub fn is_empty(&self) -> bool {
        self.particles.is_empty()
    }

    /// Live particles (spawn order).
    #[allow(dead_code)] // exercised by tests below
    pub fn particles(&self) -> &[CritParticle] {
        &self.particles
    }

    /// Queue a crit emitter on the victim box at feet-centre `pos`
    /// (width/height in blocks) and fire its first pass now.
    /// `magic` selects CRIT_MAGIC (enchantment crit) vs CRIT.
    /// Returns the first pass's accepted count.
    pub fn spawn_crit(
        &mut self,
        pos: [f32; 3],
        width: f32,
        height: f32,
        light: [u8; 2],
        magic: bool,
    ) -> usize {
        let emitter = CritEmitter {
            pos,
            width,
            height,
            light,
            magic,
            passes_left: CRIT_EMITTER_TICKS,
        };
        let n = self.run_pass(&emitter);
        self.emitters.push(CritEmitter {
            passes_left: CRIT_EMITTER_TICKS - 1,
            ..emitter
        });
        n
    }

    /// Death puff approximation: [`PUFF_COUNT`] slow gray particles
    /// (magic sprite, larger scale, 12..20 tick lives) sampled from
    /// the victim box. Vanilla 1.8.9 death smoke has no sheet slot
    /// in the derived spec, so the puff reuses the crit sprite
    /// tinted gray — a documented visual approximation only; the
    /// 20-tick death animation itself is not modelled.
    pub fn spawn_puff(&mut self, pos: [f32; 3], width: f32, height: f32, light: [u8; 2]) -> usize {
        let mut spawned = 0;
        for _ in 0..PUFF_COUNT {
            let Some(d) = self.sample_unit_ball() else {
                break;
            };
            let gray = 0.55 + 0.25 * self.rng.next_float();
            let max_age = 12 + (self.rng.next_float() * 8.0) as u32;
            self.push(CritParticle {
                pos: [
                    pos[0] + d[0] * width * 0.5,
                    pos[1] + height * 0.5 + d[1] * height * 0.5,
                    pos[2] + d[2] * width * 0.5,
                ],
                vel: [d[0] * 0.05, d[1] * 0.05 + 0.02, d[2] * 0.05],
                age_ticks: 0.0,
                max_age_ticks: max_age,
                tint: [gray, gray, gray],
                magic: true,
                light,
                scale: 1.4,
            });
            spawned += 1;
        }
        spawned
    }

    fn push(&mut self, p: CritParticle) {
        self.particles.push(p);
        if self.particles.len() > MAX_PARTICLES {
            let excess = self.particles.len() - MAX_PARTICLES;
            self.particles.drain(..excess);
        }
    }

    /// One rejection sample `d in [-1,1]^3` with `|d|^2 <= 1`
    /// (64 tries, then `None` — vanishingly unlikely, puff-only path).
    fn sample_unit_ball(&mut self) -> Option<[f32; 3]> {
        for _ in 0..64 {
            let d = [
                self.rng.next_float() * 2.0 - 1.0,
                self.rng.next_float() * 2.0 - 1.0,
                self.rng.next_float() * 2.0 - 1.0,
            ];
            if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= 1.0 {
                return Some(d);
            }
        }
        None
    }

    /// One emitter pass: [`CRIT_EMITTER_SAMPLES`] rejection samples.
    fn run_pass(&mut self, e: &CritEmitter) -> usize {
        let mut accepted = 0;
        for _ in 0..CRIT_EMITTER_SAMPLES {
            let d = [
                self.rng.next_float() * 2.0 - 1.0,
                self.rng.next_float() * 2.0 - 1.0,
                self.rng.next_float() * 2.0 - 1.0,
            ];
            if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] > 1.0 {
                continue;
            }
            let gray = 0.6 + 0.3 * self.rng.next_float();
            let tint = if e.magic {
                [gray * 0.3, gray * 0.8, gray]
            } else {
                [gray, gray, gray]
            };
            let max_age = (6.0 / (self.rng.next_float() * 0.8 + 0.6)) as u32;
            self.push(CritParticle {
                pos: [
                    e.pos[0] + d[0] * e.width * 0.25,
                    e.pos[1] + e.height * 0.5 + d[1] * e.height * 0.25,
                    e.pos[2] + d[2] * e.width * 0.25,
                ],
                vel: [0.04 * d[0], 0.04 * (d[1] + 0.2), 0.04 * d[2]],
                age_ticks: 0.0,
                max_age_ticks: max_age.max(1),
                tint,
                magic: e.magic,
                light: e.light,
                scale: 0.75,
            });
            accepted += 1;
        }
        accepted
    }

    /// Advance by `dt` seconds in fixed 0.05 s tick substeps
    /// (emitter passes and per-tick particle physics). Substeps cap
    /// at 16 per call; leftover time is dropped.
    pub fn update(&mut self, dt: f32) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        self.acc += dt;
        let mut steps = 0;
        while self.acc >= TICK_SECS_F && steps < 16 {
            self.tick_step();
            self.acc -= TICK_SECS_F;
            steps += 1;
        }
        if steps == 16 {
            self.acc = 0.0;
        }
    }

    fn tick_step(&mut self) {
        let mut i = 0;
        while i < self.emitters.len() {
            if self.emitters[i].passes_left == 0 {
                self.emitters.remove(i);
                continue;
            }
            let e = CritEmitter { ..self.emitters[i] };
            self.emitters[i].passes_left -= 1;
            if self.emitters[i].passes_left == 0 {
                self.emitters.remove(i);
            } else {
                i += 1;
            }
            self.run_pass(&e);
        }
        for p in &mut self.particles {
            p.pos = [
                p.pos[0] + p.vel[0],
                p.pos[1] + p.vel[1],
                p.pos[2] + p.vel[2],
            ];
            p.vel = [p.vel[0] * 0.7, p.vel[1] * 0.7 - 0.02, p.vel[2] * 0.7];
            p.tint[1] *= 0.96;
            p.tint[2] *= 0.9;
            p.age_ticks += 1.0;
        }
        self.particles
            .retain(|p| p.age_ticks < p.max_age_ticks as f32);
    }

    /// Camera-facing billboard quads sampling the injected crit
    /// sprites from the *entity* atlas `index`. Particles whose
    /// sprite is absent are skipped (empty mesh when none injected).
    pub fn build_mesh(&self, cam_right: [f32; 3], cam_up: [f32; 3], index: &AtlasIndex) -> Mesh {
        if self.particles.is_empty() || index.width == 0 || index.height == 0 {
            return Mesh::empty();
        }
        let Some((right, up)) = orthonormal_basis(cam_right, cam_up) else {
            return Mesh::empty();
        };
        let crit_rect = index.get(CRIT_ATLAS_NAME);
        let magic_rect = index.get(CRIT_MAGIC_ATLAS_NAME);
        if crit_rect.is_none() && magic_rect.is_none() {
            return Mesh::empty();
        }
        let normal = cross(right, up);
        let normal_i8 = [
            (normal[0].clamp(-1.0, 1.0) * 127.0).round() as i8,
            (normal[1].clamp(-1.0, 1.0) * 127.0).round() as i8,
            (normal[2].clamp(-1.0, 1.0) * 127.0).round() as i8,
        ];
        let mut mesh = Mesh::empty();
        for p in &self.particles {
            let Some(rect) = (if p.magic { magic_rect } else { crit_rect }) else {
                continue;
            };
            let half = 0.1 * p.scale * p.scale_factor();
            let color = p.vertex_color();
            let base = mesh.vertices.len() as u32;
            for (sr, su, cu, cv) in [
                (-1.0f32, -1.0f32, 0.0f32, 0.0f32),
                (1.0, -1.0, 1.0, 0.0),
                (1.0, 1.0, 1.0, 1.0),
                (-1.0, 1.0, 0.0, 1.0),
            ] {
                mesh.vertices.push(Vertex::new(
                    [
                        p.pos[0] + right[0] * sr * half + up[0] * su * half,
                        p.pos[1] + right[1] * sr * half + up[1] * su * half,
                        p.pos[2] + right[2] * sr * half + up[2] * su * half,
                    ],
                    color,
                    uv_in_rect(rect, index.width, index.height, cu, cv),
                    p.light,
                    normal_i8,
                ));
            }
            mesh.indices
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        mesh
    }

    /// [`build_mesh`](CritParticleSystem::build_mesh) with the basis
    /// of a render [`Camera`] (degrees), via `hand::camera_basis`.
    pub fn build_mesh_for_camera(&self, cam: &Camera, index: &AtlasIndex) -> Mesh {
        let yaw = if cam.yaw.is_finite() {
            cam.yaw.to_radians()
        } else {
            0.0
        };
        let pitch = if cam.pitch.is_finite() {
            cam.pitch.to_radians()
        } else {
            0.0
        };
        let (right, up, _forward) = crate::hand::camera_basis(yaw, pitch);
        self.build_mesh(right, up, index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc189_core::BlockId;
    use std::collections::BTreeMap;

    fn state(id: u8) -> BlockState {
        BlockState::new(BlockId(id), 0)
    }

    /// Hand-built atlas: stone at (16,0), grass_side at (32,0),
    /// missingno at (0,0), destroy_stage_N at (N*16, 16). 256x256.
    fn test_atlas() -> AtlasIndex {
        let mut rects = BTreeMap::new();
        rects.insert("missingno".to_string(), [0u16, 0, 16, 16]);
        rects.insert("blocks/stone".to_string(), [16u16, 0, 16, 16]);
        rects.insert("blocks/grass_side".to_string(), [32u16, 0, 16, 16]);
        rects.insert("blocks/dirt".to_string(), [48u16, 0, 16, 16]);
        for n in 0..10u16 {
            rects.insert(format!("blocks/destroy_stage_{n}"), [n * 16, 16, 16, 16]);
        }
        AtlasIndex {
            rects,
            width: 256,
            height: 256,
            skipped: Vec::new(),
        }
    }

    fn assert_near(a: f32, b: f32, eps: f32, what: &str) {
        assert!((a - b).abs() <= eps, "{what}: {a} vs {b} (eps {eps})");
    }

    fn mesh_bounds(mesh: &Mesh) -> ([f32; 3], [f32; 3]) {
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for v in &mesh.vertices {
            for i in 0..3 {
                lo[i] = lo[i].min(v.pos[i]);
                hi[i] = hi[i].max(v.pos[i]);
            }
        }
        (lo, hi)
    }

    #[test]
    fn crack_stage_mapping_table() {
        let table: [(f32, u8); 16] = [
            (0.0, 0),
            (0.09, 0),
            (0.1, 1),
            (0.19, 1),
            (0.2, 2),
            (0.35, 3),
            (0.5, 5),
            (0.55, 5),
            (0.8, 8),
            (0.89, 8),
            (0.9, 9),
            (0.99, 9),
            (1.0, 9),
            (1.5, 9),
            (-0.5, 0),
            (f32::NAN, 0),
        ];
        for (progress, want) in table {
            assert_eq!(crack_stage(progress), want, "progress {progress}");
        }
        assert_eq!(crack_stage(f32::INFINITY), 9);
        assert_eq!(crack_stage(f32::NEG_INFINITY), 0);
        // Names: exact stage names, clamped above 9.
        assert_eq!(crack_texture_name(0), "blocks/destroy_stage_0");
        assert_eq!(crack_texture_name(9), "blocks/destroy_stage_9");
        assert_eq!(crack_texture_name(200), "blocks/destroy_stage_9");
    }

    #[test]
    fn crack_overlay_mesh_bounds_counts_and_uvs() {
        let atlas = test_atlas();
        let pos = BlockPos::new(3, 64, -2);
        let mesh = build_crack_overlay_mesh(pos, 0.0, &atlas);
        assert_eq!(mesh.vertices.len(), 24, "6 faces x 4 verts");
        assert_eq!(mesh.indices.len(), 36);
        let (lo, hi) = mesh_bounds(&mesh);
        let pad = (CRACK_EXPAND - 1.0) * 0.5;
        for i in 0..3 {
            let base = [3.0f32, 64.0, -2.0][i];
            assert_near(lo[i], base - pad, 1e-6, "lo");
            assert_near(hi[i], base + 1.0 + pad, 1e-6, "hi");
            assert_near(hi[i] - lo[i], CRACK_EXPAND, 1e-5, "extent");
            assert!(hi[i] - lo[i] > 1.0, "overlay cube larger than block");
        }
        // Every vertex: full-bright, opaque white, UV inside the
        // stage-0 rect (texels x 0..16, y 16..32 of 256x256, half-texel
        // inset): u in [0.5/256, 15.5/256], v_gl likewise within the
        // flipped band (conversion mirrors mesher::sprite_uv).
        for v in &mesh.vertices {
            assert_eq!(v.color, [255, 255, 255, 255]);
            assert_eq!(v.light, [15, 15]);
            let u = f32::from(v.uv[0]) / 65535.0;
            let v_gl = f32::from(v.uv[1]) / 65535.0;
            assert!(
                (0.4 / 256.0..=15.6 / 256.0).contains(&u),
                "u {u} outside stage-0 rect"
            );
            // GL v is flipped: stage-0 pixel band y 16..32 of 256
            // lands at v_gl = 1 - v_pixel in ~0.873..=0.940.
            assert!(
                (1.0 - 32.6 / 256.0..=1.0 - 15.4 / 256.0).contains(&v_gl),
                "v {v_gl} outside flipped stage-0 band"
            );
        }
        // Index sanity: each quad references its own 4 verts.
        for (i, quad) in mesh.indices.chunks_exact(6).enumerate() {
            assert_eq!(
                quad,
                &[
                    (i * 4) as u32,
                    (i * 4 + 1) as u32,
                    (i * 4 + 2) as u32,
                    (i * 4) as u32,
                    (i * 4 + 2) as u32,
                    (i * 4 + 3) as u32
                ]
            );
        }
    }

    #[test]
    fn crack_overlay_stage_selects_texture_and_missing_sprite_is_empty() {
        let atlas = test_atlas();
        let pos = BlockPos::new(0, 64, 0);
        let early = build_crack_overlay_mesh(pos, 0.05, &atlas);
        let late = build_crack_overlay_mesh(pos, 0.95, &atlas);
        assert_eq!(early.vertices.len(), 24);
        assert_eq!(late.vertices.len(), 24);
        // Stage 9 rect starts at texel x=144 vs stage 0 at x=0: the
        // first corner UVs must differ clearly.
        assert_ne!(early.vertices[0].uv, late.vertices[0].uv);
        let u_late = f32::from(late.vertices[0].uv[0]) / 65535.0;
        assert!(
            u_late > 140.0 / 256.0,
            "stage-9 u {u_late} should sit in the stage-9 rect"
        );
        // Procedural-style atlas without destroy stages: empty mesh,
        // never a missingno cube.
        let mut bare = test_atlas();
        bare.rects.retain(|k, _| !k.contains("destroy_stage"));
        let mesh = build_crack_overlay_mesh(pos, 0.5, &bare);
        assert!(mesh.is_empty(), "missing destroy sprite draws nothing");
        // Zero-dimension index: empty too.
        let zero = AtlasIndex::default();
        assert!(build_crack_overlay_mesh(pos, 0.5, &zero).is_empty());
    }

    #[test]
    fn destroy_stage_files_exist_in_vanilla_tree() {
        // Evidence test (skipped when the local tree is absent, like
        // hand.rs's steve test): destroy_stage_0..9 are real
        // `blocks/` category files the atlas collector packs.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../local-assets/vanilla-1.8.9/assets/minecraft/textures/blocks");
        if !root.is_dir() {
            return;
        }
        for n in 0..=9 {
            let path = root.join(format!("destroy_stage_{n}.png"));
            assert!(path.exists(), "missing {}", path.display());
        }
    }

    #[test]
    fn breaking_info_hand_times_match_vanilla() {
        use mc189_sim::breaking::HeldTool;
        let hand = HeldTool::hand();
        let ticks = |id: u8| {
            breaking_info_from_registry(state(id))
                .breaking_info()
                .break_time_ticks(&hand)
        };
        // Vanilla hand break times (ticks): dirt 15 (0.75 s), stone
        // 150 (7.5 s, unharvestable divisor), glass 9, obsidian 5000.
        assert_eq!(ticks(3), Some(15), "dirt");
        assert_eq!(ticks(1), Some(150), "stone by hand");
        assert_eq!(ticks(20), Some(9), "glass");
        assert_eq!(ticks(49), Some(5000), "obsidian by hand");
        assert_eq!(ticks(7), None, "bedrock unbreakable in survival");
        // Wooden pickaxe (item 270) on stone: ceil(1.5*30/2) = 23.
        let wood_pick = HeldTool::from_item_id(270);
        assert_eq!(
            breaking_info_from_registry(state(1))
                .breaking_info()
                .break_time_ticks(&wood_pick),
            Some(23),
            "stone by wood pick"
        );
        // Unknown-id fallback row: hardness 1.0 hand = 30 ticks.
        assert_eq!(ticks(200), Some(30), "fallback row");
    }

    #[test]
    fn breaking_info_from_registry_table() {
        use mc189_sim::breaking::{DropMetaRule as SimMeta, HeldTool};

        // Stone: drops cobblestone (item 4, fixed meta 0), pickaxe.
        let stone = breaking_info_from_registry(state(1));
        assert_eq!(stone.hardness, 1.5);
        assert_eq!(stone.tool, ToolKind::Pickaxe);
        assert_eq!(stone.min_level, 0);
        assert_eq!(stone.drops.len(), 1);
        assert_eq!(stone.drops[0].item_id, 4);
        assert_eq!(stone.drops[0].meta_rule, SimMeta::Fixed(0));
        assert_eq!((stone.drops[0].count_min, stone.drops[0].count_max), (1, 1));
        assert_eq!(stone.drops[0].chance, 1.0);
        assert!(!stone.drops[0].fortune_applies);
        // The Silk Touch row is carried (item 1, block meta) even
        // though held tools never set the silk flag today.
        let silk = stone.silk_drop.expect("stone silk row");
        assert_eq!(silk.item_id, 1);
        assert_eq!(silk.meta_rule, SimMeta::BlockMeta);

        // Diamond ore: drops diamond (264) with Fortune; iron and
        // gold ore drop one raw item each without Fortune.
        let diamond = breaking_info_from_registry(state(56));
        assert_eq!(diamond.drops[0].item_id, 264);
        assert!(diamond.drops[0].fortune_applies);
        assert_eq!(diamond.min_level, 2);
        let iron = breaking_info_from_registry(state(15));
        assert_eq!(iron.drops[0].item_id, 265);
        assert!(!iron.drops[0].fortune_applies);
        let gold = breaking_info_from_registry(state(14));
        assert_eq!(gold.drops[0].item_id, 266);
        assert!(!gold.drops[0].fortune_applies);

        // Leaves: a 5% sapling entry with species-masked meta, and
        // the leaves surface for the shears speed rule.
        let leaves = breaking_info_from_registry(state(18));
        assert_eq!(leaves.surface, BlockSurface::Leaves);
        assert_eq!(leaves.speed_tool, ToolKind::Shears);
        assert_eq!(leaves.drops.len(), 1);
        assert_eq!(leaves.drops[0].item_id, 6);
        assert!(
            (leaves.drops[0].chance - 0.05).abs() < 1e-6,
            "leaves sapling chance {}",
            leaves.drops[0].chance
        );
        assert_eq!(leaves.drops[0].meta_rule, SimMeta::BlockMetaMasked(3));

        // Species-masked meta carries through for logs.
        let log = breaking_info_from_registry(state(17));
        assert_eq!(log.drops[0].meta_rule, SimMeta::BlockMetaMasked(3));

        // Bedrock: unbreakable outside creative.
        let bedrock = breaking_info_from_registry(state(7));
        assert_eq!(bedrock.hardness, -1.0);
        assert_eq!(
            bedrock.breaking_info().break_time_ticks(&HeldTool::hand()),
            None
        );

        // Unknown ids use the documented fallback row (hardness
        // 1.0, hand, no drops).
        let unknown = breaking_info_from_registry(state(200));
        assert_eq!(unknown.hardness, 1.0);
        assert_eq!(unknown.tool, ToolKind::Hand);
        assert!(unknown.drops.is_empty());
        assert!(unknown.silk_drop.is_none());
    }

    #[test]
    fn breaking_tick_drives_crack_progress_to_completion() {
        use mc189_sim::breaking::{
            tick_breaking, BreakEvent, BreakTickInput, BreakingState, HeldTool,
        };
        use mc189_sim::gamemode::GameMode;
        let pos = BlockPos::new(1, 64, 2);
        let owned = breaking_info_from_registry(state(3)); // dirt: 15 ticks by hand
        let info = owned.breaking_info();
        let mut st: Option<BreakingState> = None;
        let mut rng = JavaRandom::new(1);
        let mk = |held: bool| BreakTickInput {
            held_attack: held,
            pos,
            target: state(3),
            info: &info,
            tool: HeldTool::hand(),
            gamemode: GameMode::Survival,
            item_allows_break: false,
        };
        // 14 ticks: monotonic progress, crack stage reaches 9.
        let mut last = 0.0f32;
        for _ in 0..14 {
            match tick_breaking(&mut st, &mk(true), &mut rng) {
                BreakEvent::Progress(p) => {
                    assert!(p > last, "progress monotonic: {last} -> {p}");
                    last = p;
                }
                other => panic!("expected Progress, got {other:?}"),
            }
        }
        assert_near(last, 14.0 / 15.0, 1e-5, "dirt progress after 14 ticks");
        assert_eq!(crack_stage(last), 9);
        // Progress feeds this module's overlay directly.
        let mesh = build_crack_overlay_mesh(pos, last, &test_atlas());
        assert_eq!(mesh.vertices.len(), 24);
        // Tick 15 completes: state cleared, and the rolled drops
        // carry one dirt item (meta from the block state).
        match tick_breaking(&mut st, &mk(true), &mut rng) {
            BreakEvent::Completed(c) => {
                assert_eq!(c.pos, pos);
                assert_eq!(c.target, state(3));
                assert!(!c.instant);
                assert_eq!(c.drops, vec![mc189_sim::inventory::ItemStack::new(3, 1, 0)]);
            }
            other => panic!("expected Completed, got {other:?}"),
        }
        assert!(st.is_none(), "state cleared on completion");
        // Release mid-break clears via Idle.
        let _ = tick_breaking(&mut st, &mk(true), &mut rng);
        assert!(st.is_some());
        assert_eq!(
            tick_breaking(&mut st, &mk(false), &mut rng),
            BreakEvent::Idle
        );
        assert!(st.is_none(), "state cleared on release");
    }

    #[test]
    fn spawn_burst_count_bounds_and_air_noop() {
        let atlas = test_atlas();
        let mut sys = ParticleSystem::new(42);
        let pos = BlockPos::new(8, 64, 8);
        let n = sys.spawn_burst(pos, state(1), &atlas, [3, 12]);
        assert_eq!(n, BURST_COUNT);
        assert_eq!(sys.len(), BURST_COUNT);
        assert!(!sys.is_empty());
        for p in &sys.particles {
            assert_near(p.age, 0.0, 1e-9, "fresh age");
            assert!(
                (0.5..=1.0).contains(&p.life),
                "life {} in 0.5..=1.0",
                p.life
            );
            assert!(
                (0.02..=0.05).contains(&p.size),
                "size {} in 0.02..=0.05",
                p.size
            );
            assert!(
                (-0.5..=0.5).contains(&p.vel[0]) && (-0.5..=0.5).contains(&p.vel[2]),
                "horizontal vel {:?}",
                p.vel
            );
            assert!(
                (0.25..=1.0).contains(&p.vel[1]),
                "up-biased vel_y {}",
                p.vel[1]
            );
            for i in 0..3 {
                let base = [8.0f32, 64.0, 8.0][i];
                assert!(
                    (base + 0.1..=base + 0.9).contains(&p.pos[i]),
                    "spawn pos {:?} inside block",
                    p.pos
                );
            }
            // Sub-rect inside the stone sprite (16,0,16,16), 3x3 max.
            assert!(p.subrect[0] >= 16 && p.subrect[0] + p.subrect[2] <= 32);
            assert!(p.subrect[1] + p.subrect[3] <= 16);
            assert!(p.subrect[2] >= 1 && p.subrect[2] <= 3);
            assert_eq!(p.light, [3, 12]);
            assert_eq!(p.alpha(), 255, "fresh particle opaque");
            assert_near(p.scale_factor(), 1.0, 1e-6, "fresh scale");
        }
        // Air spawns nothing.
        let mut air = ParticleSystem::new(42);
        assert_eq!(air.spawn_burst(pos, BlockState::AIR, &atlas, [15, 15]), 0);
        assert!(air.is_empty());
    }

    #[test]
    fn spawn_burst_is_deterministic_per_seed() {
        let atlas = test_atlas();
        let pos = BlockPos::new(0, 64, 0);
        let mut a = ParticleSystem::new(1234);
        let mut b = ParticleSystem::new(1234);
        a.spawn_burst(pos, state(1), &atlas, [15, 15]);
        b.spawn_burst(pos, state(1), &atlas, [15, 15]);
        assert_eq!(a.particles, b.particles, "same seed, same burst");
        let mut c = ParticleSystem::new(98765);
        c.spawn_burst(pos, state(1), &atlas, [15, 15]);
        assert_ne!(a.particles, c.particles, "different seed, different burst");
    }

    #[test]
    fn update_moves_gravity_drags_and_expires() {
        let atlas = test_atlas();
        let mut sys = ParticleSystem::new(7);
        sys.spawn_burst(BlockPos::new(0, 64, 0), state(1), &atlas, [15, 15]);
        let before: Vec<Particle> = sys.particles.clone();
        // dt guards: 0 / negative / NaN change nothing.
        for bad in [0.0f32, -1.0, f32::NAN, f32::INFINITY] {
            sys.update(bad);
            assert_eq!(sys.particles, before, "dt {bad} must be a no-op");
        }
        sys.update(0.1);
        assert_eq!(sys.len(), before.len(), "nothing expires at 0.1s");
        let mut moved = 0;
        let mut vy_sum_before = 0.0f32;
        let mut vy_sum_after = 0.0f32;
        for (new, old) in sys.particles.iter().zip(before.iter()) {
            assert_near(new.age, 0.1, 1e-6, "age advanced");
            if new.pos != old.pos {
                moved += 1;
            }
            vy_sum_before += old.vel[1];
            vy_sum_after += new.vel[1];
        }
        assert!(moved > 0, "particles moved");
        assert!(
            vy_sum_after < vy_sum_before,
            "gravity+drag lowers vy sum {vy_sum_before} -> {vy_sum_after}"
        );
        // Past every life (max 1.0s): all expired.
        sys.update(2.0);
        assert!(sys.is_empty(), "all particles expired after 2.1s total");
        // update on empty is a quiet no-op.
        sys.update(0.5);
        assert!(sys.is_empty());
    }

    #[test]
    fn billboard_corners_face_camera_plane() {
        let atlas = test_atlas();
        let mut sys = ParticleSystem::new(99);
        sys.spawn_burst(BlockPos::new(8, 64, 8), state(1), &atlas, [15, 15]);
        // Camera facing south (+Z): right = -X, up = +Y, forward = +Z.
        let mesh = sys.build_mesh([-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], &atlas);
        assert_eq!(mesh.vertices.len(), BURST_COUNT * 4);
        assert_eq!(mesh.indices.len(), BURST_COUNT * 6);
        for (qi, p) in sys.particles.iter().enumerate() {
            let quad = &mesh.vertices[qi * 4..qi * 4 + 4];
            for v in quad {
                let off = [
                    v.pos[0] - p.pos[0],
                    v.pos[1] - p.pos[1],
                    v.pos[2] - p.pos[2],
                ];
                // Billboard plane: zero component along forward (+Z).
                assert_near(off[2], 0.0, 1e-6, "corner on billboard plane");
                assert_eq!(v.normal, [0, 0, -127], "normal = cross(right, up)");
                assert_eq!(v.light, [15, 15]);
            }
            // Quad spans a positive width across right and height
            // across up (spin keeps both extents > 0 for a square).
            let span = |axis: [f32; 3]| -> f32 {
                let dots: Vec<f32> = quad
                    .iter()
                    .map(|v| {
                        dot(
                            [
                                v.pos[0] - p.pos[0],
                                v.pos[1] - p.pos[1],
                                v.pos[2] - p.pos[2],
                            ],
                            axis,
                        )
                    })
                    .collect();
                dots.iter().copied().fold(f32::MIN, f32::max)
                    - dots.iter().copied().fold(f32::MAX, f32::min)
            };
            assert!(span([-1.0, 0.0, 0.0]) > 0.0, "right span");
            assert!(span([0.0, 1.0, 0.0]) > 0.0, "up span");
        }
        // Degenerate basis / empty system / zero-dim atlas: empty mesh.
        assert!(sys.build_mesh([0.0; 3], [0.0, 1.0, 0.0], &atlas).is_empty());
        assert!(sys
            .build_mesh([-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], &AtlasIndex::default())
            .is_empty());
        let empty = ParticleSystem::new(1);
        assert!(empty
            .build_mesh([-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], &atlas)
            .is_empty());
    }

    #[test]
    fn billboard_shrinks_and_fades_with_age() {
        let atlas = test_atlas();
        let mut sys = ParticleSystem::new(2024);
        sys.spawn_burst(BlockPos::new(8, 64, 8), state(1), &atlas, [15, 15]);
        let right = [-1.0, 0.0, 0.0];
        let up = [0.0, 1.0, 0.0];
        let width_of = |mesh: &Mesh, p: &Particle| -> f32 {
            // Quad 0 extent along world X (spin mixes axes, but the
            // corner set's X span shrinks with the scale factor).
            let c = &mesh.vertices[0..4];
            let mut lo = f32::INFINITY;
            let mut hi = f32::NEG_INFINITY;
            for v in c {
                lo = lo.min(v.pos[0]);
                hi = hi.max(v.pos[0]);
            }
            let _ = p;
            hi - lo
        };
        let before = sys.build_mesh(right, up, &atlas);
        let w0 = width_of(&before, &sys.particles[0]);
        let life0 = sys.particles[0].life;
        // Age particle 0 to 80% of its life (others may expire; quad 0
        // is min-age ordered by spawn, still index 0 if alive).
        sys.update(life0 * 0.8);
        assert!(!sys.is_empty());
        let after = sys.build_mesh(right, up, &atlas);
        let w1 = width_of(&after, &sys.particles[0]);
        assert!(w1 < w0, "quad shrinks with age: {w0} -> {w1} (particle 0)");
        // At 80% age remaining_frac=0.2 < 0.35: faded alpha < 255.
        assert!(
            sys.particles[0].alpha() < 255,
            "aged particle fades, alpha={}",
            sys.particles[0].alpha()
        );
        let alpha0 = after.vertices[0].color[3];
        assert!(alpha0 < 255, "mesh carries the fade, alpha={alpha0}");
    }

    #[test]
    fn build_mesh_for_camera_matches_explicit_basis() {
        let atlas = test_atlas();
        let mut sys = ParticleSystem::new(5);
        sys.spawn_burst(BlockPos::new(8, 64, 8), state(1), &atlas, [15, 15]);
        // yaw 0 / pitch 0 camera (degrees): matches hand::camera_basis
        // (right=-X, up=+Y), so meshes agree vertex-for-vertex.
        let cam = Camera {
            pos: [8.5, 65.62, 8.5],
            yaw: 0.0,
            pitch: 0.0,
            fov: 75.0,
        };
        let via_cam = sys.build_mesh_for_camera(&cam, &atlas);
        let via_basis = sys.build_mesh([-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], &atlas);
        assert_eq!(via_cam.vertices.len(), via_basis.vertices.len());
        assert_eq!(via_cam.vertices, via_basis.vertices);
    }

    // --- Crit particles + sprite injection ---

    fn crit_test_atlas() -> AtlasIndex {
        let mut rects = BTreeMap::new();
        rects.insert("particle/crit".to_string(), [16u16, 16, 8, 8]);
        rects.insert("particle/crit_magic".to_string(), [24u16, 16, 8, 8]);
        rects.insert("missingno".to_string(), [0u16, 0, 16, 16]);
        AtlasIndex {
            rects,
            width: 64,
            height: 64,
            skipped: Vec::new(),
        }
    }

    fn synthetic_sheet() -> DecodedPng {
        let mut pixels = vec![0u8; 128 * 128 * 4];
        let put = |pixels: &mut Vec<u8>, x: usize, y: usize, rgba: [u8; 4]| {
            let i = (y * 128 + x) * 4;
            pixels[i..i + 4].copy_from_slice(&rgba);
        };
        for y in 32..40 {
            for x in 8..16 {
                put(&mut pixels, x, y, [255, 255, 255, 255]);
            }
        }
        put(&mut pixels, 8, 32, [206, 206, 206, 255]);
        for y in 32..40 {
            for x in 16..24 {
                put(&mut pixels, x, y, [200, 210, 220, 255]);
            }
        }
        DecodedPng {
            width: 128,
            height: 128,
            pixels,
        }
    }

    fn blank_atlas(w: u32, h: u32) -> AtlasImage {
        AtlasImage {
            width: w,
            height: h,
            pixels: vec![0u8; (w * h * 4) as usize],
        }
    }

    fn pixel_at(img: &AtlasImage, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * img.width + x) * 4) as usize;
        img.pixels[i..i + 4].try_into().unwrap()
    }

    #[test]
    fn crit_constants_match_derived_sheet_rects() {
        assert_eq!(CRIT_RECT_SRC, [8, 32, 8, 8]);
        assert_eq!(CRIT_MAGIC_RECT_SRC, [16, 32, 8, 8]);
        assert_eq!(CRIT_ATLAS_NAME, "particle/crit");
        assert_eq!(CRIT_MAGIC_ATLAS_NAME, "particle/crit_magic");
        assert_eq!(CRIT_LAYER, RenderLayer::Entity);
        assert_eq!(CRIT_EMITTER_TICKS, 3);
        assert_eq!(CRIT_EMITTER_SAMPLES, 16);
    }

    #[test]
    fn inject_crit_sprites_copies_pixels_and_registers_rects() {
        let sheet = synthetic_sheet();
        let mut image = blank_atlas(64, 64);
        let mut index = AtlasIndex {
            rects: BTreeMap::from([("entity/pig/pig".to_string(), [0u16, 0, 16, 16])]),
            width: 64,
            height: 64,
            skipped: Vec::new(),
        };
        assert!(inject_crit_sprites_from_sheet(
            &sheet, &mut image, &mut index
        ));
        let crit = index.get(CRIT_ATLAS_NAME).expect("crit rect");
        let magic = index.get(CRIT_MAGIC_ATLAS_NAME).expect("magic rect");
        assert_eq!([crit[2], crit[3]], [8, 8]);
        assert_eq!([magic[2], magic[3]], [8, 8]);
        // No overlap with the pre-existing pig rect (with 1px gap).
        let disjoint = |a: [u16; 4], b: [u16; 4]| {
            a[0] + a[2] < b[0] || b[0] + b[2] < a[0] || a[1] + a[3] < b[1] || b[1] + b[3] < a[1]
        };
        assert!(disjoint(crit, [0, 0, 16, 16]), "crit {crit:?} clear of pig");
        assert!(
            disjoint(magic, [0, 0, 16, 16]),
            "magic {magic:?} clear of pig"
        );
        assert_eq!(
            (magic[0], magic[1]),
            (crit[0] + 8, crit[1]),
            "sprites side by side, exactly adjacent"
        );
        // Pixels copied verbatim from the sheet rects.
        assert_eq!(
            pixel_at(&image, u32::from(crit[0]), u32::from(crit[1])),
            [206, 206, 206, 255]
        );
        assert_eq!(
            pixel_at(&image, u32::from(crit[0]) + 1, u32::from(crit[1])),
            [255, 255, 255, 255]
        );
        assert_eq!(
            pixel_at(&image, u32::from(magic[0]), u32::from(magic[1])),
            [200, 210, 220, 255]
        );
        // Idempotent: a second call keeps the same rects.
        let before = (crit, magic);
        assert!(inject_crit_sprites_from_sheet(
            &sheet, &mut image, &mut index
        ));
        assert_eq!(index.get(CRIT_ATLAS_NAME), Some(before.0));
        assert_eq!(index.get(CRIT_MAGIC_ATLAS_NAME), Some(before.1));
    }

    #[test]
    fn inject_crit_sprites_no_space_or_bad_sheet_fails_cleanly() {
        let sheet = synthetic_sheet();
        // Fully occupied 16x8 atlas: no free block.
        let mut image = blank_atlas(16, 8);
        let mut index = AtlasIndex {
            rects: BTreeMap::from([("entity/pig/pig".to_string(), [0u16, 0, 16, 8])]),
            width: 16,
            height: 8,
            skipped: Vec::new(),
        };
        assert!(!inject_crit_sprites_from_sheet(
            &sheet, &mut image, &mut index
        ));
        assert!(
            index.get(CRIT_ATLAS_NAME).is_none(),
            "no partial registration"
        );
        // Undersized sheet.
        let tiny = DecodedPng {
            width: 16,
            height: 16,
            pixels: vec![0u8; 16 * 16 * 4],
        };
        let mut image2 = blank_atlas(64, 64);
        let mut index2 = AtlasIndex {
            width: 64,
            height: 64,
            ..Default::default()
        };
        assert!(!inject_crit_sprites_from_sheet(
            &tiny,
            &mut image2,
            &mut index2
        ));
        assert!(index2.get(CRIT_ATLAS_NAME).is_none());
    }

    #[test]
    fn crit_spawn_deterministic_counts_bounds_and_tint() {
        let mut sys = CritParticleSystem::new(7);
        let first = sys.spawn_crit([0.5, 64.0, 0.5], 0.9, 0.9, [3, 12], false);
        assert!(first <= CRIT_EMITTER_SAMPLES, "pass count {first}");
        assert_eq!(sys.len(), first);
        let tint0 = sys.particles()[0].tint;
        for p in sys.particles() {
            assert!(
                p.vel[0].abs() <= 0.04 && p.vel[2].abs() <= 0.04,
                "horizontal vel {:?}",
                p.vel
            );
            assert!(
                (-0.032..=0.048).contains(&p.vel[1]),
                "vertical vel {} (0.04*(d1+0.2))",
                p.vel[1]
            );
            assert!(
                (4..=10).contains(&p.max_age_ticks),
                "life {}",
                p.max_age_ticks
            );
            assert_eq!(p.tint[0], p.tint[1], "normal crit gray channels equal");
            assert_eq!(p.tint[1], p.tint[2]);
            assert!((0.6..=0.9).contains(&p.tint[0]), "gray {}", p.tint[0]);
            // Spawn box: offsets bounded by width/4, height/4 around centre.
            assert!(
                (0.5 - 0.23..=0.5 + 0.23).contains(&p.pos[0]),
                "spawn x {}",
                p.pos[0]
            );
            assert!(
                (64.0 + 0.45 - 0.23..=64.0 + 0.45 + 0.23).contains(&p.pos[1]),
                "spawn y {}",
                p.pos[1]
            );
            assert_eq!(p.light, [3, 12]);
            assert!((p.scale_factor() - 1.0).abs() < 1e-6, "fresh scale factor");
            assert_eq!(p.vertex_color()[3], 255);
        }
        // Two more emitter passes arrive over the next two ticks;
        // nothing expires yet (min life 4 ticks).
        sys.update(0.05);
        sys.update(0.05);
        assert!(sys.len() >= first, "passes only add");
        assert!(
            sys.len() <= 3 * CRIT_EMITTER_SAMPLES,
            "3 passes max: {}",
            sys.len()
        );
        // Tint decayed exactly one green/blue step per tick (2 ticks
        // for particle 0): g *= 0.96^2, b *= 0.9^2, r unchanged.
        if !sys.particles().is_empty() {
            let t = sys.particles()[0].tint;
            assert_near(t[0], tint0[0], 1e-6, "red undecayed");
            assert_near(t[1], tint0[1] * 0.96 * 0.96, 1e-5, "green decay");
            assert_near(t[2], tint0[2] * 0.9 * 0.9, 1e-5, "blue decay");
        }
        // Determinism.
        let mut a = CritParticleSystem::new(99);
        let mut b = CritParticleSystem::new(99);
        a.spawn_crit([0.0, 64.0, 0.0], 0.9, 0.9, [15, 15], false);
        b.spawn_crit([0.0, 64.0, 0.0], 0.9, 0.9, [15, 15], false);
        a.update(0.1);
        b.update(0.1);
        assert_eq!(a.particles(), b.particles(), "same seed, same burst");
        // Magic tint ratios: (0.3g, 0.8g, g).
        let mut m = CritParticleSystem::new(5);
        m.spawn_crit([0.0, 64.0, 0.0], 0.9, 0.9, [15, 15], true);
        for p in m.particles() {
            assert!(p.magic);
            assert_near(p.tint[0] / p.tint[2], 0.3, 1e-6, "magic r/b");
            assert_near(p.tint[1] / p.tint[2], 0.8, 1e-6, "magic g/b");
        }
    }

    #[test]
    fn crit_mesh_uvs_inside_rects_and_tint_channels() {
        let atlas = crit_test_atlas();
        let mut sys = CritParticleSystem::new(11);
        sys.spawn_crit([0.5, 64.0, 0.5], 0.9, 0.9, [15, 15], false);
        assert!(!sys.is_empty());
        let mesh = sys.build_mesh([-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], &atlas);
        assert_eq!(mesh.vertices.len(), sys.len() * 4);
        assert_eq!(mesh.indices.len(), sys.len() * 6);
        for v in &mesh.vertices {
            let u = f32::from(v.uv[0]) / 65535.0;
            let v_gl = f32::from(v.uv[1]) / 65535.0;
            // CRIT rect texels x 16..24, y 16..24 of 64x64 (half-texel
            // inset inside), GL v flipped.
            assert!(
                (15.0 / 64.0..=25.0 / 64.0).contains(&u),
                "u {u} in crit band"
            );
            assert!(
                (1.0 - 25.0 / 64.0..=1.0 - 15.0 / 64.0).contains(&v_gl),
                "v {v_gl} in flipped crit band"
            );
            assert_eq!(v.color[0], v.color[1], "normal crit r==g");
            assert_eq!(v.color[1], v.color[2], "normal crit g==b");
            assert_eq!(v.color[3], 255);
            assert_eq!(v.light, [15, 15]);
        }
        // Magic: r < g < b vertex colours, UVs in the magic band.
        let mut m = CritParticleSystem::new(12);
        m.spawn_crit([0.5, 64.0, 0.5], 0.9, 0.9, [15, 15], true);
        let mm = m.build_mesh([-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], &atlas);
        assert!(!mm.is_empty());
        for v in &mm.vertices {
            let u = f32::from(v.uv[0]) / 65535.0;
            assert!(
                (23.0 / 64.0..=33.0 / 64.0).contains(&u),
                "u {u} in magic band"
            );
            assert!(
                v.color[0] < v.color[1] && v.color[1] < v.color[2],
                "magic tint {:?}",
                v.color
            );
        }
        // Missing sprites: empty mesh, never missingno.
        let bare = AtlasIndex {
            rects: BTreeMap::from([("missingno".to_string(), [0u16, 0, 16, 16])]),
            width: 64,
            height: 64,
            skipped: Vec::new(),
        };
        assert!(sys
            .build_mesh([-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], &bare)
            .is_empty());
        // Camera-basis path agrees with the explicit basis.
        let cam = Camera {
            pos: [0.5, 65.62, 0.5],
            yaw: 0.0,
            pitch: 0.0,
            fov: 75.0,
        };
        assert_eq!(
            sys.build_mesh_for_camera(&cam, &atlas).vertices,
            sys.build_mesh([-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], &atlas)
                .vertices
        );
    }

    #[test]
    fn puff_spawns_gray_magic_particles() {
        let mut sys = CritParticleSystem::new(21);
        let n = sys.spawn_puff([0.5, 64.0, 0.5], 0.9, 0.9, [15, 15]);
        assert_eq!(n, PUFF_COUNT);
        assert_eq!(sys.len(), PUFF_COUNT);
        for p in sys.particles() {
            assert!(p.magic, "puff uses the magic sprite");
            assert_eq!(p.tint[0], p.tint[1], "gray puff");
            assert_eq!(p.tint[1], p.tint[2]);
            assert!(
                (12..=19).contains(&p.max_age_ticks),
                "puff life {}",
                p.max_age_ticks
            );
            assert!(
                p.vel[0].abs() <= 0.05 && p.vel[2].abs() <= 0.05,
                "puff vel {:?}",
                p.vel
            );
        }
        // Deterministic per seed.
        let mut again = CritParticleSystem::new(21);
        again.spawn_puff([0.5, 64.0, 0.5], 0.9, 0.9, [15, 15]);
        assert_eq!(again.particles(), sys.particles());
    }

    #[test]
    fn real_particles_sheet_injects_into_entity_atlas() {
        // Evidence test (skipped when the local tree is absent):
        // the real vanilla sheet decodes and both sprites land in a
        // free block of a blank entity atlas.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../local-assets/vanilla-1.8.9");
        if !root
            .join("assets/minecraft/textures/particle/particles.png")
            .is_file()
        {
            return;
        }
        let mut image = blank_atlas(64, 64);
        let mut index = AtlasIndex {
            rects: BTreeMap::from([("entity/pig/pig".to_string(), [0u16, 0, 16, 16])]),
            width: 64,
            height: 64,
            skipped: Vec::new(),
        };
        assert!(inject_crit_sprites(&root, &mut image, &mut index));
        assert!(index.get(CRIT_ATLAS_NAME).is_some());
        assert!(index.get(CRIT_MAGIC_ATLAS_NAME).is_some());
    }
}
