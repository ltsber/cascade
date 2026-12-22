//! First-person hand + held-item rendering.
//!
//! Vanilla 1.8.9 renders the right arm and the held item in view
//! space (`ItemRenderer.renderItemInFirstPerson` / `renderPlayerArm`):
//! an equip translate of roughly (0.56, -0.52, -0.72) in view space
//! (right, up, backward), arm swing rotations driven by
//! `getSwingProgress` over a 6-tick swing, walk bobbing from the
//! distance-walked counter, and an eating pose that raises the item
//! to the face. Confidence: MEDIUM on the exact vanilla constants
//! (recalled from the 1.8.9 MCP shape of the code, not re-derived
//! from a decompile here); HIGH on the qualitative contract —
//! bottom-right anchor, 6-tick swing, bob while walking, eat pose.
//!
//! This module cannot change the renderer's camera pass (edit
//! scope), so the hand is built each frame as ordinary world-space
//! boxes positioned relative to the eye/camera basis
//! (`eye + right*x + up*y + forward*z` in view coordinates; view
//! offsets below are documented approximations of vanilla's
//! transform, tuned to sit bottom-right at fov 75) and drawn after
//! the chunks with the existing `draw_mesh` path.
//! Known limitation vs vanilla: the hand depth-tests against the
//! world (vanilla renders the hand with depth cleared, so it never
//! clips into a wall); keeping every hand vertex well past the
//! near plane (0.1) keeps it visible in normal play.
//!
//! Textures: the held block item is a textured cube whose faces
//! take sprite names from `mc189_render::mesher::texture_name_for`
//! (the same table the mesher uses; grass top/bottom and log
//! end/side therefore come out right). The arm uses the right-arm
//! region of the vanilla player skin (`entity/steve.png`, 64x64):
//! box texture offset (40, 16), 4x12x4 (confidence HIGH — verified
//! against the local file: the (44,16) 4x4 cap is sleeve teal,
//! the (48,16) 4x4 cap is skin, and the side strip at y=20..32 is
//! teal for 4 rows then skin for 8). The atlas collector only
//! packs `blocks/` + `items/`, so [`extend_atlas_with_arm`]
//! extends the already-built atlas canvas (height to the next
//! power of two, width unchanged so existing row strides and
//! sprite UVs stay valid), copies that 16x16 region into the new
//! rows and registers it as `entity/steve_arm` in the
//! `AtlasIndex` — all before `play.rs` uploads the atlas via
//! `set_atlas`/`set_atlas_index` (no render-crate change).

use mc189_core::{BlockId, BlockState};
use mc189_render::atlas::{decode_png, AtlasIndex};
use mc189_render::mesher::{texture_name_for, FaceDir};
use mc189_render::{AtlasImage, Mesh, RenderLayer, Vertex};
use std::collections::BTreeMap;

/// Swing duration in game ticks (20 ticks/sec => 0.3 s). Vanilla
/// `EntityLivingBase.swing` uses a 6-tick swing-progress cycle
/// (MEDIUM confidence on the constant, HIGH on the feel).
pub const SWING_DURATION_TICKS: f32 = 6.0;
/// Peak arm pitch during a swing, radians (~57 degrees;
/// retuned from 1.15 so the swing peak clears near plane 0.1).
pub const SWING_MAX_ANGLE: f32 = 1.0;
/// Atlas sprite name registered for the copied steve arm region.
pub const ARM_TEXTURE_NAME: &str = "entity/steve_arm";

/// Idle item centre in view coordinates (right, up, forward-from-eye).
/// Tuned from live captures (WIRE): the earlier (0.42, -0.38, 0.62)
/// projected the 0.28 cube to ~29% of screen height, clipped at
/// the bottom, with the forearm off-screen. Now at fov 75 / 16:9
/// the centre sits at NDC ~(0.48, -0.41) — cube fully on-screen
/// bottom-right at ~19% of screen height, wrist just below it,
/// forearm entering from the corner.
const IDLE_ITEM_CENTER: [f32; 3] = [0.62, -0.30, 0.95];
/// Eating item centre: raised toward the face centre.
const EAT_ITEM_CENTER: [f32; 3] = [0.34, -0.06, 0.80];
/// Idle wrist point (item rests just in front/above it). Kept
/// just inside the bottom edge in projection (NDC y ~ -0.95 at
/// fov 75) so the forearm end is visible at the item's lower
/// edge instead of being projected off-screen.
const IDLE_WRIST: [f32; 3] = [0.52, -0.44, 0.82];
const EAT_WRIST: [f32; 3] = [0.40, -0.26, 0.72];
/// Elbow/shoulder pivot: off-screen bottom-right; the visible
/// forearm enters the frame from the corner, as in vanilla.
const ELBOW: [f32; 3] = [0.95, -0.85, 0.55];
/// Held-cube half extent (0.28 blocks across on screen).
const ITEM_HALF: f32 = 0.14;
/// Arm cross-section half extent (0.14 blocks across).
const ARM_HALF_WIDTH: f32 = 0.07;

// ---------------------------------------------------------------------------
// Small vector helpers ([f32; 3] throughout; world or view space labelled
// at each use site — view space here is (right, up, forward)).
// ---------------------------------------------------------------------------

type V3 = [f32; 3];

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn scale(a: V3, s: f32) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn len(a: V3) -> f32 {
    dot(a, a).sqrt()
}
fn norm(a: V3) -> V3 {
    let l = len(a);
    if l > 1e-9 {
        scale(a, 1.0 / l)
    } else {
        [0.0, 1.0, 0.0]
    }
}
fn lerp3(a: V3, b: V3, t: f32) -> V3 {
    add(a, scale(sub(b, a), t))
}

/// Rotate a vector expressed in view coordinates (right, up, forward).
/// The (right, up, forward) frame is left-handed, so the rotation
/// formulas carry the signs worked out from the world-space
/// Rodrigues rule with right x up = -forward etc.:
/// - about right (axis 0): up rotates toward -forward for +angle,
/// - about up (axis 1): right rotates toward +forward for +angle,
/// - about forward (axis 2): right rotates toward -up for +angle.
fn rotate_view(v: V3, axis: usize, angle: f32) -> V3 {
    let (s, c) = angle.sin_cos();
    match axis {
        0 => [v[0], v[1] * c + v[2] * s, -v[1] * s + v[2] * c],
        1 => [v[0] * c - v[2] * s, v[1], v[0] * s + v[2] * c],
        _ => [v[0] * c + v[1] * s, -v[0] * s + v[1] * c, v[2]],
    }
}

/// Camera basis `(right, up, forward)` in world space for Minecraft
/// yaw/pitch *radians* (pitch positive = looking down, the
/// `mc189-sim` convention). Matches `Camera::basis` in mc189-render:
/// right = (-cos yaw, 0, -sin yaw) from the horizontal forward, so
/// pitch = +/-90 deg stays well-defined; up = right x forward.
pub fn camera_basis(yaw_rad: f32, pitch_rad: f32) -> (V3, V3, V3) {
    let (sy, cy) = yaw_rad.sin_cos();
    let (sp, cp) = pitch_rad.sin_cos();
    let fwd = [-sy * cp, -sp, cy * cp];
    let right = [-cy, 0.0, -sy];
    let up = cross(right, fwd);
    (right, up, fwd)
}

fn view_to_world_offset(v: V3, basis: (V3, V3, V3)) -> V3 {
    add(
        add(scale(basis.0, v[0]), scale(basis.1, v[1])),
        scale(basis.2, v[2]),
    )
}

fn world_to_view(w: V3, basis: (V3, V3, V3)) -> V3 {
    [dot(w, basis.0), dot(w, basis.1), dot(w, basis.2)]
}

// ---------------------------------------------------------------------------
// Animation state
// ---------------------------------------------------------------------------

/// First-person hand animation state. `play.rs` owns the instance:
/// it calls [`HandState::update_frame`] per rendered frame,
/// [`HandState::observe_tick`] per game tick, and
/// [`HandState::trigger_swing`] on break/place clicks.
#[derive(Debug, Clone, PartialEq)]
pub struct HandState {
    /// Eating pose hook for the eat-state integrator:
    /// set true while the player is eating/drinking; the pose
    /// blends toward the face over ~0.2 s. Defaults false.
    pub eating: bool,
    /// 0.0 (idle pose) .. 1.0 (eating pose); driven by `eating`.
    eat_blend: f32,
    /// Ticks since the swing trigger; None when not swinging.
    swing_age_ticks: Option<f32>,
    /// Horizontal distance walked while grounded (bob driver).
    walk_dist: f64,
    prev_xz: Option<[f64; 2]>,
}

impl Default for HandState {
    fn default() -> Self {
        Self {
            eating: false,
            eat_blend: 0.0,
            swing_age_ticks: None,
            walk_dist: 0.0,
            prev_xz: None,
        }
    }
}

impl HandState {
    pub const fn new() -> Self {
        Self {
            eating: false,
            eat_blend: 0.0,
            swing_age_ticks: None,
            walk_dist: 0.0,
            prev_xz: None,
        }
    }

    /// Start (or restart) the swing animation.
    pub fn trigger_swing(&mut self) {
        self.swing_age_ticks = Some(0.0);
    }

    /// Swing progress in 0..1 while swinging, else None.
    pub fn swing_progress(&self) -> Option<f32> {
        self.swing_age_ticks
            .map(|age| (age / SWING_DURATION_TICKS).clamp(0.0, 1.0))
    }

    /// Feed the player feet position each frame; accumulates
    /// horizontal distance walked while grounded (walk bobbing).
    /// Teleports (large deltas) are ignored so scripted moves and
    /// respawns do not spin the bob phase.
    pub fn note_move(&mut self, pos: [f64; 3], on_ground: bool) {
        let xz = [pos[0], pos[2]];
        if let Some(prev) = self.prev_xz {
            if on_ground {
                let dx = xz[0] - prev[0];
                let dz = xz[1] - prev[1];
                let d = (dx * dx + dz * dz).sqrt();
                if d.is_finite() && d < 2.0 {
                    self.walk_dist += d;
                }
            }
        }
        self.prev_xz = Some(xz);
    }

    /// Per-rendered-frame hook used by play.rs: easies the eating
    /// blend toward `eating` (swing timing is tick-driven, see
    /// [`HandState::observe_tick`]).
    pub fn update_frame(&mut self, dt_secs: f32) {
        let target = if self.eating { 1.0 } else { 0.0 };
        let step = (dt_secs.max(0.0) * 5.0).clamp(0.0, 1.0);
        self.eat_blend += (target - self.eat_blend).clamp(-step, step);
    }

    /// Per-tick hook used by play.rs: walk-bob accumulation plus
    /// the 6-tick swing countdown (one tick per game tick).
    pub fn observe_tick(&mut self, pos: [f64; 3], on_ground: bool) {
        self.note_move(pos, on_ground);
        if let Some(age) = self.swing_age_ticks {
            let next = age + 1.0;
            self.swing_age_ticks = if next >= SWING_DURATION_TICKS {
                None
            } else {
                Some(next)
            };
        }
    }
}

/// Swing curve over progress `p` in 0..1: 0 at both ends, 1 at the
/// middle. Approximates the vanilla swing-progress easing
/// (MEDIUM confidence; the endpoints/peak placement are the
/// observable contract).
pub fn swing_curve(p: f32) -> f32 {
    let p = p.clamp(0.0, 1.0);
    (p * core::f32::consts::PI).sin()
}

/// Arm pitch angle (radians) at swing progress `p`.
pub fn swing_angle(p: f32) -> f32 {
    SWING_MAX_ANGLE * swing_curve(p)
}

/// Walk-bob view offset `(right, up)` for a walked distance.
/// Subtle by design (vanilla equip bobbing is a few percent of a
/// block): |y| <= 0.02, |x| <= 0.01, phase-locked to stride length.
pub fn bob_offset_for(walk_dist: f64) -> [f32; 2] {
    let d = if walk_dist.is_finite() {
        walk_dist as f32
    } else {
        0.0
    };
    [(d * 1.6).cos() * 0.01, (d * 3.2).sin() * 0.02]
}

// ---------------------------------------------------------------------------
// Pose (pure view-space math)
// ---------------------------------------------------------------------------

/// Hand pose in view coordinates (right, up, forward-from-eye).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HandPose {
    pub item_center: V3,
    /// Item cube axes (unit vectors in view coords) for local X/Y/Z.
    pub item_axes: [V3; 3],
    pub elbow: V3,
    pub wrist: V3,
}

/// Compute the hand pose for `state`. Pure: no rendering, no atlas.
pub fn hand_pose(state: &HandState) -> HandPose {
    let bob = bob_offset_for(state.walk_dist);
    let eat = state.eat_blend.clamp(0.0, 1.0);
    let (swing_p, swing_c) = match state.swing_progress() {
        Some(p) => (p, swing_curve(p)),
        None => (0.0, 0.0),
    };
    let swing_ang = swing_angle(swing_p);

    let mut item_center = lerp3(IDLE_ITEM_CENTER, EAT_ITEM_CENTER, eat);
    let mut wrist = lerp3(IDLE_WRIST, EAT_WRIST, eat);
    // Walk bob shifts the whole hand; extra forward dip mid-swing.
    item_center = add(item_center, [bob[0], bob[1], 0.10 * swing_c]);
    wrist = add(wrist, [bob[0], bob[1], 0.10 * swing_c]);
    let elbow = add(ELBOW, [bob[0] * 0.3, bob[1] * 0.3, 0.0]);

    // Swing: rotate item + wrist about the right axis through the
    // elbow pivot, and pitch the item by the same angle.
    if swing_ang.abs() > 1e-6 {
        item_center = add(elbow, rotate_view(sub(item_center, elbow), 0, swing_ang));
        wrist = add(elbow, rotate_view(sub(wrist, elbow), 0, swing_ang));
    }

    // Item orientation: rest tilt (yaw -0.55 about up, pitch 0.30
    // about right, roll 0.22 about forward), plus swing pitch and
    // the eating tilt toward the face.
    let mut axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let pitch = 0.30 + swing_ang - 0.85 * eat;
    for axis in axes.iter_mut() {
        *axis = rotate_view(*axis, 2, 0.22);
        *axis = rotate_view(*axis, 0, pitch);
        *axis = rotate_view(*axis, 1, -0.55);
    }

    HandPose {
        item_center,
        item_axes: axes,
        elbow,
        wrist,
    }
}

// ---------------------------------------------------------------------------
// Atlas canvas extension (steve arm cell)
// ---------------------------------------------------------------------------

/// Extend the atlas canvas (height only, to the next power of
/// two strictly past the old bottom row) so a fresh 16x16 cell
/// exists at `(0, old_height)` without disturbing any existing
/// texel or sprite UV: width is unchanged, so every old row
/// keeps its stride and the old pixel prefix is preserved
/// verbatim; the new rows are zero-filled. Returns the extended
/// image, the updated index (its `width`/`height` follow the new
/// canvas so `uv_rect` normalisation stays correct) with
/// [`ARM_TEXTURE_NAME`] registered at the new cell, and the cell
/// rect. Pure: same inputs always give the same outputs; a bad
/// image (invalid, narrower than 16, rect sizes overflowing
/// `u16`, or already carrying the arm sprite) is returned
/// unextended as `(image, index, existing-or-None)` — here the
/// failure cases return the clones plus `None`, except the
/// already-registered case which returns the existing rect.
pub fn extend_canvas_with_arm_cell(
    image: &AtlasImage,
    index: &AtlasIndex,
) -> (AtlasImage, AtlasIndex, Option<[u16; 4]>) {
    if let Some(rect) = index.get(ARM_TEXTURE_NAME) {
        return (image.clone(), index.clone(), Some(rect));
    }
    if image.validate().is_err() || image.width < 16 {
        return (image.clone(), index.clone(), None);
    }
    let old_h = image.height;
    let Some(new_h) = old_h
        .checked_add(16)
        .and_then(|n| n.checked_next_power_of_two())
    else {
        return (image.clone(), index.clone(), None);
    };
    if new_h <= old_h || old_h > u32::from(u16::MAX) {
        return (image.clone(), index.clone(), None);
    }
    let mut pixels = image.pixels.clone();
    pixels.resize((image.width as usize) * (new_h as usize) * 4, 0);
    let mut index = index.clone();
    index.width = image.width;
    index.height = new_h;
    let cell = [0u16, old_h as u16, 16, 16];
    index.rects.insert(ARM_TEXTURE_NAME.to_string(), cell);
    (
        AtlasImage {
            width: image.width,
            height: new_h,
            pixels,
        },
        index,
        Some(cell),
    )
}

/// Copy the steve right-arm region (40,16,16,16) into the new
/// canvas cell from [`extend_canvas_with_arm_cell`]. Falls back
/// to synthesized sleeve/skin bands when `steve_png` is empty
/// or fails to decode (matching the sampled steve bands: the
/// (44,16) top cap is sleeve teal, the (48,16) bottom cap is
/// skin, and the side strip at cell y=4..16 is teal for its
/// first 4 rows then skin for 8).
fn copy_arm_texels(image: &mut AtlasImage, cell: [u16; 4], steve_png: &[u8]) {
    let (ox, oy) = (u32::from(cell[0]), u32::from(cell[1]));
    let aw = image.width;
    let mut copied = false;
    if !steve_png.is_empty() {
        if let Ok(png) = decode_png(steve_png) {
            if png.width >= 56 && png.height >= 32 {
                for row in 0..16u32 {
                    let src = ((((16 + row) * png.width) + 40) * 4) as usize;
                    let dst = (((oy + row) * aw + ox) * 4) as usize;
                    let n = 16 * 4usize;
                    if src + n <= png.pixels.len() && dst + n <= image.pixels.len() {
                        image.pixels[dst..dst + n].copy_from_slice(&png.pixels[src..src + n]);
                    }
                }
                copied = true;
            }
        }
    }
    if !copied {
        let teal = [0u8, 168, 168, 255];
        let skin = [150u8, 95, 65, 255];
        for ty in 0..16u32 {
            for tx in 0..16u32 {
                let px = match (tx, ty) {
                    (4..=7, 0..=3) => teal,  // top cap (shoulder)
                    (8..=11, 0..=3) => skin, // bottom cap (hand)
                    (_, 4..=7) => teal,      // side strip sleeve rows
                    (_, 8..=15) => skin,     // side strip skin rows
                    _ => [0, 0, 0, 0],
                };
                let at = (((oy + ty) * aw + ox + tx) * 4) as usize;
                image.pixels[at..at + 4].copy_from_slice(&px);
            }
        }
    }
}

/// Owned-pair form used by play.rs's atlas loader (its
/// `extend_atlas_with_steve` wrapper, called inside `load_atlas`
/// before `set_atlas`/`set_atlas_index`): extend the canvas,
/// copy the arm texels from `steve_png` bytes (empty slice = no
/// skin available, synthesized bands), return the extended pair
/// with `entity/steve_arm` registered. Idempotent.
pub fn extend_atlas_with_arm(
    image: &AtlasImage,
    index: &AtlasIndex,
    steve_png: &[u8],
) -> (AtlasImage, AtlasIndex) {
    let (mut image, index, cell) = extend_canvas_with_arm_cell(image, index);
    if let Some(cell) = cell {
        // On the already-registered early return this re-copies
        // identical texels into the same cell, which is harmless.
        copy_arm_texels(&mut image, cell, steve_png);
    }
    (image, index)
}

// ---------------------------------------------------------------------------
// Mesh building
// ---------------------------------------------------------------------------

/// Draw layer for a held block id: cutout for glass/leaves (their
/// interior/holes must discard), solid otherwise.
pub fn hand_item_layer(block_id: u8) -> RenderLayer {
    match block_id {
        18 | 20 => RenderLayer::Cutout,
        _ => RenderLayer::Solid,
    }
}

fn norm_u16(x: f32) -> u16 {
    (x.clamp(0.0, 1.0) * 65535.0).round() as u16
}

/// Vertex UV for unit-quad coords (`cu`, `cv`, cv=0 at sprite
/// bottom) inside pixel rect `[x, y, w, h]`. Mirrors
/// `mesher::sprite_uv`: half-texel inset, v flipped for the glow
/// backend's vertical upload flip. Shared with the world item-entity
/// mesh builder (`item_entity`).
pub(crate) fn uv_in_rect(rect: [u16; 4], aw: u32, ah: u32, cu: f32, cv: f32) -> [u16; 2] {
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

fn resolve_rect(index: &AtlasIndex, name: &str) -> [u16; 4] {
    index
        .get(name)
        .or_else(|| index.get("missingno"))
        .unwrap_or([0, 0, 1, 1])
}

/// One box face: texture rect, v flip, grayscale shade multiplier.
struct FaceSpec {
    rect: [u16; 4],
    v_flip: bool,
    shade: f32,
}

/// Local cube faces in order [+X, -X, +Y, -Y, +Z, -Z]: four corners
/// (signs for local x/y/z) with unit uv per corner, wound CCW seen
/// from outside (the glow backend disables culling, but correct
/// winding keeps normals honest for tests and later passes).
const FACE_CORNERS: [[[f32; 3]; 4]; 6] = [
    // +X
    [
        [1.0, -1.0, 1.0],
        [1.0, -1.0, -1.0],
        [1.0, 1.0, -1.0],
        [1.0, 1.0, 1.0],
    ],
    // -X
    [
        [-1.0, -1.0, -1.0],
        [-1.0, -1.0, 1.0],
        [-1.0, 1.0, 1.0],
        [-1.0, 1.0, -1.0],
    ],
    // +Y
    [
        [-1.0, 1.0, 1.0],
        [1.0, 1.0, 1.0],
        [1.0, 1.0, -1.0],
        [-1.0, 1.0, -1.0],
    ],
    // -Y
    [
        [-1.0, -1.0, -1.0],
        [1.0, -1.0, -1.0],
        [1.0, -1.0, 1.0],
        [-1.0, -1.0, 1.0],
    ],
    // +Z
    [
        [-1.0, -1.0, 1.0],
        [1.0, -1.0, 1.0],
        [1.0, 1.0, 1.0],
        [-1.0, 1.0, 1.0],
    ],
    // -Z
    [
        [1.0, -1.0, -1.0],
        [-1.0, -1.0, -1.0],
        [-1.0, 1.0, -1.0],
        [1.0, 1.0, -1.0],
    ],
];
const FACE_UVS: [[[f32; 2]; 4]; 6] = [
    [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
    [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
    [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
    [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
    [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
    [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
];
/// Outward normal per face in local coords (+X, -X, +Y, -Y, +Z, -Z).
const FACE_NORMALS: [V3; 6] = [
    [1.0, 0.0, 0.0],
    [-1.0, 0.0, 0.0],
    [0.0, 1.0, 0.0],
    [0.0, -1.0, 0.0],
    [0.0, 0.0, 1.0],
    [0.0, 0.0, -1.0],
];

fn shade_color(shade: f32) -> [u8; 4] {
    let v = (shade.clamp(0.0, 1.0) * 255.0).round() as u8;
    [v, v, v, 255]
}

/// Append an oriented box (24 verts, 36 indices) to `mesh`.
/// `center`/`axes` are in view coordinates; vertices are converted
/// to world space via `eye` + camera `basis`.
#[allow(clippy::too_many_arguments)]
fn push_box(
    mesh: &mut Mesh,
    center: V3,
    axes: [V3; 3],
    half: V3,
    faces: [FaceSpec; 6],
    eye: V3,
    basis: (V3, V3, V3),
    atlas_w: u32,
    atlas_h: u32,
) {
    let base = mesh.vertices.len() as u32;
    for (fi, face) in faces.iter().enumerate() {
        let n_local = FACE_NORMALS[fi];
        let n_view = add(
            add(scale(axes[0], n_local[0]), scale(axes[1], n_local[1])),
            scale(axes[2], n_local[2]),
        );
        let n_world = norm(view_to_world_offset(n_view, basis));
        let normal_i8 = [
            (n_world[0].clamp(-1.0, 1.0) * 127.0).round() as i8,
            (n_world[1].clamp(-1.0, 1.0) * 127.0).round() as i8,
            (n_world[2].clamp(-1.0, 1.0) * 127.0).round() as i8,
        ];
        for (ci, corner) in FACE_CORNERS[fi].iter().enumerate() {
            let local = [
                center[0]
                    + axes[0][0] * corner[0] * half[0]
                    + axes[1][0] * corner[1] * half[1]
                    + axes[2][0] * corner[2] * half[2],
                center[1]
                    + axes[0][1] * corner[0] * half[0]
                    + axes[1][1] * corner[1] * half[1]
                    + axes[2][1] * corner[2] * half[2],
                center[2]
                    + axes[0][2] * corner[0] * half[0]
                    + axes[1][2] * corner[1] * half[1]
                    + axes[2][2] * corner[2] * half[2],
            ];
            let world = add(eye, view_to_world_offset(local, basis));
            let [cu, cv] = FACE_UVS[fi][ci];
            let cv = if face.v_flip { 1.0 - cv } else { cv };
            mesh.vertices.push(Vertex::new(
                world,
                shade_color(face.shade),
                uv_in_rect(face.rect, atlas_w, atlas_h, cu, cv),
                [15, 15],
                normal_i8,
            ));
        }
        let b = base + (fi as u32) * 4;
        mesh.indices
            .extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
    }
}

/// Build the first-person hand mesh (held item cube + forearm box
/// when `arm_cell` is Some) in world space for the given eye and
/// Minecraft yaw/pitch radians. Returns the mesh and the draw
/// layer for the held block. Light is pinned to [15, 15] (full
/// bright), matching vanilla's unlit hand pass closely enough for
/// the daytime slice; fog is a non-issue at <1 block distance.
pub fn build_hand_mesh_for_block(
    state: &HandState,
    eye: [f64; 3],
    yaw_rad: f32,
    pitch_rad: f32,
    block_id: u8,
    atlas: &AtlasIndex,
    arm_cell: Option<[u16; 4]>,
) -> (Mesh, RenderLayer) {
    let block_state = BlockState::new(BlockId(block_id), 0);
    let face_dirs = [
        FaceDir::East,
        FaceDir::West,
        FaceDir::Up,
        FaceDir::Down,
        FaceDir::South,
        FaceDir::North,
    ];
    let item_faces = face_dirs.map(|dir| FaceSpec {
        rect: resolve_rect(atlas, texture_name_for(block_state, dir)),
        v_flip: false,
        shade: dir.shade(),
    });
    build_hand_mesh_core(
        state,
        eye,
        yaw_rad,
        pitch_rad,
        item_faces,
        atlas.width,
        atlas.height,
        arm_cell,
        hand_item_layer(block_id),
    )
}

/// Shared core: pre-resolved held-item face specs + optional arm
/// cell -> hand mesh at the given draw `layer`. Both the block path
/// ([`build_hand_mesh_for_block`]) and the flat-item path
/// ([`build_hand_mesh`] with direct rects) funnel here.
#[allow(clippy::too_many_arguments)]
fn build_hand_mesh_core(
    state: &HandState,
    eye: [f64; 3],
    yaw_rad: f32,
    pitch_rad: f32,
    item_faces: [FaceSpec; 6],
    atlas_w: u32,
    atlas_h: u32,
    arm_cell: Option<[u16; 4]>,
    layer: RenderLayer,
) -> (Mesh, RenderLayer) {
    let basis = camera_basis(yaw_rad, pitch_rad);
    let eye_f: V3 = [
        if eye[0].is_finite() {
            eye[0] as f32
        } else {
            0.0
        },
        if eye[1].is_finite() {
            eye[1] as f32
        } else {
            0.0
        },
        if eye[2].is_finite() {
            eye[2] as f32
        } else {
            0.0
        },
    ];
    let pose = hand_pose(state);
    let mut mesh = Mesh::empty();

    // Held item cube. Local +Y is item-up (grass_top / log end),
    // -Y is item-down, +/-Z are the far/near faces, +/-X the sides.
    push_box(
        &mut mesh,
        pose.item_center,
        pose.item_axes,
        [ITEM_HALF, ITEM_HALF, ITEM_HALF],
        item_faces,
        eye_f,
        basis,
        atlas_w,
        atlas_h,
    );

    // Forearm: oriented box from elbow (pivot) to wrist. Local +Y
    // runs elbow -> wrist, so the +Y cap is the skin hand end and
    // the -Y cap the teal shoulder. Side faces use the steve side
    // strip (cell y=4..16); v is flipped so the sleeve rows sit at
    // the shoulder end.
    if let Some(cell) = arm_cell {
        let rect = |dx: u16, dy: u16, w: u16, h: u16| [cell[0] + dx, cell[1] + dy, w, h];
        let along_w = norm(view_to_world_offset(sub(pose.wrist, pose.elbow), basis));
        let fwd_w = basis.2;
        let side_w = norm(cross(along_w, fwd_w));
        let side2_w = cross(side_w, along_w);
        let axes_view = [
            world_to_view(side_w, basis),
            world_to_view(along_w, basis),
            world_to_view(side2_w, basis),
        ];
        let center = scale(add(pose.elbow, pose.wrist), 0.5);
        let half_len = len(sub(pose.wrist, pose.elbow)) * 0.5;
        let arm_faces = [
            FaceSpec {
                rect: rect(8, 4, 4, 12),
                v_flip: true,
                shade: 0.72,
            },
            FaceSpec {
                rect: rect(12, 4, 4, 12),
                v_flip: true,
                shade: 0.62,
            },
            FaceSpec {
                rect: rect(8, 0, 4, 4),
                v_flip: false,
                shade: 1.0,
            },
            FaceSpec {
                rect: rect(4, 0, 4, 4),
                v_flip: false,
                shade: 0.6,
            },
            FaceSpec {
                rect: rect(0, 4, 4, 12),
                v_flip: true,
                shade: 0.85,
            },
            FaceSpec {
                rect: rect(4, 4, 4, 12),
                v_flip: true,
                shade: 0.8,
            },
        ];
        push_box(
            &mut mesh,
            center,
            axes_view,
            [ARM_HALF_WIDTH, half_len, ARM_HALF_WIDTH],
            arm_faces,
            eye_f,
            basis,
            atlas_w,
            atlas_h,
        );
    }

    (mesh, layer)
}

// ---------------------------------------------------------------------------
// play.rs-facing adapter API (the signatures play.rs was wired
// against): pre-resolved UV rects + a Mesh-only builder that play.rs
// draws with its fixed Cutout layer.
// ---------------------------------------------------------------------------

/// Pre-resolved held-item texture rects (one per box face, order
/// [+X, -X, +Y, -Y, +Z, -Z]) plus the atlas dimensions they were
/// resolved against.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeldItemUvs {
    block_id: u8,
    rects: [[u16; 4]; 6],
    atlas_width: u32,
    atlas_height: u32,
    /// True for flat-item rects ([`held_item_uvs_for_item`]): the
    /// rects are used verbatim on every face instead of being
    /// re-derived from `block_id` via `texture_name_for`.
    direct_faces: bool,
}

/// Resolve held-item face rects for `block_id` from `atlas`
/// (missingno fallback per face, via `texture_name_for`).
pub fn held_item_uvs(block_id: u8, atlas: &AtlasIndex) -> HeldItemUvs {
    let state = BlockState::new(BlockId(block_id), 0);
    let dirs = [
        FaceDir::East,
        FaceDir::West,
        FaceDir::Up,
        FaceDir::Down,
        FaceDir::South,
        FaceDir::North,
    ];
    HeldItemUvs {
        block_id,
        rects: dirs.map(|dir| resolve_rect(atlas, texture_name_for(state, dir))),
        atlas_width: atlas.width,
        atlas_height: atlas.height,
        direct_faces: false,
    }
}

/// Atlas sprite name for a flat (non-block) held item id: the foods
/// on the play hotbar. Unknown ids fall back to `missingno` (same
/// policy as [`resolve_rect`]).
pub fn item_sprite_name(item_id: u16) -> &'static str {
    match item_id {
        260 => "items/apple",
        297 => "items/bread",
        364 => "items/beef_cooked",
        _ => "missingno",
    }
}

/// Resolve held-item face rects for a flat item id (`item_id` > 255,
/// e.g. foods): every cube face takes the item sprite rect (vanilla
/// renders items as flat sprites; the cube is this module's standing
/// approximation for held blocks, kept for items so the eat pose
/// reads the same from every angle). Missingno fallback per
/// [`resolve_rect`].
pub fn held_item_uvs_for_item(item_id: u16, atlas: &AtlasIndex) -> HeldItemUvs {
    let rect = resolve_rect(atlas, item_sprite_name(item_id));
    HeldItemUvs {
        block_id: 0,
        rects: [rect; 6],
        atlas_width: atlas.width,
        atlas_height: atlas.height,
        direct_faces: true,
    }
}

/// Pre-resolved arm cell (None when the atlas carries no injected
/// steve arm; the hand then renders the item without a forearm).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArmUvs {
    cell: Option<[u16; 4]>,
}

/// Look up the injected steve arm cell in `atlas`.
pub fn arm_uvs(atlas: &AtlasIndex) -> ArmUvs {
    ArmUvs {
        cell: atlas.get(ARM_TEXTURE_NAME),
    }
}

/// Build the hand mesh for play.rs's draw call: eye position,
/// Minecraft yaw/pitch radians, animation state, and the
/// pre-resolved [`held_item_uvs`]/[`arm_uvs`] products.
pub fn build_hand_mesh(
    eye: [f64; 3],
    yaw_rad: f32,
    pitch_rad: f32,
    state: &HandState,
    item: &HeldItemUvs,
    arm: &ArmUvs,
) -> Mesh {
    let dirs = [
        FaceDir::East,
        FaceDir::West,
        FaceDir::Up,
        FaceDir::Down,
        FaceDir::South,
        FaceDir::North,
    ];
    if item.direct_faces {
        // Flat item (food): rects verbatim on every face, shaded per
        // direction like the block path. Play draws Cutout always.
        let item_faces = std::array::from_fn(|i| FaceSpec {
            rect: item.rects[i],
            v_flip: false,
            shade: dirs[i].shade(),
        });
        return build_hand_mesh_core(
            state,
            eye,
            yaw_rad,
            pitch_rad,
            item_faces,
            item.atlas_width,
            item.atlas_height,
            arm.cell,
            RenderLayer::Cutout,
        )
        .0;
    }
    // Rebuild a minimal index carrying exactly the resolved rects
    // so the shared builder resolves faces identically.
    let state_block = BlockState::new(BlockId(item.block_id), 0);
    let mut rects = BTreeMap::new();
    for (dir, rect) in dirs.iter().zip(item.rects.iter()) {
        rects.insert(texture_name_for(state_block, *dir).to_string(), *rect);
    }
    if let Some(cell) = arm.cell {
        rects.insert(ARM_TEXTURE_NAME.to_string(), cell);
    }
    let index = AtlasIndex {
        rects,
        width: item.atlas_width,
        height: item.atlas_height,
        skipped: Vec::new(),
    };
    build_hand_mesh_for_block(
        state,
        eye,
        yaw_rad,
        pitch_rad,
        item.block_id,
        &index,
        arm.cell,
    )
    .0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn test_atlas() -> AtlasIndex {
        let mut rects = BTreeMap::new();
        for (i, name) in [
            "blocks/stone",
            "blocks/dirt",
            "blocks/grass_top",
            "blocks/grass_side",
            "blocks/cobblestone",
            "blocks/planks_oak",
            "blocks/sand",
            "blocks/log_oak",
            "blocks/log_oak_top",
            "blocks/leaves_oak",
            "blocks/glass",
            "blocks/brick",
            "missingno",
        ]
        .iter()
        .enumerate()
        {
            rects.insert(
                (*name).to_string(),
                [((i % 8) * 16) as u16, ((i / 8) * 16) as u16, 16, 16],
            );
        }
        AtlasIndex {
            rects,
            width: 128,
            height: 64,
            skipped: Vec::new(),
        }
    }

    fn assert_near(a: f32, b: f32, what: &str) {
        assert!((a - b).abs() < 1e-5, "{what}: {a} vs {b}");
    }

    #[test]
    fn swing_curve_endpoints_and_peak() {
        assert_near(swing_curve(0.0), 0.0, "t0");
        assert_near(swing_curve(1.0), 0.0, "t1");
        assert_near(swing_curve(0.5), 1.0, "peak");
        assert_near(swing_angle(0.0), 0.0, "angle0");
        assert_near(swing_angle(1.0), 0.0, "angle1");
        assert_near(swing_angle(0.5), SWING_MAX_ANGLE, "angle peak");
        // Out-of-range progress clamps instead of wrapping.
        assert_near(swing_curve(-0.5), 0.0, "clamp low");
        assert_near(swing_curve(1.5), 0.0, "clamp high");
        assert!(swing_curve(0.25) > 0.7 && swing_curve(0.25) < 1.0);
    }

    #[test]
    fn swing_state_advance_and_expiry() {
        let mut s = HandState::new();
        assert_eq!(s.swing_progress(), None);
        s.trigger_swing();
        assert_eq!(s.swing_progress(), Some(0.0));
        for _ in 0..3 {
            s.observe_tick([8.5, 64.0, 8.5], true);
        }
        let p = s.swing_progress().expect("still swinging");
        assert!((p - 0.5).abs() < 0.05, "p={p}");
        for _ in 0..3 {
            s.observe_tick([8.5, 64.0, 8.5], true);
        }
        assert_eq!(s.swing_progress(), None);
    }

    #[test]
    fn bob_offset_bounded_and_periodic() {
        assert_near(bob_offset_for(0.0)[1], 0.0, "start y");
        assert_near(bob_offset_for(0.0)[0], 0.01, "start x");
        for d in [0.5, 1.0, 7.3, 100.0, 1000.0] {
            let [x, y] = bob_offset_for(d);
            assert!(x.abs() <= 0.01 + 1e-6, "x amp {x}");
            assert!(y.abs() <= 0.02 + 1e-6, "y amp {y}");
        }
        // One full y period (2pi/3.2 blocks) returns to the same y.
        let period = 2.0 * core::f64::consts::PI / 3.2;
        assert_near(
            bob_offset_for(1.0 + period)[1],
            bob_offset_for(1.0)[1],
            "period",
        );
    }

    #[test]
    fn camera_basis_matches_canonical_directions() {
        // yaw 0 / pitch 0: facing south (+Z), screen-right is -X.
        let (r, u, f) = camera_basis(0.0, 0.0);
        assert_eq!(f, [0.0, 0.0, 1.0]);
        assert_eq!(r, [-1.0, 0.0, 0.0]);
        assert_eq!(u, [0.0, 1.0, 0.0]);
        // yaw +90deg (west, -X): screen-right is north (-Z).
        let (r, u, f) = camera_basis(core::f32::consts::FRAC_PI_2, 0.0);
        assert_near(f[0], -1.0, "west f x");
        assert_near(f[2], 0.0, "west f z");
        assert_near(r[2], -1.0, "west r z");
        assert_near(u[1], 1.0, "west u y");
        // Straight down (pitch +90deg, MC sign): still orthonormal.
        let (r, u, f) = camera_basis(0.0, core::f32::consts::FRAC_PI_2);
        assert_near(f[1], -1.0, "down f y");
        assert_near(len(r), 1.0, "down |r|");
        assert_near(len(u), 1.0, "down |u|");
        assert_near(dot(r, f), 0.0, "down r.f");
        assert_near(dot(u, f), 0.0, "down u.f");
    }

    #[test]
    fn idle_pose_is_bottom_right_in_front() {
        let pose = hand_pose(&HandState::new());
        assert!(pose.item_center[0] > 0.3, "right: {:?}", pose.item_center);
        assert!(pose.item_center[1] < -0.2, "down: {:?}", pose.item_center);
        assert!(
            pose.item_center[2] > 0.5,
            "in front: {:?}",
            pose.item_center
        );
        assert!(pose.wrist[2] > 0.4);
        // Pose constants (live-tuned, see IDLE_ITEM_CENTER):
        // right 0.62, down 0.30, forward 0.95; cube 0.28 across.
        assert!(
            (pose.item_center[0] - 0.62).abs() < 0.02,
            "right {}",
            pose.item_center[0]
        );
        assert!(
            (pose.item_center[1] + 0.30).abs() < 0.02,
            "down {}",
            pose.item_center[1]
        );
        assert!(
            (pose.item_center[2] - 0.95).abs() < 0.02,
            "fwd {}",
            pose.item_center[2]
        );
        assert_near(ITEM_HALF * 2.0, 0.28, "brief item size");
        for axis in pose.item_axes {
            assert_near(len(axis), 1.0, "unit axis");
        }
        // Projected position at fov 75, aspect 16:9 sits in the
        // bottom-right quadrant (not centre, not off-screen).
        let tan_half = (75.0f32.to_radians() * 0.5).tan();
        let ndc_y = pose.item_center[1] / (pose.item_center[2] * tan_half);
        let ndc_x = pose.item_center[0] / (pose.item_center[2] * tan_half * (16.0 / 9.0));
        assert!((-0.95..-0.4).contains(&ndc_y), "ndc_y={ndc_y}");
        assert!((0.2..0.85).contains(&ndc_x), "ndc_x={ndc_x}");
    }

    #[test]
    fn swing_pose_lifts_and_returns() {
        let idle = hand_pose(&HandState::new());
        let mut s = HandState::new();
        s.swing_age_ticks = Some(3.0); // p = 0.5, curve peak
        let mid = hand_pose(&s);
        assert!(
            mid.item_center[1] > idle.item_center[1] + 0.05,
            "swing lifts"
        );
        assert_ne!(mid.item_center, idle.item_center);
        // p=0 and p=1 poses equal the idle pose (curve endpoints).
        s.swing_age_ticks = Some(0.0);
        assert_eq!(hand_pose(&s).item_center, idle.item_center);
    }

    #[test]
    fn eating_pose_raises_item_toward_face() {
        let idle = hand_pose(&HandState::new());
        let mut s = HandState::new();
        s.eating = true;
        s.update_frame(1.0); // blend saturates
        assert_near(s.eat_blend, 1.0, "blend");
        let eat = hand_pose(&s);
        assert!(eat.item_center[1] > idle.item_center[1] + 0.2, "raised");
        assert!(
            eat.item_center[0].abs() < idle.item_center[0].abs(),
            "centred"
        );
        assert!(eat.wrist[1] > idle.wrist[1], "wrist follows");
    }

    #[test]
    fn note_move_accumulates_only_grounded_small_deltas() {
        let mut s = HandState::new();
        s.note_move([0.0, 64.0, 0.0], true);
        s.note_move([1.0, 64.0, 0.0], true); // +1 block grounded
        assert_near(s.walk_dist as f32, 1.0, "grounded dist");
        s.note_move([2.0, 64.0, 0.0], false); // airborne: no accumulate
        assert_near(s.walk_dist as f32, 1.0, "airborne dist");
        s.note_move([500.0, 64.0, 0.0], true); // teleport: ignored
        assert_near(s.walk_dist as f32, 1.0, "teleport dist");
    }

    #[test]
    fn build_hand_mesh_counts_depths_and_hotbar_layer() {
        let atlas = test_atlas();
        let arm = Some([96u16, 32, 16, 16]);
        let (mesh, layer) = build_hand_mesh_for_block(
            &HandState::new(),
            [8.5, 65.62, 8.5],
            0.0,
            0.0,
            1,
            &atlas,
            arm,
        );
        assert_eq!(layer, RenderLayer::Solid);
        // Item cube + arm box.
        assert_eq!(mesh.vertices.len(), 48);
        assert_eq!(mesh.indices.len(), 72);
        // Every vertex in front of the eye beyond the near plane,
        // and inside a sane hand-sized volume (< 2 blocks away).
        let (_r, _u, fwd) = camera_basis(0.0, 0.0);
        for v in &mesh.vertices {
            let rel = sub(v.pos, [8.5, 65.62, 8.5]);
            let depth = dot(rel, fwd);
            assert!(depth > 0.1, "depth {depth} for {rel:?}");
            assert!(len(rel) < 2.0, "hand vertex too far: {rel:?}");
            assert_eq!(v.light, [15, 15]);
        }
        // Glass/leaves held items take the cutout layer.
        let (_, glass_layer) = build_hand_mesh_for_block(
            &HandState::new(),
            [0.0, 0.0, 0.0],
            0.0,
            0.0,
            20,
            &atlas,
            None,
        );
        assert_eq!(glass_layer, RenderLayer::Cutout);
        // No arm cell -> item only.
        let (item_only, _) = build_hand_mesh_for_block(
            &HandState::new(),
            [0.0, 0.0, 0.0],
            0.0,
            0.0,
            1,
            &atlas,
            None,
        );
        assert_eq!(item_only.vertices.len(), 24);
        assert_eq!(item_only.indices.len(), 36);
    }

    #[test]
    fn hand_forward_extent_guard() {
        // KD#34: min forward extent (distance from the eye plane
        // along camera forward to the closest hand/item vertex,
        // from the real builder) must stay > 0.40 at idle/eat and
        // exceed Camera::NEAR (0.10) at swing peak and over the
        // whole swing curve. Before the retune the swing peak/curve
        // reached only 0.0607 (below NEAR); lowering SWING_MAX_ANGLE
        // 1.15 -> 1.00 raises it to 0.1509 while idle/eat stay at
        // their measured baselines (idle item 0.7219/hand 0.4864,
        // eat item 0.5683/hand 0.4815), pinned within +/-0.05.
        let atlas = test_atlas();
        let eye = [8.5, 65.62, 8.5];
        let eye_f: V3 = [eye[0] as f32, eye[1] as f32, eye[2] as f32];
        let fwd = camera_basis(0.0, 0.0).2;
        let arm_cell = Some([96u16, 32, 16, 16]);
        // Min forward extent over a built mesh's vertices. Item-only
        // (arm_cell None) vs with-arm builds separate the item cube
        // from the whole hand, both through the production builder.
        let min_forward = |state: &HandState, with_arm: bool| -> f32 {
            let (mesh, _) = build_hand_mesh_for_block(
                state,
                eye,
                0.0,
                0.0,
                1,
                &atlas,
                if with_arm { arm_cell } else { None },
            );
            mesh.vertices
                .iter()
                .map(|v| dot(sub(v.pos, eye_f), fwd))
                .fold(f32::INFINITY, f32::min)
        };

        let idle = HandState::new();
        let mut eat = HandState::new();
        eat.eating = true;
        eat.update_frame(1.0);

        let idle_item = min_forward(&idle, false);
        let idle_hand = min_forward(&idle, true);
        let eat_item = min_forward(&eat, false);
        let eat_hand = min_forward(&eat, true);
        assert!(
            idle_item > 0.40 && (idle_item - 0.7219).abs() <= 0.05,
            "KD#34 idle item min-forward {idle_item:.4} (hand {idle_hand:.4}) \
             outside 0.40/0.7219 +/- 0.05"
        );
        assert!(
            idle_hand > 0.40 && (idle_hand - 0.4864).abs() <= 0.05,
            "KD#34 idle hand min-forward {idle_hand:.4} (item {idle_item:.4}) \
             outside 0.40/0.4864 +/- 0.05"
        );
        assert!(
            eat_item > 0.40 && (eat_item - 0.5683).abs() <= 0.05,
            "KD#34 eat item min-forward {eat_item:.4} (hand {eat_hand:.4}) \
             outside 0.40/0.5683 +/- 0.05"
        );
        assert!(
            eat_hand > 0.40 && (eat_hand - 0.4815).abs() <= 0.05,
            "KD#34 eat hand min-forward {eat_hand:.4} (item {eat_item:.4}) \
             outside 0.40/0.4815 +/- 0.05"
        );

        // Full swing curve, sampled; the peak is p = 0.5.
        let mut swing_curve_min = f32::INFINITY;
        let mut swing_curve_min_t = 0.0f32;
        for step in 0..=100 {
            let t = step as f32 / 100.0;
            let mut swinging = HandState::new();
            swinging.swing_age_ticks = Some(t * SWING_DURATION_TICKS);
            let hand_min = min_forward(&swinging, true);
            if hand_min < swing_curve_min {
                swing_curve_min = hand_min;
                swing_curve_min_t = t;
            }
        }
        let mut peak = HandState::new();
        peak.swing_age_ticks = Some(SWING_DURATION_TICKS * 0.5);
        let swing_peak_item = min_forward(&peak, false);
        let swing_peak_hand = min_forward(&peak, true);
        assert!(
            swing_peak_item > 0.10,
            "KD#34 swing-peak item min-forward {swing_peak_item:.4} (before 0.0607, \
             after 0.1509; hand {swing_peak_hand:.4}, curve min {swing_curve_min:.4} \
             at t={swing_curve_min_t:.2}) <= NEAR 0.10"
        );
        assert!(
            swing_peak_hand > 0.10,
            "KD#34 swing-peak hand min-forward {swing_peak_hand:.4} (before 0.0607, \
             after 0.1509; item {swing_peak_item:.4}, curve min {swing_curve_min:.4} \
             at t={swing_curve_min_t:.2}) <= NEAR 0.10"
        );
        assert!(
            swing_curve_min > 0.10,
            "KD#34 swing curve min-forward {swing_curve_min:.4} at t={swing_curve_min_t:.2} \
             (before 0.0607, after 0.1509; peak item {swing_peak_item:.4}, \
             hand {swing_peak_hand:.4}) <= NEAR 0.10"
        );
    }

    #[test]
    fn hand_mesh_follows_yaw_and_pitch() {
        let atlas = test_atlas();
        // Facing west (-X): screen-right is -Z, so the hand centre
        // lands west and north of the eye; facing down it lands
        // below the eye height.
        let (mesh, _) = build_hand_mesh_for_block(
            &HandState::new(),
            [10.0, 70.0, 10.0],
            core::f32::consts::FRAC_PI_2,
            0.0,
            1,
            &atlas,
            None,
        );
        let all_west = mesh.vertices.iter().all(|v| v.pos[0] < 10.0);
        let all_north = mesh.vertices.iter().all(|v| v.pos[2] < 10.0);
        assert!(all_west && all_north, "west-facing hand placement");
        let (mesh_down, _) = build_hand_mesh_for_block(
            &HandState::new(),
            [10.0, 70.0, 10.0],
            0.0,
            core::f32::consts::FRAC_PI_2,
            1,
            &atlas,
            None,
        );
        assert!(mesh_down.vertices.iter().all(|v| v.pos[1] < 70.0));
    }

    #[test]
    fn canvas_extension_synthetic_preserves_pixels_and_registers() {
        // Deterministic patterned 64x32 canvas.
        let mut pixels = vec![0u8; 64 * 32 * 4];
        for (i, b) in pixels.iter_mut().enumerate() {
            *b = (i % 251) as u8;
        }
        let image = AtlasImage {
            width: 64,
            height: 32,
            pixels: pixels.clone(),
        };
        let index = AtlasIndex {
            rects: BTreeMap::from([("missingno".to_string(), [0u16, 0, 16, 16])]),
            width: 64,
            height: 32,
            skipped: Vec::new(),
        };
        let (ext, ext_index, cell) = extend_canvas_with_arm_cell(&image, &index);
        // Height 32 -> next pow2 past 32+16 = 64; width unchanged.
        assert_eq!(ext.width, 64);
        assert_eq!(ext.height, 64);
        assert_eq!(ext.pixels.len(), 64 * 64 * 4);
        // Old texels preserved verbatim (width unchanged -> prefix).
        assert_eq!(&ext.pixels[..pixels.len()], &pixels[..]);
        let cell = cell.expect("new cell");
        assert_eq!(cell, [0, 32, 16, 16]);
        assert_eq!(ext_index.get(ARM_TEXTURE_NAME), Some(cell));
        assert_eq!(ext_index.width, 64);
        assert_eq!(ext_index.height, 64);
        assert_eq!(ext_index.get("missingno"), Some([0, 0, 16, 16]));
        // The owned-pair wrapper extends + synthesizes bands.
        let (ext2, ext2_index) = extend_atlas_with_arm(&image, &index, &[]);
        assert_eq!(ext2_index.get(ARM_TEXTURE_NAME), Some([0, 32, 16, 16]));
        // Synthetic arm bands landed opaque in the new cell.
        let (ox, oy) = (u32::from(cell[0]), u32::from(cell[1]));
        let mut opaque = 0;
        for ty in 0..16u32 {
            for tx in 0..16u32 {
                let at = (((oy + ty) * 64 + ox + tx) * 4) as usize;
                if ext2.pixels[at + 3] > 0 {
                    opaque += 1;
                }
            }
        }
        assert!(opaque >= 64, "opaque texels {opaque}");
        // Idempotent: second call keeps dims and rect.
        let (ext3, index3) = extend_atlas_with_arm(&ext2, &ext_index, &[]);
        assert_eq!(ext3.height, 64);
        assert_eq!(index3.get(ARM_TEXTURE_NAME), Some(cell));
        assert_eq!(index3.height, 64);
    }

    #[test]
    fn canvas_extension_copies_real_steve_arm_when_present() {
        // Evidence test against the local vanilla tree (skipped
        // when absent): steve right arm at (40,16) -- (44,16) cap
        // is sleeve teal (0,192,192 avg), (48,16) cap is skin.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../local-assets/vanilla-1.8.9/assets/minecraft/textures/entity/steve.png");
        let Ok(bytes) = std::fs::read(&path) else {
            return;
        };
        let image = AtlasImage {
            width: 64,
            height: 32,
            pixels: vec![0u8; 64 * 32 * 4],
        };
        let index = AtlasIndex {
            rects: BTreeMap::new(),
            width: 64,
            height: 32,
            skipped: Vec::new(),
        };
        let (ext, ext_index) = extend_atlas_with_arm(&image, &index, &bytes);
        let cell = ext_index.get(ARM_TEXTURE_NAME).expect("arm registered");
        assert_eq!(cell, [0, 32, 16, 16]);
        let px = |x: u32, y: u32| -> [u8; 4] {
            let at = (((y * ext.width) + x) * 4) as usize;
            ext.pixels[at..at + 4].try_into().unwrap()
        };
        let top_cap = px(4 + 1, 32 + 1); // steve (45,17): sleeve teal
        assert!(
            top_cap[0] < 60 && top_cap[1] > 120 && top_cap[2] > 120,
            "top cap should be teal sleeve, got {top_cap:?}"
        );
        let bottom_cap = px(8 + 1, 32 + 1); // steve (49,17): skin
        assert!(
            bottom_cap[0] > 50 && bottom_cap[1] > 30 && bottom_cap[2] > 20,
            "bottom cap should be skin, got {bottom_cap:?}"
        );
        let side_sleeve = px(1, 32 + 4); // steve (41,20): sleeve row
        assert!(
            side_sleeve[0] < 60 && side_sleeve[1] > 80,
            "side strip top row should be sleeve, got {side_sleeve:?}"
        );
        let side_skin = px(1, 32 + 8); // steve (41,24): skin row
        assert!(
            side_skin[0] > 80,
            "side strip lower rows should be skin, got {side_skin:?}"
        );
    }

    #[test]
    fn play_adapter_api_matches_for_block_builder() {
        let mut atlas = test_atlas();
        atlas
            .rects
            .insert(ARM_TEXTURE_NAME.to_string(), [96, 32, 16, 16]);
        let item = held_item_uvs(2, &atlas); // grass: top != side rects
                                             // +Y face (index 2) resolves to grass_top, -Y (3) to dirt
                                             // (absent from the fixture -> missingno fallback differs).
        assert_eq!(item.rects[2], atlas.get("blocks/grass_top").unwrap());
        let arm = arm_uvs(&atlas);
        assert_eq!(arm.cell, Some([96, 32, 16, 16]));
        let via_adapter =
            build_hand_mesh([8.5, 65.62, 8.5], 0.0, 0.0, &HandState::new(), &item, &arm);
        let (via_block, _) = build_hand_mesh_for_block(
            &HandState::new(),
            [8.5, 65.62, 8.5],
            0.0,
            0.0,
            2,
            &atlas,
            Some([96, 32, 16, 16]),
        );
        assert_eq!(via_adapter, via_block);
        // No arm registered -> item only through the adapter too.
        let bare = AtlasIndex {
            width: 128,
            height: 64,
            ..test_atlas()
        };
        let no_arm = build_hand_mesh(
            [0.0, 0.0, 0.0],
            0.0,
            0.0,
            &HandState::new(),
            &held_item_uvs(1, &bare),
            &arm_uvs(&bare),
        );
        assert_eq!(no_arm.vertices.len(), 24);
    }

    #[test]
    fn tick_hooks_drive_swing_and_eat_blend() {
        let mut s = HandState::new();
        s.trigger_swing();
        for _ in 0..3 {
            s.observe_tick([1.0, 64.0, 1.0], true);
        }
        assert_eq!(s.swing_progress(), Some(0.5));
        for _ in 0..3 {
            s.observe_tick([1.0, 64.0, 1.0], true);
        }
        assert_eq!(s.swing_progress(), None);
        s.eating = true;
        s.update_frame(1.0);
        assert_near(s.eat_blend, 1.0, "eat blend saturates");
    }

    #[test]
    fn held_item_uvs_for_food_items() {
        // Flat items (steak/bread/apple): every face takes the item
        // sprite rect; unknown ids fall back to missingno.
        let mut rects = BTreeMap::new();
        rects.insert("items/beef_cooked".to_string(), [16, 0, 16, 16]);
        rects.insert("items/apple".to_string(), [32, 0, 16, 16]);
        rects.insert("missingno".to_string(), [0, 0, 16, 16]);
        let atlas = AtlasIndex {
            rects,
            width: 256,
            height: 256,
            skipped: Vec::new(),
        };
        let steak = held_item_uvs_for_item(364, &atlas);
        assert!(steak.direct_faces);
        assert_eq!(steak.rects, [[16, 0, 16, 16]; 6]);
        assert_eq!(item_sprite_name(260), "items/apple");
        assert_eq!(item_sprite_name(297), "items/bread");
        assert_eq!(item_sprite_name(364), "items/beef_cooked");
        assert_eq!(item_sprite_name(9999), "missingno");
        let unknown = held_item_uvs_for_item(9999, &atlas);
        assert_eq!(unknown.rects, [[0, 0, 16, 16]; 6]);
        // Direct-faces build: item cube only (no arm registered),
        // 24 verts / 36 indices, all UVs inside the steak rect.
        let mesh = build_hand_mesh(
            [8.5, 65.62, 8.5],
            0.0,
            0.0,
            &HandState::new(),
            &steak,
            &arm_uvs(&atlas),
        );
        assert_eq!(mesh.vertices.len(), 24);
        assert_eq!(mesh.indices.len(), 36);
        for v in &mesh.vertices {
            let u = f32::from(v.uv[0]) / 65535.0;
            assert!(
                (16.0 / 256.0..=32.0 / 256.0).contains(&u),
                "u {u} outside steak rect"
            );
        }
    }
}
