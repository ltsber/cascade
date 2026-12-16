//! Player body and per-tick movement physics.
//!
//! Conventions (read before integrating — other modules depend on these):
//! - [`PlayerBody::pos`] is the **feet centre** in block units (`[x, y, z]`,
//!   y up). The collision box extends `width / 2` to each side in x/z and
//!   `height` upward from `pos[1]`; the eye is at
//!   `pos[1] + effective_eye_height` (standing eye height, minus the
//!   sneak drop while sneaking).
//! - [`PlayerBody::yaw`] / `pitch` are **radians** (this is a sim crate, not
//!   the wire). Yaw follows the Minecraft convention: `0` faces south
//!   (+z), `+π/2` faces west (−x), `π` faces north (−z), `-π/2` faces
//!   east (+x); i.e. the horizontal forward vector is
//!   `(-sin(yaw), cos(yaw))` in `(x, z)`. Pitch follows MC sign too:
//!   `0` is horizontal, positive looks **down** (`+π/2` = straight down).
//!   Use [`PlayerBody::set_yaw_degrees`] / `yaw_degrees()` to convert from
//!   protocol degrees if you are handed MC rotation values.
//! - [`PlayerBody::vel`] is the velocity **at the tick boundary** (after
//!   friction and gravity below have been applied). It is also the
//!   pre-acceleration velocity for the next tick: next tick's horizontal
//!   displacement is `vel.xz + accel.xz` (friction is applied *after* the
//!   move), and next tick's vertical displacement is `vel.y` (or the jump
//!   velocity if a jump fires). Callers measuring "speed per tick" should
//!   measure position delta over a tick, not `|vel.xz|` directly.
//!
//! Tick order in [`PlayerBody::tick`] is exactly the researched 1.8.9
//! order this crate was specified from:
//! 0. liquid detection at the tick-start position (vanilla
//!    `handleWaterMovement` runs before living movement): any liquid
//!    block overlapped by the body AABB selects the liquid branch.
//!    [`PlayerBody::sneaking`] is latched from the input here too, so
//!    [`PlayerBody::eye_pos`] drops while sneaking (see
//!    [`SNEAK_EYE_DROP`]);
//! 1. sneak scales both input axes by 0.3;
//! 2. jump / swim-up: on dry land, if `on_ground` from the end of last
//!    tick, `vy = 0.42` plus a 0.2 horizontal sprint boost along yaw
//!    when sprinting. In liquid the ground jump never fires (vanilla
//!    checks `isInWater`/`isInLava` first): holding jump instead adds
//!    [`SWIM_UP_VELOCITY`] to `vy` *before* the move, every tick, and
//!    there is no sprint-jump boost in liquid;
//! 3. horizontal acceleration (Minecraft `moveFlying` normalisation:
//!    input magnitude below 1 is *not* scaled up, magnitude above 1
//!    (diagonals) is scaled down to the accel parameter). Dry ground:
//!    slipperiness-derived accel (+ sprint factor ×1.3); dry air and
//!    liquid: the vanilla liquid/air `moveFlying` parameter 0.02
//!    (sprint ×1.3 also applies to the liquid accel — sprint-swimming
//!    exists in 1.8.9);
//! 4. [`crate::collision::move_entity_sneak`] integrates the
//!    displacement, with sneak edge truncation requested while
//!    sneaking (the collision module itself gates truncation on being
//!    grounded after the Y phase, mirroring vanilla's
//!    `isSneaking() && onGround` check inside `moveEntity`);
//! 5. post-move friction `vel.xz *= f` — dry: `slipperiness * 0.91`
//!    on ground, `0.91` in air; liquid: the liquid drag below;
//! 6. post-move gravity: dry airborne `vy = (vy - 0.08) * 0.98`, resting
//!    (on ground after the move) `vy = 0`, which takes precedence
//!    over the liquid rule below when resting on the liquid bed (as
//!    on dry land, so no sink velocity accumulates while standing);
//!    liquid `vy = vy * drag - 0.02` (water drag [`WATER_DRAG`], lava
//!    drag [`LAVA_DRAG`]);
//! 7. small-`|vy|` snap: `|vy| < 0.005` ⇒ `vy = 0`.
//!
//! Liquid constants are the 1.8.9 MCP `EntityLivingBase`
//! `moveEntityWithHeading` water/lava branches: `moveFlying(…, 0.02F)`,
//! post-move `motion *= 0.800000011920929` (f32 `0.8`) in water /
//! `0.5` in lava, then `motionY -= 0.02`; swim-up is the `+0.04F`
//! (`0.03999999910593033` as f64) added while jump is held in water
//! (`EntityPlayerSP.onLivingUpdate`) / lava (`handleJumpLava`).
//! Confidence: HIGH for drags, the −0.02 gravity and the 0.02F
//! `moveFlying` parameter (verbatim branch constants, and their
//! fixed points match observed speeds: sink −0.1/tick water /
//! −0.04/tick lava, swim-up +0.1/tick displacement); MEDIUM for
//! applying the +0.04 swim-up add in lava (same `handleJumpLava`
//! constant recalled, less directly sourced here) and for the ×1.3
//! sprint factor on the liquid accel (sprint-swimming is observable
//! in 1.8.9; the exact in-branch placement is inferred).
//!
//! Ladder climbing is still *not* handled in `tick`;
//! [`BlockWorld::is_climbable`] remains available for that later work.
//! Lava ignition (vanilla `setFire(15)` while in lava) is also not
//! modelled: neither this crate's survival module nor `PlayerBody`
//! carries a fire-timer field today, so there is no hook to raise —
//! noted here instead of inventing one.

use mc189_core::BlockState;

/// Effective ground acceleration for slipperiness 0.6 (stone), per tick.
///
/// FLAG (discrepancy carried over from the research notes): the literal
/// decompiled 1.8.9 form uses 0.1 here, which gives a steady walking
/// speed of `0.1 / (1 - 0.6 * 0.91) = 0.2203` blocks/tick. The observed
/// in-game steady speed is 0.2159 blocks/tick (= 4.317 m/s ÷ 20), which
/// this constant reproduces: `0.098 / (1 - 0.546) = 0.21586`. We use the
/// *effective* 0.098 so the simulation matches observed behaviour rather
/// than the nominal code constant.
pub const GROUND_ACCEL: f64 = 0.098;
/// Air-control acceleration parameter (`jumpMovementFactor`), per tick.
pub const AIR_ACCEL: f64 = 0.02;
/// Base horizontal friction multiplier (air, and the `0.91` in ground
/// friction `slipperiness * 0.91`).
pub const FRICTION_BASE: f64 = 0.91;
/// Gravity subtracted from `vy` per airborne tick.
pub const GRAVITY_PER_TICK: f64 = 0.08;
/// Multiplicative vertical drag applied after gravity.
pub const GRAVITY_DRAG: f64 = 0.98;
/// Vertical velocity set by a ground jump, before the move.
pub const JUMP_VELOCITY: f64 = 0.42;
/// Ground-acceleration multiplier while sprinting (applied to the
/// ground accel and, since sprint-swimming exists in 1.8.9, to the
/// liquid accel; not applied to the dry-air accel — the air/sprint
/// interaction is the jump boost instead). Audit: x1.3 reproduces the
/// observed 5.61 m/s sprint (0.2159 x 1.3 = 0.2807 blocks/tick) and the
/// 0.2 jump boost below is the verbatim `jump()` sprint term; both
/// were already correct for 1.8.9 dry land and are unchanged.
pub const SPRINT_SPEED_FACTOR: f64 = 1.3;
/// Horizontal velocity added along yaw on a sprinting jump.
pub const SPRINT_JUMP_BOOST: f64 = 0.2;
/// Input-axis scale while sneaking.
pub const SNEAK_INPUT_SCALE: f64 = 0.3;
/// Post-gravity `|vy|` below this snaps to zero.
pub const SMALL_VY_SNAP: f64 = 0.005;
/// Default player collision width (blocks).
pub const PLAYER_WIDTH: f32 = 0.6;
/// Default player collision height (blocks).
pub const PLAYER_HEIGHT: f32 = 1.8;
/// Default eye height above the feet (blocks).
pub const PLAYER_EYE_HEIGHT: f32 = 1.62;
/// Eye-height drop while sneaking (`EntityPlayer.getEyeHeight`:
/// `f = 1.62F; if (isSneaking()) f -= 0.08F;` in 1.8.9 MCP).
pub const SNEAK_EYE_DROP: f32 = 0.08;
/// Sneaking eye height for a default-sized body: 1.62 − 0.08 = 1.54.
///
/// FLAG: a source labelled HIGH confidence lists
/// "eye 1.62 (sneak 1.27)". 1.27 is the *post-1.14* crouching-pose eye
/// height (pose hitbox height 1.5, eye 1.27); the 1.8.9 code subtracts
/// exactly 0.08. We follow the 1.8.9 constant (1.54) and record the
/// errant value here as a known wrong-era conflation.
pub const PLAYER_SNEAK_EYE_HEIGHT: f32 = 1.54;
/// Water `moveFlying` acceleration parameter in the liquid branch
/// (vanilla passes the same 0.02F as the air `jumpMovementFactor`).
pub const WATER_ACCEL: f64 = AIR_ACCEL;
/// Post-move velocity drag in water (f32 0.8 = 0.800000011920929D).
pub const WATER_DRAG: f64 = 0.8;
/// Post-move velocity drag in lava.
pub const LAVA_DRAG: f64 = 0.5;
/// Post-move downward velocity subtracted per tick in water and lava
/// (`motionY -= 0.02D`, after the drag multiply).
pub const LIQUID_GRAVITY_PER_TICK: f64 = 0.02;
/// Vertical velocity added before the move per tick while jump is
/// held in liquid (source literal 0.04F = 0.03999999910593033D).
/// Fixed points: water displacement +0.1/tick rising, lava +0.04/tick.
pub const SWIM_UP_VELOCITY: f64 = 0.04;

/// The world queries player physics (and, via re-export, the collision
/// module) is allowed to make.
///
/// Defined here, in `player`, rather than in `collision` so that
/// `collision` can be implemented without a circular dependency:
/// `collision` re-exports this trait as
/// `crate::collision::BlockWorld` (the *same* trait object type).
///
/// Implementors only *must* provide [`BlockWorld::block_at`]. The other
/// methods have vanilla-1.8.9 defaults; override them for special
/// shapes/materials (slabs, ice variants handled elsewhere, modded
/// blocks, …). All methods are object-safe.
pub trait BlockWorld {
    /// Block state at a block coordinate. Air is `BlockState::AIR`.
    fn block_at(&self, x: i32, y: i32, z: i32) -> BlockState;

    /// Whether the block at the coordinate collides with an entity body.
    /// Default: every non-air block is a full solid cube. Override for
    /// partial shapes (slabs, fences, …) — the collision code owns how
    /// partial shapes are swept once this reports them.
    fn is_solid(&self, x: i32, y: i32, z: i32) -> bool {
        !self.block_at(x, y, z).is_air()
    }

    /// Block slipperiness at the coordinate (vanilla `Block.slipperiness`).
    /// Default: ice/packed ice (79/174) = 0.98, slime block (133) = 0.8,
    /// everything else (including air) = 0.6.
    fn slipperiness_at(&self, x: i32, y: i32, z: i32) -> f32 {
        match self.block_at(x, y, z).id().get() {
            79 | 174 => 0.98,
            133 => 0.8,
            _ => 0.6,
        }
    }

    /// Whether the block is climbable (ladder 65, vine 106).
    fn is_climbable(&self, x: i32, y: i32, z: i32) -> bool {
        matches!(self.block_at(x, y, z).id().get(), 65 | 106)
    }

    /// Whether the block is a liquid (water 8/9, lava 10/11,
    /// flowing and still forms).
    fn is_liquid(&self, x: i32, y: i32, z: i32) -> bool {
        matches!(self.block_at(x, y, z).id().get(), 8..=11)
    }

    /// Optional fast path for section-aware sweeps: a snapshot of the
    /// 16×16×16 section at chunk `(chunk_x, chunk_z)`, vertical
    /// section `section_y`, indexed `(y & 15) * 256 + (z & 15) * 16 +
    /// (x & 15)` over local coordinates — the section-local order the
    /// world storage layer uses. `Some` must agree with
    /// [`BlockWorld::block_at`] for every cell of the section and
    /// with the default `is_liquid` id rule; `None` (the default)
    /// keeps the per-block fallback. Implementors only need this when
    /// their storage resolves whole sections cheaper than per-cell
    /// lookups.
    fn section_blocks(
        &self,
        _chunk_x: i32,
        _section_y: i32,
        _chunk_z: i32,
    ) -> Option<Box<[BlockState; 4096]>> {
        None
    }
}

/// One tick of player movement input.
///
/// Axis semantics (Minecraft `moveEntityWithHeading` convention):
/// - `forward`: −1..=1 along the facing (yaw) direction. `+1` = W
///   (forwards), `−1` = S (backwards), `0` = no forward input.
/// - `strafe`: −1..=1 along the player's-left direction. `+1` = A
///   (left), `−1` = D (right). (Positive strafe is *left* in MC's
///   `moveFlying` rotation; see the module docs for yaw convention.)
///
/// Values outside −1..=1 are clamped; non-finite values are treated as
/// 0. Both axes together go through MC normalisation in
/// [`PlayerBody::tick`], so `(1, 1)` is a unit diagonal, not √2 speed.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Input {
    /// Forward/back axis, −1..=1 (`+1` = forwards).
    pub forward: f32,
    /// Strafe axis, −1..=1 (`+1` = left).
    pub strafe: f32,
    /// Jump held. On dry land fires only on a tick starting
    /// `on_ground` (no auto bunny-hop buffering in this model; callers
    /// re-assert per tick). In liquid it instead adds the swim-up
    /// velocity every tick (see [`SWIM_UP_VELOCITY`]).
    pub jump: bool,
    /// Sprint held. Multiplies ground (and liquid) acceleration by
    /// [`SPRINT_SPEED_FACTOR`] and adds [`SPRINT_JUMP_BOOST`] along yaw
    /// on a dry-land jump. Ignored while sneaking (sneak wins, as in MC).
    pub sprint: bool,
    /// Sneak held. Scales both input axes by [`SNEAK_INPUT_SCALE`]
    /// before acceleration, enables sneak edge truncation in the move
    /// (while grounded), and lowers the eye by [`SNEAK_EYE_DROP`] for
    /// as long as it is held (latched into [`PlayerBody::sneaking`]).
    pub sneak: bool,
}

impl Input {
    /// Input with the given forward/strafe axes and no buttons pressed.
    pub const fn new(forward: f32, strafe: f32) -> Self {
        Self {
            forward,
            strafe,
            jump: false,
            sprint: false,
            sneak: false,
        }
    }

    /// All-zero input (stands still; gravity/collision still applied).
    pub const IDLE: Self = Self {
        forward: 0.0,
        strafe: 0.0,
        jump: false,
        sprint: false,
        sneak: false,
    };
}

/// Player collision body + kinematic state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerBody {
    /// Feet-centre position in block units, `[x, y, z]`.
    pub pos: [f64; 3],
    /// Tick-boundary velocity in blocks/tick (see module docs).
    pub vel: [f64; 3],
    /// Yaw in **radians** (0 = south/+z; see module docs).
    pub yaw: f32,
    /// Pitch in **radians**, MC sign (positive = looking down).
    pub pitch: f32,
    /// Set by the last move: feet are resting on a solid top surface.
    pub on_ground: bool,
    /// Set by the last move: x or z displacement was clamped by a block.
    pub collided_horizontally: bool,
    /// Set by the last move: y displacement was clamped by a block
    /// (landing *or* head bump; check `on_ground` / `vel` sign to tell).
    pub collided_vertically: bool,
    /// Collision box width in x/z (blocks). Default 0.6.
    pub width: f32,
    /// Collision box height (blocks). Default 1.8.
    pub height: f32,
    /// Standing eye height above [`PlayerBody::pos`] (blocks).
    /// Default 1.62; while [`PlayerBody::sneaking`] the effective eye
    /// height is this minus [`SNEAK_EYE_DROP`] (see
    /// [`PlayerBody::effective_eye_height`]).
    pub eye_height: f32,
    /// Sneaking as of the last [`PlayerBody::tick`] input (or set
    /// directly by a caller between ticks). Drives the sneaking eye
    /// height in [`PlayerBody::eye_pos`].
    pub sneaking: bool,
    /// The body AABB overlapped water at the start of the last tick
    /// (vanilla `isInWater` at `handleWaterMovement` time).
    pub in_water: bool,
    /// The body AABB overlapped lava at the start of the last tick
    /// (vanilla `isInLava`). Water wins if both are somehow overlapped,
    /// matching vanilla's if/else-if branch order.
    pub in_lava: bool,
}

impl Default for PlayerBody {
    fn default() -> Self {
        Self::new([0.0, 0.0, 0.0])
    }
}

impl PlayerBody {
    /// Body at `pos` (feet centre), zero velocity, facing south,
    /// vanilla dimensions (0.6 × 1.8, eye 1.62), not on ground.
    pub const fn new(pos: [f64; 3]) -> Self {
        Self {
            pos,
            vel: [0.0, 0.0, 0.0],
            yaw: 0.0,
            pitch: 0.0,
            on_ground: false,
            collided_horizontally: false,
            collided_vertically: false,
            width: PLAYER_WIDTH,
            height: PLAYER_HEIGHT,
            eye_height: PLAYER_EYE_HEIGHT,
            sneaking: false,
            in_water: false,
            in_lava: false,
        }
    }

    /// Effective eye height above the feet: the standing
    /// [`PlayerBody::eye_height`] minus [`SNEAK_EYE_DROP`] while
    /// sneaking (1.54 for a default body; see
    /// [`PLAYER_SNEAK_EYE_HEIGHT`]).
    pub fn effective_eye_height(&self) -> f32 {
        if self.sneaking {
            self.eye_height - SNEAK_EYE_DROP
        } else {
            self.eye_height
        }
    }

    /// Eye position (feet centre + effective eye height).
    pub fn eye_pos(&self) -> [f64; 3] {
        [
            self.pos[0],
            self.pos[1] + f64::from(self.effective_eye_height()),
            self.pos[2],
        ]
    }

    /// Collision box as `(min, max)` corners: x/z centred on `pos`,
    /// y from the feet (`pos[1]`) to `pos[1] + height`.
    pub fn bounding_box(&self) -> ([f64; 3], [f64; 3]) {
        let half = f64::from(self.width) * 0.5;
        let min = [self.pos[0] - half, self.pos[1], self.pos[2] - half];
        let max = [
            self.pos[0] + half,
            self.pos[1] + f64::from(self.height),
            self.pos[2] + half,
        ];
        (min, max)
    }

    /// Horizontal forward unit vector `(-sin(yaw), cos(yaw))` in `(x, z)`.
    pub fn forward_xz(&self) -> [f64; 2] {
        let (sin, cos) = f64::from(self.yaw).sin_cos();
        [-sin, cos]
    }

    /// Full look direction (unit), MC pitch sign (positive pitch = down):
    /// `(-sin(yaw)·cos(pitch), -sin(pitch), cos(yaw)·cos(pitch))`.
    pub fn look_dir(&self) -> [f64; 3] {
        let (sin_yaw, cos_yaw) = f64::from(self.yaw).sin_cos();
        let (sin_pitch, cos_pitch) = f64::from(self.pitch).sin_cos();
        [-sin_yaw * cos_pitch, -sin_pitch, cos_yaw * cos_pitch]
    }

    /// Yaw converted to Minecraft protocol degrees (0 = south,
    /// 90 = west, 180 = north, −90 = east).
    pub fn yaw_degrees(&self) -> f32 {
        self.yaw.to_degrees()
    }

    /// Set yaw from Minecraft protocol degrees; see [`PlayerBody::yaw_degrees`].
    pub fn set_yaw_degrees(&mut self, degrees: f32) {
        self.yaw = degrees.to_radians();
    }

    /// Advance one tick (20 Hz game tick) under `input` against `world`.
    ///
    /// See the module docs for the exact step order and velocity
    /// semantics. The displacement itself is performed by
    /// [`crate::collision::move_entity_sneak`] (with the sneak flag;
    /// edge truncation is gated on grounded-after-Y inside it), which
    /// also owns `on_ground` / `collided_*` for this tick. Liquid
    /// state for the tick is latched into `in_water` / `in_lava` and
    /// sneak into `sneaking` at tick start.
    pub fn tick(&mut self, input: &Input, world: &dyn BlockWorld) {
        // -- 1. Input axes, sneak scale -----------------------------------
        let sneak = input.sneak;
        // Sprint while sneaking does nothing (sneak wins, as in MC).
        let sprint = input.sprint && !sneak;
        let mut move_forward = clamp_axis(input.forward);
        let mut move_strafe = clamp_axis(input.strafe);
        if sneak {
            move_forward *= SNEAK_INPUT_SCALE;
            move_strafe *= SNEAK_INPUT_SCALE;
        }
        // Latch sneak for the eye height (and callers) before anything
        // else reads body state this tick.
        self.sneaking = sneak;

        // -- 0. Liquid detection at the tick-start position ----------------
        // Vanilla `handleWaterMovement` (in `onEntityUpdate`, before
        // living movement) flags water/lava from the blocks overlapped
        // by the bounding box. The liquid branch then wins over both
        // the ground and air branches for the whole tick, even when
        // standing on the bed — exactly as vanilla's if/else-if chain
        // in `moveEntityWithHeading` does.
        let (in_water, in_lava) = liquid_state(self, world);
        self.in_water = in_water;
        self.in_lava = in_lava;
        // (drag, gravity) for the liquid branch, if any. Water checked
        // first, matching vanilla's branch order.
        let liquid: Option<(f64, f64)> = if in_water {
            Some((WATER_DRAG, LIQUID_GRAVITY_PER_TICK))
        } else if in_lava {
            Some((LAVA_DRAG, LIQUID_GRAVITY_PER_TICK))
        } else {
            None
        };

        // -- Support friction / acceleration parameter ---------------------
        // Decided from `on_ground` *at tick start* (the end state of last
        // tick's move) and the slipperiness of the block supporting the
        // feet. Ground: f = S * 0.91, a = GROUND_ACCEL * (0.6 / S)^3
        // (× sprint factor). Air: f = 0.91, a = AIR_ACCEL. Liquid:
        // f = liquid drag, a = WATER_ACCEL (× sprint factor).
        // The same `f` is reused for the post-move friction in step 5.
        let (friction, accel_param) = if let Some((drag, _)) = liquid {
            let sprint_factor = if sprint { SPRINT_SPEED_FACTOR } else { 1.0 };
            (drag, WATER_ACCEL * sprint_factor)
        } else if self.on_ground {
            let slip = support_slipperiness(self, world);
            let sprint_factor = if sprint { SPRINT_SPEED_FACTOR } else { 1.0 };
            let a = GROUND_ACCEL * (0.6 / slip).powi(3) * sprint_factor;
            (slip * FRICTION_BASE, a)
        } else {
            (FRICTION_BASE, AIR_ACCEL)
        };

        // -- 2. Jump / swim-up ----------------------------------------------
        // Liquid wins over the ground jump (vanilla checks inWater /
        // inLava before onGround): holding jump adds SWIM_UP_VELOCITY
        // pre-move each tick — no 0.42 set, no sprint-jump boost.
        if liquid.is_some() {
            if input.jump {
                self.vel[1] += SWIM_UP_VELOCITY;
            }
        } else if input.jump && self.on_ground {
            self.vel[1] = JUMP_VELOCITY;
            if sprint {
                let fwd = self.forward_xz();
                self.vel[0] += SPRINT_JUMP_BOOST * fwd[0];
                self.vel[2] += SPRINT_JUMP_BOOST * fwd[1];
            }
        }

        // -- 3. Horizontal acceleration (`moveFlying` normalisation) -------
        // len² < 1e-4 ⇒ no accel. Otherwise scale = accel_param / len with
        // len floored at 1: partial analog input gives proportional
        // accel, diagonals are scaled down to the accel parameter.
        let len2 = move_forward * move_forward + move_strafe * move_strafe;
        if len2 >= 1e-4 {
            let mut len = len2.sqrt();
            if len < 1.0 {
                len = 1.0;
            }
            let scale = accel_param / len;
            let f_comp = move_forward * scale;
            let s_comp = move_strafe * scale;
            let (sin_yaw, cos_yaw) = f64::from(self.yaw).sin_cos();
            // MC rotation: +strafe is the player's left.
            self.vel[0] += s_comp * cos_yaw - f_comp * sin_yaw;
            self.vel[2] += f_comp * cos_yaw + s_comp * sin_yaw;
        }

        // -- 4. Move (collision owns pos + contact flags) ------------------
        // Sneak wiring: always route through move_entity_sneak with
        // the sneak flag. Its contract gates edge truncation on the
        // grounded-after-Y state (vanilla's isSneaking() && onGround
        // check inside moveEntity), so passing the flag while airborne
        // is a no-op there and sneaking on the ground at a ledge stops
        // flush at the edge instead of falling off.
        crate::collision::move_entity_sneak(self, world, sneak);

        // -- 5. Post-move horizontal friction ------------------------------
        self.vel[0] *= friction;
        self.vel[2] *= friction;

        // -- 6. Post-move gravity -------------------------------------------
        // Liquid: vy = vy * drag - 0.02 (drag multiply first, gravity
        // second, as in vanilla's branches). Terminal sink: water
        // -0.02/(1-0.8) = -0.1/tick, lava -0.02/(1-0.5) = -0.04/tick.
        if self.on_ground {
            self.vel[1] = 0.0;
        } else if let Some((drag, gravity)) = liquid {
            self.vel[1] = self.vel[1] * drag - gravity;
        } else {
            self.vel[1] = (self.vel[1] - GRAVITY_PER_TICK) * GRAVITY_DRAG;
        }

        // -- 7. Small-vy snap -----------------------------------------------
        if self.vel[1].abs() < SMALL_VY_SNAP {
            self.vel[1] = 0.0;
        }
    }
}

/// Clamp an input axis to −1..=1; non-finite input counts as 0.
fn clamp_axis(v: f32) -> f64 {
    if v.is_finite() {
        f64::from(v.clamp(-1.0, 1.0))
    } else {
        0.0
    }
}

/// Which liquids the body AABB overlaps right now, as
/// `(in_water, in_lava)` — vanilla `handleWaterMovement`'s
/// `isAABBInMaterial` test, adapted to this crate's `BlockWorld`:
/// every block the AABB overlaps (flush faces excluded, see the
/// `1e-7` shrink below) is classified by id (water 8/9, lava 10/11),
/// falling back to the trait's [`BlockWorld::is_liquid`] as water for
/// any exotic liquid a world impl reports. Surface-height fractions
/// (vanilla water surfaces sit at 0.875 of the top block) are not
/// modelled: detection is per overlapped block, as elsewhere in this
/// crate's collision model.
fn liquid_state(body: &PlayerBody, world: &dyn BlockWorld) -> (bool, bool) {
    const EPS: f64 = 1e-7;
    let (min, max) = body.bounding_box();
    let x0 = min[0].floor() as i32;
    let x1 = (max[0] - EPS).floor() as i32;
    let y0 = min[1].floor() as i32;
    let y1 = (max[1] - EPS).floor() as i32;
    let z0 = min[2].floor() as i32;
    let z1 = (max[2] - EPS).floor() as i32;
    let (mut water, mut lava) = (false, false);
    for bx in x0..=x1 {
        for by in y0..=y1 {
            for bz in z0..=z1 {
                match world.block_at(bx, by, bz).id().get() {
                    8 | 9 => water = true,
                    10 | 11 => lava = true,
                    _ => {
                        if world.is_liquid(bx, by, bz) {
                            water = true;
                        }
                    }
                }
            }
        }
    }
    (water, lava)
}

/// Slipperiness of the block directly supporting the feet (the block
/// whose top the feet rest on: `floor(pos.y - ε)` at the feet centre).
/// Non-finite/non-positive values from a world impl fall back to the
/// vanilla default 0.6 (the `(0.6 / S)^3` term must never blow up).
fn support_slipperiness(body: &PlayerBody, world: &dyn BlockWorld) -> f64 {
    let bx = body.pos[0].floor() as i32;
    let by = (body.pos[1] - 0.01).floor() as i32;
    let bz = body.pos[2].floor() as i32;
    let s = f64::from(world.slipperiness_at(bx, by, bz));
    if s.is_finite() && s > 0.0 {
        s
    } else {
        0.6
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc189_core::BlockId;

    /// Flat stone world: solid stone for `y < 64`, air above. The top
    /// surface a player stands on is therefore `y = 64`.
    struct FlatWorld;

    impl BlockWorld for FlatWorld {
        fn block_at(&self, _x: i32, y: i32, _z: i32) -> BlockState {
            if y < 64 {
                BlockState::new(BlockId(1), 0) // stone
            } else {
                BlockState::AIR
            }
        }

        fn slipperiness_at(&self, _x: i32, _y: i32, _z: i32) -> f32 {
            0.6 // stone
        }
    }

    fn settled_body() -> (PlayerBody, FlatWorld) {
        let world = FlatWorld;
        let mut body = PlayerBody::new([0.5, 64.0, 0.5]);
        for _ in 0..10 {
            body.tick(&Input::IDLE, &world);
        }
        assert!(body.on_ground);
        (body, world)
    }

    #[test]
    fn idle_settles_on_ground() {
        let world = FlatWorld;
        // Spawned exactly on the surface...
        let mut body = PlayerBody::new([0.5, 64.0, 0.5]);
        assert!(!body.on_ground);
        for _ in 0..5 {
            body.tick(&Input::IDLE, &world);
        }
        assert!(body.on_ground, "should settle on_ground");
        assert_eq!(body.pos, [0.5, 64.0, 0.5]);
        assert_eq!(body.vel, [0.0, 0.0, 0.0]);

        // ...and dropped from above lands and rests on the same surface.
        let mut faller = PlayerBody::new([0.5, 67.0, 0.5]);
        for _ in 0..30 {
            faller.tick(&Input::IDLE, &world);
        }
        assert!(faller.on_ground);
        assert_eq!(faller.pos[1], 64.0);
        assert_eq!(faller.vel, [0.0, 0.0, 0.0]);
    }

    #[test]
    fn walk_steady_state_speed() {
        let (mut body, world) = settled_body();
        let walk = Input::new(1.0, 0.0);
        let mut last_delta = 0.0;
        for _ in 0..100 {
            let before = body.pos;
            body.tick(&walk, &world);
            last_delta =
                ((body.pos[0] - before[0]).powi(2) + (body.pos[2] - before[2]).powi(2)).sqrt();
        }
        // Observed MC walk speed: 0.2159 blocks/tick. Steady state of
        // u = f·u + a with f = 0.6·0.91 = 0.546, a = 0.098 (see the
        // GROUND_ACCEL flag): 0.098 / (1 − 0.546) = 0.21586.
        let expected = 0.2159;
        let rel_err = (last_delta - expected).abs() / expected;
        assert!(
            rel_err < 0.01,
            "steady walk {last_delta} blocks/tick, expected ~{expected} (rel err {rel_err})"
        );
        // Tick-boundary velocity is post-friction: vel = displacement · f.
        let post = (body.vel[0].powi(2) + body.vel[2].powi(2)).sqrt();
        assert!(
            (post - expected * 0.546).abs() / (expected * 0.546) < 0.01,
            "post-friction vel {post}, expected ~{}",
            expected * 0.546
        );
        assert!(body.on_ground);
    }

    #[test]
    fn sneak_walk_speed_scales_by_0_3() {
        let (mut body, world) = settled_body();
        let sneak_walk = Input {
            forward: 1.0,
            sneak: true,
            ..Input::IDLE
        };
        let mut last_delta = 0.0;
        for _ in 0..100 {
            let before = body.pos;
            body.tick(&sneak_walk, &world);
            last_delta =
                ((body.pos[0] - before[0]).powi(2) + (body.pos[2] - before[2]).powi(2)).sqrt();
        }
        // Single-axis sneak: input 0.3 survives moveFlying normalisation
        // (len floored at 1), so accel and steady speed scale by 0.3.
        let expected = 0.2159 * SNEAK_INPUT_SCALE;
        assert!(
            (last_delta - expected).abs() / expected < 0.01,
            "sneak walk {last_delta}, expected ~{expected}"
        );
    }

    #[test]
    fn jump_apex_height() {
        let (mut body, world) = settled_body();
        let start_y = body.pos[1];
        let mut apex = start_y;
        // Jump tick, then idle until well past landing.
        body.tick(
            &Input {
                jump: true,
                ..Input::IDLE
            },
            &world,
        );
        apex = apex.max(body.pos[1]);
        for _ in 0..20 {
            body.tick(&Input::IDLE, &world);
            apex = apex.max(body.pos[1]);
        }
        // Nominal MC jump apex ≈ 1.252 blocks. With the specified
        // post-gravity small-vy snap, the final +0.0030 rising tick is
        // zeroed before it can displace, giving ≈1.2492 — inside the
        // 0.01 tolerance either way.
        let height = apex - start_y;
        assert!(
            (height - 1.252).abs() < 0.01,
            "jump apex {height} blocks, expected ~1.252"
        );
        assert!(body.on_ground);
        assert_eq!(body.pos[1], start_y);
    }

    #[test]
    fn sprint_jump_boost() {
        // Walk-jump and sprint-jump from rest, same tick, yaw = 0
        // (forward = +z), so the boost lands entirely on +z.
        let jump_walk = Input {
            forward: 1.0,
            jump: true,
            ..Input::IDLE
        };
        let jump_sprint = Input {
            forward: 1.0,
            jump: true,
            sprint: true,
            ..Input::IDLE
        };

        let (mut walker, world) = settled_body();
        let before = walker.pos;
        walker.tick(&jump_walk, &world);
        let walk_dz = walker.pos[2] - before[2];
        let walk_dy = walker.pos[1] - before[1];

        let (mut sprinter, world) = settled_body();
        let before = sprinter.pos;
        sprinter.tick(&jump_sprint, &world);
        let sprint_dz = sprinter.pos[2] - before[2];
        let sprint_dy = sprinter.pos[1] - before[1];

        // Same vertical jump...
        assert!((walk_dy - JUMP_VELOCITY).abs() < 1e-9);
        assert!((sprint_dy - JUMP_VELOCITY).abs() < 1e-9);
        // ...walk displacement is just ground accel (0.098). Tolerance
        // 1e-6: slipperiness comes back as f32, so (0.6/S)^3 carries
        // ~1e-7 relative error from the f32 representation of 0.6.
        assert!((walk_dz - GROUND_ACCEL).abs() < 1e-6, "walk_dz {walk_dz}");
        // ...sprint adds the 0.2 boost plus accel × (1.3 − 1) = 0.0294.
        let expected_diff = SPRINT_JUMP_BOOST + GROUND_ACCEL * (SPRINT_SPEED_FACTOR - 1.0);
        let diff = sprint_dz - walk_dz;
        assert!(
            (diff - expected_diff).abs() < 1e-6,
            "sprint-jump extra displacement {diff}, expected {expected_diff}"
        );
        assert!(sprint_dz > walk_dz);
    }

    // -- Liquid fixtures -----------------------------------------------------
    // Stone bed with its top surface at y=64, liquid blocks (still
    // water 9 / still lava 11) for 64 <= y < top. `top = 80` pools are
    // deep enough that a body near y=70-76 stays submerged for a whole
    // measurement run.
    struct LiquidWorld {
        top: i32,
        liquid: u8,
    }

    impl BlockWorld for LiquidWorld {
        fn block_at(&self, _x: i32, y: i32, _z: i32) -> BlockState {
            if y < 64 {
                BlockState::new(BlockId(1), 0) // stone bed, top at y=64
            } else if y < self.top {
                BlockState::new(BlockId(self.liquid), 0)
            } else {
                BlockState::AIR
            }
        }
    }

    fn deep_water() -> LiquidWorld {
        LiquidWorld { top: 80, liquid: 9 }
    }

    /// Median-ish helper: the displacement of the final tick of a run
    /// (runs below are long enough that transients have decayed).
    fn run(body: &mut PlayerBody, input: &Input, world: &dyn BlockWorld, ticks: usize) -> [f64; 3] {
        let mut delta = [0.0; 3];
        for _ in 0..ticks {
            let before = body.pos;
            body.tick(input, world);
            delta = [
                body.pos[0] - before[0],
                body.pos[1] - before[1],
                body.pos[2] - before[2],
            ];
        }
        delta
    }

    #[test]
    fn water_terminal_sink_velocity() {
        let world = deep_water();
        let mut body = PlayerBody::new([0.5, 75.0, 0.5]);
        let delta = run(&mut body, &Input::IDLE, &world, 50);
        assert!(body.in_water && !body.in_lava, "must be in_water");
        // vy boundary fixed point vy*0.8 - 0.02 = vy  =>  vy = -0.1,
        // and with no jump held the per-tick displacement is vy_prev.
        assert!(
            (delta[1] + 0.1).abs() < 0.002,
            "terminal sink displacement {}, expected -0.1 (vy {})",
            delta[1],
            body.vel[1]
        );
        assert!((body.vel[1] + 0.1).abs() < 0.002, "vy {}", body.vel[1]);
        assert!(
            body.pos[1] > 66.0,
            "still submerged above bed: {}",
            body.pos[1]
        );
    }

    #[test]
    fn water_jump_hold_rises_no_ground_jump() {
        let world = deep_water();
        // Standing on the bed underwater, jump held: the ground jump
        // (0.42) must NOT fire — vanilla checks isInWater first, so
        // the first tick rises by exactly the +0.04 swim-up add.
        let mut bed = PlayerBody::new([0.5, 64.0, 0.5]);
        for _ in 0..5 {
            bed.tick(&Input::IDLE, &world);
        }
        assert!(bed.on_ground && bed.in_water);
        let before = bed.pos;
        bed.tick(
            &Input {
                jump: true,
                ..Input::IDLE
            },
            &world,
        );
        let dy = bed.pos[1] - before[1];
        assert!(
            (dy - SWIM_UP_VELOCITY).abs() < 1e-9,
            "first underwater jump tick dy {dy}, expected +{SWIM_UP_VELOCITY} (not 0.42)"
        );

        // Held jump rises to the fixed point: boundary vy = 0.06,
        // per-tick displacement vy+0.04 = 0.1.
        let jump = Input {
            jump: true,
            ..Input::IDLE
        };
        let mut body = PlayerBody::new([0.5, 70.0, 0.5]);
        let delta = run(&mut body, &jump, &world, 60);
        assert!(
            (delta[1] - 0.1).abs() < 0.002,
            "swim-up displacement {}, expected ~0.1",
            delta[1]
        );
        assert!(
            (body.vel[1] - 0.06).abs() < 0.002,
            "swim-up boundary vy {}, expected ~0.06",
            body.vel[1]
        );
        assert!(body.in_water);
    }

    #[test]
    fn water_horizontal_drag_and_sprint_swim() {
        let world = deep_water();
        // Walk-swim: accel 0.02 vs drag 0.8 => steady displacement
        // 0.02/(1-0.8) = 0.1/tick, well under the dry-land 0.2159.
        let walk = Input::new(1.0, 0.0);
        let mut body = PlayerBody::new([0.5, 76.0, 0.5]);
        let delta = run(&mut body, &walk, &world, 100);
        let speed = (delta[0].powi(2) + delta[2].powi(2)).sqrt();
        assert!(
            (speed - 0.1).abs() < 0.003,
            "walk-swim speed {speed}, expected ~0.1"
        );
        assert!(speed < 0.2159 * 0.6, "water drag must cap below land walk");

        // Sprint-swim: the x1.3 sprint factor applies to the liquid
        // accel => 0.026/(1-0.8) = 0.13/tick.
        let sprint = Input {
            forward: 1.0,
            sprint: true,
            ..Input::IDLE
        };
        let mut sprinter = PlayerBody::new([0.5, 76.0, 0.5]);
        let delta = run(&mut sprinter, &sprint, &world, 80);
        let speed = (delta[0].powi(2) + delta[2].powi(2)).sqrt();
        assert!(
            (speed - 0.13).abs() < 0.003,
            "sprint-swim speed {speed}, expected ~0.13"
        );
    }

    #[test]
    fn lava_slower_sink_and_swim() {
        let world = LiquidWorld {
            top: 80,
            liquid: 11, // still lava
        };
        // Forward in lava: horiz 0.02/(1-0.5) = 0.04/tick,
        // sink -0.02/(1-0.5) = -0.04/tick.
        let walk = Input::new(1.0, 0.0);
        let mut body = PlayerBody::new([0.5, 75.0, 0.5]);
        let delta = run(&mut body, &walk, &world, 100);
        assert!(body.in_lava && !body.in_water, "must be in_lava only");
        let horiz = (delta[0].powi(2) + delta[2].powi(2)).sqrt();
        assert!(
            (horiz - 0.04).abs() < 0.003,
            "lava horizontal speed {horiz}, expected ~0.04 (slower than water 0.1)"
        );
        assert!(
            (delta[1] + 0.04).abs() < 0.003,
            "lava sink displacement {}, expected ~-0.04",
            delta[1]
        );

        // Jump held in lava: (+0.04 pre-move, x0.5 drag, -0.02) has
        // boundary fixed point vy = 0 and displacement +0.04/tick.
        let jump = Input {
            jump: true,
            ..Input::IDLE
        };
        let mut riser = PlayerBody::new([0.5, 70.0, 0.5]);
        let y0 = riser.pos[1];
        run(&mut riser, &jump, &world, 25);
        assert!(
            (riser.pos[1] - y0 - 1.0).abs() < 0.01,
            "lava jump-hold rose {}, expected ~1.0 over 25 ticks",
            riser.pos[1] - y0
        );
    }

    #[test]
    fn water_surface_bob_is_bounded() {
        // Surface block top at y=68. No passive buoyancy in 1.8.9:
        // jump held forever bobs at the surface — the body pops just
        // out of the liquid detection band, dry gravity nibbles the
        // rise back, and it settles into a small bounded cycle rather
        // than sinking away or oscillating wildly.
        let world = LiquidWorld { top: 68, liquid: 9 };
        let jump = Input {
            jump: true,
            ..Input::IDLE
        };
        let mut body = PlayerBody::new([0.5, 65.0, 0.5]);
        run(&mut body, &jump, &world, 200);
        let (mut lo, mut hi, mut max_step) = (f64::MAX, f64::MIN, 0.0f64);
        for _ in 0..200 {
            let before = body.pos;
            body.tick(&jump, &world);
            lo = lo.min(body.pos[1]);
            hi = hi.max(body.pos[1]);
            max_step = max_step.max((body.pos[1] - before[1]).abs());
        }
        assert!(
            lo > 66.0 && hi < 69.5,
            "surface bob feet band [{lo}, {hi}], expected within (66, 69.5) around surface 68"
        );
        assert!(
            max_step < 0.3,
            "surface bob max vertical step {max_step}, expected < 0.3 (no wild oscillation)"
        );
    }

    #[test]
    fn exit_water_onto_shore_at_surface() {
        // Pool for x < 3 (bed top 64, water top 68); shore for x >= 3
        // with its top also at 68 — the vanilla beach geometry (shore
        // top ~0.125 above the actual 0.875-high surface, i.e. at the
        // surface block's top in this crate's block model). Holding
        // forward+jump swims the body up the shore face, bobs over
        // the top edge, and lands on the shore.
        struct ExitWorld;
        impl BlockWorld for ExitWorld {
            fn block_at(&self, x: i32, y: i32, _z: i32) -> BlockState {
                if x >= 3 {
                    if y < 68 {
                        BlockState::new(BlockId(1), 0)
                    } else {
                        BlockState::AIR
                    }
                } else if y < 64 {
                    BlockState::new(BlockId(1), 0)
                } else if y < 68 {
                    BlockState::new(BlockId(9), 0)
                } else {
                    BlockState::AIR
                }
            }
        }
        let world = ExitWorld;
        let mut body = PlayerBody::new([2.5, 65.0, 0.5]);
        body.set_yaw_degrees(-90.0); // face east (+x), toward the shore
        let input = Input {
            forward: 1.0,
            jump: true,
            ..Input::IDLE
        };
        let mut landed_on_shore = false;
        for _ in 0..300 {
            body.tick(&input, &world);
            if body.on_ground && body.pos[0] > 3.0 && (body.pos[1] - 68.0).abs() < 1e-6 {
                landed_on_shore = true;
                break;
            }
        }
        assert!(
            landed_on_shore,
            "never exited onto shore: final pos {:?}, on_ground {}",
            body.pos, body.on_ground
        );
    }

    #[test]
    fn sneak_edge_prevents_falling_off_ledge() {
        // Platform columns x <= 1 (top surface y=64, east edge x=2);
        // air beyond. Sneak-walking east must stop flush at the edge
        // (centre x = 2 - 0.3 = 1.7) and never fall; the same walk
        // without sneak goes off the edge.
        struct LedgeWorld;
        impl BlockWorld for LedgeWorld {
            fn block_at(&self, x: i32, y: i32, _z: i32) -> BlockState {
                if y == 63 && x <= 1 {
                    BlockState::new(BlockId(1), 0)
                } else {
                    BlockState::AIR
                }
            }
        }
        let world = LedgeWorld;
        let sneak_east = Input {
            forward: 1.0,
            sneak: true,
            ..Input::IDLE
        };
        let mut body = PlayerBody::new([0.5, 64.0, 0.5]);
        body.set_yaw_degrees(-90.0);
        body.tick(&Input::IDLE, &world); // settle on_ground
        assert!(body.on_ground);
        for _ in 0..200 {
            body.tick(&sneak_east, &world);
            assert_eq!(body.pos[1], 64.0, "sneaking body left the platform surface");
            assert!(body.on_ground, "sneaking body lost ground contact");
        }
        assert!(
            (body.pos[0] - 1.7).abs() < 1e-6,
            "sneak body stopped at x={}, expected flush 1.7",
            body.pos[0]
        );

        // Control: no sneak — walks off and falls.
        let walk_east = Input::new(1.0, 0.0);
        let mut walker = PlayerBody::new([0.5, 64.0, 0.5]);
        walker.set_yaw_degrees(-90.0);
        walker.tick(&Input::IDLE, &world);
        let mut fell = false;
        for _ in 0..120 {
            walker.tick(&walk_east, &world);
            if walker.pos[1] < 63.5 {
                fell = true;
                break;
            }
        }
        assert!(fell, "non-sneaking control must fall off the ledge");
    }

    #[test]
    fn sneak_eye_height_drops_by_0_08() {
        let (mut body, world) = settled_body();
        // Standing: eye at 1.62.
        assert!(!body.sneaking);
        assert!((body.effective_eye_height() - PLAYER_EYE_HEIGHT).abs() < 1e-6);
        assert!((body.eye_pos()[1] - (body.pos[1] + 1.62)).abs() < 1e-6);

        // Sneak held for a tick: latched, eye drops to 1.54.
        body.tick(
            &Input {
                sneak: true,
                ..Input::IDLE
            },
            &world,
        );
        assert!(body.sneaking);
        assert!(
            (body.effective_eye_height() - PLAYER_SNEAK_EYE_HEIGHT).abs() < 1e-6,
            "sneak eye {}, expected {PLAYER_SNEAK_EYE_HEIGHT}",
            body.effective_eye_height()
        );
        assert!((body.eye_pos()[1] - (body.pos[1] + 1.54)).abs() < 1e-6);

        // Released: back to standing.
        body.tick(&Input::IDLE, &world);
        assert!(!body.sneaking);
        assert!((body.eye_pos()[1] - (body.pos[1] + 1.62)).abs() < 1e-6);

        // Direct field set (no tick) also moves the eye.
        body.sneaking = true;
        assert!((body.eye_pos()[1] - (body.pos[1] + 1.54)).abs() < 1e-6);
        body.sneaking = false;
        assert!((body.eye_pos()[1] - (body.pos[1] + 1.62)).abs() < 1e-6);
    }
}
