//! Entity collision movement: swept, axis-separated AABB vs 1.8.9 block
//! collision boxes.
//!
//! Contract (kept from the placeholder so `player::PlayerBody::tick`
//! keeps working): [`move_entity`] updates `body.pos` by `body.vel`
//! (blocks/tick) and sets `on_ground`, `collided_horizontally` and
//! `collided_vertically` for the move just performed. `body.vel` itself
//! is **not** modified here — friction and the post-move
//! gravity/`vy = 0` on landing are the caller's job (`player::tick`
//! steps 5–7). [`BlockWorld`] is defined in `player` and re-exported
//! here; the two names denote the same trait.
//!
//! Algorithm (vanilla 1.8 `Entity.moveEntity`, simplified where noted):
//! 1. Resolve **Y, then X, then Z**. Each axis move is swept: the body's
//!    AABB is expanded by that axis' displacement, every block in the
//!    swept volume contributes its collision boxes (see
//!    [`collision_boxes`]), and the displacement is clipped to the
//!    nearest face in the direction of travel. Downward Y clipping and
//!    mere ground contact (zero or exact-landing Y displacement) set
//!    `on_ground`; any Y clipping sets `collided_vertically`, any X/Z
//!    clipping sets `collided_horizontally`.
//! 2. **Step assist (0.6):** if X or Z was clamped while grounded, retry
//!    the horizontal move lifted by [`STEP_HEIGHT`]; if that succeeds,
//!    drop back down by up to `STEP_HEIGHT`, settling on the step top.
//!    This is what lets a player walk up a half slab (rise 0.5) without
//!    jumping. Fences (1.5 high) stay blocked: even lifted they clamp.
//! 3. **Sneak edge truncation** ([`move_entity_sneak`]): while sneaking
//!    and grounded, each horizontal displacement is truncated so the
//!    leading footprint corners stay over a supporting top surface —
//!    the player stops flush at the block edge instead of walking off.
//!    The 0.3 input scaling while sneaking is *not* done here; it is
//!    already applied by `player::Input`/`tick` before the move.
//!
//! Deliberate simplifications / limitations:
//! - `BlockWorld::is_solid`, `slipperiness_at` and `is_climbable` are
//!   not consulted by the sweep. Shapes come from [`collision_boxes`]
//!   applied to `block_at` states; slipperiness/climbing vertical
//!   handling belongs to the caller tick (which queries them itself).
//!   A world that relied on the placeholder's `is_solid = false` to make
//!   an exotic state walk-through should instead make that state one of
//!   the no-collision ids in [`collision_boxes`].
//! - A body already embedded inside a collision box is not pushed out;
//!   faces behind the leading face are ignored for that axis. Spawning
//!   inside solid ground is a caller/world bug, as in vanilla.
//! - Corner/connected shapes that need neighbouring blocks (inner/outer
//!   stairs, fence arms, pane connections, door hinge swing against a
//!   neighbour) use the straight/centre shape only —
//!   [`collision_boxes`] receives a single block state by design.
//! - Non-finite velocity components are treated as 0 for that axis
//!   rather than poisoning `pos` with NaN.

pub use super::player::BlockWorld;
pub use super::player::PlayerBody;

use mc189_core::BlockState;

/// Blocks/tick height the step assist can climb (vanilla player
/// `stepHeight`).
pub const STEP_HEIGHT: f64 = 0.6;

/// Shrink for block-range / overlap tests: a face exactly flush with a
/// block face does not count as overlapping that block.
const EPS: f64 = 1e-7;
/// Tolerance for "feet exactly on a box top" ground-contact tests.
const CONTACT_EPS: f64 = 1e-3;

/// Move `body` by its current `body.vel` (blocks/tick), without sneak
/// edge truncation. See the module docs for the full contract.
pub fn move_entity(body: &mut PlayerBody, world: &dyn BlockWorld) {
    move_entity_sneak(body, world, false);
}

/// [`move_entity`] with sneak edge truncation when `sneaking` is true.
///
/// Sneaking only truncates horizontal displacement at support edges
/// (and only while grounded after the Y phase); it does not scale the
/// displacement — input scaling is the caller's (`player::tick`) job.
pub fn move_entity_sneak(body: &mut PlayerBody, world: &dyn BlockWorld, sneaking: bool) {
    // Step eligibility uses the grounded state carried into this move
    // (end of last tick), mirroring vanilla's `onGround` field.
    let start_on_ground = body.on_ground;
    body.collided_horizontally = false;
    body.collided_vertically = false;
    body.on_ground = false;

    let vel = sanitize(body.vel);

    // -- Y first ----------------------------------------------------------
    let y_clamped = move_axis(body, world, 1, vel[1]);
    if y_clamped {
        body.collided_vertically = true;
        if vel[1] < 0.0 {
            body.on_ground = true;
        }
    }
    // Ground contact after Y (covers zero-Y resting and exact landings)
    // gates both sneak truncation and the step assist.
    let grounded_after_y = body.on_ground || standing_on_solid(body, world);
    if grounded_after_y {
        body.on_ground = true;
    }
    let post_y_pos = body.pos;

    // -- Horizontal displacement, sneak-truncated before the sweep -------
    let (mut dx, mut dz) = (vel[0], vel[2]);
    if sneaking && grounded_after_y {
        dx = sneak_clamp_axis(body, world, 0, dx);
        dz = sneak_clamp_axis(body, world, 2, dz);
    }

    // -- X, then Z ---------------------------------------------------------
    let clamped_x = move_axis(body, world, 0, dx);
    let clamped_z = move_axis(body, world, 2, dz);
    if clamped_x || clamped_z {
        body.collided_horizontally = true;
    }

    // -- Step assist: retry XZ lifted by STEP_HEIGHT, then drop ----------
    if (clamped_x || clamped_z) && (start_on_ground || grounded_after_y) {
        // Snapshot the clamped XZ result: a failed step attempt must
        // restore *that*, not the post-Y position (the partial slide
        // along the wall is real progress the player keeps).
        let pre_step_pos = body.pos;
        if try_step(body, world, post_y_pos, dx, dz) {
            body.collided_horizontally = false;
        } else {
            body.pos = pre_step_pos;
        }
    }

    // Standing contact counts as on_ground even when this tick's Y
    // displacement was zero (resting), exactly as the placeholder did:
    // without it the caller's ground/air friction branches would
    // oscillate every other tick while walking on flat ground.
    if !body.on_ground && standing_on_solid(body, world) {
        body.on_ground = true;
    }
}

/// One step-assist attempt from `post_y_pos` (position after the Y
/// phase): lift by [`STEP_HEIGHT`], replay X then Z, and on success
/// drop straight down by up to `STEP_HEIGHT`, settling on whatever top
/// the swept drop finds. On any horizontal clamp while lifted, restore
/// `post_y_pos` and return `false`; the caller then restores its own
/// snapshot of the original (clamped) horizontal result.
fn try_step(
    body: &mut PlayerBody,
    world: &dyn BlockWorld,
    post_y_pos: [f64; 3],
    dx: f64,
    dz: f64,
) -> bool {
    body.pos = post_y_pos;
    body.pos[1] += STEP_HEIGHT;

    let clamped_x = move_axis(body, world, 0, dx);
    let clamped_z = move_axis(body, world, 2, dz);
    if clamped_x || clamped_z {
        body.pos = post_y_pos;
        return false;
    }

    // Settle: drop up to STEP_HEIGHT. Landing on a step top clamps the
    // drop, which is a genuine vertical clamp for this move.
    let drop_clamped = move_axis(body, world, 1, -STEP_HEIGHT);
    if drop_clamped && standing_on_solid(body, world) {
        body.collided_vertically = true;
        body.on_ground = true;
    }
    true
}

fn sanitize(vel: [f64; 3]) -> [f64; 3] {
    vel.map(|v| if v.is_finite() { v } else { 0.0 })
}

/// Move along one axis by `delta`, clipped at the nearest collision-box
/// face in the direction of travel. Returns true if the displacement
/// was clamped (including clamped to zero by a face already touching
/// the leading side).
fn move_axis(body: &mut PlayerBody, world: &dyn BlockWorld, axis: usize, delta: f64) -> bool {
    if delta == 0.0 || !delta.is_finite() {
        return false;
    }
    let (min, max) = body.bounding_box();
    let (old_min, old_max) = (min[axis], max[axis]);

    // Swept volume for this axis = union of the box before/after.
    let (mut swept_min, mut swept_max) = (min, max);
    if delta > 0.0 {
        swept_max[axis] += delta;
    } else {
        swept_min[axis] += delta;
    }
    let (x0, x1) = block_range(swept_min[0], swept_max[0]);
    let (y0, y1) = block_range(swept_min[1], swept_max[1]);
    let (z0, z1) = block_range(swept_min[2], swept_max[2]);

    let mut clamped = delta;
    for bx in x0..=x1 {
        for by in y0..=y1 {
            for bz in z0..=z1 {
                let state = world.block_at(bx, by, bz);
                if state.is_air() {
                    continue;
                }
                for b in collision_boxes(state, bx, by, bz) {
                    let b = b.map(f64::from);
                    // Must overlap the body on both non-moving axes
                    // (strictly: flush faces do not overlap).
                    if !overlaps_other_axes(min, max, &b, axis) {
                        continue;
                    }
                    if delta > 0.0 {
                        // Face ahead of (or flush with) the leading side.
                        let allowed = b[axis] - old_max;
                        if allowed >= -EPS && allowed < clamped {
                            clamped = allowed.max(0.0);
                        }
                    } else {
                        let allowed = b[axis + 3] - old_min;
                        if allowed <= EPS && allowed > clamped {
                            clamped = allowed.min(0.0);
                        }
                    }
                }
            }
        }
    }

    body.pos[axis] += clamped;
    (clamped - delta).abs() > 1e-9
}

fn overlaps_other_axes(min: [f64; 3], max: [f64; 3], b: &[f64; 6], axis: usize) -> bool {
    (0..3).all(|a| a == axis || (b[a] < max[a] - EPS && min[a] < b[a + 3] - EPS))
}

/// Integer block range overlapped by `[min, max]` on one axis.
fn block_range(min: f64, max: f64) -> (i32, i32) {
    (min.floor() as i32, (max - EPS).floor() as i32)
}

/// True if any collision-box top is (within [`CONTACT_EPS`]) exactly at
/// the body's feet level, overlapping its footprint strictly.
fn standing_on_solid(body: &PlayerBody, world: &dyn BlockWorld) -> bool {
    let (min, max) = body.bounding_box();
    let feet = body.pos[1];
    let (x0, x1) = block_range(min[0], max[0]);
    let (z0, z1) = block_range(min[2], max[2]);
    // A supporting box top at feet level lives in the block row holding
    // feet (landing on a slab top at feet = k+0.5) or the row below it
    // (feet exactly on a block boundary). Check both.
    let y_lo = feet.floor() as i32 - 1;
    let y_hi = feet.floor() as i32;
    for bx in x0..=x1 {
        for by in y_lo..=y_hi {
            for bz in z0..=z1 {
                let state = world.block_at(bx, by, bz);
                if state.is_air() {
                    continue;
                }
                for b in collision_boxes(state, bx, by, bz) {
                    let top = f64::from(b[4]);
                    if (top - feet).abs() <= CONTACT_EPS
                        && f64::from(b[0]) < max[0] - EPS
                        && min[0] < f64::from(b[3]) - EPS
                        && f64::from(b[2]) < max[2] - EPS
                        && min[2] < f64::from(b[5]) - EPS
                    {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// True if the point `(px, pz)` (xz) is over a collision box whose top
/// is at `feet` level (within [`CONTACT_EPS`]).
fn support_at_point(world: &dyn BlockWorld, feet: f64, px: f64, pz: f64) -> bool {
    let bx = px.floor() as i32;
    let bz = pz.floor() as i32;
    let y_lo = feet.floor() as i32 - 1;
    let y_hi = feet.floor() as i32;
    for by in y_lo..=y_hi {
        let state = world.block_at(bx, by, bz);
        if state.is_air() {
            continue;
        }
        for b in collision_boxes(state, bx, by, bz) {
            let top = f64::from(b[4]);
            if (top - feet).abs() <= CONTACT_EPS
                && f64::from(b[0]) - EPS <= px
                && px < f64::from(b[3]) - EPS
                && f64::from(b[2]) - EPS <= pz
                && pz < f64::from(b[5]) - EPS
            {
                return true;
            }
        }
    }
    false
}

/// Truncate one horizontal axis displacement (`axis` = 0 or 2) so the
/// leading footprint corners stay over support at feet level. The
/// leading edge is pulled back to the nearest block boundary behind
/// the proposed position (or the move is cancelled entirely if the
/// body already overhangs that boundary). Returns the new delta.
fn sneak_clamp_axis(body: &PlayerBody, world: &dyn BlockWorld, axis: usize, mut delta: f64) -> f64 {
    if delta == 0.0 {
        return 0.0;
    }
    let (min, max) = body.bounding_box();
    let feet = body.pos[1];
    let other = 2 - axis; // axes 0 and 2 are complements: 2-0=2, 2-2=0

    for _ in 0..4 {
        let proposed_min = min[axis] + delta;
        let proposed_max = max[axis] + delta;
        // Leading corners, nudged just inside the footprint.
        let (lead, lead_in) = if delta > 0.0 {
            (proposed_max, proposed_max - 1e-4)
        } else {
            (proposed_min, proposed_min + 1e-4)
        };
        // Both leading corners: the inset leading-edge coordinate
        // paired with each inset coordinate on the other axis.
        let both_supported = [min[other] + 1e-4, max[other] - 1e-4].iter().all(|&o| {
            let (px, pz) = if axis == 0 {
                (lead_in, o)
            } else {
                (o, lead_in)
            };
            support_at_point(world, feet, px, pz)
        });
        if both_supported {
            return delta;
        }

        // Pull the leading edge back to the block boundary behind it.
        let boundary = if delta > 0.0 {
            lead.floor()
        } else {
            lead.ceil()
        };
        let current_lead = if delta > 0.0 { max[axis] } else { min[axis] };
        if (delta > 0.0 && boundary <= current_lead + EPS)
            || (delta < 0.0 && boundary >= current_lead - EPS)
        {
            return 0.0;
        }
        let truncated = boundary - current_lead;
        if truncated == 0.0 || truncated.signum() != delta.signum() {
            return 0.0;
        }
        delta = truncated;
    }
    0.0
}

// ===========================================================================
// Collision boxes
// ===========================================================================

/// Collision boxes of one block, in **world** coordinates, as
/// `[min_x, min_y, min_z, max_x, max_y, max_z]` per box (block origin
/// `(x, y, z)` plus the local shape). Empty = no entity collision.
///
/// Categories (Agent 14/15 §3.2 table): full cube (the default for any
/// non-air block not listed below), half slabs, straight stairs
/// (base + back upper half), fence/wall posts 1.5 high, fence gates
/// (open = none), doors 0.1875 thick, trapdoors, soul sand 0.875 high,
/// snow layers 0.125/layer, carpet 0.0625 high, and the no-collision
/// set (signs, ladders, vines, torches, rails, wires, flowers,
/// liquids, fire, web, …).
///
/// Metadata decoding (1.8.9, 4-bit meta). Horizontal facing values use
/// `EnumFacing.getHorizontal` order: `0 = south (+z)`, `1 = west (−x)`,
/// `2 = north (−z)`, `3 = east (+x)`, taken from the low two bits
/// (`meta & 3`) unless noted:
///
/// - **Slabs** (44 stone, 126 wood, 182 red sandstone): bit 3 (`meta & 8`)
///   = top half; low 3 bits = material variant (irrelevant here).
/// - **Stairs**: low 2 bits = facing, bit 2 (`meta & 4`) = upside-down.
///   Straight shape only. UNVERIFIED: which half is "back" for a given
///   facing value may be mirrored vs vanilla; the two-box base+upper
///   structure and the upside-down flip are as in `BlockStairs`.
/// - **Doors** (64 oak, 71 iron, 193–197 wood variants): low 2 bits =
///   facing, bit 2 = open, bit 3 = hinge side. Panel thickness 3/16
///   (0.1875). UNVERIFIED: exact hinge/open panel placement.
/// - **Fence gates** (107 oak, 183–187 variants): low 2 bits =
///   facing, bit 2 = open (no collision). Closed = centred 0.25-thick
///   panel across the block. UNVERIFIED: closed height (0..1 used).
/// - **Trapdoors** (96 oak, 167 iron): low 2 bits = facing, bit 2 =
///   open, bit 3 = upper half. Closed = 3/16 horizontal plate at the
///   bottom (or top for upper). UNVERIFIED: open plate placement.
/// - **Snow** (78): low 3 bits = layers − 1, height `(meta+1) * 0.125`
///   clamped to 1.0 (meta 7 = full-height snow).
/// - **Cocoa** (127): low 2 bits = facing, bits 2–3 = age. UNVERIFIED
///   box placement (small pod box on the facing side).
///
/// UNVERIFIED single-box approximations for less common partial blocks
/// (no neighbour context available): cactus, cake, bed, anvil,
/// cauldron, brewing stand, daylight sensor, enchantment table, end
/// portal frame, hopper, lily pad. Pressure plates are treated as
/// no-collision (their 0.0625 shape is selection-only; believed
/// UNVERIFIED against 1.8.9 `getCollisionBoundingBox == null`).
/// Stair/fence/gate/door id lists for the rarer variants are also
/// UNVERIFIED beyond the well-known oak/stone ids.
pub fn collision_boxes(state: BlockState, x: i32, y: i32, z: i32) -> Vec<[f32; 6]> {
    let id = state.id().get();
    let meta = state.meta();

    // No-collision vanilla blocks: air is handled by the caller too,
    // but returning empty here keeps this function total.
    if matches!(
        id,
        0 // air
        | 6 // sapling
        | 8 | 9 | 10 | 11 // flowing/still water & lava
        | 27 | 28 | 66 | 157 // rails: powered, detector, normal, activator
        | 30 // cobweb
        | 31 // tall grass / dead bush
        | 37 | 38 // flowers (dandelion, poppy …)
        | 39 | 40 // brown/red mushrooms
        | 50 // torch
        | 51 // fire
        | 55 // redstone wire
        | 59 // wheat crops
        | 63 | 68 // signs (standing, wall)
        | 65 // ladder
        | 69 // lever
        | 70 | 72 | 147 | 148 // pressure plates (selection box only)
        | 75 | 76 // redstone torches
        | 77 | 143 // buttons (stone, wood)
        | 83 // sugar cane
        | 90 // nether portal
        | 93 | 94 // repeater (off, on)
        | 104 | 105 // pumpkin / melon stems
        | 106 // vines
        | 131 | 132 // tripwire, tripwire hook
        | 140 // flower pot
        | 144 // mob heads / skulls
        | 149 | 150 // comparators (off, on)
        | 166 // barrier
        | 175 // double plants (sunflower, lilac, …)
    ) {
        return Vec::new();
    }

    match id {
        // Farmland: 15/16 high.
        60 => vec![box_at(x, y, z, [0.0, 0.0, 0.0], [1.0, 0.9375, 1.0])],
        // Bed: 9/16 high (UNVERIFIED: facing does not change footprint).
        26 => vec![box_at(x, y, z, [0.0, 0.0, 0.0], [1.0, 0.5625, 1.0])],
        // Cake: 0.5 high, inset 1/16 (UNVERIFIED: bite count ignored).
        92 => vec![box_at(
            x,
            y,
            z,
            [0.0625, 0.0, 0.0625],
            [0.9375, 0.5, 0.9375],
        )],
        // Cactus: inset 1/16, 15/16 high (UNVERIFIED: cactus above
        // would extend the height to 1.0; needs neighbour context).
        81 => vec![box_at(
            x,
            y,
            z,
            [0.0625, 0.0, 0.0625],
            [0.9375, 0.9375, 0.9375],
        )],
        // Soul sand: 0.875 high.
        88 => vec![box_at(x, y, z, [0.0, 0.0, 0.0], [1.0, 0.875, 1.0])],
        // Snow layers: 0.125 per layer, meta = layers - 1.
        78 => {
            let height = ((meta & 7) as f32 + 1.0) * 0.125;
            vec![box_at(
                x,
                y,
                z,
                [0.0, 0.0, 0.0],
                [1.0, height.min(1.0), 1.0],
            )]
        }
        // Carpet: 0.0625 high.
        171 => vec![box_at(x, y, z, [0.0, 0.0, 0.0], [1.0, 0.0625, 1.0])],
        // Lily pad: very thin plate (UNVERIFIED height 1/64).
        111 => vec![box_at(
            x,
            y,
            z,
            [0.0625, 0.0, 0.0625],
            [0.9375, 0.015625, 0.9375],
        )],
        // Enchantment table: 0.75 high (UNVERIFIED).
        116 => vec![box_at(x, y, z, [0.0, 0.0, 0.0], [1.0, 0.75, 1.0])],
        // End portal frame: 13/16 high (UNVERIFIED).
        120 => vec![box_at(x, y, z, [0.0, 0.0, 0.0], [1.0, 0.8125, 1.0])],
        // Daylight sensor: 0.375 high (UNVERIFIED).
        151 => vec![box_at(x, y, z, [0.0, 0.0, 0.0], [1.0, 0.375, 1.0])],
        // Anvil: inset 1/8 footprint (UNVERIFIED; square footprint so
        // facing meta does not affect the box).
        145 => vec![box_at(x, y, z, [0.125, 0.0, 0.125], [0.875, 1.0, 0.875])],
        // Cauldron: outer box approximated solid (UNVERIFIED; the
        // hollow interior walls are not modelled).
        118 => vec![box_at(x, y, z, [0.125, 0.0, 0.125], [0.875, 1.0, 0.875])],
        // Brewing stand: centre post (UNVERIFIED).
        117 => vec![box_at(
            x,
            y,
            z,
            [0.4375, 0.0, 0.4375],
            [0.5625, 0.875, 0.5625],
        )],
        // Hopper: rim + chute (UNVERIFIED approximation).
        154 => vec![
            box_at(x, y, z, [0.0, 0.8125, 0.0], [1.0, 1.0, 1.0]),
            box_at(x, y, z, [0.3125, 0.0, 0.3125], [0.6875, 0.8125, 0.6875]),
        ],
        // Iron bars / glass panes: centre post.
        101 | 102 | 160 => vec![box_at(x, y, z, [0.375, 0.0, 0.375], [0.625, 1.0, 0.625])],
        // Cocoa pod: small box on the facing side (UNVERIFIED).
        127 => vec![cocoa_box(meta, x, y, z)],
        // Fences & cobblestone wall: centre post, 1.5 high. Connected
        // arms need neighbour context and are not modelled.
        85 | 139 | 188 | 189 | 190 | 191 | 192 => {
            vec![box_at(x, y, z, [0.375, 0.0, 0.375], [0.625, 1.5, 0.625])]
        }
        // Half slabs (stone 44 incl. all stone variants, wood 126,
        // red sandstone 182); bit 3 = top half. Double slabs
        // (43, 125, 181, …) fall through to the full-cube default.
        44 | 126 | 182 => {
            if meta & 8 != 0 {
                vec![box_at(x, y, z, [0.0, 0.5, 0.0], [1.0, 1.0, 1.0])]
            } else {
                vec![box_at(x, y, z, [0.0, 0.0, 0.0], [1.0, 0.5, 1.0])]
            }
        }
        // Stairs: oak 53, stone 67, brick 108, stone brick 109,
        // nether brick 114, spruce 134, birch 135, jungle 136,
        // quartz 156, red sandstone 180 (UNVERIFIED: sandstone 128,
        // acacia 163, dark oak 164).
        53 | 67 | 108 | 109 | 114 | 128 | 134 | 135 | 136 | 156 | 163 | 164 | 180 => {
            stairs_boxes(meta, x, y, z)
        }
        // Doors: oak 64, iron 71, spruce…dark oak 193–197.
        64 | 71 | 193 | 194 | 195 | 196 | 197 => door_boxes(meta, x, y, z),
        // Fence gates: oak 107, spruce…dark oak 183–187.
        107 | 183 | 184 | 185 | 186 | 187 => gate_boxes(meta, x, y, z),
        // Trapdoors: oak 96, iron 167.
        96 | 167 => trapdoor_boxes(meta, x, y, z),
        // Everything else non-air: full cube. This covers the great
        // majority of vanilla blocks (stone, ores, wood, leaves, …),
        // double slabs, pistons/heads, chests and — by design, per the
        // crate-wide rule — unknown/modded ids are treated as solid
        // full cubes rather than silently becoming walk-through air.
        _ => vec![box_at(x, y, z, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0])],
    }
}

fn box_at(x: i32, y: i32, z: i32, lo: [f32; 3], hi: [f32; 3]) -> [f32; 6] {
    [
        x as f32 + lo[0],
        y as f32 + lo[1],
        z as f32 + lo[2],
        x as f32 + hi[0],
        y as f32 + hi[1],
        z as f32 + hi[2],
    ]
}

/// Straight-stairs shape: full-width base half plus the back upper
/// half. `meta & 3` = facing (0 south, 1 west, 2 north, 3 east),
/// `meta & 4` = upside-down (shape mirrored in Y). Corner pieces need
/// neighbours and degrade to this straight shape.
fn stairs_boxes(meta: u8, x: i32, y: i32, z: i32) -> Vec<[f32; 6]> {
    let facing = meta & 3;
    let upside_down = meta & 4 != 0;
    if !upside_down {
        let upper = match facing {
            0 => box_at(x, y, z, [0.0, 0.5, 0.0], [1.0, 1.0, 0.5]), // back = north
            1 => box_at(x, y, z, [0.5, 0.5, 0.0], [1.0, 1.0, 1.0]), // back = east
            2 => box_at(x, y, z, [0.0, 0.5, 0.5], [1.0, 1.0, 1.0]), // back = south
            _ => box_at(x, y, z, [0.0, 0.5, 0.0], [0.5, 1.0, 1.0]), // back = west
        };
        vec![box_at(x, y, z, [0.0, 0.0, 0.0], [1.0, 0.5, 1.0]), upper]
    } else {
        let lower = match facing {
            0 => box_at(x, y, z, [0.0, 0.0, 0.5], [1.0, 0.5, 1.0]),
            1 => box_at(x, y, z, [0.0, 0.0, 0.0], [0.5, 0.5, 1.0]),
            2 => box_at(x, y, z, [0.0, 0.0, 0.0], [1.0, 0.5, 0.5]),
            _ => box_at(x, y, z, [0.5, 0.0, 0.0], [1.0, 0.5, 1.0]),
        };
        vec![box_at(x, y, z, [0.0, 0.5, 0.0], [1.0, 1.0, 1.0]), lower]
    }
}

/// Door panel, 0.1875 thick (`meta & 3` facing, bit 2 open, bit 3
/// hinge). UNVERIFIED: exact hinge/open placement (see module docs on
/// [`collision_boxes`]); closed-panel placement follows the facing
/// face, open panels swing to a hinge-side end strip.
fn door_boxes(meta: u8, x: i32, y: i32, z: i32) -> Vec<[f32; 6]> {
    const T: f32 = 0.1875;
    let facing = meta & 3;
    let open = meta & 4 != 0;
    let hinge = meta & 8 != 0;
    let b = if !open {
        match facing {
            0 => box_at(x, y, z, [0.0, 0.0, 1.0 - T], [1.0, 1.0, 1.0]),
            1 => box_at(x, y, z, [0.0, 0.0, 0.0], [T, 1.0, 1.0]),
            2 => box_at(x, y, z, [0.0, 0.0, 0.0], [1.0, 1.0, T]),
            _ => box_at(x, y, z, [1.0 - T, 0.0, 0.0], [1.0, 1.0, 1.0]),
        }
    } else {
        // Open: panel swung 90°, lying along the facing axis at one
        // end (the hinge end). End choice from the hinge bit is
        // UNVERIFIED.
        match facing {
            0 | 2 => {
                if hinge {
                    box_at(x, y, z, [1.0 - T, 0.0, 0.0], [1.0, 1.0, 1.0])
                } else {
                    box_at(x, y, z, [0.0, 0.0, 0.0], [T, 1.0, 1.0])
                }
            }
            _ => {
                if hinge {
                    box_at(x, y, z, [0.0, 0.0, 1.0 - T], [1.0, 1.0, 1.0])
                } else {
                    box_at(x, y, z, [0.0, 0.0, 0.0], [1.0, 1.0, T])
                }
            }
        }
    };
    vec![b]
}

/// Fence gate (`meta & 3` facing, bit 2 open): open = no collision,
/// closed = centred 0.25-thick panel spanning the block.
fn gate_boxes(meta: u8, x: i32, y: i32, z: i32) -> Vec<[f32; 6]> {
    if meta & 4 != 0 {
        return Vec::new();
    }
    let facing = meta & 3;
    let b = match facing {
        0 | 2 => box_at(x, y, z, [0.0, 0.0, 0.375], [1.0, 1.0, 0.625]),
        _ => box_at(x, y, z, [0.375, 0.0, 0.0], [0.625, 1.0, 1.0]),
    };
    vec![b]
}

/// Trapdoor (`meta & 3` facing, bit 2 open, bit 3 upper half): closed =
/// 0.1875 horizontal plate (bottom, or top when upper); open = 0.1875
/// vertical plate at the facing edge. UNVERIFIED open placement.
fn trapdoor_boxes(meta: u8, x: i32, y: i32, z: i32) -> Vec<[f32; 6]> {
    const T: f32 = 0.1875;
    let facing = meta & 3;
    let open = meta & 4 != 0;
    let upper = meta & 8 != 0;
    if !open {
        let b = if upper {
            box_at(x, y, z, [0.0, 1.0 - T, 0.0], [1.0, 1.0, 1.0])
        } else {
            box_at(x, y, z, [0.0, 0.0, 0.0], [1.0, T, 1.0])
        };
        return vec![b];
    }
    let b = match facing {
        0 => box_at(x, y, z, [0.0, 0.0, 1.0 - T], [1.0, 1.0, 1.0]),
        1 => box_at(x, y, z, [0.0, 0.0, 0.0], [T, 1.0, 1.0]),
        2 => box_at(x, y, z, [0.0, 0.0, 0.0], [1.0, 1.0, T]),
        _ => box_at(x, y, z, [1.0 - T, 0.0, 0.0], [1.0, 1.0, 1.0]),
    };
    vec![b]
}

/// Cocoa pod against the facing side of its log (UNVERIFIED).
fn cocoa_box(meta: u8, x: i32, y: i32, z: i32) -> [f32; 6] {
    match meta & 3 {
        0 => box_at(x, y, z, [0.375, 0.25, 0.75], [0.625, 0.75, 1.0]),
        1 => box_at(x, y, z, [0.0, 0.25, 0.375], [0.25, 0.75, 0.625]),
        2 => box_at(x, y, z, [0.375, 0.25, 0.0], [0.625, 0.75, 0.25]),
        _ => box_at(x, y, z, [0.75, 0.25, 0.375], [1.0, 0.75, 0.625]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc189_core::BlockId;
    use std::collections::HashMap;

    /// Sparse map-backed world: only the blocks a test puts down exist.
    struct TestWorld {
        blocks: HashMap<(i32, i32, i32), BlockState>,
    }

    impl TestWorld {
        fn new() -> Self {
            Self {
                blocks: HashMap::new(),
            }
        }
        fn put(&mut self, x: i32, y: i32, z: i32, id: u8, meta: u8) {
            self.blocks
                .insert((x, y, z), BlockState::new(BlockId(id), meta));
        }
        /// Full stone floor with its top surface at `top_y` over the
        /// given xz range (inclusive).
        fn floor(&mut self, top_y: i32, x0: i32, x1: i32, z0: i32, z1: i32) {
            for x in x0..=x1 {
                for z in z0..=z1 {
                    self.put(x, top_y - 1, z, 1, 0); // stone
                }
            }
        }
    }

    impl BlockWorld for TestWorld {
        fn block_at(&self, x: i32, y: i32, z: i32) -> BlockState {
            self.blocks
                .get(&(x, y, z))
                .copied()
                .unwrap_or(BlockState::AIR)
        }
    }

    fn body(pos: [f64; 3], vel: [f64; 3]) -> PlayerBody {
        let mut b = PlayerBody::new(pos);
        b.vel = vel;
        b
    }

    fn approx(a: f64, expected: f64) {
        // 1e-6, not tighter: box coordinates are f32 by contract and
        // the body's f32 width/height widen to f64 with ~1e-8 error.
        assert!((a - expected).abs() < 1e-6, "expected {expected}, got {a}");
    }

    #[test]
    fn fall_onto_floor_sets_on_ground_and_preserves_vel() {
        let mut world = TestWorld::new();
        world.floor(64, -2, 2, -2, 2);

        let mut b = body([0.5, 65.0, 0.5], [0.0, -1.5, 0.0]);
        move_entity(&mut b, &world);

        approx(b.pos[1], 64.0);
        assert!(b.on_ground);
        assert!(b.collided_vertically);
        assert!(!b.collided_horizontally);
        // move_entity itself does not touch velocity: the caller's
        // tick applies gravity / `vy = 0` on landing after the move.
        assert_eq!(b.vel, [0.0, -1.5, 0.0]);

        // End-to-end through the caller tick: vy is zeroed post-move.
        let mut t = body([0.5, 65.0, 0.5], [0.0, -1.5, 0.0]);
        t.tick(&crate::player::Input::IDLE, &world);
        approx(t.pos[1], 64.0);
        assert!(t.on_ground);
        assert_eq!(t.vel[1], 0.0);
    }

    #[test]
    fn wall_slide_x_blocked_z_free() {
        let mut world = TestWorld::new();
        world.floor(64, -2, 3, -2, 3);
        world.put(1, 64, 0, 1, 0); // stone wall east of the body

        let mut b = body([0.5, 64.0, 0.5], [1.0, 0.0, 0.5]);
        move_entity(&mut b, &world);

        // X clamps flush at the wall face (centre 0.7 => maxX = 1.0);
        // Z slides the full 0.5 once flush (touching != overlapping).
        approx(b.pos[0], 0.7);
        approx(b.pos[2], 1.0);
        approx(b.pos[1], 64.0);
        assert!(b.collided_horizontally);
        assert!(b.on_ground);
    }

    #[test]
    fn step_slab_half_auto_steps_without_jump() {
        let mut world = TestWorld::new();
        world.floor(64, -2, 3, -2, 2);
        world.put(1, 64, 0, 44, 0); // bottom stone slab, top at 64.5

        let mut b = body([0.5, 64.0, 0.5], [0.5, 0.0, 0.0]);
        b.on_ground = true;
        move_entity(&mut b, &world);

        approx(b.pos[0], 1.0);
        approx(b.pos[1], 64.5); // rose exactly the slab height
        assert!(b.on_ground);
        assert!(
            !b.collided_horizontally,
            "a successful step is not a horizontal collision"
        );
    }

    #[test]
    fn fence_one_and_half_high_blocks_and_no_step() {
        // Direct box shape: 1.5 high centre post.
        let fence = collision_boxes(BlockState::new(BlockId(85), 0), 1, 64, 0);
        assert_eq!(fence.len(), 1);
        assert!((fence[0][4] - 65.5).abs() < 1e-6);
        assert!((fence[0][0] - 1.375).abs() < 1e-6);
        assert!((fence[0][3] - 1.625).abs() < 1e-6);

        let mut world = TestWorld::new();
        world.floor(64, -2, 3, -2, 2);
        world.put(1, 64, 0, 85, 0); // oak fence

        let mut b = body([0.9, 64.0, 0.5], [0.5, 0.0, 0.0]);
        b.on_ground = true;
        move_entity(&mut b, &world);

        // Clamped at the fence post face (maxX = 1.375) and the 0.6
        // step assist cannot clear a 1.5-high fence.
        approx(b.pos[0], 1.075);
        approx(b.pos[1], 64.0);
        assert!(b.collided_horizontally);
        assert!(b.on_ground);
    }

    #[test]
    fn corner_y_first_landing_beats_wall() {
        // Floor top at 64 in column x=0; column x=1 has the same floor
        // plus a wall block on top (face at x=1, y 64..65). The body
        // starts west of the wall face, above the wall top, moving
        // east and down.
        //
        // Y-first (vanilla): Y lands on the x=0 floor at y=64, then X
        // is blocked by the wall at feet level -> rests at x=0.7.
        // X-first would instead glide over the wall (airborne above
        // it) and land on the wall top at y=65.
        let mut world = TestWorld::new();
        world.put(0, 63, 0, 1, 0);
        world.put(1, 63, 0, 1, 0);
        world.put(1, 64, 0, 1, 0);

        let mut b = body([0.5, 65.2, 0.5], [0.6, -1.5, 0.0]);
        move_entity(&mut b, &world);

        approx(b.pos[0], 0.7);
        approx(b.pos[1], 64.0);
        assert!(b.on_ground);
        assert!(b.collided_vertically);
        assert!(b.collided_horizontally);
    }

    #[test]
    fn sneak_truncates_at_platform_edge() {
        let mut world = TestWorld::new();
        // Platform columns x=0 and x=1 only; top surface y=64, east
        // edge at x=2.
        world.floor(64, 0, 1, 0, 0);

        let mut b = body([1.5, 64.0, 0.5], [1.0, 0.0, 0.0]);
        b.on_ground = true;
        move_entity_sneak(&mut b, &world, true);

        // Leading edge stops flush with the platform edge (x=2):
        // centre = 2 - 0.3 = 1.7, and no collision was involved.
        approx(b.pos[0], 1.7);
        assert!(b.on_ground);
        assert!(!b.collided_horizontally);
    }

    #[test]
    fn collision_box_categories() {
        let at = |id: u8, meta: u8| collision_boxes(BlockState::new(BlockId(id), meta), 0, 0, 0);

        // Full cube default (stone), air empty.
        assert_eq!(at(1, 0), vec![[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]]);
        assert!(at(0, 0).is_empty());

        // Slabs: bottom/top halves via meta bit 3.
        assert_eq!(at(44, 0), vec![[0.0, 0.0, 0.0, 1.0, 0.5, 1.0]]);
        assert_eq!(at(44, 8), vec![[0.0, 0.5, 0.0, 1.0, 1.0, 1.0]]);

        // Stairs (meta 0 = facing south, upright): base + back upper.
        let stairs = at(53, 0);
        assert_eq!(stairs.len(), 2);
        assert_eq!(stairs[0], [0.0, 0.0, 0.0, 1.0, 0.5, 1.0]);
        assert_eq!(stairs[1], [0.0, 0.5, 0.0, 1.0, 1.0, 0.5]);

        // Door: 0.1875 thick panel; gate open = none, closed = panel.
        let door = at(64, 0);
        assert_eq!(door.len(), 1);
        assert!((door[0][5] - door[0][2] - 0.1875).abs() < 1e-6);
        assert!(at(107, 4).is_empty(), "open gate (meta bit 2)");
        assert_eq!(at(107, 0).len(), 1, "closed gate");
        // Trapdoor closed plate 0.1875 high.
        let trap = at(96, 0);
        assert!((trap[0][4] - trap[0][1] - 0.1875).abs() < 1e-6);

        // Soul sand 0.875, carpet 0.0625, snow meta 2 = 3 layers.
        assert_eq!(at(88, 0), vec![[0.0, 0.0, 0.0, 1.0, 0.875, 1.0]]);
        assert_eq!(at(171, 0), vec![[0.0, 0.0, 0.0, 1.0, 0.0625, 1.0]]);
        assert_eq!(at(78, 2), vec![[0.0, 0.0, 0.0, 1.0, 0.375, 1.0]]);
        assert_eq!(at(78, 7), vec![[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]]);

        // No-collision set: sign, ladder, vine, torch, rail, wire,
        // flower, liquids, fire, web.
        for id in [63u8, 68, 65, 106, 50, 66, 55, 38, 9, 11, 51, 30] {
            assert!(at(id, 0).is_empty(), "block id {id} must not collide");
        }
    }

    #[test]
    fn head_bump_clamps_upward() {
        let mut world = TestWorld::new();
        world.floor(64, -1, 1, -1, 1);
        world.put(0, 66, 0, 1, 0); // ceiling block, underside at y=66

        // Head at 64 + 1.8 = 65.8; +0.5 would penetrate to 66.3.
        let mut b = body([0.5, 64.0, 0.5], [0.0, 0.5, 0.0]);
        move_entity(&mut b, &world);

        approx(b.pos[1], 64.2); // head flush under the ceiling
        assert!(b.collided_vertically);
        assert!(!b.on_ground);
    }
}
