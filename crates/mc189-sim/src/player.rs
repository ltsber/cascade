//! Player body and per-tick movement physics — vanilla Minecraft 1.8.9.
//!
//! Provenance: every formula below is transcribed from the 1.8.9 MCP
//! decompile (`EntityLivingBase.onLivingUpdate`, `moveEntityWithHeading`,
//! `jump`, `EntityPlayer.onLivingUpdate`, `EntityPlayer.moveEntityWithHeading`,
//! `EntityPlayerSP.onLivingUpdate`, `Entity.moveEntity`, `moveFlying`,
//! `Entity.getLookVec`, `Entity.handleWaterMovement`, `Entity.isInLava`,
//! `Entity.isOffsetPositionInLiquid`, `World.handleMaterialAcceleration`,
//! `World.isMaterialInBB`, `World.isAnyLiquid`, `MathHelper.sin/cos`).
//! Field values are float (`f32`) wherever the Java source computes in
//! `float`, and `f64` wherever it computes/stores `double`
//! (motionX/Y/Z, position). Trigonometry uses the vanilla 65536-entry
//! `MathHelper.SIN_TABLE` (lazily built as f32 from the same f64
//! `Math.sin` formula, so it is bit-identical to the JVM table on this
//! platform for all 65536 entries); `moveFlying`, the sprint jump boost,
//! `forward_xz` and `look_dir` all index that table as 1.8.9 does.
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
//!   Exception (contract with `collision.rs`): while dry and grounded the
//!   stored `vel.y` is normalised to `0.0`; [`PlayerBody::tick`] internally
//!   reconstructs vanilla's resting `motionY = -0.08 * 0.98 = -0.0784` at
//!   tick start so position trajectories (including walking off a ledge)
//!   are exactly vanilla's. Liquid resting velocity keeps vanilla's
//!   `-0.02` (the liquid branch applies drag/gravity after landing).
//!
//! Tick order in [`PlayerBody::tick`] is the vanilla 1.8.9 integrated-server
//! order (server-side `EntityPlayer`/`EntityPlayerSP` with
//! `isServerWorld()` true; verified `EntityPlayerSP.isServerWorld`
//! returns `true`, so the `!isServerWorld()` 0.98 motion damp is *not*
//! applied to players):
//! 0. tick-start liquid detection (`handleWaterMovement` during
//!    `Entity.onEntityUpdate` before living movement; `isInLava` is a live
//!    query in the travel branch but the position is the same at tick
//!    start) and sneak latch; input axes get sneak ×0.3F;
//! 1. flight vertical input (`EntityPlayerSP.onLivingUpdate`: sneak
//!    `motionY -= flySpeed*3`, jump `motionY += flySpeed*3`, i.e.
//!    `±0.15000000596046448`) applied before the super tick;
//! 2. `jumpTicks` decrement, small-`|motion|` snap (`< 0.005` on x/y/z),
//!    then jump block: in water (`isInWater`) or lava (`isInLava`) jump
//!    held adds +0.03999999910593033 to `motionY` (no ground jump, no
//!    `jumpTicks`); otherwise jump held + `onGround` + `jumpTicks == 0`
//!    fires `jump()` (`motionY = 0.42`, sprint adds
//!    `-sin(yaw)*0.2F` to X and `+cos(yaw)*0.2F` to Z, sets
//!    `jumpTicks = 10`); jump not held resets `jumpTicks = 0`;
//! 3. input axes × 0.98F (`moveStrafing *= 0.98F; moveForward *= 0.98F`);
//! 4. travel (`moveEntityWithHeading` branch selection):
//!    dry/air when `!in_water || flying`, else lava; water otherwise.
//!    - dry/air: `f4 = onGround ? slipperiness*0.91F : 0.91F`,
//!      `f = 0.16277136F / (f4*f4*f4)`,
//!      `f5 = onGround ? getAIMoveSpeed()*f : jumpMovementFactor`
//!      (`jumpMovementFactor = 0.02F (+30% when sprinting)`, or
//!      `flySpeed * (sprint ? 2 : 1)` while flying);
//!      `moveFlying(strafe, forward, f5)`; ladder clamp
//!      (`x/z ±0.15F`, `y >= -0.15D`, sneak `y >= 0`); `moveEntity`;
//!      ladder wall boost (`collidedHorizontally && isOnLadder` ⇒
//!      `motionY = 0.2D`); gravity `(motionY - 0.08)*0.9800000190734863`;
//!      horizontal friction `motionX/Z *= f4`. While flying the velocity
//!      `d3` at entry to travel is restored as `motionY = d3 * 0.6`
//!      after the dry branch (gravity discarded), and `jumpMovementFactor`
//!      is the fly speed override;
//!    - water: `moveFlying(..., 0.02F)` (Depth Strider not modelled),
//!      `moveEntity`, `motionX/Z *= 0.8F` (`0.800000011920929`),
//!      `motionY *= 0.800000011920929; motionY -= 0.02`; shore boost:
//!      `collidedHorizontally && isOffsetPositionInLiquid(motionX,
//!      motionY + 0.6f - newY + oldY, motionZ)` ⇒ `motionY =
//!      0.30000001192092896`;
//!    - lava: same with `moveFlying(..., 0.02F)`, drag `0.5`,
//!      `motionY -= 0.02`, same 0.3 boost;
//! 5. `moveEntity` semantics implemented around `collision::move_entity_sneak`:
//!    clamped X/Z components zeroed, any vertical clamp zeroes `motionY`
//!    (`Block.onLanded` default), `on_ground = collided_vertically && d4
//!    < 0.0D` from the entry vertical delta `d4` (`Entity.moveEntity`'s
//!    exact `isCollidedVertically = d4 != y; onGround =
//!    isCollidedVertically && d4 < 0.0D`), then ladder boost / gravity /
//!    friction as above. Sneak edge truncation is enabled only when
//!    `on_ground` was true at tick start (vanilla `Entity.moveEntity`'s
//!    `flag = this.onGround && this.isSneaking() && instanceof
//!    EntityPlayer`; `collision.rs` additionally requires grounded after
//!    its Y phase).
//!
//! Confidence: HIGH for all constants and order (verbatim MCP values
//! listed with each constant; integration tick order confirmed against
//! `EntityPlayerSP.onLivingUpdate` → `EntityPlayer.onLivingUpdate` →
//! `EntityLivingBase.onLivingUpdate`). MEDIUM for two deliberate
//! adaptations of this crate's model:
//! - Surface-height liquid fractions are not modelled (liquids are full
//!   blocks, matching `BlockWorld::is_liquid`/`collision.rs`). The
//!   1.8.9 water AABB `expand(0,-0.4,0).contract(0.001,0.001,0.001)`
//!   and lava AABB `expand(-0.1,-0.4,-0.1)` are implemented with exact
//!   `AxisAlignedBB.expand`/`contract` semantics (negative expand shrinks:
//!   water box = feet+0.401 .. head−0.401, lava = inset 0.1000000015
//!   horizontally and 0.400000006 vertically). Because `expand(-0.4)`
//!   shrinks from both ends, shallow water (≤0.4 deep) does not flag
//!   `in_water`; that is what the 1.8.9 source does.
//! - `Entity.moveEntity`'s per-axis clamp zeroing is reconstructed from
//!   the collision module's combined `collided_horizontally` flag plus
//!   position delta comparison (the collision module is shared and does
//!   not expose per-axis flags). Sneak edge truncation can look like an
//!   axis clamp here; the resulting velocity is zeroed one tick early
//!   while the position is unchanged. `collision.rs`'s `standing_on_solid`
//!   reports onGround for zero-Y contact; the player tick overrides
//!   `on_ground` with the exact vanilla `d4 < 0` formula after the move
//!   (direct `move_entity` callers keep the contact contract).
//! - `collision.rs` sneak edge truncation internally requires grounded
//!   after its Y phase; the vanilla tick also uses tick-start `onGround`.
//!   `tick_impl` passes `sneak && on_ground_at_tick_start`, which is
//!   exact whenever a grounded sneak move actually has support (the edge
//!   guard keeps it there); already-overhanging or ladder edge cases stay
//!   approximations.
//! Not modelled (no hook in `Input`/`PlayerBody` today): Depth Strider
//! enchantment, jump boost potion, food/sprint eligibility checks
//! (caller passes `Input::sprint`), use-item 0.2F input scaling, cobweb
//! (`isInWeb`), and lava fire timer. Lava `isInLava` is detected from
//! block ids 10/11; water from 8/9 (falling back to `BlockWorld::is_liquid`
//! for exotic liquids). `smoothCamera` (F8) is not a runtime setting in
//! this client, so look is the vanilla unsmoothed branch.

use mc189_core::BlockState;
use std::sync::OnceLock;

/// Player `movementSpeed` attribute base (`EntityPlayer.applyEntityAttributes`:
/// `0.10000000149011612D` = f32 `0.1F` widened). This is the raw
/// `getAIMoveSpeed` value before the per-tick `0.98F` input decay and
/// the `0.16277136F / f^3` ground factor. Confidence: HIGH.
pub const PLAYER_WALK_SPEED: f64 = 0.10000000149011612;
/// Sprint speed-boost attribute modifier amount
/// (`EntityLivingBase.sprintingSpeedBoostModifier`: `0.30000001192092896D`,
/// Operation 2 = multiply `base * (1 + amount)`). Confidence: HIGH.
pub const SPRINT_SPEED_BOOST_AMOUNT: f64 = 0.30000001192092896;
/// Effective sprint movement-speed multiplier `1 + amount`
/// (`1.300000011920929` in double, then cast to f32 by
/// `setAIMoveSpeed((float)…)`; `0.1F * 1.3` ⇒ `0.13000001F`). Confidence: HIGH.
pub const SPRINT_SPEED_FACTOR: f64 = 1.0 + SPRINT_SPEED_BOOST_AMOUNT;
/// Air-control acceleration parameter (`EntityPlayer.speedInAir = 0.02F`,
/// copied to `jumpMovementFactor` each living tick). Confidence: HIGH.
pub const AIR_ACCEL: f64 = 0.02;
/// Horizontal friction base (`f4 = 0.91F`, and ground
/// `slipperiness * 0.91F`). Confidence: HIGH.
pub const FRICTION_BASE: f64 = 0.91;
/// Gravity subtracted from `vy` per spoken-tick (`motionY -= 0.08D`).
/// Confidence: HIGH.
pub const GRAVITY_PER_TICK: f64 = 0.08;
/// Multiplicative vertical drag (`motionY *= 0.9800000190734863D`).
/// Confidence: HIGH.
pub const GRAVITY_DRAG: f64 = 0.9800000190734863;
/// Vertical velocity set by a ground jump (`getJumpUpwardsMotion()`
/// returns `0.42F`). Confidence: HIGH.
pub const JUMP_VELOCITY: f64 = 0.42;
/// Horizontal velocity added along yaw on a sprinting jump (`jump()`:
/// `motionX -= sin(yaw)*0.2F`, `motionZ += cos(yaw)*0.2F`). Confidence: HIGH.
pub const SPRINT_JUMP_BOOST: f64 = 0.2;
/// Input-axis scale while sneaking (`MovementInputFromOptions`:
/// `moveForward *= 0.3F; moveStrafe *= 0.3F`). Confidence: HIGH.
pub const SNEAK_INPUT_SCALE: f64 = 0.3;
/// Per-tick input decay applied to both input axes before travel
/// (`EntityLivingBase.onLivingUpdate`: `moveStrafing *= 0.98F;
/// moveForward *= 0.98F`). For a full-forward key press this turns the
/// nominal 0.1 ground acceleration into `0.1F * 0.98F = 0.098F`.
/// Confidence: HIGH.
pub const INPUT_DECAY: f64 = 0.98;
/// Tick-start `|motion|` below this snaps to zero (`Math.abs(...) < 0.005D`
/// on X, Y and Z). Confidence: HIGH.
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
/// (`EntityLivingBase.moveEntityWithHeading`: `moveFlying(strafe, forward,
/// 0.02F)`; sprint does not change it). Confidence: HIGH.
pub const WATER_ACCEL: f64 = 0.02;
/// Post-move velocity drag in water (`motionX/Z *= 0.8F`,
/// `motionY *= 0.800000011920929D`). Confidence: HIGH.
pub const WATER_DRAG: f64 = 0.8;
/// Post-move velocity drag in lava (`motionX/Y/Z *= 0.5D`).
/// Confidence: HIGH.
pub const LAVA_DRAG: f64 = 0.5;
/// Post-move downward velocity subtracted per tick in water and lava
/// (`motionY -= 0.02D`, after the drag multiply). Confidence: HIGH.
pub const LIQUID_GRAVITY_PER_TICK: f64 = 0.02;
/// Vertical velocity added before the move per tick while jump is
/// held in liquid (`EntityLivingBase.updateAITick`/`handleJumpLava`:
/// `motionY += 0.03999999910593033D`). Fixed points: water displacement
/// +0.1/tick rising, lava +0.04/tick. Confidence: HIGH.
pub const SWIM_UP_VELOCITY: f64 = 0.03999999910593033;
/// Creative flight default speed (`PlayerCapabilities.flySpeed = 0.05F`).
/// Used as the flying `jumpMovementFactor` (doubled when sprinting) and
/// vertical input is `flySpeed * 3.0F`. Confidence: HIGH.
pub const FLY_SPEED: f64 = 0.05;
/// Ladder clamp on horizontal velocity (`float f6 = 0.15F`). Confidence: HIGH.
pub const LADDER_HORIZONTAL_CLAMP: f64 = 0.15000000596046448;
/// Ladder downward velocity clamp (`motionY < -0.15D` ⇒ `-0.15D`; double
/// literal, not f32). Confidence: HIGH.
pub const LADDER_FALL_CLAMP: f64 = 0.15;
/// Ladder wall boost (`motionY = 0.2D` when collided horizontally while
/// on a ladder). Confidence: HIGH.
pub const LADDER_CLIMB_BOOST: f64 = 0.2;
/// Liquid shore boost velocity (`motionY = 0.30000001192092896D`).
/// Confidence: HIGH.
pub const LIQUID_SHORE_BOOST: f64 = 0.30000001192092896;
/// Resting dry-ground `motionY` vanilla stores at the end of a grounded
/// airborne travel (`moveEntity` `Block.onLanded` zeroes motionY, then
/// `motionY = (0 - 0.08) * 0.9800000190734863`). We reconstruct it at
/// tick start because the stored boundary `vel.y` is contractually 0 on
/// ground (see module docs). Confidence: HIGH (derived).
const RESTING_GROUND_VY: f64 = -GRAVITY_PER_TICK * GRAVITY_DRAG;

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
    /// Jump held. On dry land fires only when `on_ground` and
    /// `jump_ticks == 0` (vanilla `jumpTicks`, 10-tick cooldown, so
    /// holding jump bunny-hops every 10 ticks when a jump fires); in
    /// liquid it adds [`SWIM_UP_VELOCITY`] every tick instead; while
    /// flying it adds `fly_speed * 3` vertical before travel. Release
    /// resets `jump_ticks` to 0.
    pub jump: bool,
    /// Sprint held. Applies the vanilla ×1.3 movement-speed attribute
    /// modifier to ground acceleration and adds 30% to the air
    /// `jumpMovementFactor` (`0.02F` → `0.026F`), adds
    /// [`SPRINT_JUMP_BOOST`] along yaw on a dry-land jump, doubles
    /// creative flight acceleration, and does **not** change the liquid
    /// `moveFlying(..., 0.02F)` parameter. Ignored while sneaking
    /// (sneak wins, as in MC).
    pub sprint: bool,
    /// Sneak held. Scales both input axes by [`SNEAK_INPUT_SCALE`]
    /// before acceleration, enables sneak edge truncation in the move
    /// (while grounded), lowers creative-flight vertical velocity, stops
    /// downward ladder motion, and lowers the eye by [`SNEAK_EYE_DROP`]
    /// for as long as it is held (latched into [`PlayerBody::sneaking`]).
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
    /// Vanilla `EntityLivingBase.jumpTicks`: counts down from 10 after
    /// a ground jump; a new jump requires it to reach 0 (reset to 0
    /// whenever jump is not held).
    pub jump_ticks: u8,
    /// Vanilla `EntityLivingBase.jumpMovementFactor` (initial field
    /// value `0.02F`): the air acceleration parameter used by the
    /// non-flying dry/air branch. Updated at the end of each tick
    /// (`EntityPlayer.onLivingUpdate` tail) to `speedInAir` plus the
    /// 30% sprint bonus, so a mid-air sprint change takes effect on
    /// the following tick exactly as in 1.8.9.
    pub jump_movement_factor: f32,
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
            jump_ticks: 0,
            jump_movement_factor: 0.02_f32,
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

    /// Horizontal forward vector `(-sin(yaw), cos(yaw))` in `(x, z)`,
    /// using the vanilla `MathHelper.SIN_TABLE` values (the same f32
    /// components `Entity.moveFlying` adds for pure forward input).
    pub fn forward_xz(&self) -> [f64; 2] {
        [f64::from(-mc_sin(self.yaw)), f64::from(mc_cos(self.yaw))]
    }

    /// Full look direction from vanilla `Entity.getLookVec` (MC pitch
    /// sign, positive pitch = down): `getLookVec` computes
    /// `f = cos(-yaw - π)`, `f1 = sin(-yaw - π)`,
    /// `f2 = -cos(-pitch)`, `f3 = sin(-pitch)` in f32 via `MathHelper`
    /// table lookups, then `(f1·f2, f3, f·f2)`. With the table identities
    /// this equals `(-sin(yaw)·cos(pitch), -sin(pitch),
    /// cos(yaw)·cos(pitch))`, quantised by the 16-bit table exactly as
    /// in 1.8.9 (including the ~1e-16 residual at axis-aligned yaw).
    pub fn look_dir(&self) -> [f64; 3] {
        let yaw_arg = -self.yaw - std::f32::consts::PI;
        let f = mc_cos(yaw_arg);
        let f1 = mc_sin(yaw_arg);
        let f2 = -mc_cos(-self.pitch);
        let f3 = mc_sin(-self.pitch);
        [f64::from(f1 * f2), f64::from(f3), f64::from(f * f2)]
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

    /// Advance one tick (20 Hz game tick) under `input` against `world`
    /// on foot/in liquid (creative flight is [`PlayerBody::tick_flying`]).
    ///
    /// See the module docs for the exact vanilla 1.8.9 step order and
    /// velocity semantics. The displacement itself is performed by
    /// [`crate::collision::move_entity_sneak`] (with the sneak flag;
    /// edge truncation is gated on grounded-after-Y inside it), which
    /// also owns `on_ground` / `collided_*` for this tick. Liquid state
    /// for the tick is latched into `in_water` / `in_lava` and sneak
    /// into `sneaking` at tick start.
    pub fn tick(&mut self, input: &Input, world: &dyn BlockWorld) {
        self.tick_impl(input, world, false);
    }

    /// Vanilla creative-flight tick (`capabilities.isFlying`): same
    /// order as [`PlayerBody::tick`] with the `EntityPlayerSP`
    /// vertical input (`sneak` −0.15, `jump` +0.15) before the super
    /// tick and the `EntityPlayer.moveEntityWithHeading` override
    /// (`jumpMovementFactor = flySpeed * (sprint ? 2 : 1)`, dry/air
    /// branch even in liquid, final `motionY = d3 * 0.6`). Does not
    /// auto-disable flight; callers mirror
    /// `EntityPlayerSP.onLivingUpdate`'s `onGround && isFlying ⇒
    /// isFlying = false` check after the tick.
    pub fn tick_flying(&mut self, input: &Input, world: &dyn BlockWorld) {
        self.tick_impl(input, world, true);
    }

    fn tick_impl(&mut self, input: &Input, world: &dyn BlockWorld, flying: bool) {
        // -- 0. Input axes + sneak scale + tick-start liquid detection -----
        let sneak = input.sneak;
        // Sprint while sneaking does nothing (sneak wins, as in MC).
        let sprint = input.sprint && !sneak;
        let mut move_forward = clamp_axis_f32(input.forward);
        let mut move_strafe = clamp_axis_f32(input.strafe);
        if sneak {
            // MovementInputFromOptions: `moveStrafe = (float)((double)moveStrafe * 0.3D)`
            move_forward = (f64::from(move_forward) * 0.3) as f32;
            move_strafe = (f64::from(move_strafe) * 0.3) as f32;
        }
        self.sneaking = sneak;

        // Vanilla `handleWaterMovement` (in `Entity.onEntityUpdate`,
        // before living movement) flags water from the AABB
        // `expand(0,-0.4,0).contract(0.001)`; `isInLava` tests
        // `expand(-0.1,-0.4,-0.1)` for Material.lava. Latch both at
        // tick start (position does not change before travel).
        let (in_water, in_lava) = liquid_state(self, world);
        self.in_water = in_water;
        self.in_lava = in_lava;

        // -- 1. Flight vertical input (EntityPlayerSP pre-super) -----------
        let mut motion = self.vel;
        if flying {
            let step = f64::from(FLY_SPEED_F32 * 3.0_f32);
            if sneak {
                motion[1] -= step;
            }
            if input.jump {
                motion[1] += step;
            }
        }

        // -- 2. jumpTicks, snap, jump block --------------------------------
        if self.jump_ticks > 0 {
            self.jump_ticks -= 1;
        }
        // Dry grounded body: reconstruct vanilla's resting -0.0784
        // motionY (see module docs; stored vel.y is contractually 0).
        if !in_water && !in_lava && !flying && self.on_ground && self.vel[1] == 0.0 {
            motion[1] = RESTING_GROUND_VY;
        }
        for v in motion.iter_mut() {
            if v.abs() < SMALL_VY_SNAP {
                *v = 0.0;
            }
        }
        if input.jump {
            if in_water || in_lava {
                motion[1] += SWIM_UP_VELOCITY;
            } else if self.on_ground && self.jump_ticks == 0 {
                motion[1] = JUMP_VELOCITY;
                if sprint {
                    let sin = mc_sin(self.yaw);
                    let cos = mc_cos(self.yaw);
                    motion[0] -= f64::from(sin * 0.2_f32);
                    motion[2] += f64::from(cos * 0.2_f32);
                }
                self.jump_ticks = 10;
            }
        } else {
            self.jump_ticks = 0;
        }

        // -- 3. Input decay (per tick, on the freshly-read axes) -----------
        move_strafe *= 0.98_f32;
        move_forward *= 0.98_f32;

        let old_pos = self.pos;
        let old_y = old_pos[1];
        let pre_travel_vy = motion[1];
        let mut store_zero_vy_on_ground = false;
        // Vanilla `Entity.moveEntity`: `flag = this.onGround &&
        // this.isSneaking() && this instanceof EntityPlayer` is read
        // from the tick-start onGround field (before the move updates
        // it). Gate the collision helper's edge truncation with it.
        let sneak_edge = sneak && self.on_ground;

        // -- 4. Travel: branch selection (vanilla nested if/else) ----------
        if !in_water || flying {
            if !in_lava || flying {
                // -- dry / air (and creative flight) branch -----------------
                // f4 pre-move (onGround is still the tick-start value).
                let f4_pre: f32 = if self.on_ground {
                    support_slipperiness_f32(self, world) * 0.91_f32
                } else {
                    0.91_f32
                };
                let f: f32 = 0.16277136_f32 / (f4_pre * f4_pre * f4_pre);
                let f5: f32 = if self.on_ground {
                    get_ai_move_speed(sprint) * f
                } else if flying {
                    FLY_SPEED_F32 * if sprint { 2.0_f32 } else { 1.0_f32 }
                } else {
                    self.jump_movement_factor
                };
                move_flying(&mut motion, move_strafe, move_forward, f5, self.yaw);

                // Ladder clamp before the move (pre-move position).
                if is_on_ladder(self, world) {
                    motion[0] = motion[0].clamp(-LADDER_HORIZONTAL_CLAMP, LADDER_HORIZONTAL_CLAMP);
                    motion[2] = motion[2].clamp(-LADDER_HORIZONTAL_CLAMP, LADDER_HORIZONTAL_CLAMP);
                    if motion[1] < -LADDER_FALL_CLAMP {
                        motion[1] = -LADDER_FALL_CLAMP;
                    }
                    if sneak && motion[1] < 0.0 {
                        motion[1] = 0.0;
                    }
                }

                move_and_apply_clamps(self, world, sneak_edge, &mut motion, old_pos);

                let ladder_boost = self.collided_horizontally && is_on_ladder(self, world);
                if ladder_boost {
                    motion[1] = LADDER_CLIMB_BOOST;
                }
                motion[1] -= GRAVITY_PER_TICK;
                motion[1] *= GRAVITY_DRAG;
                motion[0] *= f64::from(f4_pre);
                motion[2] *= f64::from(f4_pre);
                if flying {
                    // EntityPlayer.moveEntityWithHeading flight override:
                    // restore motionY = d3 * 0.6 and discard gravity.
                    motion[1] = pre_travel_vy * 0.6;
                } else if self.on_ground && !ladder_boost {
                    // Resting ground contract: store 0 rather than the
                    // vanilla post-gravity -0.0784; tick start reconstructs
                    // it. A ladder wall boost must survive as real upward
                    // motion even while onGround is still true.
                    store_zero_vy_on_ground = true;
                }
            } else {
                // -- lava branch -------------------------------------------------
                move_flying(&mut motion, move_strafe, move_forward, 0.02_f32, self.yaw);
                move_and_apply_clamps(self, world, sneak_edge, &mut motion, old_pos);
                motion[0] *= LAVA_DRAG;
                motion[1] *= LAVA_DRAG;
                motion[2] *= LAVA_DRAG;
                motion[1] -= LIQUID_GRAVITY_PER_TICK;
                if self.collided_horizontally
                    && is_offset_position_in_liquid(
                        self,
                        world,
                        [
                            motion[0],
                            motion[1] + 0.6000000238418579 - self.pos[1] + old_y,
                            motion[2],
                        ],
                    )
                {
                    motion[1] = LIQUID_SHORE_BOOST;
                }
            }
        } else {
            // -- water branch --------------------------------------------------
            // Depth Strider not modelled: f1 = 0.8F, f2 = 0.02F.
            let f1: f32 = 0.8_f32;
            let f2: f32 = 0.02_f32;
            move_flying(&mut motion, move_strafe, move_forward, f2, self.yaw);
            move_and_apply_clamps(self, world, sneak_edge, &mut motion, old_pos);
            motion[0] *= f64::from(f1);
            motion[1] *= 0.800000011920929;
            motion[2] *= f64::from(f1);
            motion[1] -= LIQUID_GRAVITY_PER_TICK;
            if self.collided_horizontally
                && is_offset_position_in_liquid(
                    self,
                    world,
                    [
                        motion[0],
                        motion[1] + 0.6000000238418579 - self.pos[1] + old_y,
                        motion[2],
                    ],
                )
            {
                motion[1] = LIQUID_SHORE_BOOST;
            }
        }

        self.vel = motion;
        if store_zero_vy_on_ground {
            self.vel[1] = 0.0;
        }
        // EntityPlayer.onLivingUpdate tail (runs after the living
        // travel every tick): jumpMovementFactor = speedInAir (+30%
        // while sprinting), consumed by the next tick's air branch.
        self.jump_movement_factor = jump_movement_factor(sprint);
    }
}

/// f32 literal 0.05F widened to f64 only for docs/tests; used as f32 at
/// the call sites so the Java float products round identically.
const FLY_SPEED_F32: f32 = FLY_SPEED as f32;

/// Clamp an input axis to −1..=1; non-finite input counts as 0.
fn clamp_axis_f32(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

/// `getAIMoveSpeed()`: `movementSpeed` attribute (0.10000000149011612D)
/// with the sprint modifier applied (Operation 2: `×(1 + 0.30000001192092896D)`)
/// then cast to float exactly as `setAIMoveSpeed((float)…)`. Returns f32.
fn get_ai_move_speed(sprint: bool) -> f32 {
    let base = PLAYER_WALK_SPEED;
    let value = if sprint {
        base * SPRINT_SPEED_FACTOR
    } else {
        base
    };
    value as f32
}

/// `jumpMovementFactor`: `speedInAir` (0.02F), plus `speedInAir * 0.3D`
/// (computed in double, then cast to float) while sprinting. f32 result.
fn jump_movement_factor(sprint: bool) -> f32 {
    let speed_in_air = 0.02_f32;
    if sprint {
        (f64::from(speed_in_air) + f64::from(speed_in_air) * 0.3) as f32
    } else {
        speed_in_air
    }
}

/// Vanilla `Entity.moveFlying(strafe, forward, friction)` in exact f32
/// arithmetic: normalise input (len² < 1e-4 ⇒ no accel; len floored at 1;
/// diagonals scaled down to `friction`), rotate by yaw, add to motion.
fn move_flying(motion: &mut [f64; 3], mut strafe: f32, mut forward: f32, friction: f32, yaw: f32) {
    let mut f = strafe * strafe + forward * forward;
    if f >= 1.0e-4_f32 {
        // MathHelper.sqrt_float: (float)Math.sqrt((double)value).
        f = f64::from(f).sqrt() as f32;
        if f < 1.0_f32 {
            f = 1.0_f32;
        }
        f = friction / f;
        strafe *= f;
        forward *= f;
        let sin = mc_sin(yaw);
        let cos = mc_cos(yaw);
        motion[0] += f64::from(strafe * cos - forward * sin);
        motion[2] += f64::from(forward * cos + strafe * sin);
    }
}

/// Vanilla `MathHelper.SIN_TABLE`: 65536 f32 entries,
/// `SIN_TABLE[i] = (float)Math.sin((double)i * Math.PI * 2.0D / 65536.0D)`.
/// Built lazily once; `MathHelper.sin/cos` (not `fastMath`) index it.
fn sin_table() -> &'static [f32; 65536] {
    static TABLE: OnceLock<Box<[f32; 65536]>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let v: Vec<f32> = (0..65536)
            .map(|i| ((i as f64) * std::f64::consts::PI * 2.0 / 65536.0).sin() as f32)
            .collect();
        v.into_boxed_slice()
            .try_into()
            .expect("sin table has 65536 entries")
    })
}

/// `MathHelper.sin(float)`: `SIN_TABLE[(int)(v * 10430.378F) & 65535]`.
/// Java `(int)` truncates toward zero and saturates; Rust `as i32` for
/// f32 does the same, then `& 65535` keeps the low 16 bits.
fn mc_sin(v: f32) -> f32 {
    let idx = ((v * 10430.378_f32) as i32 & 65535) as usize;
    sin_table()[idx]
}

/// `MathHelper.cos(float)`:
/// `SIN_TABLE[(int)(v * 10430.378F + 16384.0F) & 65535]`.
fn mc_cos(v: f32) -> f32 {
    let idx = ((v * 10430.378_f32 + 16384.0_f32) as i32 & 65535) as usize;
    sin_table()[idx]
}

/// Move the body through `collision::move_entity_sneak`, then apply
/// `Entity.moveEntity`'s per-axis velocity zeroing:
/// - X/Z displacement clamped by a block zeroes that component;
/// - any Y clamp (`Block.onLanded` default) zeroes `motionY`.
///
/// The collision module exposes one combined `collided_horizontally`
/// flag; per-axis clamp detection compares the actual axis displacement
/// with the intended (pre-move) `motion` component. Sneak edge
/// truncation can false-positive here (position unchanged; see module
/// docs).
fn move_and_apply_clamps(
    body: &mut PlayerBody,
    world: &dyn BlockWorld,
    sneak_edge: bool,
    motion: &mut [f64; 3],
    old_pos: [f64; 3],
) {
    // Vanilla `Entity.moveEntity(x, y, z)` receives d4 = motionY; at the
    // end of the move:
    //   isCollidedVertically = d4 != y
    //   onGround = isCollidedVertically && d4 < 0.0D
    // `collision.rs` reports vertical clipping through `collided_vertically`
    // and additionally treats standing contact at zero Y displacement as
    // grounded (a contract kept for direct `move_entity` callers). For the
    // player tick the vanilla formula is reconstructed here from d4:
    // hovering/flying at rest with d4 = 0 is NOT on ground (so creative
    // flight is not auto-disabled), while any downward clip (resting
    // gravity, landing, descending in flight) is.
    let d4 = motion[1];
    body.vel = *motion;
    crate::collision::move_entity_sneak(body, world, sneak_edge);
    let moved_x = body.pos[0] - old_pos[0];
    let moved_z = body.pos[2] - old_pos[2];
    let clamped_x = body.collided_horizontally && (moved_x - motion[0]).abs() > 1e-7;
    let clamped_z = body.collided_horizontally && (moved_z - motion[2]).abs() > 1e-7;
    if body.collided_vertically {
        motion[1] = 0.0;
    }
    if clamped_x {
        motion[0] = 0.0;
    }
    if clamped_z {
        motion[2] = 0.0;
    }
    body.on_ground = body.collided_vertically && d4 < 0.0;
}

/// `isOnLadder()`: block at `(floor(posX), floor(bbox.minY), floor(posZ))`
/// is climbable (ladder/vine). Our bounding box minY equals `pos[1]`.
fn is_on_ladder(body: &PlayerBody, world: &dyn BlockWorld) -> bool {
    let bx = body.pos[0].floor() as i32;
    let by = body.pos[1].floor() as i32;
    let bz = body.pos[2].floor() as i32;
    world.is_climbable(bx, by, bz)
}

/// Material test with vanilla `World.isMaterialInBB` block range:
/// x/z `floor(min) .. floor(max + 1)`, y likewise (upper exclusive).
fn material_in_bb<F: Fn(i32, i32, i32) -> bool>(min: [f64; 3], max: [f64; 3], pred: F) -> bool {
    let x0 = min[0].floor() as i32;
    let x1 = (max[0] + 1.0).floor() as i32;
    let y0 = min[1].floor() as i32;
    let y1 = (max[1] + 1.0).floor() as i32;
    let z0 = min[2].floor() as i32;
    let z1 = (max[2] + 1.0).floor() as i32;
    for bx in x0..x1 {
        for by in y0..y1 {
            for bz in z0..z1 {
                if pred(bx, by, bz) {
                    return true;
                }
            }
        }
    }
    false
}

/// Exact 1.8.9 `AxisAlignedBB.expand` (subtracts from min, adds to max;
/// negative values shrink) followed by `contract` (adds to min, subtracts
/// from max).
fn expand_contract(min: [f64; 3], max: [f64; 3], e: [f64; 3], c: f64) -> ([f64; 3], [f64; 3]) {
    (
        [min[0] - e[0] + c, min[1] - e[1] + c, min[2] - e[2] + c],
        [max[0] + e[0] - c, max[1] + e[1] - c, max[2] + e[2] - c],
    )
}

/// Vanilla `handleWaterMovement` AABB:
/// `expand(0.0, -0.4000000059604645, 0.0).contract(0.001, 0.001, 0.001)`
/// (shrunk 0.400000006 + 0.001 vertically from both ends, 0.001 in x/z).
fn water_aabb(min: [f64; 3], max: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    expand_contract(min, max, [0.0, -0.4000000059604645, 0.0], 0.001)
}

/// Vanilla `isInLava` AABB:
/// `expand(-0.10000000149011612, -0.4000000059604645, -0.10000000149011612)`.
fn lava_aabb(min: [f64; 3], max: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    expand_contract(
        min,
        max,
        [
            -0.10000000149011612,
            -0.4000000059604645,
            -0.10000000149011612,
        ],
        0.0,
    )
}

fn is_water_state(state: BlockState) -> bool {
    matches!(state.id().get(), 8 | 9)
}

fn is_lava_state(state: BlockState) -> bool {
    matches!(state.id().get(), 10 | 11)
}

/// Which liquids the body detects at the tick-start position, as
/// `(in_water, in_lava)`:
/// - water: `World.handleMaterialAcceleration(water_aabb, Material.water)`
///   block range (= `isMaterialInBB` range), ids 8/9, falling back to
///   `BlockWorld::is_liquid` for exotic non-lava liquids;
/// - lava: `isInLava()` = `World.isMaterialInBB(lava_aabb, Material.lava)`
///   block range, ids 10/11.
fn liquid_state(body: &PlayerBody, world: &dyn BlockWorld) -> (bool, bool) {
    let (min, max) = body.bounding_box();
    let (wmin, wmax) = water_aabb(min, max);
    let (lmin, lmax) = lava_aabb(min, max);
    let water = material_in_bb(wmin, wmax, |x, y, z| {
        let state = world.block_at(x, y, z);
        if is_water_state(state) {
            true
        } else {
            !is_lava_state(state) && world.is_liquid(x, y, z)
        }
    });
    let lava = material_in_bb(lmin, lmax, |x, y, z| is_lava_state(world.block_at(x, y, z)));
    (water, lava)
}

/// `Entity.isOffsetPositionInLiquid(x, y, z)`:
/// `isLiquidPresentInAABB(bbox.offset(x, y, z))`, where
/// `isLiquidPresentInAABB(bb)` is
/// `getCollidingBoundingBoxes(this, bb).isEmpty() && !world.isAnyLiquid(bb)`
/// (not a typo: the source returns true when the offset AABB has no
/// collision boxes *and* no liquid — used for the shore jump-out boost).
fn is_offset_position_in_liquid(
    body: &PlayerBody,
    world: &dyn BlockWorld,
    offset: [f64; 3],
) -> bool {
    let (min, max) = body.bounding_box();
    let bb_min = [min[0] + offset[0], min[1] + offset[1], min[2] + offset[2]];
    let bb_max = [max[0] + offset[0], max[1] + offset[1], max[2] + offset[2]];

    // getCollidingBoundingBoxes scans x/z floor(min)..floor(max+1) and
    // y floor(min)-1 .. floor(max+1) (the extra block below for fence/
    // wall shapes); a box counts if it strictly intersects bb.
    let x0 = bb_min[0].floor() as i32;
    let x1 = (bb_max[0] + 1.0).floor() as i32;
    let y0 = bb_min[1].floor() as i32 - 1;
    let y1 = (bb_max[1] + 1.0).floor() as i32;
    let z0 = bb_min[2].floor() as i32;
    let z1 = (bb_max[2] + 1.0).floor() as i32;
    for bx in x0..x1 {
        for by in y0..y1 {
            for bz in z0..z1 {
                let state = world.block_at(bx, by, bz);
                if state.is_air() {
                    continue;
                }
                for b in crate::collision::collision_template(state) {
                    let bmin_x = f64::from(bx as f32 + b[0]);
                    let bmin_y = f64::from(by as f32 + b[1]);
                    let bmin_z = f64::from(bz as f32 + b[2]);
                    let bmax_x = f64::from(bx as f32 + b[3]);
                    let bmax_y = f64::from(by as f32 + b[4]);
                    let bmax_z = f64::from(bz as f32 + b[5]);
                    let intersects = bmin_x < bb_max[0]
                        && bmax_x > bb_min[0]
                        && bmin_y < bb_max[1]
                        && bmax_y > bb_min[1]
                        && bmin_z < bb_max[2]
                        && bmax_z > bb_min[2];
                    if intersects {
                        return false;
                    }
                }
            }
        }
    }

    // World.isAnyLiquid: inclusive floor(min)..=floor(max) on all axes.
    let lx0 = bb_min[0].floor() as i32;
    let lx1 = bb_max[0].floor() as i32;
    let ly0 = bb_min[1].floor() as i32;
    let ly1 = bb_max[1].floor() as i32;
    let lz0 = bb_min[2].floor() as i32;
    let lz1 = bb_max[2].floor() as i32;
    for bx in lx0..=lx1 {
        for by in ly0..=ly1 {
            for bz in lz0..=lz1 {
                let state = world.block_at(bx, by, bz);
                if is_water_state(state) || is_lava_state(state) || world.is_liquid(bx, by, bz) {
                    return false;
                }
            }
        }
    }
    true
}

/// Slipperiness of the block under the feet as vanilla reads it:
/// `(floor(posX), floor(bbox.minY) - 1, floor(posZ))`. Non-finite/
/// non-positive values from a world impl fall back to the vanilla
/// default 0.6.
fn support_slipperiness_f32(body: &PlayerBody, world: &dyn BlockWorld) -> f32 {
    let bx = body.pos[0].floor() as i32;
    let by = body.pos[1].floor() as i32 - 1;
    let bz = body.pos[2].floor() as i32;
    let s = world.slipperiness_at(bx, by, bz);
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

    /// Empty world for creative-flight trajectories (no floor).
    struct AirWorld;

    impl BlockWorld for AirWorld {
        fn block_at(&self, _x: i32, _y: i32, _z: i32) -> BlockState {
            BlockState::AIR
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
    fn mathhelper_sin_cos_table_matches_vanilla() {
        // Reference bits computed with Java 1.8.9 MathHelper:
        // SIN_TABLE[i] = (float)Math.sin((double)i * Math.PI * 2.0D / 65536.0D),
        // sin(v) = SIN_TABLE[(int)(v * 10430.378F) & 65535],
        // cos(v) = SIN_TABLE[(int)(v * 10430.378F + 16384.0F) & 65535].
        assert_eq!(mc_sin(0.0).to_bits(), 0.0_f32.to_bits());
        assert_eq!(mc_cos(0.0).to_bits(), 1.0_f32.to_bits());

        let d30 = 30.0_f32.to_radians();
        assert_eq!(mc_sin(d30).to_bits(), 0x3eff_fc5f);
        assert_eq!(mc_cos(d30).to_bits(), 0x3f5d_b4e3);

        let d45 = 45.0_f32.to_radians();
        assert_eq!(mc_sin(d45).to_bits(), 0x3f35_04f3);
        assert_eq!(mc_cos(d45).to_bits(), 0x3f35_04f3);

        let d90 = 90.0_f32.to_radians();
        assert_eq!(mc_sin(d90), 1.0);
        assert_eq!(mc_cos(d90).to_bits(), 0x250d_3132); // 1.2246469E-16

        let dm90 = (-90.0_f32).to_radians();
        assert_eq!(mc_sin(dm90), -1.0);
        assert_eq!(mc_cos(dm90), 0.0);
    }

    #[test]
    fn look_dir_and_forward_match_vanilla_get_look_vec() {
        // Java 1.8.9 `Entity.getLookVec` reference bits:
        // MathHelper.sin/cos table lookups in f32, widened to double.
        let at = |bits: u32| f64::from(f32::from_bits(bits));
        let mut body = PlayerBody::new([0.0, 64.0, 0.0]);

        body.set_yaw_degrees(0.0);
        body.pitch = 0.0;
        let look = body.look_dir();
        assert_eq!(look[0].to_bits(), at(0xa50d_3132).to_bits());
        assert_eq!(look[1].to_bits(), 0.0_f64.to_bits());
        assert_eq!(look[2].to_bits(), 1.0_f64.to_bits());
        assert_eq!(body.forward_xz(), [0.0, 1.0]);

        body.set_yaw_degrees(30.0);
        let look = body.look_dir();
        assert_eq!(look[0].to_bits(), at(0xbeff_fc5f).to_bits());
        assert_eq!(look[1].to_bits(), 0.0_f64.to_bits());
        assert_eq!(look[2].to_bits(), at(0x3f5d_b4e3).to_bits());
        assert_eq!(
            body.forward_xz(),
            [at(0xbeff_fc5f), at(0x3f5d_b4e3)]
        );

        body.set_yaw_degrees(90.0);
        let look = body.look_dir();
        assert_eq!(look[0], -1.0);
        assert_eq!(look[1], 0.0);
        assert_eq!(look[2].to_bits(), at(0xa50d_3132).to_bits());
        assert_eq!(body.forward_xz(), [-1.0, at(0x250d_3132)]);

        body.set_yaw_degrees(-90.0);
        let look = body.look_dir();
        assert_eq!(look[0], 1.0);
        assert_eq!(look[1], 0.0);
        assert_eq!(look[2].to_bits(), (-0.0_f64).to_bits());
        assert_eq!(body.forward_xz(), [1.0, 0.0]);

        body.set_yaw_degrees(30.0);
        body.pitch = 15.0_f32.to_radians();
        let look = body.look_dir();
        assert_eq!(look[0].to_bits(), at(0xbef7_42de).to_bits());
        assert_eq!(look[1].to_bits(), at(0xbe84_7bd6).to_bits());
        assert_eq!(look[2].to_bits(), at(0x3f56_2679).to_bits());
    }

    #[test]
    fn walk_trajectory_yaw_30_uses_mathhelper_table() {
        // Vanilla 1.8.9 walk from rest on stone at yaw 30°, 20 ticks,
        // computed from the Java decompile (MathHelper sin/cos table +
        // moveFlying + ground friction 0.6F * 0.91F).
        let (mut body, world) = settled_body();
        body.set_yaw_degrees(30.0);
        let walk = Input::new(1.0, 0.0);
        let before = body.pos;
        body.tick(&walk, &world);
        assert!((body.pos[0] - before[0] - (-0.04899728298187256)).abs() < 1e-12);
        assert!((body.pos[2] - before[2] - 0.08487204462289810).abs() < 1e-12);
        for _ in 1..20 {
            body.tick(&walk, &world);
        }
        assert!((body.pos[0] - before[0] - (-2.0286780883569806)).abs() < 1e-9);
        assert!((body.pos[2] - before[2] - 3.5140327536983973).abs() < 1e-9);

        // Sprint jump from rest at yaw 30°: jump() boost uses its own
        // `yaw * 0.017453292F` (same table value) before the 0.98F input
        // decay; ground accel uses the ×1.3 sprint attribute.
        let (mut jumper, world) = settled_body();
        jumper.set_yaw_degrees(30.0);
        let sprint_jump = Input {
            forward: 1.0,
            jump: true,
            sprint: true,
            ..Input::IDLE
        };
        let before = jumper.pos;
        jumper.tick(&sprint_jump, &world);
        assert!((jumper.pos[0] - before[0] - (-0.16369093209505080)).abs() < 1e-12);
        assert!((jumper.pos[2] - before[2] - 0.28354193270206450).abs() < 1e-12);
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
        // Vanilla 1.8.9 steady dry walk displacement:
        // input 1.0 * 0.98F (EntityLivingBase.onLivingUpdate decay) fed
        // to moveFlying with f5 = getAIMoveSpeed() * f where
        // f = 0.16277136F / f4^3 and f4 = 0.6F * 0.91F = 0.54600006.
        // Steady displacement = a / (1 - f4) = 0.21585904 blocks/tick
        // (a = 0.98F * 0.1F * f = 0.09799999 blocks/tick).
        let expected = 0.21585903893404823;
        let rel_err = (last_delta - expected).abs() / expected;
        assert!(
            rel_err < 1e-4,
            "steady walk {last_delta} blocks/tick, expected ~{expected} (rel err {rel_err})"
        );
        // Tick-boundary velocity is post-friction: vel = displacement * f4.
        let f4 = f64::from(0.6_f32 * 0.91_f32);
        let post = (body.vel[0].powi(2) + body.vel[2].powi(2)).sqrt();
        let expected_post = expected * f4;
        assert!(
            (post - expected_post).abs() / expected_post < 1e-4,
            "post-friction vel {post}, expected ~{expected_post}"
        );
        assert!(body.on_ground);
    }

    #[test]
    fn walk_acceleration_curve_20_ticks_matches_vanilla() {
        // Trajectory pin from standstill on stone, full forward input,
        // 20 ticks: displacement per tick from
        // EntityLivingBase.onLivingUpdate (0.98F input decay) +
        // moveEntityWithHeading + Entity.moveFlying + Entity.moveEntity.
        let (mut body, world) = settled_body();
        let walk = Input::new(1.0, 0.0);
        let expected: [f64; 20] = [
            0.09799998998641968,
            0.1515079907340997,
            0.18072336253577514,
            0.19667495739230967,
            0.20538452919561712,
            0.21013995595257828,
            0.21273641926346532,
            0.21415408839587546,
            0.21492813583207915,
            0.2153507657813356,
            0.21558152176043288,
            0.21570751453965453,
            0.2157763066050995,
            0.21581386707719563,
            0.2158343750973417,
            0.21584557247764247,
            0.21585168624799644,
            0.21585502436699766,
            0.21585684698018426,
            0.21585784212709935,
        ];
        for (tick, want) in expected.iter().enumerate() {
            let before = body.pos;
            body.tick(&walk, &world);
            let dx = body.pos[0] - before[0];
            let dz = body.pos[2] - before[2];
            assert!(dx.abs() < 1e-12, "tick {} drifted x by {dx}", tick + 1);
            assert!(
                (dz - want).abs() < 1e-9,
                "tick {} displacement {dz}, expected {want}",
                tick + 1
            );
            assert!(body.on_ground);
        }
    }

    #[test]
    fn five_second_walk_and_sprint_distance() {
        // 100 ticks = 5 s at 20 Hz, from rest on flat stone.
        // Walk: 21.3263 blocks (steady-rate comparison 21.5860).
        // Sprint: 27.7242 blocks (steady-rate comparison 28.0617).
        let walk = Input::new(1.0, 0.0);
        let sprint = Input {
            forward: 1.0,
            sprint: true,
            ..Input::IDLE
        };

        let (mut walker, world) = settled_body();
        for _ in 0..100 {
            walker.tick(&walk, &world);
        }
        assert!(
            ((walker.pos[2] - 0.5) - 21.326302427741016).abs() < 1e-6,
            "5s walk distance {}",
            walker.pos[2] - 0.5
        );

        let (mut sprinter, world) = settled_body();
        for _ in 0..100 {
            sprinter.tick(&sprint, &world);
        }
        assert!(
            ((sprinter.pos[2] - 0.5) - 27.724191858974702).abs() < 1e-6,
            "5s sprint distance {}",
            sprinter.pos[2] - 0.5
        );

        // Steady sprint speed: f5 = 0.1F*1.3 * f; accel = 0.98F*f5 =
        // 0.12739998; displacement = accel / (1 - f4) = 0.28061674.
        let (mut body, world) = settled_body();
        let mut last = 0.0;
        for _ in 0..60 {
            let before = body.pos;
            body.tick(&sprint, &world);
            last = ((body.pos[0] - before[0]).powi(2) + (body.pos[2] - before[2]).powi(2)).sqrt();
        }
        let expected = 0.2806167374854845;
        assert!(
            (last - expected).abs() < 1e-6,
            "sprint steady {last}, expected {expected}"
        );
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
        // MovementInputFromOptions scales both axes by 0.3D while
        // sneaking; with the per-tick 0.98F decay the steady speed is
        // 0.21585904 * 0.3 = 0.0647577 blocks/tick.
        let expected = 0.21585903893404823 * 0.3;
        let rel_err = (last_delta - expected).abs() / expected;
        assert!(
            rel_err < 1e-3,
            "sneak walk {last_delta}, expected ~{expected}"
        );
    }

    #[test]
    fn jump_arc_apex_and_landing_tick() {
        let (mut body, world) = settled_body();
        let start_y = body.pos[1];
        body.tick(
            &Input {
                jump: true,
                ..Input::IDLE
            },
            &world,
        );
        assert_eq!(body.jump_ticks, 10);
        // Vanilla 1.8.9 jump arc: motionY = 0.42F on the jump tick;
        // post-tick gravity (vy - 0.08) * 0.9800000190734863; tick-
        // start snap |vy| < 0.005 -> 0 (so the +0.003017 tick is
        // zeroed before it displaces).
        let ys: [f64; 12] = [
            0.4200000000000017,
            0.7532000064849882,
            1.0013360176696864,
            1.16610931183763,
            1.249187141739128,
            1.249187141739128,
            1.1707871402132497,
            1.0155551356966441,
            0.7850277667836849,
            0.48071093932614417,
            0.10408044108748982,
            0.0,
        ];
        assert!(
            (body.pos[1] - start_y - ys[0]).abs() < 1e-12,
            "tick 1 y {}",
            body.pos[1] - start_y
        );
        let mut apex = body.pos[1] - start_y;
        let mut landed_tick = None;
        for (i, want) in ys.iter().enumerate().skip(1) {
            body.tick(&Input::IDLE, &world);
            let y = body.pos[1] - start_y;
            apex = apex.max(y);
            assert!(
                (y - want).abs() < 1e-9,
                "jump tick {} y {y}, expected {want}",
                i + 1
            );
            if body.on_ground && landed_tick.is_none() {
                landed_tick = Some(i + 1);
            }
        }
        assert!(
            (apex - 1.249187141739128).abs() < 1e-9,
            "jump apex {apex} blocks"
        );
        assert_eq!(landed_tick, Some(12), "first grounded tick after jump");
        assert_eq!(body.pos[1], start_y);
    }

    #[test]
    fn holding_jump_fires_every_12_ticks_due_to_jump_ticks() {
        // jumpTicks = 10 after jump(); it decrements at the start of
        // each following tick, and a new jump requires being grounded
        // with jumpTicks == 0: 1-tick rise start, land on tick 12,
        // next jump on tick 13 (period 12 ticks).
        let (mut body, world) = settled_body();
        let jump = Input {
            jump: true,
            ..Input::IDLE
        };
        let mut fired = Vec::new();
        let mut prev_vy = 0.0;
        for tick in 1..=60 {
            let before = body.pos[1];
            body.tick(&jump, &world);
            if body.vel[1] > 0.05 && prev_vy <= 0.05 {
                fired.push(tick);
                assert!(body.pos[1] > before);
            }
            prev_vy = body.vel[1];
        }
        assert_eq!(fired, vec![1, 13, 25, 37, 49]);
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

        // Same vertical jump: jump() sets motionY = 0.42F.
        assert!((walk_dy - JUMP_VELOCITY).abs() < 1e-9);
        assert!((sprint_dy - JUMP_VELOCITY).abs() < 1e-9);
        // Ground movement tick accel = 0.98F (input decay) * f5 where
        // f5 = getAIMoveSpeed() * 0.16277136F / f4^3 = 0.1F * f, f32.
        let walk_accel = 0.09799998998641968;
        assert!((walk_dz - walk_accel).abs() < 1e-9, "walk_dz {walk_dz}");
        // Sprint adds jump()'s 0.2F boost along yaw plus the 30%
        // movement-speed attribute modifier on ground accel:
        // 0.098F * 1.3 = 0.12739998 vs 0.09799999.
        let expected_diff = SPRINT_JUMP_BOOST + walk_accel * (SPRINT_SPEED_FACTOR - 1.0);
        let diff = sprint_dz - walk_dz;
        assert!(
            (diff - expected_diff).abs() < 1e-6,
            "sprint-jump extra displacement {diff}, expected {expected_diff}"
        );
        assert!(sprint_dz > walk_dz);
    }

    #[test]
    fn creative_flight_accel_and_vertical() {
        let world = AirWorld;
        // Horizontal flight: non-ground dry branch with
        // jumpMovementFactor = flySpeed * (sprint ? 2 : 1), flySpeed =
        // 0.05F; input 0.98F; post friction 0.91F.
        let input = Input::new(1.0, 0.0);
        let mut body = PlayerBody::new([0.5, 70.0, 0.5]);
        let expected_deltas: [f64; 20] = [
            0.049000002443790436,
            0.09359000595271594,
            0.13416691031525751,
            0.17109189434934202,
            0.20469363078875513,
            0.23527121182986188,
            0.2630968113791976,
            0.2884181076988488,
            0.31146048801380855,
            0.3324290547047326,
            0.35151045094339617,
            0.36887452202100945,
            0.3846758271570283,
            0.3990550152452115,
            0.4121400767825669,
            0.4240474831247303,
            0.4348832232083826,
            0.444743746968685,
            0.4537168238491631,
            0.4618823240457255,
        ];
        for (i, want) in expected_deltas.iter().enumerate() {
            let before = body.pos;
            body.tick_flying(&input, &world);
            let dz = body.pos[2] - before[2];
            assert!(body.pos[1] == 70.0, "flight drifted vertically");
            assert!(
                (dz - want).abs() < 1e-9,
                "flight tick {} dz {dz}, expected {want}",
                i + 1
            );
        }
        for _ in 0..200 {
            body.tick_flying(&input, &world);
        }
        let before = body.pos;
        body.tick_flying(&input, &world);
        let steady = body.pos[2] - before[2];
        let want_steady = 0.5444446302491012;
        assert!(
            (steady - want_steady).abs() < 1e-6,
            "flight steady {steady}, expected {want_steady}"
        );

        // Sprint doubles the flying jumpMovementFactor (0.05F -> 0.1F).
        let sprint = Input {
            forward: 1.0,
            sprint: true,
            ..Input::IDLE
        };
        let mut sprinter = PlayerBody::new([0.5, 70.0, 0.5]);
        let expected_sprint: [f64; 20] = [
            0.09800000488758087,
            0.18718001190543188,
            0.26833382063051503,
            0.34218378869868404,
            0.40938726157751026,
            0.47054242365972376,
            0.5261936227583952,
            0.5768362153976976,
            0.6229209760276171,
            0.6648581094094652,
            0.7030209018867923,
            0.7377490440420189,
            0.7693516543140566,
            0.7981100304904221,
            0.8242801535651347,
            0.8480949662494606,
            0.8697664464167651,
            0.88948749393737,
            0.9074336476983262,
            0.923764648091451,
        ];
        for (i, want) in expected_sprint.iter().enumerate() {
            let before = sprinter.pos;
            sprinter.tick_flying(&sprint, &world);
            let dz = sprinter.pos[2] - before[2];
            assert!(
                (dz - want).abs() < 1e-9,
                "sprint flight tick {} dz {dz}, expected {want}",
                i + 1
            );
        }
        for _ in 0..200 {
            sprinter.tick_flying(&sprint, &world);
        }
        let before = sprinter.pos;
        sprinter.tick_flying(&sprint, &world);
        let steady_sprint = sprinter.pos[2] - before[2];
        assert!(
            (steady_sprint - 2.0 * want_steady).abs() < 1e-6,
            "sprint flight steady {steady_sprint}, expected {}",
            2.0 * want_steady
        );

        // Vertical flight input adds flySpeed*3 = 0.15F before travel
        // and EntityPlayer.moveEntityWithHeading restores
        // motionY = d3 * 0.6 after the branch. Held jump rises by
        // d3 = v + 0.15F with v' = 0.6*d3: fixed displacement 0.375.
        let jump = Input {
            jump: true,
            ..Input::IDLE
        };
        let mut flyer = PlayerBody::new([0.5, 70.0, 0.5]);
        let expected_vert: [f64; 10] = [
            0.15000000596046448,
            0.24000000953674316,
            0.2940000116825132,
            0.32640001296996957,
            0.3458400137424462,
            0.35750401420592937,
            0.3645024144840221,
            0.3687014546508749,
            0.3712208787509894,
            0.3727325332110638,
        ];
        for (i, want) in expected_vert.iter().enumerate() {
            let before = flyer.pos;
            flyer.tick_flying(&jump, &world);
            let dy = flyer.pos[1] - before[1];
            assert!(
                (dy - want).abs() < 1e-9,
                "flight vertical tick {} dy {dy}, expected {want}",
                i + 1
            );
        }
        for _ in 0..60 {
            flyer.tick_flying(&jump, &world);
        }
        let before = flyer.pos;
        flyer.tick_flying(&jump, &world);
        let dy = flyer.pos[1] - before[1];
        assert!(
            (dy - 0.3750000149011611).abs() < 1e-6,
            "flight vertical steady dy {dy}"
        );
        assert!((flyer.vel[1] - 0.22500000894069663).abs() < 1e-7);

        // Flying at rest on the ground with no vertical input: travel
        // sees d4 = 0 and clips nothing, so Entity.moveEntity leaves
        // onGround = false (isCollidedVertically = d4 != y = false).
        // The caller's vanilla auto-disable (onGround && isFlying)
        // therefore does not fire on a plain flight toggle at rest.
        let (mut grounded, gw) = settled_body();
        grounded.tick_flying(&Input::IDLE, &gw);
        assert!(
            !grounded.on_ground,
            "zero-Y flight at rest must not report onGround (vanilla d4 = 0)"
        );
        assert_eq!(grounded.vel, [0.0, 0.0, 0.0]);
        // Descending into the ground while flying clips the negative
        // d4 (-0.15 sneak flight input ⇒ onGround = true; the flight
        // override still stores d3 * 0.6 = -0.09). That landing is
        // what triggers the caller's auto-disable.
        let (mut descending, gw) = settled_body();
        let descend = Input {
            sneak: true,
            ..Input::IDLE
        };
        descending.tick_flying(&descend, &gw);
        assert!(descending.on_ground);
        assert!(
            (descending.vel[1] - (-0.15000000596046448_f64 * 0.6)).abs() < 1e-12,
            "descending flight boundary vy {}",
            descending.vel[1]
        );
        // Jump + flying on the ground: EntityLivingBase.jump() sets
        // 0.42 (after flight's +0.15), travel displaces by 0.42 and
        // the flight override stores d3*0.6 = 0.252; airborne, so the
        // caller's auto-disable does not trigger.
        let (mut takeoff, gw) = settled_body();
        let before = takeoff.pos;
        takeoff.tick_flying(&jump, &gw);
        assert!((takeoff.pos[1] - before[1] - 0.42).abs() < 1e-9);
        assert!((takeoff.vel[1] - 0.252).abs() < 1e-9);
        assert!(!takeoff.on_ground);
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
        // Water branch: vy boundary fixed point
        // vy = vy * 0.8F - 0.02  =>  vy = -0.1,
        // and with no jump held the per-tick displacement is vy_prev.
        assert!(
            (delta[1] + 0.1).abs() < 1e-4,
            "terminal sink displacement {}, expected -0.1 (vy {})",
            delta[1],
            body.vel[1]
        );
        assert!((body.vel[1] + 0.1).abs() < 1e-4, "vy {}", body.vel[1]);
        assert!(
            body.pos[1] > 66.0,
            "still submerged above bed: {}",
            body.pos[1]
        );
    }

    #[test]
    fn water_acceleration_curve_20_ticks_matches_vanilla() {
        // Water branch moveFlying(strafe, forward, 0.02F) after the
        // 0.98F input decay: single-axis accel = 0.98F * 0.02F =
        // 0.0196 (len floored at 1), post drag 0.8F.
        let world = deep_water();
        let mut body = PlayerBody::new([0.5, 76.0, 0.5]);
        let input = Input::new(1.0, 0.0);
        let expected: [f64; 20] = [
            0.019600000232458115,
            0.03528000065207482,
            0.047824001174688324,
            0.05785920174231529,
            0.06588736231604586,
            0.07230989087073336,
            0.07744791379104587,
            0.08155833218854591,
            0.08484666695554588,
            0.08747733480834596,
            0.08958186912194588,
            0.09126549659791405,
            0.0926123985987588,
            0.09368992021549105,
            0.09455193752172186,
            0.09524155137698243,
            0.0957932424694119,
            0.09623459534993195,
            0.09658767765960952,
            0.09687014351156042,
        ];
        for (i, want) in expected.iter().enumerate() {
            let before = body.pos;
            body.tick(&input, &world);
            let dz = body.pos[2] - before[2];
            assert!(
                (dz - want).abs() < 1e-9,
                "water tick {} dz {dz}, expected {want}",
                i + 1
            );
            assert!(body.in_water);
        }
    }

    #[test]
    fn water_jump_hold_rises_no_ground_jump() {
        let world = deep_water();
        // Standing on the bed underwater, jump held: the ground jump
        // (0.42) must NOT fire — vanilla checks isInWater first, so
        // jump adds +0.03999999910593033 to the resting boundary
        // velocity (-0.02 from the water branch's post-move drag and
        // gravity). Displacement on this tick is therefore
        // 0.03999999910593033 - 0.02 = 0.01999999910593033.
        let mut bed = PlayerBody::new([0.5, 64.0, 0.5]);
        for _ in 0..5 {
            bed.tick(&Input::IDLE, &world);
        }
        assert!(bed.on_ground && bed.in_water);
        assert!((bed.vel[1] + 0.02).abs() < 1e-12);
        let before = bed.pos;
        bed.tick(
            &Input {
                jump: true,
                ..Input::IDLE
            },
            &world,
        );
        let dy = bed.pos[1] - before[1];
        let expected_first = SWIM_UP_VELOCITY - 0.02;
        assert!(
            (dy - expected_first).abs() < 1e-9,
            "first underwater jump tick dy {dy}, expected +{expected_first} (not 0.42)"
        );
        assert!(dy < 0.05, "no 0.42 ground jump underwater");

        // Held jump rises to the fixed point: boundary vy = 0.06,
        // per-tick displacement vy + 0.04 = 0.1.
        let jump = Input {
            jump: true,
            ..Input::IDLE
        };
        let mut body = PlayerBody::new([0.5, 70.0, 0.5]);
        let delta = run(&mut body, &jump, &world, 60);
        assert!(
            (delta[1] - 0.1).abs() < 1e-4,
            "swim-up displacement {}, expected ~0.1",
            delta[1]
        );
        assert!(
            (body.vel[1] - 0.06).abs() < 1e-4,
            "swim-up boundary vy {}, expected ~0.06",
            body.vel[1]
        );
        assert!(body.in_water);
    }

    #[test]
    fn water_horizontal_drag_and_sprint_swim() {
        let world = deep_water();
        // Walk-swim: moveFlying(strafe, forward, 0.02F) after the
        // 0.98F input decay gives single-axis accel 0.98F*0.02F =
        // 0.019600000232; post drag 0.8F => steady displacement
        // 0.019600000232 / (1 - 0.800000011920929) = 0.098.
        let walk = Input::new(1.0, 0.0);
        let mut body = PlayerBody::new([0.5, 76.0, 0.5]);
        let delta = run(&mut body, &walk, &world, 100);
        let speed = (delta[0].powi(2) + delta[2].powi(2)).sqrt();
        let expected = 0.098;
        assert!(
            (speed - expected).abs() < 1e-4,
            "walk-swim speed {speed}, expected ~{expected}"
        );
        assert!(speed < 0.2159 * 0.6, "water drag must cap below land walk");

        // Sprint-swim: vanilla does NOT apply the ×1.3 speed boost to
        // the liquid branch (`moveFlying(strafe, forward, 0.02F)` is
        // constant unless Depth Strider is present); speed is identical.
        let sprint = Input {
            forward: 1.0,
            sprint: true,
            ..Input::IDLE
        };
        let mut sprinter = PlayerBody::new([0.5, 76.0, 0.5]);
        let delta = run(&mut sprinter, &sprint, &world, 80);
        let sprint_speed = (delta[0].powi(2) + delta[2].powi(2)).sqrt();
        assert!(
            (sprint_speed - expected).abs() < 1e-4,
            "sprint-swim speed {sprint_speed}, expected ~{expected} (same as walk)"
        );
    }

    #[test]
    fn lava_slower_sink_and_swim() {
        let world = LiquidWorld {
            top: 80,
            liquid: 11, // still lava
        };
        // Forward in lava: moveFlying(..., 0.02F) after 0.98F decay =>
        // horiz accel 0.019600000232, drag 0.5 => 0.0392/tick;
        // sink -0.02/(1-0.5) = -0.04/tick.
        let walk = Input::new(1.0, 0.0);
        let mut body = PlayerBody::new([0.5, 75.0, 0.5]);
        let delta = run(&mut body, &walk, &world, 100);
        assert!(body.in_lava && !body.in_water, "must be in_lava only");
        let horiz = (delta[0].powi(2) + delta[2].powi(2)).sqrt();
        assert!(
            (horiz - 0.0392).abs() < 1e-4,
            "lava horizontal speed {horiz}, expected ~0.0392 (slower than water 0.098)"
        );
        assert!(
            (delta[1] + 0.04).abs() < 1e-4,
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
        // out of the shrunk water-detection band (handleWaterMovement
        // AABB expand(0,-0.4,0).contract(0.001)), dry gravity nibbles
        // the rise back, and it settles into a small bounded cycle
        // rather than sinking away or oscillating wildly.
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
        // forward+jump swims against the shore face; the water branch
        // shore boost (collidedHorizontally && isOffsetPositionInLiquid
        // => motionY = 0.3) lifts the body over the top edge, and it
        // lands on the shore.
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
    fn sneak_edge_truncation_requires_tick_start_on_ground() {
        // Fresh spawn flush at the east edge of a platform (top y=64,
        // block x=1 spans [1, 2], body centre 1.7 has maxX = 2.0).
        // Vanilla `Entity.moveEntity`'s sneak flag reads the tick-start
        // onGround field, which is false on the first tick after spawn
        // (d4 = 0 ⇒ onGround false). The sneak move is therefore not
        // edge-truncated yet: the body advances by the full air-control
        // sneak acceleration (0.3 * 0.98F input, f5 = 0.02).
        struct EdgeWorld;
        impl BlockWorld for EdgeWorld {
            fn block_at(&self, x: i32, y: i32, _z: i32) -> BlockState {
                if y == 63 && x <= 1 {
                    BlockState::new(BlockId(1), 0)
                } else {
                    BlockState::AIR
                }
            }
        }
        let world = EdgeWorld;
        let mut body = PlayerBody::new([1.7, 64.0, 0.5]);
        body.set_yaw_degrees(-90.0); // east (+x)
        assert!(!body.on_ground);
        body.tick(
            &Input {
                forward: 1.0,
                sneak: true,
                ..Input::IDLE
            },
            &world,
        );
        let expected_dx = f64::from((0.3_f32 * 0.98_f32) * 0.02_f32);
        assert!(
            (body.pos[0] - 1.7 - expected_dx).abs() < 1e-15,
            "first-tick sneak dx {} expected untruncated {expected_dx}",
            body.pos[0] - 1.7
        );
        assert_eq!(body.pos[1], 64.0);
        assert!(!body.on_ground);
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
        // Vanilla settle: first idle tick applies gravity (d4 = 0 ⇒
        // onGround false), second tick clips the -0.0784 motionY at the
        // surface (d4 < 0 ⇒ onGround true).
        body.tick(&Input::IDLE, &world);
        assert!(!body.on_ground);
        body.tick(&Input::IDLE, &world);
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
        walker.tick(&Input::IDLE, &world);
        assert!(walker.on_ground);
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
    fn ladder_clamps_fall_stops_sneak_and_wall_boost() {
        struct LadderWorld;
        impl BlockWorld for LadderWorld {
            fn block_at(&self, x: i32, y: i32, z: i32) -> BlockState {
                if y < 64 {
                    BlockState::new(BlockId(1), 0)
                } else if x == 0 && z == 0 && (64..70).contains(&y) {
                    BlockState::new(BlockId(65), 0) // ladder
                } else if x == 1 && (64..70).contains(&y) {
                    BlockState::new(BlockId(1), 0) // wall east of ladder
                } else {
                    BlockState::AIR
                }
            }
        }
        let world = LadderWorld;
        // Falling on a ladder clamps motionY to -0.15F? (double literal
        // -0.15D) before the move; gravity then applies post-move.
        let mut faller = PlayerBody::new([0.5, 67.0, 0.5]);
        faller.vel = [0.0, -2.0, 0.0];
        faller.tick(&Input::IDLE, &world);
        assert!(
            (faller.pos[1] - (67.0 - 0.15)).abs() < 1e-9,
            "ladder fall displacement {} (clamped to -0.15)",
            67.0 - faller.pos[1]
        );
        assert!((faller.vel[1] - (-0.15 - 0.08) * 0.9800000190734863).abs() < 1e-9);

        // Sneaking on a ladder stops downward motion entirely
        // (ladder clamp + isSneaking => motionY = 0 before move).
        let mut sneaker = PlayerBody::new([0.5, 67.0, 0.5]);
        sneaker.vel = [0.0, -1.0, 0.0];
        sneaker.tick(
            &Input {
                sneak: true,
                ..Input::IDLE
            },
            &world,
        );
        assert_eq!(sneaker.pos[1], 67.0, "sneak must hold on the ladder");

        // Pushing into the wall while on the ladder triggers
        // `if (isCollidedHorizontally && isOnLadder()) motionY = 0.2D`
        // before gravity/friction => stored vy = (0.2 - 0.08)*0.98.
        let mut climber = PlayerBody::new([0.5, 64.0, 0.5]);
        climber.set_yaw_degrees(-90.0); // east (+x) toward wall at x=1
        climber.tick(&Input::IDLE, &world); // gravity -0.0784, airborne
        climber.tick(&Input::IDLE, &world); // clips at floor, onGround
        assert!(climber.on_ground);
        let push = Input::new(1.0, 0.0);
        let mut boosted = false;
        for _ in 0..40 {
            climber.tick(&push, &world);
            if climber.collided_horizontally {
                let expected = (0.2 - 0.08) * 0.9800000190734863;
                assert!(
                    (climber.vel[1] - expected).abs() < 1e-6,
                    "ladder wall boost vy {}, expected {expected}",
                    climber.vel[1]
                );
                boosted = true;
                break;
            }
        }
        assert!(boosted, "never collided with the wall beside the ladder");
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
