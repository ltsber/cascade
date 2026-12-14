//! Player body and per-tick movement physics.
//!
//! Conventions (read before integrating — other agents depend on these):
//! - [`PlayerBody::pos`] is the **feet centre** in block units (`[x, y, z]`,
//!   y up). The collision box extends `width / 2` to each side in x/z and
//!   `height` upward from `pos[1]`; the eye is at `pos[1] + eye_height`.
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
//! 1. sneak scales both input axes by 0.3;
//! 2. jump (if `on_ground` from the end of last tick): `vy = 0.42`, plus a
//!    0.2 horizontal sprint boost along yaw when sprinting;
//! 3. horizontal acceleration (ground/air branch, Minecraft
//!    `moveFlying` normalisation: input magnitude below 1 is *not* scaled
//!    up, magnitude above 1 (diagonals) is scaled down to the accel
//!    parameter);
//! 4. [`crate::collision::move_entity`] integrates the displacement;
//! 5. post-move friction `vel.xz *= f`;
//! 6. post-move gravity: airborne `vy = (vy - 0.08) * 0.98`, resting
//!    (on ground after the move) `vy = 0`;
//! 7. small-`|vy|` snap: `|vy| < 0.005` ⇒ `vy = 0`.
//!
//! This is the dry-land model. Liquid/ladder vertical handling is *not*
//! in `tick` yet; the queries exist on [`BlockWorld`] for the collision
//! and survival agents to build on.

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
/// Ground-acceleration multiplier while sprinting (not applied in air;
/// the air/sprint interaction is the jump boost instead).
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

/// The world queries player physics (and, via re-export, the collision
/// module) is allowed to make.
///
/// Defined here, in `player`, rather than in `collision` so that the
/// collision agent can land its implementation in parallel without a
/// circular dependency: `collision` re-exports this trait as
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
    /// partial shapes (slabs, fences, …) — the collision agent owns how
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
    /// Jump held. Fires only on a tick starting `on_ground` (no auto
    /// bunny-hop buffering in this model; callers re-assert per tick).
    pub jump: bool,
    /// Sprint held. Multiplies ground acceleration by
    /// [`SPRINT_SPEED_FACTOR`] and adds [`SPRINT_JUMP_BOOST`] along yaw
    /// on a jump. Ignored while sneaking (sneak wins, as in MC).
    pub sprint: bool,
    /// Sneak held. Scales both input axes by [`SNEAK_INPUT_SCALE`]
    /// before acceleration.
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
    /// Eye height above [`PlayerBody::pos`] (blocks). Default 1.62.
    pub eye_height: f32,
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
        }
    }

    /// Eye position (feet centre + [`PlayerBody::eye_height`]).
    pub fn eye_pos(&self) -> [f64; 3] {
        [
            self.pos[0],
            self.pos[1] + f64::from(self.eye_height),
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
    /// [`crate::collision::move_entity`], which also owns
    /// `on_ground` / `collided_*` for this tick.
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

        // -- Support friction / acceleration parameter ---------------------
        // Decided from `on_ground` *at tick start* (the end state of last
        // tick's move) and the slipperiness of the block supporting the
        // feet. Ground: f = S * 0.91, a = GROUND_ACCEL * (0.6 / S)^3
        // (× sprint factor). Air: f = 0.91, a = AIR_ACCEL. The same `f`
        // is reused for the post-move friction in step 5.
        let (friction, accel_param) = if self.on_ground {
            let slip = support_slipperiness(self, world);
            let sprint_factor = if sprint { SPRINT_SPEED_FACTOR } else { 1.0 };
            let a = GROUND_ACCEL * (0.6 / slip).powi(3) * sprint_factor;
            (slip * FRICTION_BASE, a)
        } else {
            (FRICTION_BASE, AIR_ACCEL)
        };

        // -- 2. Jump --------------------------------------------------------
        if input.jump && self.on_ground {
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
        crate::collision::move_entity(self, world);

        // -- 5. Post-move horizontal friction ------------------------------
        self.vel[0] *= friction;
        self.vel[2] *= friction;

        // -- 6. Post-move gravity -------------------------------------------
        if self.on_ground {
            self.vel[1] = 0.0;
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
}
