//! Wave 4 (I4) — passive-animal AI goals + species scheduler factory.
//!
//! Spec: `docs/waves/wave-04-spec.md` §6 (factory/priorities), §5 (frozen
//! additive `AiContext` probe/pose fields: `ahead_blocked`,
//! `ahead_out_of_bounds` (Wave 6 §3.3, I3 bridge),
//! `standing_on_grass`, `head_yaw_add`, `head_pitch`), §2/F7 (goal-native
//! speeds are the species values the factory passes through; existing
//! goal structs are unchanged).
//!
//! Landing note (verified against the landed tree): I3's bridge stores
//! the probes/pose on `AnimalState`; the integrator has since added the
//! four defaulted fields to `AiContext` and the probe→ctx / pose→state
//! copies around `scheduler.tick` in `AnimalWorld::tick`. One caller
//! step remains: install `species_scheduler(params)` into each spawned
//! animal (spawn starts with an empty scheduler for the caller to fill
//! via `get_mut` — the play.rs/integrator spawn site owns this).
//!
//! # Existing-goal reuse inventory (verified in `entities.rs`)
//!
//! | Goal | Reused? | Notes |
//! |---|---|---
//! | `Swim` | yes, index 0 | Sets `vel_y = 0.12` pre-move. The FIXA2 constants (`WATER_DRAG 0.8`, `LIQUID_GRAVITY_PER_TICK 0.02`, `SWIM_UP_VELOCITY 0.04`, player.rs) are **not** applied inside the goal: per spec §1.2/§5.3 the I3 bridge's post-move liquid drag (`vy = vy*0.8 - 0.02`) supersedes the raw 0.12 stub. Spec assigns no Swim fix to I4, so 0.12 is pinned by test, not edited. Oscillation risk at pool edges is spec R-6 (T2 owns it). |
//! | `Panic` | yes, index 1 | `Panic::new(params.panic_speed)`. Its legacy default speed 1.25 is never used by the factory. `can_use` is `hurt_recently`; expiry is the bridge counting `panic_ticks` down to `hurt_recently = false` (spec §5.6). |
//! | `Tempt` | yes, one per food | Existing `Tempt` holds a *single* `food_item`, so the factory adds one `Tempt` per entry of `params.tempt_foods` (pig 2, chicken 3). `stop_dist = 2.0` (spec §6); the factory overrides the legacy default speed 1.25 with `walk_speed * 1.25` (≈0.25 at walk 0.20, the F7 candidate) through the pub `speed` field — the struct itself is unchanged. No max range exists in `Tempt`: the bridge decides when to set `target`/`held_item` (spec §5.1). |
//! | `FollowParent` | yes | Wired for babies; `parent_pos = None` in Wave 4 (spec §5.1), so it is inert until Wave 5 breeding. Its hard-coded 1.25 speed is legacy goal-native units (F7: structs unchanged). |
//! | `Wander` (existing) | **no** | Stays for hostiles/Wave 39, per spec §6.5 — do not edit it. `WanderLand` below supersedes it for animals. |
//! | `WatchClosest{6.0}` | yes | Lowest LOOK fallback before `Graze`. |
//! | `Mate` / `AvoidEntity` | no | Superseded for animals by Wave-5 `MateNear`/`AvoidPlayer` (below), keyed on the bridge-computed `mate_pos`/`player_pos` ctx fields. `entities::Mate`/`AvoidEntity` themselves untouched. |
//! | `AttackOnCollide` | yes (Wave 5; wrapped Wave 6) | Wolf/ocelot prey rows held it unchanged in Wave 5 (`can_use` on `ctx.target.is_some()`, ≤2.0 melee, 20t cooldown, damage into `ctx.damage_dealt`; bridge §6.1.2/6.1.5 sets `target` and applies damage); Wave 6 replaces those four row slots with [`PreyAttack`] delegating to it at the same indices. R2 C2's gated wrapper [`KillerBunnyAttack`] still delegates to it directly (killer-bunny flag + target gate, pure delegation). `LeapAtTarget` was read and deliberately **not** inserted: it appears in no §7.2 scheduler row. |
//!
//! # Wave 5 status (I4)
//!
//! I3's frozen inputs landed during this wave (`AiContext` §3.3
//! fields in `entities.rs`; 14 `AnimalKind`s + §3.1 `SpeciesParams`
//! fields + ten canonical consts in `animals.rs`), so all of §7.1's
//! new goals and §7.2's scheduler rows are implemented here:
//! [`HopMove`], [`SquidSwim`], [`AvoidPlayer`], [`FollowOwner`],
//! [`MateNear`], [`BatFlutter`], the match-extended
//! [`species_scheduler`], and [`tamed_scheduler`] (wolf/ocelot
//! wild-vs-tamed swap: this file returns both tables, the bridge
//! installs the tamed one on tame per §6.3).
//!
//! One documented deviation: `BatFlutter`'s spec floor clamp
//! (`floor+0.5 ≤ y`, §7.1) has no ctx probe — §3.3 defines only
//! `ceiling_dist`, and goals see no world. The goal therefore
//! clamps only the ceiling side (`vel_y ≤ ceiling_dist − 0.5`);
//! descent is bounded by ordinary bridge floor collision. If the
//! integrator adds a `floor_dist` probe later, the fly tick gains
//! the symmetric clamp in one place.
//! Prey wiring (§7.2/§6.1.2): wolf/ocelot rows key on
//! `ctx.target` (bridge-set from `prey_pos`/attacker); damage
//! application is bridge-side (§6.1.5). Wave 5 inserted the
//! existing `AttackOnCollide` unchanged; Wave 6 (§7.2) inserts
//! [`PreyAttack`] — the same delegation plus the KD#28 stall
//! tracker — at those slots. `LeapAtTarget` appears in no §7.2
//! row and is not inserted. Attack speed/damage are factory
//! candidates pinned as consts in this file (no damage field
//! exists on `SpeciesParams`).
//! R2 condition C2 (integrator decision, Wave 5): the §7.2 rabbit
//! row originally contained no attack goal, so the bridge's
//! killer-bunny target assignment (§6.1.2) had nothing acting on it.
//! [`KillerBunnyAttack`] (below) closes that: inserted at rabbit
//! index 2 (after `Panic`), gated on the bridge-computed
//! `ctx.killer_bunny` flag (rabbit variant 7 + named) plus a
//! bridge-set `ctx.target`, delegating melee to the unchanged
//! [`AttackOnCollide`]. Rabbit goal count 11 -> 12.
//!
//! # Wave 6 status (I4, spec §7)
//!
//! Edge-aware wander (KD#27 goal half): [`WanderLand`] and
//! [`HopMove`] treat the I3 bridge probe `ctx.ahead_out_of_bounds`
//! exactly like `ahead_blocked` — shared heading re-pick, horizontal
//! velocity zeroed that tick, bout clock frozen. The re-pick draws
//! are the goals' existing `ctx.rng` heading draws (no new draw
//! shapes; `None` rng keeps the deterministic +137° fallback), so
//! draw discipline is unchanged. Bounds cover the loaded area only;
//! loaded-terrain cliff falls stay vanilla.
//!
//! Ridge stall (KD#28): the new [`PreyAttack`] goal wraps
//! [`AttackOnCollide`] for the wolf (wild + tamed) and ocelot
//! (wild + tamed) prey rows only, at the same scheduler indices
//! (counts unchanged). `entities::AttackOnCollide` itself is
//! untouched (hostiles/Wave 39, killer bunny) — `PreyAttack`
//! delegates chase/melee to its inner instance and adds a
//! deterministic stall tracker (zero RNG draws, ever): per tick,
//! `dist < last_dist − 0.05` resets the no-progress counter, else
//! it increments; counter `> 200` arms a 100-tick cooldown during
//! which `can_use` is false, zeroes horizontal velocity on the
//! trigger tick, and resets the tracker.
//!
//! # New goals
//!
//! - [`WanderLand`] — MOVE. Holds a heading for a 40–120 tick bout, then a
//!   short rest window (30–70 ticks, candidate) during which `can_use` is
//!   false. The rest window is a necessary adaptation, not decoration:
//!   `AiScheduler::tick` (entities.rs) runs **exactly one** goal per tick
//!   (first usable), so with an always-usable wander the LOOK companions
//!   (`IdleLook`, `WatchClosest`, `Graze`) placed after it in the spec §6
//!   order could never run and their pose outputs would be dead. Rest
//!   windows let the scheduler fall through to them while the body is
//!   still (rest entry zeroes horizontal velocity). Heading picks reject
//!   water/solid edges: the bridge probe `ctx.ahead_blocked` is computed
//!   for the *current* yaw before the tick, so on a blocked probe the goal
//!   turns away and does not walk that tick; the next tick's probe covers
//!   the new heading. Wave 6: `ctx.ahead_out_of_bounds` (walk-bounds
//!   edge, I3 bridge) takes the identical turn-away branch. A stuck check (commanded to move, on ground, next
//!   tick at the same XZ) re-picks the heading — this is the
//!   `collided_horizontally` re-pick of spec §6.5 expressed through state
//!   the frozen `AiContext` actually carries (the flag itself lives on
//!   I3's `AnimalState`, and a wall it collided with is by construction
//!   also the solid ahead-probe on the following tick). One-block ledges
//!   are crossed by the bridge jump assist (§5.4) before the stuck check
//!   can matter: a jumping animal changes XZ.
//! - [`IdleLook`] — LOOK. Writes random `head_yaw_add`/`head_pitch` for a
//!   40–100 tick bout, then an idle pause (40–100 ticks, neutral head)
//!   during which `can_use` is false so `WatchClosest`/`Graze` can run.
//!   Never touches body yaw/velocity/position ("body still").
//! - [`Graze`] — LOOK, sheep only (factory flag). On grass, writes
//!   `head_pitch = 0.85` for a 40–100 tick eating bout; entry is gated by
//!   a ≥600 tick cooldown (candidate, spec §6.8). Completion is the
//!   grass→dirt hook *event definition* for the world layer:
//!   `completed_bouts` increments and `just_completed` latches (read via
//!   [`Graze::take_just_completed`] when the goal is held concretely).
//!   The goal itself cannot convert grass to dirt — `AiContext` carries
//!   no `BlockWorld` (spec §1.1) and `AnimalEvent` (§5) has no graze
//!   variant — so block mutation stays with the bridge/world layer
//!   (deferred, KD-noted), exactly like drops/particles in Wave 4.
//! - [`HopMove`] — MOVE, rabbit (Wave 5 §7.1): 20–60t crouch rest
//!   (vel 0; `can_use` false so LOOK goals run, `WanderLand` rest
//!   parity), then a hop bout: grounded ticks set `vel_y = 0.42` +
//!   horizontal `heading_velocity(speed)`; airborne ticks keep
//!   `heading_velocity(speed·0.35)` and leave `vel_y` to ordinary
//!   bridge gravity (no mover change). Heading re-picked per bout
//!   like `WanderLand`, with `ahead_blocked` turn-away on grounded
//!   hop ticks (bout clock does not advance while blocked) and the
//!   same stuck re-pick. Wave 6: `ahead_out_of_bounds` shares that
//!   grounded turn-away branch (airborne arcs stay committed).
//! - [`SquidSwim`] — MOVE, squid (Wave 5 §7.1): rng phases — rise
//!   10–30t (`vel_y=+0.08`, heading speed 0.06), sink 20–60t
//!   (`vel_y=−0.06`, speed 0.03); dry ⇒ unusable. No surface-seeking
//!   term (the ctx carries no depth and none is invented). Internal
//!   countdown only: in water the goal is always usable so no tick
//!   is ever skipped while phasing (unlike rest-window goals).
//! - [`AvoidPlayer`] — MOVE, wild ocelot (Wave 5 §7.1): player
//!   within 6.0 ⇒ flee, unless sneaking + holding a fish (approach
//!   exception).
//! - [`FollowOwner`] — MOVE, tamed wolf/ocelot (Wave 5 §7.1):
//!   follow the player past 2.5 blocks; blocked while sitting.
//!   (Horse-family tamed rows keep Tempt-driven following — no
//!   `FollowOwner` in their §7.2 row.)
//! - [`MateNear`] — MOVE|LOOK (Wave 5 §7.1): love>0 + bridge
//!   `mate_pos` ⇒ approach the partner.
//! - [`BatFlutter`] — MOVE|LOOK (Wave 5 §7.1): Hang/Fly state
//!   machine over `ceiling_dist`/`hanging`/`player_pos` (see the
//!   Wave-5 status note for the floor-clamp deviation).
//! - [`KillerBunnyAttack`] — MOVE|LOOK (Wave 5 R2 C2): killer-bunny
//!   melee at rabbit index 2; `can_use` iff `ctx.killer_bunny` and a
//!   bridge-set `ctx.target` is present, tick delegates unchanged to
//!   an inner [`AttackOnCollide`] (no RNG draws either way).
//! - [`PreyAttack`] — MOVE (Wave 6 §7.2, KD#28): wolf/ocelot prey
//!   melee wrapping an inner [`AttackOnCollide`] (same chase speed,
//!   ≤2.0 melee, 20t cooldown, `damage_dealt`) plus the stall
//!   tracker described in the Wave-6 status note. Zero RNG draws
//!   in `can_use` and `tick` on every path.
//!
//! # Clock contract
//!
//! Bout/rest/cooldown expiry is anchored on `ctx.tick_count`: the bridge
//! must pass a per-animal monotonically increasing tick (its age tick
//! counter satisfies this). Each cyclical goal *also* carries an internal
//! countdown advanced in `tick`, so direct-tick callers that freeze
//! `tick_count` still progress through phases; scheduler-driven callers
//! (the production path) expire phases by `tick_count`.

use mc189_java_math::JavaRandom;

use crate::animals::{AnimalKind, SpeciesParams};
use crate::entities::{
    dist, AiContext, AiScheduler, AttackOnCollide, FollowParent, Goal, Panic, Swim, Tempt,
    WatchClosest, MUTEX_LOOK, MUTEX_MOVE,
};

// ---------------------------------------------------------------------------
// Tempt food item ids (raw 1.8.9 ids; spec §1.4 — the registry items table
// is an empty stub, real table is Wave 39+ scope). Confidence HIGH per spec.
// ---------------------------------------------------------------------------

pub const ITEM_WHEAT: u16 = 296;
pub const ITEM_WHEAT_SEEDS: u16 = 295;
pub const ITEM_CARROT: u16 = 391;
pub const ITEM_POTATO: u16 = 392;
pub const ITEM_PUMPKIN_SEEDS: u16 = 361;
pub const ITEM_MELON_SEEDS: u16 = 362;

/// Pig tempt foods: carrot + potato. (Beetroot does not exist in 1.8.9 —
/// it arrived in 1.9 — so it is deliberately excluded.)
pub const PIG_TEMPT_FOODS: &[u16] = &[ITEM_CARROT, ITEM_POTATO];
pub const SHEEP_TEMPT_FOODS: &[u16] = &[ITEM_WHEAT];
pub const COW_TEMPT_FOODS: &[u16] = &[ITEM_WHEAT];
pub const CHICKEN_TEMPT_FOODS: &[u16] = &[ITEM_WHEAT_SEEDS, ITEM_PUMPKIN_SEEDS, ITEM_MELON_SEEDS];

/// Species tempt-food table. The four Wave-4 tables above mirror
/// their canonical `SpeciesParams` (pinned by test); Wave-5 kinds
/// read the canonical params directly — F8 single-home, no
/// duplicate per-kind tables for new species.
pub fn tempt_foods_for(kind: AnimalKind) -> &'static [u16] {
    match kind {
        AnimalKind::Pig => PIG_TEMPT_FOODS,
        AnimalKind::Sheep => SHEEP_TEMPT_FOODS,
        AnimalKind::Cow => COW_TEMPT_FOODS,
        AnimalKind::Chicken => CHICKEN_TEMPT_FOODS,
        _ => kind.params().tempt_foods,
    }
}

/// Tempt stop distance (spec §6.3). `Tempt::can_use` requires
/// `dist > stop_dist`, so a following animal comes to rest in
/// `(stop_dist - one_step, stop_dist]`.
pub const TEMPT_STOP_DIST: f32 = 2.0;
/// Factory tempt speed factor over species walk speed (F7 candidate ≈0.25).
pub const TEMPT_SPEED_FACTOR: f32 = 1.25;
/// `WatchClosest` range (spec §6.7).
pub const WATCH_RANGE: f32 = 6.0;
/// Sheep graze head pitch in radians, head down (spec §6.8).
pub const GRAZE_HEAD_PITCH: f32 = 0.85;
/// Minimum ticks between graze bout entries (spec §6.8 candidate ≥600).
pub const GRAZE_COOLDOWN_TICKS: u64 = 600;

// ---------------------------------------------------------------------------
// Small deterministic helpers (single rng draw shapes, no-rng fallbacks)
// ---------------------------------------------------------------------------

/// Inclusive `[lo, hi]` pick; `lo` when no rng is present in the ctx.
fn pick_range(rng: Option<&mut JavaRandom>, lo: u32, hi: u32) -> u32 {
    match rng {
        Some(r) => lo + (r.next_int_bound((hi - lo + 1) as i32) as u32),
        None => lo,
    }
}

fn norm360(deg: f32) -> f32 {
    let m = deg % 360.0;
    if m < 0.0 {
        m + 360.0
    } else {
        m
    }
}

fn pick_heading(rng: Option<&mut JavaRandom>, current_deg: f32) -> f32 {
    match rng {
        Some(r) => r.next_float() * 360.0,
        None => norm360(current_deg + 137.0),
    }
}

/// Re-pick a heading that differs from `current_deg` (up to 8 draws,
/// then the deterministic +137° fallback). Shared by `WanderLand`
/// and `HopMove` ("heading re-pick like WanderLand", Wave-5 §7.1) so
/// the two goals cannot drift apart.
fn repick_heading_value(rng: Option<&mut JavaRandom>, current_deg: f32) -> f32 {
    let mut rng = rng;
    for _ in 0..8 {
        let cand = pick_heading(rng.as_deref_mut(), current_deg);
        if (cand - current_deg).abs() > 1e-6 {
            return cand;
        }
    }
    norm360(current_deg + 137.0)
}

/// Horizontal velocity for `heading_deg` at `speed`, matching the existing
/// `Wander` convention (yaw 0 ⇒ +z south, yaw 90 ⇒ −x west).
fn heading_velocity(heading_deg: f32, speed: f64) -> [f64; 2] {
    let yaw = f64::from(heading_deg).to_radians();
    [-yaw.sin() * speed, yaw.cos() * speed]
}

fn dist_xz(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dz = a[2] - b[2];
    (dx * dx + dz * dz).sqrt()
}

// ---------------------------------------------------------------------------
// WanderLand (new, spec §6.5)
// ---------------------------------------------------------------------------

/// Land wander for passive animals: heading bouts on the ground, with
/// ahead-probe (water/solid edge) rejection, stuck re-picks, and rest
/// windows that let LOOK goals run under the single-goal scheduler.
#[derive(Debug, Clone, Copy)]
pub struct WanderLand {
    pub speed: f32,
    pub heading_deg: f32,
    /// Walking ticks left in the current bout.
    pub ticks_left: u32,
    /// True during the rest window between bouts.
    pub resting: bool,
    /// Internal rest countdown (advanced only when ticked directly).
    pub rest_ticks_left: u32,
    /// Absolute rest expiry on the ctx clock.
    pub rest_until_tick: u64,
    pub started: bool,
    stuck_ref_pos: [f64; 3],
    stuck_ref_tick: u64,
    stuck_armed: bool,
}

impl WanderLand {
    pub fn new(speed: f32) -> Self {
        Self {
            speed,
            heading_deg: 0.0,
            ticks_left: 0,
            resting: false,
            rest_ticks_left: 0,
            rest_until_tick: 0,
            started: false,
            stuck_ref_pos: [0.0; 3],
            stuck_ref_tick: 0,
            stuck_armed: false,
        }
    }

    fn is_resting(&self, ctx: &AiContext) -> bool {
        if !self.resting || self.rest_ticks_left == 0 {
            return false;
        }
        if self.rest_until_tick > 0 && ctx.tick_count >= self.rest_until_tick {
            return false;
        }
        true
    }

    fn update_stuck_ref(&mut self, ctx: &AiContext, armed: bool) {
        self.stuck_ref_pos = ctx.entity.pos;
        self.stuck_ref_tick = ctx.tick_count;
        self.stuck_armed = armed;
    }

    /// Commanded to move last tick, on the ground, and the bridge left us
    /// at the same XZ one tick later: the `collided_horizontally` case.
    fn stuck_triggered(&self, ctx: &AiContext) -> bool {
        self.stuck_armed
            && ctx.entity.on_ground
            && ctx.tick_count == self.stuck_ref_tick + 1
            && dist_xz(ctx.entity.pos, self.stuck_ref_pos) < 1e-9
    }

    fn repick_heading(&mut self, ctx: &mut AiContext) {
        self.heading_deg = repick_heading_value(ctx.rng.as_deref_mut(), self.heading_deg);
    }

    fn begin_bout(&mut self, ctx: &mut AiContext) {
        self.heading_deg = pick_heading(ctx.rng.as_deref_mut(), self.heading_deg);
        self.ticks_left = pick_range(ctx.rng.as_deref_mut(), 40, 120);
        self.started = true;
        self.resting = false;
        self.rest_ticks_left = 0;
        self.stuck_armed = false;
    }

    fn begin_rest(&mut self, ctx: &mut AiContext) {
        let dur = pick_range(ctx.rng.as_deref_mut(), 30, 70);
        self.resting = true;
        self.rest_ticks_left = dur;
        self.rest_until_tick = ctx.tick_count + u64::from(dur);
        self.stuck_armed = false;
        ctx.entity.vel[0] = 0.0;
        ctx.entity.vel[2] = 0.0;
    }
}

impl Goal for WanderLand {
    fn mutex(&self) -> u8 {
        MUTEX_MOVE
    }

    fn can_use(&mut self, ctx: &AiContext) -> bool {
        ctx.entity.on_ground && !ctx.in_water && !self.is_resting(ctx)
    }

    fn tick(&mut self, ctx: &mut AiContext) {
        // Rest window: scheduler normally never ticks us here (can_use is
        // false); a direct tick advances the internal countdown / clock.
        if self.resting {
            if self.rest_ticks_left > 0 {
                self.rest_ticks_left -= 1;
            }
            let expired = self.rest_ticks_left == 0
                || (self.rest_until_tick > 0 && ctx.tick_count >= self.rest_until_tick);
            if !expired {
                ctx.entity.vel[0] = 0.0;
                ctx.entity.vel[2] = 0.0;
                self.update_stuck_ref(ctx, false);
                return;
            }
            self.begin_bout(ctx);
        }
        if !self.started {
            self.begin_bout(ctx);
        }
        // Collided-with-something re-pick (see module docs).
        if self.stuck_triggered(ctx) {
            self.begin_bout(ctx);
        }
        // Water/solid edge ahead for the *current* yaw, or the
        // walk-bounds edge (`ahead_out_of_bounds`, Wave 6 §7.1 —
        // treated exactly like `ahead_blocked`, shared re-pick):
        // turn away and do not walk this tick. The bout clock does
        // not advance while blocked, so the (new) heading walk
        // resumes when the bridge probe clears on a later tick.
        // Draw discipline: the re-pick is this goal's existing
        // heading draw (`repick_heading_value`, `ctx.rng` when
        // present, deterministic +137° fallback otherwise) — the
        // out-of-bounds branch introduces no new draw shapes.
        if ctx.ahead_blocked || ctx.ahead_out_of_bounds {
            self.repick_heading(ctx);
            ctx.entity.yaw = self.heading_deg;
            ctx.entity.vel[0] = 0.0;
            ctx.entity.vel[2] = 0.0;
            self.update_stuck_ref(ctx, false);
            return;
        }
        let vel = heading_velocity(self.heading_deg, f64::from(self.speed));
        ctx.entity.vel[0] = vel[0];
        ctx.entity.vel[2] = vel[1];
        ctx.entity.yaw = self.heading_deg;
        self.update_stuck_ref(ctx, true);
        self.ticks_left = self.ticks_left.saturating_sub(1);
        if self.ticks_left == 0 {
            self.begin_rest(ctx);
        }
    }
}

// ---------------------------------------------------------------------------
// IdleLook (new, spec §6.6)
// ---------------------------------------------------------------------------

/// Head-wander while idle: random pose bouts with neutral idle pauses.
/// Writes only `ctx.head_yaw_add` / `ctx.head_pitch` (pose outputs read by
/// the I3 wrapper into `AnimalRenderState`); body yaw, velocity and
/// position are never touched.
#[derive(Debug, Default, Clone, Copy)]
pub struct IdleLook {
    /// Walking-look ticks left in the current bout.
    pub ticks_left: u32,
    pub idle_until_tick: u64,
    pub idle_ticks_left: u32,
    pub active: bool,
    pub started: bool,
    /// Mirrors of the last values written to the ctx (for concrete users).
    pub yaw_add: f32,
    pub pitch: f32,
}

impl IdleLook {
    pub fn new() -> Self {
        Self::default()
    }

    fn is_idle(&self, ctx: &AiContext) -> bool {
        self.started
            && !self.active
            && self.idle_ticks_left > 0
            && (ctx.tick_count == 0 || ctx.tick_count < self.idle_until_tick)
    }

    fn write(&self, ctx: &mut AiContext) {
        ctx.head_yaw_add = self.yaw_add;
        ctx.head_pitch = self.pitch;
    }

    fn begin_active(&mut self, ctx: &mut AiContext) {
        match ctx.rng.as_deref_mut() {
            Some(r) => {
                self.yaw_add = (r.next_float() * 2.0 - 1.0) * 0.9;
                self.pitch = (r.next_float() * 2.0 - 1.0) * 0.35;
            }
            None => {
                self.yaw_add = 0.6;
                self.pitch = 0.0;
            }
        }
        self.ticks_left = pick_range(ctx.rng.as_deref_mut(), 40, 100);
        self.active = true;
        self.started = true;
        self.idle_ticks_left = 0;
        self.write(ctx);
    }

    fn begin_idle(&mut self, ctx: &mut AiContext) {
        let dur = pick_range(ctx.rng.as_deref_mut(), 40, 100);
        self.active = false;
        self.idle_ticks_left = dur;
        self.idle_until_tick = ctx.tick_count + u64::from(dur);
        self.yaw_add = 0.0;
        self.pitch = 0.0;
        self.write(ctx);
    }
}

impl Goal for IdleLook {
    fn mutex(&self) -> u8 {
        MUTEX_LOOK
    }

    fn can_use(&mut self, ctx: &AiContext) -> bool {
        !self.is_idle(ctx)
    }

    fn tick(&mut self, ctx: &mut AiContext) {
        if !self.started {
            self.begin_active(ctx);
            return;
        }
        if !self.active {
            // Idle pause: scheduler normally does not tick us here.
            if self.idle_ticks_left > 0 {
                self.idle_ticks_left -= 1;
            }
            let expired = self.idle_ticks_left == 0
                || (self.idle_until_tick > 0 && ctx.tick_count >= self.idle_until_tick);
            if !expired {
                self.yaw_add = 0.0;
                self.pitch = 0.0;
                self.write(ctx);
                return;
            }
            self.begin_active(ctx);
            return;
        }
        self.write(ctx);
        self.ticks_left = self.ticks_left.saturating_sub(1);
        if self.ticks_left == 0 {
            self.begin_idle(ctx);
        }
    }
}

// ---------------------------------------------------------------------------
// Graze (new, spec §6.8 — sheep only, via the factory flag)
// ---------------------------------------------------------------------------

/// Sheep grazing: head down (`head_pitch = 0.85`) on grass for a
/// 40–100 tick bout, gated by a ≥600 tick re-entry cooldown. Bout
/// completion latches the grass→dirt hook (`just_completed` /
/// `completed_bouts`); block conversion itself belongs to the world
/// layer (see module docs). The animal bridge additionally reads a
/// completion signal off `ctx.arrows_fired` (incremented once per
/// completed bout — the `damage_dealt` side-channel precedent; no
/// animal scheduler row contains a shooter goal, so the counter is
/// otherwise untouched there) and queues the grass→dirt block
/// change for the caller to apply. A dedicated `AiContext` field
/// would be cleaner but lives in `entities.rs` (integrator follow-up).
#[derive(Debug, Default, Clone, Copy)]
pub struct Graze {
    pub active: bool,
    pub ticks_left: u32,
    pub next_eligible_tick: u64,
    pub cooldown_ticks_left: u32,
    pub completed_bouts: u32,
    pub just_completed: bool,
}

impl Graze {
    pub fn new() -> Self {
        Self::default()
    }

    fn eligible(&self, ctx: &AiContext) -> bool {
        ctx.tick_count >= self.next_eligible_tick || self.cooldown_ticks_left == 0
    }

    /// Consume the completion latch (hook-event read side).
    pub fn take_just_completed(&mut self) -> bool {
        let v = self.just_completed;
        self.just_completed = false;
        v
    }
}

impl Goal for Graze {
    fn mutex(&self) -> u8 {
        MUTEX_LOOK
    }

    fn can_use(&mut self, ctx: &AiContext) -> bool {
        ctx.standing_on_grass && !ctx.in_water && (self.active || self.eligible(ctx))
    }

    fn tick(&mut self, ctx: &mut AiContext) {
        if !ctx.standing_on_grass || ctx.in_water {
            // Never raise the head-down pitch off grass; abandon any bout
            // in progress without completion credit.
            self.active = false;
            self.ticks_left = 0;
            ctx.head_pitch = 0.0;
            return;
        }
        if !self.active {
            if !self.eligible(ctx) {
                // Scheduler never ticks us here; a direct tick burns the
                // internal cooldown so frozen-clock callers still progress.
                if self.cooldown_ticks_left > 0 {
                    self.cooldown_ticks_left -= 1;
                    if self.cooldown_ticks_left == 0 {
                        self.next_eligible_tick = ctx.tick_count;
                    }
                }
                return;
            }
            self.active = true;
            self.just_completed = false;
            self.ticks_left = pick_range(ctx.rng.as_deref_mut(), 40, 100);
        }
        ctx.head_pitch = GRAZE_HEAD_PITCH;
        ctx.head_yaw_add = 0.0;
        self.ticks_left = self.ticks_left.saturating_sub(1);
        if self.ticks_left == 0 {
            self.active = false;
            self.completed_bouts += 1;
            self.just_completed = true;
            // Bridge side-channel (see struct docs): the
            // `AnimalWorld` graze→dirt conversion reads this counter
            // after the scheduler tick. No RNG draw.
            ctx.arrows_fired += 1;
            self.cooldown_ticks_left = GRAZE_COOLDOWN_TICKS as u32;
            self.next_eligible_tick = ctx.tick_count + GRAZE_COOLDOWN_TICKS;
            ctx.head_pitch = 0.0;
        }
    }
}

// ---------------------------------------------------------------------------
// HopMove (Wave 5 §7.1 — rabbit hop locomotion)
// ---------------------------------------------------------------------------

/// Vertical velocity set on a grounded hop tick (spec §7.1 literal;
/// coincides with `player::JUMP_VELOCITY` today, but pinned here as
/// the goal-native value so a player-physics change cannot silently
/// retune rabbit hops).
pub const HOP_VEL_Y: f64 = 0.42;
/// Crouch-rest duration bounds between hop bouts (spec §7.1).
pub const HOP_CROUCH_MIN_TICKS: u32 = 20;
pub const HOP_CROUCH_MAX_TICKS: u32 = 60;
/// Hop-bout duration bounds (candidate — §7.1 pins only the crouch
/// window; a bout spans roughly one grounded hop plus its airborne
/// arc at these speeds).
pub const HOP_BOUT_MIN_TICKS: u32 = 10;
pub const HOP_BOUT_MAX_TICKS: u32 = 30;
/// Horizontal speed factor while airborne (spec §7.1 air drift).
pub const HOP_AIR_DRIFT_FACTOR: f64 = 0.35;

/// Rabbit hop locomotion: crouch rest windows alternate with hop
/// bouts. Grounded hop ticks launch (`vel_y = `[`HOP_VEL_Y`]) along
/// the bout heading at `speed`; airborne ticks only steer the
/// horizontal drift (`speed·0.35`) and never touch `vel_y` — the
/// bridge's ordinary dry gravity owns the arc.
#[derive(Debug, Clone, Copy)]
pub struct HopMove {
    pub speed: f32,
    pub heading_deg: f32,
    /// Hop ticks left in the current bout (0 while crouched).
    pub ticks_left: u32,
    /// True during the crouch-rest window between bouts.
    pub resting: bool,
    /// Internal crouch countdown (advanced only when ticked directly).
    pub rest_ticks_left: u32,
    /// Absolute crouch expiry on the ctx clock.
    pub rest_until_tick: u64,
    pub started: bool,
    stuck_ref_pos: [f64; 3],
    stuck_ref_tick: u64,
    stuck_armed: bool,
}

impl HopMove {
    pub fn new(speed: f32) -> Self {
        Self {
            speed,
            heading_deg: 0.0,
            ticks_left: 0,
            resting: false,
            rest_ticks_left: 0,
            rest_until_tick: 0,
            started: false,
            stuck_ref_pos: [0.0; 3],
            stuck_ref_tick: 0,
            stuck_armed: false,
        }
    }

    fn is_resting(&self, ctx: &AiContext) -> bool {
        if !self.resting || self.rest_ticks_left == 0 {
            return false;
        }
        if self.rest_until_tick > 0 && ctx.tick_count >= self.rest_until_tick {
            return false;
        }
        true
    }

    fn update_stuck_ref(&mut self, ctx: &AiContext, armed: bool) {
        self.stuck_ref_pos = ctx.entity.pos;
        self.stuck_ref_tick = ctx.tick_count;
        self.stuck_armed = armed;
    }

    /// Commanded to hop last tick, still on the ground this tick at
    /// the same XZ: the `WanderLand` stuck case (see its docs).
    fn stuck_triggered(&self, ctx: &AiContext) -> bool {
        self.stuck_armed
            && ctx.entity.on_ground
            && ctx.tick_count == self.stuck_ref_tick + 1
            && dist_xz(ctx.entity.pos, self.stuck_ref_pos) < 1e-9
    }

    fn repick_heading(&mut self, ctx: &mut AiContext) {
        self.heading_deg = repick_heading_value(ctx.rng.as_deref_mut(), self.heading_deg);
    }

    fn begin_hop_bout(&mut self, ctx: &mut AiContext) {
        self.heading_deg = pick_heading(ctx.rng.as_deref_mut(), self.heading_deg);
        self.ticks_left = pick_range(
            ctx.rng.as_deref_mut(),
            HOP_BOUT_MIN_TICKS,
            HOP_BOUT_MAX_TICKS,
        );
        self.started = true;
        self.resting = false;
        self.rest_ticks_left = 0;
        self.stuck_armed = false;
    }

    fn begin_crouch(&mut self, ctx: &mut AiContext) {
        let dur = pick_range(
            ctx.rng.as_deref_mut(),
            HOP_CROUCH_MIN_TICKS,
            HOP_CROUCH_MAX_TICKS,
        );
        self.resting = true;
        self.rest_ticks_left = dur;
        self.rest_until_tick = ctx.tick_count + u64::from(dur);
        self.ticks_left = 0;
        self.started = true;
        self.stuck_armed = false;
        ctx.entity.vel[0] = 0.0;
        ctx.entity.vel[2] = 0.0;
    }
}

impl Goal for HopMove {
    fn mutex(&self) -> u8 {
        MUTEX_MOVE
    }

    fn can_use(&mut self, ctx: &AiContext) -> bool {
        // Usable airborne as well as grounded (air drift must keep
        // running mid-arc); unusable in water and during crouch
        // rest (rest entries zero horizontal velocity, so LOOK
        // goals run while the rabbit sits still — WanderLand parity).
        !ctx.in_water && !self.is_resting(ctx)
    }

    fn tick(&mut self, ctx: &mut AiContext) {
        // Crouch window: the scheduler normally never ticks us here
        // (can_use is false); a direct tick advances the countdown.
        if self.resting {
            if self.rest_ticks_left > 0 {
                self.rest_ticks_left -= 1;
            }
            let expired = self.rest_ticks_left == 0
                || (self.rest_until_tick > 0 && ctx.tick_count >= self.rest_until_tick);
            if !expired {
                ctx.entity.vel[0] = 0.0;
                ctx.entity.vel[2] = 0.0;
                self.update_stuck_ref(ctx, false);
                return;
            }
            self.begin_hop_bout(ctx);
        }
        if !self.started {
            // First ever tick: the cycle starts crouched (§7.1 order).
            self.begin_crouch(ctx);
            return;
        }
        // Collided-with-something re-pick (WanderLand parity).
        if self.stuck_triggered(ctx) {
            self.repick_heading(ctx);
        }
        if ctx.entity.on_ground {
            // Water/solid edge ahead for the *current* yaw, or the
            // walk-bounds edge (`ahead_out_of_bounds`, Wave 6 §7.1 —
            // exactly like `ahead_blocked`, WanderLand parity): turn
            // away and do not hop this tick. The bout clock does not
            // advance while blocked; airborne ticks never consult
            // either probe — the arc is committed. Draw discipline:
            // the shared existing heading re-pick draws only.
            if ctx.ahead_blocked || ctx.ahead_out_of_bounds {
                self.repick_heading(ctx);
                ctx.entity.yaw = self.heading_deg;
                ctx.entity.vel[0] = 0.0;
                ctx.entity.vel[2] = 0.0;
                self.update_stuck_ref(ctx, false);
                return;
            }
            ctx.entity.vel[1] = HOP_VEL_Y;
            let vel = heading_velocity(self.heading_deg, f64::from(self.speed));
            ctx.entity.vel[0] = vel[0];
            ctx.entity.vel[2] = vel[1];
            ctx.entity.yaw = self.heading_deg;
            self.update_stuck_ref(ctx, true);
        } else {
            let vel = heading_velocity(
                self.heading_deg,
                f64::from(self.speed) * HOP_AIR_DRIFT_FACTOR,
            );
            ctx.entity.vel[0] = vel[0];
            ctx.entity.vel[2] = vel[1];
            ctx.entity.yaw = self.heading_deg;
            self.update_stuck_ref(ctx, false);
        }
        self.ticks_left = self.ticks_left.saturating_sub(1);
        if self.ticks_left == 0 {
            self.begin_crouch(ctx);
        }
    }
}

// ---------------------------------------------------------------------------
// SquidSwim (Wave 5 §7.1 — squid drift/swim cycles)
// ---------------------------------------------------------------------------

/// Rise-phase vertical velocity (spec §7.1). The bridge's post-move
/// liquid drag (`vy·0.8 − 0.02`) still applies on top, exactly like
/// the reused `Swim` stub's 0.12 (see module docs).
pub const SQUID_RISE_VEL_Y: f64 = 0.08;
/// Sink-phase vertical velocity (spec §7.1).
pub const SQUID_SINK_VEL_Y: f64 = -0.06;
/// Horizontal heading speed while rising (spec §7.1).
pub const SQUID_RISE_SPEED: f32 = 0.06;
/// Horizontal heading speed while sinking (spec §7.1).
pub const SQUID_SINK_SPEED: f32 = 0.03;
/// Rise-phase duration bounds (spec §7.1).
pub const SQUID_RISE_MIN_TICKS: u32 = 10;
pub const SQUID_RISE_MAX_TICKS: u32 = 30;
/// Sink-phase duration bounds (spec §7.1).
pub const SQUID_SINK_MIN_TICKS: u32 = 20;
pub const SQUID_SINK_MAX_TICKS: u32 = 60;

/// Squid swim cycle: alternating rng-timed rise/sink phases in
/// water, each with its own vertical velocity and heading speed.
/// Dry ⇒ unusable (ordinary gravity settles it). No
/// surface-seeking term — sink phases fire at any depth.
#[derive(Debug, Clone, Copy)]
pub struct SquidSwim {
    pub heading_deg: f32,
    /// Ticks left in the current phase.
    pub ticks_left: u32,
    /// True during the rise phase, false during sink.
    pub rising: bool,
    pub started: bool,
}

impl SquidSwim {
    pub fn new() -> Self {
        Self {
            heading_deg: 0.0,
            ticks_left: 0,
            rising: true,
            started: false,
        }
    }

    fn begin_phase(&mut self, ctx: &mut AiContext) {
        self.heading_deg = pick_heading(ctx.rng.as_deref_mut(), self.heading_deg);
        self.ticks_left = if self.rising {
            pick_range(
                ctx.rng.as_deref_mut(),
                SQUID_RISE_MIN_TICKS,
                SQUID_RISE_MAX_TICKS,
            )
        } else {
            pick_range(
                ctx.rng.as_deref_mut(),
                SQUID_SINK_MIN_TICKS,
                SQUID_SINK_MAX_TICKS,
            )
        };
        self.started = true;
    }
}

impl Default for SquidSwim {
    fn default() -> Self {
        Self::new()
    }
}

impl Goal for SquidSwim {
    fn mutex(&self) -> u8 {
        MUTEX_MOVE
    }

    fn can_use(&mut self, ctx: &AiContext) -> bool {
        ctx.in_water
    }

    fn tick(&mut self, ctx: &mut AiContext) {
        if !self.started {
            // First phase is always rise (§7.1 order).
            self.rising = true;
            self.begin_phase(ctx);
        } else if self.ticks_left == 0 {
            self.rising = !self.rising;
            self.begin_phase(ctx);
        }
        let (vel_y, speed) = if self.rising {
            (SQUID_RISE_VEL_Y, SQUID_RISE_SPEED)
        } else {
            (SQUID_SINK_VEL_Y, SQUID_SINK_SPEED)
        };
        ctx.entity.vel[1] = vel_y;
        let vel = heading_velocity(self.heading_deg, f64::from(speed));
        ctx.entity.vel[0] = vel[0];
        ctx.entity.vel[2] = vel[1];
        ctx.entity.yaw = self.heading_deg;
        self.ticks_left = self.ticks_left.saturating_sub(1);
    }
}

// ---------------------------------------------------------------------------
// AvoidPlayer (Wave 5 §7.1 — wild ocelot flee)
// ---------------------------------------------------------------------------

/// Player-flee trigger range in blocks (spec §7.1: usable iff the
/// player is strictly inside 6.0).
pub const AVOID_PLAYER_RANGE: f32 = 6.0;

/// Wild-ocelot player avoidance. Flees the player inside `range`
/// unless the player is sneaking while holding one of `fish` — the
/// sneak-approach exception that lets a player close in to tame.
/// The existing `AvoidEntity` cannot express this: its nearest
/// entity is any-species and never the player.
#[derive(Debug, Clone, Copy)]
pub struct AvoidPlayer {
    pub range: f32,
    pub flee_speed: f32,
    pub fish: &'static [u16],
}

impl AvoidPlayer {
    pub fn new(range: f32, flee_speed: f32, fish: &'static [u16]) -> Self {
        Self {
            range,
            flee_speed,
            fish,
        }
    }
}

impl Goal for AvoidPlayer {
    fn mutex(&self) -> u8 {
        MUTEX_MOVE
    }

    fn can_use(&mut self, ctx: &AiContext) -> bool {
        let Some(player) = ctx.player_pos else {
            return false;
        };
        if dist(ctx.entity.pos, player) >= f64::from(self.range) {
            return false;
        }
        let sneak_approach =
            ctx.player_sneaking && ctx.held_item.is_some_and(|item| self.fish.contains(&item));
        !sneak_approach
    }

    fn tick(&mut self, ctx: &mut AiContext) {
        if let Some(player) = ctx.player_pos {
            ctx.move_away_from(player, f64::from(self.flee_speed));
        }
    }
}

// ---------------------------------------------------------------------------
// FollowOwner (Wave 5 §7.1 — tamed wolf/ocelot follow)
// ---------------------------------------------------------------------------

/// Follow stops once the owner is within this distance (spec §7.1:
/// usable iff player distance > 2.5).
pub const FOLLOW_OWNER_STOP_DIST: f32 = 2.5;

/// Tamed-animal owner following. Sitting blocks the goal outright
/// (the bridge additionally skips the whole scheduler for sitting
/// animals, §6.1.3 — the goal-level gate keeps the behaviour pinned
/// for direct goal users). Long-range teleport is bridge-side
/// (§6.1.6), never this goal's job.
#[derive(Debug, Clone, Copy)]
pub struct FollowOwner {
    pub speed: f32,
    pub stop_dist: f32,
}

impl FollowOwner {
    pub fn new(speed: f32) -> Self {
        Self {
            speed,
            stop_dist: FOLLOW_OWNER_STOP_DIST,
        }
    }
}

impl Default for FollowOwner {
    fn default() -> Self {
        Self::new(0.3)
    }
}

impl Goal for FollowOwner {
    fn mutex(&self) -> u8 {
        MUTEX_MOVE
    }

    fn can_use(&mut self, ctx: &AiContext) -> bool {
        !ctx.sitting
            && ctx
                .player_pos
                .is_some_and(|p| dist(ctx.entity.pos, p) > f64::from(self.stop_dist))
    }

    fn tick(&mut self, ctx: &mut AiContext) {
        if let Some(player) = ctx.player_pos {
            ctx.move_towards(player, f64::from(self.speed));
        }
    }
}

// ---------------------------------------------------------------------------
// MateNear (Wave 5 §7.1 — love-mode partner approach)
// ---------------------------------------------------------------------------

/// Love-mode partner approach against the bridge-computed
/// `ctx.mate_pos` (nearest adult same-kind animal in love within
/// 8 blocks, §6.1.1). Replaces the any-species `entities::Mate` for
/// animals; that struct itself is untouched (hostiles/Wave 39).
#[derive(Debug, Clone, Copy)]
pub struct MateNear {
    pub speed: f32,
}

impl MateNear {
    pub fn new(speed: f32) -> Self {
        Self { speed }
    }
}

impl Default for MateNear {
    fn default() -> Self {
        // Parity with `entities::Mate`'s legacy approach speed;
        // the species factory always passes a species speed.
        Self { speed: 1.0 }
    }
}

impl Goal for MateNear {
    fn mutex(&self) -> u8 {
        MUTEX_MOVE | MUTEX_LOOK
    }

    fn can_use(&mut self, ctx: &AiContext) -> bool {
        ctx.love_ticks > 0 && ctx.mate_pos.is_some()
    }

    fn tick(&mut self, ctx: &mut AiContext) {
        if let Some(mate) = ctx.mate_pos {
            ctx.move_towards(mate, f64::from(self.speed));
        }
    }
}

// ---------------------------------------------------------------------------
// BatFlutter (Wave 5 §7.1 — roost/flight state machine)
// ---------------------------------------------------------------------------

/// Hang entry/stable ceiling distance: hang while a solid is
/// closer than this above the head (spec §7.1).
pub const BAT_HANG_CEILING_DIST: f32 = 2.0;
/// Closer ceiling required for a mid-flight re-hang (spec §7.1).
pub const BAT_HANG_CLOSE_CEILING_DIST: f32 = 1.2;
/// Player distance that provokes flight (spec §7.1: < 4.0).
pub const BAT_PROVOKE_DIST: f64 = 4.0;
/// Minimum ticks aloft before a re-hang is allowed (spec §7.1).
pub const BAT_MIN_FLIGHT_TICKS: u32 = 100;
/// Re-hang bout-timer bounds, re-rolled per eligibility window
/// (spec §7.1: 40–120t).
pub const BAT_BOUT_MIN_TICKS: u32 = 40;
pub const BAT_BOUT_MAX_TICKS: u32 = 120;
/// Horizontal flight speed (spec §7.1).
pub const BAT_FLY_SPEED: f32 = 0.18;
/// Heading turn per flight tick, degrees (0.06 rad, spec §7.1).
pub const BAT_TURN_DEG_PER_TICK: f32 = 3.4377468;
/// Vertical bob amplitude: `vel_y = sin(tick·0.3)·0.06` (spec §7.1).
pub const BAT_VEL_Y_AMPLITUDE: f64 = 0.06;
/// Required clearance below the ceiling while flying (spec §7.1:
/// `y ≤ ceiling − eff_h − 0.5`; with `ceiling_dist` measured from
/// the head top this caps `vel_y` at `ceiling_dist − 0.5`).
pub const BAT_CEILING_MARGIN: f32 = 0.5;
/// Bridge ceiling-probe cap: at/above this, "no ceiling found".
pub const BAT_CEILING_NONE: f32 = 16.0;

/// Bat roost/flight cycle. The bridge owns the physical hang snap
/// (`pos_y := ceiling_bottom − eff_height`, §6.1) and copies
/// `hanging` state ↔ ctx; this goal only flags `ctx.hanging` and
/// owns flight velocity. Floor side of the spec clamp has no ctx
/// probe (`ceiling_dist` only) — descent is bounded by bridge
/// floor collision; see module docs (integrator may add a
/// `floor_dist` probe later).
#[derive(Debug, Clone, Copy)]
pub struct BatFlutter {
    pub heading_deg: f32,
    /// Ticks flown since the last hang (≥100 gates re-hanging).
    pub flight_ticks: u32,
    /// Ticks until the next re-hang eligibility roll.
    pub bout_ticks_left: u32,
    /// True once any flight tick has run (a never-flown bat under a
    /// close ceiling hangs immediately, per the Hang usable rule).
    pub has_flown: bool,
}

impl BatFlutter {
    pub fn new() -> Self {
        Self {
            heading_deg: 0.0,
            flight_ticks: 0,
            bout_ticks_left: 0,
            has_flown: false,
        }
    }

    fn provoked(&self, ctx: &AiContext) -> bool {
        ctx.player_pos
            .is_some_and(|p| dist(ctx.entity.pos, p) < BAT_PROVOKE_DIST)
    }

    fn hangable(&self, ctx: &AiContext) -> bool {
        !self.provoked(ctx) && ctx.ceiling_dist < BAT_HANG_CEILING_DIST
    }
}

impl Default for BatFlutter {
    fn default() -> Self {
        Self::new()
    }
}

impl Goal for BatFlutter {
    fn mutex(&self) -> u8 {
        MUTEX_MOVE | MUTEX_LOOK
    }

    fn can_use(&mut self, ctx: &AiContext) -> bool {
        // A stably hanging bat yields the tick to LOOK goals
        // (WatchClosest): its velocity is already zeroed by the
        // hang-entry tick and the bridge snap holds it in place.
        !(ctx.hanging && self.hangable(ctx))
    }

    fn tick(&mut self, ctx: &mut AiContext) {
        // Stable hang (direct-tick callers land here; the scheduler
        // normally rests in can_use above).
        if ctx.hanging && self.hangable(ctx) {
            ctx.hanging = true;
            ctx.entity.vel = [0.0; 3];
            self.flight_ticks = 0;
            return;
        }
        ctx.hanging = false;
        // Hang entry: never-flown bats hang under any close
        // ceiling; flown bats may re-hang only after ≥100t aloft,
        // a very close ceiling, and an expired bout timer.
        let rehang_eligible = self.has_flown
            && self.flight_ticks >= BAT_MIN_FLIGHT_TICKS
            && ctx.ceiling_dist < BAT_HANG_CLOSE_CEILING_DIST
            && self.bout_ticks_left == 0;
        if self.hangable(ctx) && (!self.has_flown || rehang_eligible) {
            ctx.hanging = true;
            ctx.entity.vel = [0.0; 3];
            self.flight_ticks = 0;
            return;
        }
        // Flight.
        self.has_flown = true;
        self.flight_ticks = self.flight_ticks.saturating_add(1);
        if self.bout_ticks_left == 0 {
            self.bout_ticks_left = pick_range(
                ctx.rng.as_deref_mut(),
                BAT_BOUT_MIN_TICKS,
                BAT_BOUT_MAX_TICKS,
            );
        } else {
            self.bout_ticks_left -= 1;
        }
        let sign = match ctx.rng.as_deref_mut() {
            Some(rng) => {
                if rng.next_float() < 0.5 {
                    -1.0_f32
                } else {
                    1.0_f32
                }
            }
            None => {
                if ctx.tick_count % 2 == 0 {
                    1.0_f32
                } else {
                    -1.0_f32
                }
            }
        };
        self.heading_deg = norm360(self.heading_deg + sign * BAT_TURN_DEG_PER_TICK);
        let mut vel_y = (ctx.tick_count as f64 * 0.3).sin() * BAT_VEL_Y_AMPLITUDE;
        if ctx.ceiling_dist < BAT_CEILING_NONE {
            let max_up = f64::from(ctx.ceiling_dist - BAT_CEILING_MARGIN);
            if vel_y > max_up {
                vel_y = max_up;
            }
        }
        let vel = heading_velocity(self.heading_deg, f64::from(BAT_FLY_SPEED));
        ctx.entity.vel = [vel[0], vel_y, vel[1]];
        ctx.entity.yaw = self.heading_deg;
    }
}

// ---------------------------------------------------------------------------
// KillerBunnyAttack (Wave 5 R2 condition C2 — killer bunny melee)
// ---------------------------------------------------------------------------

/// Killer-bunny melee damage candidate (RECALL-LOW; `SpeciesParams`
/// carries no damage field — pinned here like
/// [`WOLF_ATTACK_DAMAGE`]/[`OCELOT_ATTACK_DAMAGE`], KD).
pub const KILLER_BUNNY_ATTACK_DAMAGE: f32 = 1.0;

/// Killer-bunny attack (R2 C2): the bridge sets `ctx.target` to the
/// player for a variant-7 + named rabbit (§6.1.2) and flags
/// `ctx.killer_bunny`; this goal is what acts on that target in the
/// rabbit scheduler. `can_use` gates on the flag first, then the
/// inner [`AttackOnCollide`]'s own target check; `tick` is pure
/// delegation to the inner goal (same ≤2.0 melee range, 20-tick
/// cooldown and `ctx.damage_dealt` accounting, bridge-applied per
/// §6.1.5). Neither `can_use` nor `tick` draws RNG — probing this
/// goal every tick for a normal (non-killer) rabbit is therefore
/// determinism-neutral. The approach speed is the shared
/// `attack_speed` factory candidate (walk × 1.25), same as the
/// wolf/ocelot prey rows.
#[derive(Debug, Clone, Copy)]
pub struct KillerBunnyAttack {
    pub inner: AttackOnCollide,
}

impl KillerBunnyAttack {
    pub fn new(speed: f32, damage: f32) -> Self {
        Self {
            inner: AttackOnCollide::new(speed, damage),
        }
    }
}

impl Default for KillerBunnyAttack {
    fn default() -> Self {
        // Rabbit attack_speed candidate (0.20 walk × 1.25); the
        // species factory always passes `attack_speed(p)` explicitly.
        Self::new(0.25, KILLER_BUNNY_ATTACK_DAMAGE)
    }
}

impl Goal for KillerBunnyAttack {
    fn mutex(&self) -> u8 {
        MUTEX_MOVE | MUTEX_LOOK
    }

    fn can_use(&mut self, ctx: &AiContext) -> bool {
        ctx.killer_bunny && self.inner.can_use(ctx)
    }

    fn tick(&mut self, ctx: &mut AiContext) {
        self.inner.tick(ctx);
    }
}

// ---------------------------------------------------------------------------
// PreyAttack (Wave 6 §7.2 — KD#28 ridge-stall timeout, wolf/ocelot prey)
// ---------------------------------------------------------------------------

/// Stall progress epsilon (blocks, spec §7.2): a tick counts as
/// progress iff the target distance fell by strictly more than
/// this versus the previous tick's distance.
pub const PREY_STALL_PROGRESS_EPSILON: f64 = 0.05;
/// Consecutive no-progress ticks tolerated before the stall
/// cooldown arms: the trigger is `since_progress > 200`, i.e. the
/// 201st consecutive non-progress tick (spec §7.2).
pub const PREY_STALL_LIMIT_TICKS: u32 = 200;
/// Stall cooldown length in ticks (spec §7.2: `cooldown_until =
/// tick + 100`); `can_use` is false throughout it.
pub const PREY_STALL_COOLDOWN_TICKS: u32 = 100;

/// Prey melee with a ridge-stall timeout (KD#28): wraps an inner
/// [`AttackOnCollide`] unchanged — chase at the factory attack
/// speed, melee at ≤2.0, 20-tick inner cooldown, damage into
/// `ctx.damage_dealt` (bridge-applied) — and adds the spec §7.2
/// stall tracker on top.
///
/// Tracker semantics (per ticked tick carrying a target, distance
/// measured pre-move against `ctx.target`): `dist < last_dist −
/// 0.05` ⇒ `since_progress = 0`, else `since_progress += 1`;
/// `last_dist` then updates to this tick's distance. The first
/// tick after construction starts from `last_dist = +∞`, so it
/// always counts as progress. When
/// `since_progress > 200` the goal arms the stall cooldown
/// (`cooldown_until_tick = tick_count + 100`, mirrored into
/// `cooldown_ticks_left` for frozen-clock direct tickers), resets
/// the tracker, zeroes horizontal velocity (`vel_y` stays
/// bridge-owned, WanderLand-parity), and does not delegate that
/// tick. While the cooldown runs `can_use` is false (the
/// scheduler falls through to the next goal) and a direct tick
/// only burns the internal countdown with horizontal velocity
/// zeroed — no chase, no damage. Expiry is by the ctx tick clock
/// (`tick_count >= cooldown_until_tick`); the internal countdown
/// alone expires it for direct-tick callers that freeze
/// `tick_count`. Losing the target resets the tracker (the
/// cooldown, if any, is unaffected) — but only for direct `tick`
/// callers: the production scheduler never ticks this goal
/// targetless, because `can_use` delegates to the inner goal's
/// target gate, so in production the tracker simply goes stale
/// while no target is carried and the next targeted tick is
/// judged against the last targeted distance. Progress is defined
/// solely by distance decrease, per spec: dealing damage does not
/// by itself reset the stall clock.
///
/// Draw discipline: **zero RNG draws** on every path — neither
/// `can_use` nor `tick` (including stall trigger and cooldown)
/// touches `ctx.rng`, so swapping this goal into the wolf/ocelot
/// rows at the plain [`AttackOnCollide`] indices is
/// determinism-neutral for every species.
#[derive(Debug, Clone, Copy)]
pub struct PreyAttack {
    pub inner: AttackOnCollide,
    /// Previous tick's target distance; `+∞` means "no baseline"
    /// (next tick counts as progress).
    pub last_dist: f64,
    /// Consecutive ticks without >[`PREY_STALL_PROGRESS_EPSILON`]
    /// distance decrease.
    pub since_progress: u32,
    /// Absolute stall-cooldown expiry on the ctx clock (0 = none).
    pub cooldown_until_tick: u64,
    /// Internal stall-cooldown countdown (advanced only when
    /// ticked directly during cooldown).
    pub cooldown_ticks_left: u32,
}

impl PreyAttack {
    pub fn new(speed: f32, damage: f32) -> Self {
        Self {
            inner: AttackOnCollide::new(speed, damage),
            last_dist: f64::INFINITY,
            since_progress: 0,
            cooldown_until_tick: 0,
            cooldown_ticks_left: 0,
        }
    }

    /// True while the stall cooldown suppresses the goal. Pure
    /// (no state mutation) so scheduler probing stays
    /// side-effect free: absolute-clock expiry wins over a stale
    /// internal countdown left by ticks that never ran.
    fn in_stall_cooldown(&self, ctx: &AiContext) -> bool {
        self.cooldown_ticks_left > 0
            && (self.cooldown_until_tick == 0 || ctx.tick_count < self.cooldown_until_tick)
    }

    fn clear_stall_cooldown(&mut self) {
        self.cooldown_until_tick = 0;
        self.cooldown_ticks_left = 0;
    }

    fn reset_tracker(&mut self) {
        self.last_dist = f64::INFINITY;
        self.since_progress = 0;
    }
}

impl Goal for PreyAttack {
    fn mutex(&self) -> u8 {
        // Delegated: the inner goal's MOVE bit, exactly like the
        // plain AttackOnCollide row this replaces.
        self.inner.mutex()
    }

    fn can_use(&mut self, ctx: &AiContext) -> bool {
        let cooling = self.in_stall_cooldown(ctx);
        !cooling && self.inner.can_use(ctx)
    }

    fn tick(&mut self, ctx: &mut AiContext) {
        if self.in_stall_cooldown(ctx) {
            // Direct-tick callers only: burn the internal
            // countdown (production callers never tick us here —
            // `can_use` is false). Frozen-clock expiry lands when
            // the countdown reaches zero.
            if self.cooldown_ticks_left > 0 {
                self.cooldown_ticks_left -= 1;
            }
            if self.cooldown_ticks_left > 0 {
                ctx.entity.vel[0] = 0.0;
                ctx.entity.vel[2] = 0.0;
                return;
            }
            self.clear_stall_cooldown();
        } else if self.cooldown_ticks_left > 0 || self.cooldown_until_tick > 0 {
            // Absolute-clock expiry reached with no direct
            // cooldown tick in between: clear and resume below.
            self.clear_stall_cooldown();
        }
        let Some(target) = ctx.target else {
            // No target: the chase is over — reset the tracker
            // (a resumed/new target starts from a +∞ baseline).
            self.reset_tracker();
            self.inner.tick(ctx);
            return;
        };
        let d = dist(ctx.entity.pos, target);
        if d < self.last_dist - PREY_STALL_PROGRESS_EPSILON {
            self.since_progress = 0;
        } else {
            self.since_progress = self.since_progress.saturating_add(1);
        }
        self.last_dist = d;
        if self.since_progress > PREY_STALL_LIMIT_TICKS {
            self.reset_tracker();
            self.cooldown_until_tick = ctx.tick_count + u64::from(PREY_STALL_COOLDOWN_TICKS);
            self.cooldown_ticks_left = PREY_STALL_COOLDOWN_TICKS;
            ctx.entity.vel[0] = 0.0;
            ctx.entity.vel[2] = 0.0;
            return;
        }
        self.inner.tick(ctx);
    }
}

// ---------------------------------------------------------------------------
// Species scheduler factory (spec §6)
// ---------------------------------------------------------------------------

/// One `Tempt` per food at the factory approach speed
/// (`walk_speed * TEMPT_SPEED_FACTOR`, stop distance
/// [`TEMPT_STOP_DIST`]) — the shared §7.2 "Tempt×n" row segment.
fn add_tempt_goals(sched: &mut AiScheduler, walk_speed: f32, tempt_foods: &[u16]) {
    for &food in tempt_foods {
        let mut tempt = Tempt::new(food, TEMPT_STOP_DIST);
        tempt.speed = walk_speed * TEMPT_SPEED_FACTOR;
        sched.add_goal(Box::new(tempt));
    }
}

/// Approach/follow speed candidate shared by `MateNear` and
/// `FollowOwner` rows: `walk_speed * TEMPT_SPEED_FACTOR` (the
/// existing Tempt approach factor, F7 candidate).
fn approach_speed(walk_speed: f32) -> f32 {
    walk_speed * TEMPT_SPEED_FACTOR
}

/// Build the default land-herbivore scheduler from primitive
/// species values (see [`species_scheduler`] for the per-kind
/// entry point).
///
/// Priority order (index 0 first, Wave-5 §7.2 Pig/Sheep/Cow/Chicken
/// row): `Swim`, `Panic`, `MateNear`, one `Tempt` per food,
/// `FollowParent`, `WanderLand`, `IdleLook`, `WatchClosest{6.0}`,
/// then `Graze` iff `graze_enabled`.
pub fn build_scheduler(
    walk_speed: f32,
    panic_speed: f32,
    tempt_foods: &[u16],
    graze_enabled: bool,
) -> AiScheduler {
    let mut sched = AiScheduler::new();
    sched.add_goal(Box::new(Swim));
    sched.add_goal(Box::new(Panic::new(panic_speed)));
    sched.add_goal(Box::new(MateNear::new(approach_speed(walk_speed))));
    add_tempt_goals(&mut sched, walk_speed, tempt_foods);
    sched.add_goal(Box::new(FollowParent));
    sched.add_goal(Box::new(WanderLand::new(walk_speed)));
    sched.add_goal(Box::new(IdleLook::new()));
    sched.add_goal(Box::new(WatchClosest::new(WATCH_RANGE)));
    if graze_enabled {
        sched.add_goal(Box::new(Graze::new()));
    }
    sched
}

/// Wolf melee damage candidate (RECALL-LOW; `SpeciesParams` carries
/// no damage field — pinned here as our deterministic rule, KD).
pub const WOLF_ATTACK_DAMAGE: f32 = 4.0;
/// Ocelot melee damage candidate (RECALL-LOW, same note as wolf).
pub const OCELOT_ATTACK_DAMAGE: f32 = 3.0;

/// Attack approach speed candidate for prey rows:
/// `walk_speed * TEMPT_SPEED_FACTOR` (same F7 factor as Tempt).
fn attack_speed(p: &SpeciesParams) -> f32 {
    approach_speed(p.walk_speed)
}

/// Rabbit row (§7.2 as amended by R2 C2): `Swim, Panic,
/// KillerBunnyAttack, MateNear, Tempt×n, FollowParent, HopMove,
/// IdleLook, WatchClosest, Graze` (12 goals for the 3-food rabbit).
/// The attack goal is inert unless the bridge flags a variant-7 +
/// named killer bunny with a player target (§6.1.2).
fn rabbit_scheduler(p: &SpeciesParams) -> AiScheduler {
    let mut sched = AiScheduler::new();
    sched.add_goal(Box::new(Swim));
    sched.add_goal(Box::new(Panic::new(p.panic_speed)));
    sched.add_goal(Box::new(KillerBunnyAttack::new(
        attack_speed(p),
        KILLER_BUNNY_ATTACK_DAMAGE,
    )));
    sched.add_goal(Box::new(MateNear::new(approach_speed(p.walk_speed))));
    add_tempt_goals(&mut sched, p.walk_speed, p.tempt_foods);
    sched.add_goal(Box::new(FollowParent));
    sched.add_goal(Box::new(HopMove::new(p.walk_speed)));
    sched.add_goal(Box::new(IdleLook::new()));
    sched.add_goal(Box::new(WatchClosest::new(WATCH_RANGE)));
    sched.add_goal(Box::new(Graze::new()));
    sched
}

/// §7.2 Horse-family row: `Swim, Panic, MateNear (horse/donkey
/// only), Tempt×n, FollowParent, WanderLand, IdleLook,
/// WatchClosest, Graze`. Mule is sterile and the undeads never
/// breed, so only Horse/Donkey get `MateNear`; skeleton/zombie
/// carry no tempt foods (empty in params), yielding zero Tempts.
fn horse_family_scheduler(p: &SpeciesParams) -> AiScheduler {
    let mut sched = AiScheduler::new();
    sched.add_goal(Box::new(Swim));
    sched.add_goal(Box::new(Panic::new(p.panic_speed)));
    if matches!(p.kind, AnimalKind::Horse | AnimalKind::Donkey) {
        sched.add_goal(Box::new(MateNear::new(approach_speed(p.walk_speed))));
    }
    add_tempt_goals(&mut sched, p.walk_speed, p.tempt_foods);
    sched.add_goal(Box::new(FollowParent));
    sched.add_goal(Box::new(WanderLand::new(p.walk_speed)));
    sched.add_goal(Box::new(IdleLook::new()));
    sched.add_goal(Box::new(WatchClosest::new(WATCH_RANGE)));
    sched.add_goal(Box::new(Graze::new()));
    sched
}

/// §7.2 wild-ocelot row (Wave 6 §7.2): `Swim, AvoidPlayer, Panic,
/// Tempt×2, PreyAttack, WanderLand, IdleLook, WatchClosest`. The
/// `AvoidPlayer` fish list is the species tempt table (raw fish /
/// raw salmon); its flee speed is the species panic speed
/// candidate. `PreyAttack` (KD#28) sits at the plain
/// `AttackOnCollide` index 5 — same slot, same count.
fn ocelot_wild_scheduler(p: &SpeciesParams) -> AiScheduler {
    let mut sched = AiScheduler::new();
    sched.add_goal(Box::new(Swim));
    sched.add_goal(Box::new(AvoidPlayer::new(
        AVOID_PLAYER_RANGE,
        p.panic_speed,
        p.tempt_foods,
    )));
    sched.add_goal(Box::new(Panic::new(p.panic_speed)));
    add_tempt_goals(&mut sched, p.walk_speed, p.tempt_foods);
    sched.add_goal(Box::new(PreyAttack::new(
        attack_speed(p),
        OCELOT_ATTACK_DAMAGE,
    )));
    sched.add_goal(Box::new(WanderLand::new(p.walk_speed)));
    sched.add_goal(Box::new(IdleLook::new()));
    sched.add_goal(Box::new(WatchClosest::new(WATCH_RANGE)));
    sched
}

/// §7.2 tamed-wolf row (Wave 6 §7.2): `Swim, PreyAttack,
/// FollowOwner, WanderLand, IdleLook, WatchClosest` — the
/// KD#28 stall-timeout goal at the plain `AttackOnCollide`
/// index 1.
fn wolf_tamed_scheduler(p: &SpeciesParams) -> AiScheduler {
    let mut sched = AiScheduler::new();
    sched.add_goal(Box::new(Swim));
    sched.add_goal(Box::new(PreyAttack::new(
        attack_speed(p),
        WOLF_ATTACK_DAMAGE,
    )));
    sched.add_goal(Box::new(FollowOwner::new(approach_speed(p.walk_speed))));
    sched.add_goal(Box::new(WanderLand::new(p.walk_speed)));
    sched.add_goal(Box::new(IdleLook::new()));
    sched.add_goal(Box::new(WatchClosest::new(WATCH_RANGE)));
    sched
}

/// §7.2 tamed-ocelot (cat) row (Wave 6 §7.2): `Swim, PreyAttack,
/// FollowOwner, MateNear, Tempt×2, WanderLand, IdleLook,
/// WatchClosest` — `PreyAttack` at the plain `AttackOnCollide`
/// index 1.
fn ocelot_tamed_scheduler(p: &SpeciesParams) -> AiScheduler {
    let mut sched = AiScheduler::new();
    sched.add_goal(Box::new(Swim));
    sched.add_goal(Box::new(PreyAttack::new(
        attack_speed(p),
        OCELOT_ATTACK_DAMAGE,
    )));
    sched.add_goal(Box::new(FollowOwner::new(approach_speed(p.walk_speed))));
    sched.add_goal(Box::new(MateNear::new(approach_speed(p.walk_speed))));
    add_tempt_goals(&mut sched, p.walk_speed, p.tempt_foods);
    sched.add_goal(Box::new(WanderLand::new(p.walk_speed)));
    sched.add_goal(Box::new(IdleLook::new()));
    sched.add_goal(Box::new(WatchClosest::new(WATCH_RANGE)));
    sched
}

/// Wave-5 §7.2 wild factory: priority order and speeds straight
/// from the species params, one row per kind (index 0 first):
///
/// | Kind(s) | Scheduler |
/// |---|---|
/// | Pig/Sheep/Cow/Chicken/Mooshroom | Swim, Panic, MateNear, Tempt×n, FollowParent, WanderLand, IdleLook, WatchClosest{6}, Graze (sheep only; Mooshroom = cow row exactly, Wave 6 §7.2) |
/// | Rabbit | Swim, Panic, KillerBunnyAttack (R2 C2, index 2), MateNear, Tempt×3, FollowParent, HopMove, IdleLook, WatchClosest, Graze |
/// | Horse/Donkey/Mule/Skeleton/Zombie | Swim, Panic, MateNear (horse/donkey), Tempt×n, FollowParent, WanderLand, IdleLook, WatchClosest, Graze |
/// | Wolf (wild) | Swim, PreyAttack, WanderLand, IdleLook, WatchClosest |
/// | Ocelot (wild) | Swim, AvoidPlayer, Panic, Tempt×2, PreyAttack, WanderLand, IdleLook, WatchClosest |
/// | Squid | SquidSwim, WatchClosest{6} |
/// | Bat | BatFlutter, WatchClosest{6} |
///
/// Tamed wolf/ocelot rows live in [`tamed_scheduler`]; the bridge
/// installs that table on tame (§6.3), this factory always returns
/// the wild row.
pub fn species_scheduler(p: &SpeciesParams) -> AiScheduler {
    match p.kind {
        AnimalKind::Pig
        | AnimalKind::Sheep
        | AnimalKind::Cow
        | AnimalKind::Mooshroom
        | AnimalKind::Chicken => build_scheduler(
            p.walk_speed,
            p.panic_speed,
            p.tempt_foods,
            p.kind == AnimalKind::Sheep,
        ),
        AnimalKind::Rabbit => rabbit_scheduler(p),
        AnimalKind::Horse
        | AnimalKind::Donkey
        | AnimalKind::Mule
        | AnimalKind::SkeletonHorse
        | AnimalKind::ZombieHorse => horse_family_scheduler(p),
        AnimalKind::Wolf => wolf_wild_scheduler(p.walk_speed, attack_speed(p), WOLF_ATTACK_DAMAGE),
        AnimalKind::Ocelot => ocelot_wild_scheduler(p),
        AnimalKind::Squid => squid_scheduler(),
        AnimalKind::Bat => bat_scheduler(),
    }
}

/// Convenience for callers holding only the kind, on the default
/// land-herbivore row ([`build_scheduler`], sheep graze flag).
/// Wave-5 kinds with their own rows (rabbit, horse family, wolf,
/// ocelot, squid, bat) must use [`species_scheduler`] instead;
/// speeds must still be supplied.
pub fn scheduler_for_kind(kind: AnimalKind, walk_speed: f32, panic_speed: f32) -> AiScheduler {
    build_scheduler(
        walk_speed,
        panic_speed,
        tempt_foods_for(kind),
        kind == AnimalKind::Sheep,
    )
}

/// Wave-5 §7.2 squid row: `SquidSwim`, `WatchClosest{6}`.
///
/// No per-species speeds are needed — the squid's phase velocities
/// are spec constants on [`SquidSwim`] — so [`species_scheduler`]
/// delegates here for `AnimalKind::Squid`.
pub fn squid_scheduler() -> AiScheduler {
    let mut sched = AiScheduler::new();
    sched.add_goal(Box::new(SquidSwim::new()));
    sched.add_goal(Box::new(WatchClosest::new(WATCH_RANGE)));
    sched
}

/// Wave-5 §7.2 wild-wolf row (Wave 6 §7.2): `Swim`, `PreyAttack`
/// (prey / attacker), `WanderLand`, `IdleLook`, `WatchClosest{6}`.
///
/// Prey wiring keys off `ctx.target`, which the Wave-5 bridge
/// sets to the nearest prey (≤ aggro range) or the attacker of a
/// hurt tamed wolf (§6.1.2); damage application is bridge-side
/// (§6.1.5). Wave 6 swaps the row's plain `AttackOnCollide` for
/// [`PreyAttack`] at the same index 1 (same count, zero extra
/// RNG draws): the inner `AttackOnCollide` in `entities.rs` stays
/// verbatim for hostiles/killer-bunny, and `PreyAttack` adds only
/// the deterministic KD#28 stall tracker around it.
/// `LeapAtTarget` is deliberately absent — no §7.2 row contains
/// it. Speeds/damage are caller-supplied (future `WOLF_PARAMS`)
/// so this factory invents no numbers; note there is no
/// `Panic`/`Tempt`/`FollowParent` in the wild row.
pub fn wolf_wild_scheduler(walk_speed: f32, attack_speed: f32, attack_damage: f32) -> AiScheduler {
    let mut sched = AiScheduler::new();
    sched.add_goal(Box::new(Swim));
    sched.add_goal(Box::new(PreyAttack::new(attack_speed, attack_damage)));
    sched.add_goal(Box::new(WanderLand::new(walk_speed)));
    sched.add_goal(Box::new(IdleLook::new()));
    sched.add_goal(Box::new(WatchClosest::new(WATCH_RANGE)));
    sched
}

/// Wave-5 §7.2 bat row: `BatFlutter`, `WatchClosest{6}`.
/// [`species_scheduler`] delegates here for `AnimalKind::Bat`.
pub fn bat_scheduler() -> AiScheduler {
    let mut sched = AiScheduler::new();
    sched.add_goal(Box::new(BatFlutter::new()));
    sched.add_goal(Box::new(WatchClosest::new(WATCH_RANGE)));
    sched
}

/// Wave-5 §7.2 tamed factory (wolf/ocelot rows), installed by the
/// bridge on tame (§6.3) in place of the wild [`species_scheduler`]
/// row — the wild-vs-tamed swap mechanism: this file returns both
/// tables, the bridge picks.
///
/// - Wolf tamed: `Swim, PreyAttack, FollowOwner, WanderLand,
///   IdleLook, WatchClosest`.
/// - Ocelot tamed: `Swim, PreyAttack, FollowOwner, MateNear,
///   Tempt×2, WanderLand, IdleLook, WatchClosest`.
///
/// Any other kind falls back to its wild row (no tame swap applies;
/// horse-family taming per §9.3 keeps the wild row).
pub fn tamed_scheduler(p: &SpeciesParams) -> AiScheduler {
    match p.kind {
        AnimalKind::Wolf => wolf_tamed_scheduler(p),
        AnimalKind::Ocelot => ocelot_tamed_scheduler(p),
        _ => species_scheduler(p),
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::Entity;
    use crate::player::{GRAVITY_DRAG, GRAVITY_PER_TICK};

    const WALK: f32 = 0.21;
    const PANIC_SPEED: f32 = 0.35;

    fn params(kind: AnimalKind) -> SpeciesParams {
        // Canonical I3 consts (PIG_PARAMS etc. via AnimalKind::params).
        *kind.params()
    }

    fn grounded_entity() -> Entity {
        let mut e = Entity::mob(1, 92, [0.0, 64.0, 0.0]);
        e.on_ground = true;
        e
    }

    fn step_pos(e: &mut Entity) {
        e.pos[0] += e.vel[0];
        e.pos[2] += e.vel[2];
    }

    fn approx(a: f64, b: f64, eps: f64) -> bool {
        (a - b).abs() <= eps
    }

    fn vel_xz_mag(e: &Entity) -> f64 {
        (e.vel[0] * e.vel[0] + e.vel[2] * e.vel[2]).sqrt()
    }

    #[test]
    fn tempt_food_tables_match_spec() {
        assert_eq!(COW_TEMPT_FOODS, &[296]);
        assert_eq!(SHEEP_TEMPT_FOODS, &[296]);
        assert_eq!(PIG_TEMPT_FOODS, &[391, 392]); // carrot, potato (no beetroot in 1.8.9)
        assert_eq!(CHICKEN_TEMPT_FOODS, &[295, 361, 362]);
        assert_eq!(tempt_foods_for(AnimalKind::Pig), PIG_TEMPT_FOODS);
        assert_eq!(tempt_foods_for(AnimalKind::Sheep), SHEEP_TEMPT_FOODS);
        assert_eq!(tempt_foods_for(AnimalKind::Cow), COW_TEMPT_FOODS);
        assert_eq!(tempt_foods_for(AnimalKind::Chicken), CHICKEN_TEMPT_FOODS);
        // Tables must match the canonical SpeciesParams the factory reads.
        for kind in AnimalKind::all() {
            assert_eq!(
                kind.params().tempt_foods,
                tempt_foods_for(kind),
                "params/table drift for {kind:?}"
            );
        }
    }

    #[test]
    fn scheduler_goal_counts_per_species() {
        // Wave-5 §7.2 W4 row: Swim, Panic, MateNear, Tempt*n,
        // FollowParent, WanderLand, IdleLook, WatchClosest = 7 + n;
        // sheep adds Graze.
        assert_eq!(species_scheduler(&params(AnimalKind::Cow)).goals.len(), 8);
        assert_eq!(
            species_scheduler(&params(AnimalKind::Sheep)).goals.len(),
            9 // 1 food + Graze last
        );
        assert_eq!(species_scheduler(&params(AnimalKind::Pig)).goals.len(), 9);
        assert_eq!(
            species_scheduler(&params(AnimalKind::Chicken)).goals.len(),
            10
        );
        assert_eq!(
            build_scheduler(WALK, PANIC_SPEED, COW_TEMPT_FOODS, true)
                .goals
                .len(),
            9
        );
        assert_eq!(
            scheduler_for_kind(AnimalKind::Sheep, WALK, PANIC_SPEED)
                .goals
                .len(),
            9
        );
    }

    /// One scheduler tick on a fresh ctx; returns (running index, vel).
    fn sched_tick(
        sched: &mut AiScheduler,
        e: &mut Entity,
        rng: &mut JavaRandom,
        setup: impl Fn(&mut AiContext),
    ) -> (Option<usize>, [f64; 3]) {
        let mut ctx = AiContext::with_rng(e, rng);
        setup(&mut ctx);
        let idx = sched.tick(&mut ctx);
        let vel = ctx.entity.vel;
        (idx, vel)
    }

    #[test]
    fn scheduler_priority_swim_beats_panic_tempt_wander() {
        let mut sched = species_scheduler(&params(AnimalKind::Cow));
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(42);
        let (idx, vel) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.in_water = true;
            ctx.hurt_recently = true;
            ctx.attacker_pos = Some([5.0, 64.0, 0.0]);
            ctx.held_item = Some(ITEM_WHEAT);
            ctx.target = Some([10.0, 64.0, 0.0]);
        });
        assert_eq!(idx, Some(0)); // Swim
        assert!(
            approx(vel[1], 0.12, 1e-12),
            "Swim stub pinned, vel_y={}",
            vel[1]
        );
    }

    #[test]
    fn scheduler_priority_panic_beats_tempt_and_wander() {
        let mut sched = species_scheduler(&params(AnimalKind::Cow));
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(42);
        let (idx, vel) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.hurt_recently = true;
            ctx.attacker_pos = Some([5.0, 64.0, 0.0]);
            ctx.held_item = Some(ITEM_WHEAT);
            ctx.target = Some([-10.0, 64.0, 0.0]);
        });
        assert_eq!(idx, Some(1)); // Panic
        assert!(vel[0] < 0.0, "flees attacker at +x, vel={vel:?}");
        let expect = f64::from(params(AnimalKind::Cow).panic_speed);
        assert!(
            approx(vel[0].abs(), expect, 1e-9),
            "panic speed from params"
        );
    }

    #[test]
    fn scheduler_priority_tempt_beats_followparent_and_wander() {
        let mut sched = species_scheduler(&params(AnimalKind::Cow));
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(42);
        let (idx, vel) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.is_baby = true;
            ctx.parent_pos = Some([0.0, 64.0, -20.0]);
            ctx.held_item = Some(ITEM_WHEAT);
            ctx.target = Some([10.0, 64.0, 0.0]);
        });
        assert_eq!(idx, Some(3)); // Tempt (cow: Swim0 Panic1 MateNear2 Tempt3)
        assert!(vel[0] > 0.0, "moves toward holder at +x, vel={vel:?}");
        let expect = f64::from(params(AnimalKind::Cow).walk_speed * TEMPT_SPEED_FACTOR);
        assert!(approx(vel[0], expect, 1e-9), "tempt speed factory wiring");
    }

    #[test]
    fn scheduler_priority_followparent_beats_wander_for_baby() {
        let mut sched = species_scheduler(&params(AnimalKind::Cow));
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(42);
        let (idx, vel) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.is_baby = true;
            ctx.parent_pos = Some([0.0, 64.0, -20.0]);
        });
        assert_eq!(idx, Some(4)); // FollowParent (after MateNear insertion)
        assert!(vel[2] < 0.0, "trails parent at -z, vel={vel:?}");
    }

    #[test]
    fn scheduler_priority_wanderland_when_idle() {
        let mut sched = species_scheduler(&params(AnimalKind::Cow));
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(42);
        let (idx, vel) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.tick_count = 0;
        });
        assert_eq!(idx, Some(5)); // WanderLand (cow, after MateNear insertion)
        let mag = (vel[0] * vel[0] + vel[2] * vel[2]).sqrt();
        let expect = f64::from(params(AnimalKind::Cow).walk_speed);
        assert!(approx(mag, expect, 1e-9), "wander at walk speed");
    }

    #[test]
    fn scheduler_pig_tempt_carrot_and_potato_wheat_control() {
        // Pig indices: Swim0 Panic1 MateNear2 Tempt(carrot)3
        // Tempt(potato)4 FollowParent5 WanderLand6 ...
        for (item, expect_idx) in [(ITEM_CARROT, Some(3)), (ITEM_POTATO, Some(4))] {
            let mut sched = species_scheduler(&params(AnimalKind::Pig));
            let mut e = grounded_entity();
            let mut rng = JavaRandom::new(42);
            let (idx, _) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
                ctx.held_item = Some(item);
                ctx.target = Some([10.0, 64.0, 0.0]);
            });
            assert_eq!(idx, expect_idx, "pig item {item}");
        }
        // Wrong-item control: wheat does not tempt a pig.
        let mut sched = species_scheduler(&params(AnimalKind::Pig));
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(42);
        let (idx, _) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.held_item = Some(ITEM_WHEAT);
            ctx.target = Some([10.0, 64.0, 0.0]);
        });
        assert_eq!(idx, Some(6)); // falls through to WanderLand
    }

    #[test]
    fn scheduler_chicken_tempt_each_seed() {
        // Chicken indices: Tempt at 3 (295), 4 (361), 5 (362).
        for (item, expect_idx) in [
            (ITEM_WHEAT_SEEDS, Some(3)),
            (ITEM_PUMPKIN_SEEDS, Some(4)),
            (ITEM_MELON_SEEDS, Some(5)),
        ] {
            let mut sched = species_scheduler(&params(AnimalKind::Chicken));
            let mut e = grounded_entity();
            let mut rng = JavaRandom::new(42);
            let (idx, _) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
                ctx.held_item = Some(item);
                ctx.target = Some([10.0, 64.0, 0.0]);
            });
            assert_eq!(idx, expect_idx, "chicken item {item}");
        }
    }

    #[test]
    fn panic_expires_when_hurt_flag_clears() {
        // Bridge expiry model: hurt_recently drops when panic_ticks hits 0;
        // the scheduler then falls back from Panic to WanderLand.
        let mut sched = species_scheduler(&params(AnimalKind::Cow));
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(42);
        let (idx, _) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.hurt_recently = true;
            ctx.attacker_pos = Some([5.0, 64.0, 0.0]);
            ctx.tick_count = 10;
        });
        assert_eq!(idx, Some(1));
        e.vel = [0.0; 3];
        let (idx, _) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.hurt_recently = false;
            ctx.attacker_pos = None;
            ctx.tick_count = 41; // panic window (30 ticks from t=10) elapsed
        });
        assert_eq!(idx, Some(5)); // WanderLand again
    }

    #[test]
    fn wanderland_never_walks_into_blocked_ahead() {
        let mut e = grounded_entity();
        e.yaw = 10.0;
        let mut rng = JavaRandom::new(42);
        let mut goal = WanderLand::new(WALK);
        let mut ctx = AiContext::with_rng(&mut e, &mut rng);
        ctx.ahead_blocked = true;
        ctx.tick_count = 0;
        assert!(goal.can_use(&ctx));
        for t in 0..5u64 {
            ctx.tick_count = t;
            ctx.ahead_blocked = true;
            goal.tick(&mut ctx);
            assert!(
                approx(ctx.entity.vel[0], 0.0, 1e-12) && approx(ctx.entity.vel[2], 0.0, 1e-12),
                "blocked tick {t} must not walk, vel={:?}",
                ctx.entity.vel
            );
            assert!(
                (ctx.entity.yaw - 10.0).abs() > 1e-6,
                "blocked tick {t} must turn away from initial yaw 10, yaw={}",
                ctx.entity.yaw
            );
            assert!(approx(
                f64::from(ctx.entity.yaw),
                f64::from(goal.heading_deg),
                1e-6
            ));
        }
        // Probe clears: walk resumes along the (repicked) heading.
        ctx.tick_count = 5;
        ctx.ahead_blocked = false;
        goal.tick(&mut ctx);
        let mag = vel_xz_mag(ctx.entity);
        assert!(approx(mag, f64::from(WALK), 1e-9), "resumes at walk speed");
        let expect = heading_velocity(goal.heading_deg, f64::from(WALK));
        assert!(approx(ctx.entity.vel[0], expect[0], 1e-9));
        assert!(approx(ctx.entity.vel[2], expect[1], 1e-9));
    }

    #[test]
    fn wanderland_can_use_ground_dry_and_not_resting() {
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(1);
        let mut goal = WanderLand::new(WALK);
        let mut ctx = AiContext::with_rng(&mut e, &mut rng);
        assert!(goal.can_use(&ctx));
        ctx.in_water = true;
        assert!(!goal.can_use(&ctx));
        ctx.in_water = false;
        ctx.entity.on_ground = false;
        assert!(!goal.can_use(&ctx));
        ctx.entity.on_ground = true;
        // Rest window on the absolute clock.
        goal.resting = true;
        goal.rest_ticks_left = 10;
        goal.rest_until_tick = 100;
        ctx.tick_count = 50;
        assert!(!goal.can_use(&ctx));
        ctx.tick_count = 100;
        assert!(goal.can_use(&ctx), "rest expires at rest_until_tick");
    }

    #[test]
    fn wanderland_bout_holds_heading_then_repicks_and_rests() {
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(7);
        let mut goal = WanderLand::new(WALK);
        let mut ctx = AiContext::with_rng(&mut e, &mut rng);
        let mut headings: Vec<f32> = Vec::new();
        let mut walk_ticks_of_first = 0u32;
        let mut first_heading = f32::NAN;
        for t in 0..400u64 {
            ctx.tick_count = t;
            ctx.ahead_blocked = false;
            if goal.can_use(&ctx) {
                goal.tick(&mut ctx);
                if first_heading.is_nan() {
                    first_heading = goal.heading_deg;
                }
                if (goal.heading_deg - first_heading).abs() <= 1e-6 {
                    walk_ticks_of_first += 1;
                }
                headings.push(goal.heading_deg);
                step_pos(ctx.entity);
            }
        }
        assert!(
            walk_ticks_of_first >= 40,
            "first heading held for a full 40+ tick bout, got {walk_ticks_of_first}"
        );
        let distinct = headings
            .iter()
            .filter(|h| (**h - first_heading).abs() > 1e-6)
            .count();
        assert!(distinct > 0, "a later bout repicks the heading");
    }

    #[test]
    fn wanderland_stuck_repick_when_bridge_does_not_move_entity() {
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(99);
        let mut goal = WanderLand::new(WALK);
        let mut ctx = AiContext::with_rng(&mut e, &mut rng);
        ctx.tick_count = 0;
        goal.tick(&mut ctx);
        let h1 = goal.heading_deg;
        assert!(vel_xz_mag(ctx.entity) > 0.0);
        // Bridge leaves XZ unchanged (wall): next tick must repick.
        ctx.tick_count = 1;
        goal.tick(&mut ctx);
        assert!(
            (goal.heading_deg - h1).abs() > 1e-6,
            "stuck repick changes heading {h1} -> {}",
            goal.heading_deg
        );
        assert!(approx(vel_xz_mag(ctx.entity), f64::from(WALK), 1e-9));
    }

    #[test]
    fn scheduler_rest_window_lets_idlelook_run_body_still() {
        // Cow scheduler through the full single-goal loop: WanderLand bouts,
        // rest windows, IdleLook bouts while resting.
        let mut sched = species_scheduler(&params(AnimalKind::Cow));
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(7);
        let mut saw_wander = false;
        let mut saw_idle = false;
        for t in 0..500u64 {
            let idx = {
                let mut ctx = AiContext::with_rng(&mut e, &mut rng);
                ctx.tick_count = t;
                ctx.ahead_blocked = false;
                sched.tick(&mut ctx)
            };
            if idx == Some(5) {
                saw_wander = true;
            }
            if idx == Some(6) {
                saw_idle = true;
                // IdleLook ticks must not move the body.
                assert!(approx(e.vel[0], 0.0, 1e-12) && approx(e.vel[2], 0.0, 1e-12));
            }
            step_pos(&mut e);
        }
        assert!(saw_wander, "WanderLand ran");
        assert!(saw_idle, "IdleLook ran during a WanderLand rest window");
    }

    #[test]
    fn idlelook_varies_head_yaw_body_still() {
        let mut e = grounded_entity();
        e.yaw = 33.0;
        let mut rng = JavaRandom::new(123);
        let mut goal = IdleLook::new();
        let mut ctx = AiContext::with_rng(&mut e, &mut rng);
        let mut values: Vec<f32> = Vec::new();
        for t in 0..600u64 {
            ctx.tick_count = t;
            if goal.can_use(&ctx) {
                goal.tick(&mut ctx);
                values.push(ctx.head_yaw_add);
                assert!(ctx.head_yaw_add.abs() <= 0.9 + 1e-6);
                assert!(ctx.head_pitch.abs() <= 0.35 + 1e-6);
            }
        }
        assert!(!values.is_empty());
        let distinct = values
            .iter()
            .filter(|v| (**v - values[0]).abs() > 1e-6)
            .count();
        assert!(distinct > 0, "head yaw varies across bouts: {values:?}");
        assert!(
            approx(f64::from(ctx.entity.yaw), 33.0, 1e-12),
            "body yaw untouched"
        );
        assert!(approx(ctx.entity.vel[0], 0.0, 1e-12) && approx(ctx.entity.vel[2], 0.0, 1e-12));
        assert!(approx(ctx.entity.pos[0], 0.0, 1e-12));
    }

    #[test]
    fn graze_sets_pitch_only_on_grass_and_completes() {
        // On stone: never usable, pitch never raised.
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(5);
        let mut goal = Graze::new();
        let mut ctx = AiContext::with_rng(&mut e, &mut rng);
        ctx.standing_on_grass = false;
        for t in 0..200u64 {
            ctx.tick_count = t;
            if goal.can_use(&ctx) {
                goal.tick(&mut ctx);
            }
            assert!(approx(f64::from(ctx.head_pitch), 0.0, 1e-12));
        }
        assert_eq!(goal.completed_bouts, 0);

        // On grass: bout raises pitch, completes within 100 ticks, hook fires.
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(5);
        let mut goal = Graze::new();
        let mut ctx = AiContext::with_rng(&mut e, &mut rng);
        ctx.standing_on_grass = true;
        let mut saw_down = false;
        for t in 0..150u64 {
            ctx.tick_count = t;
            if goal.can_use(&ctx) {
                goal.tick(&mut ctx);
            }
            if (ctx.head_pitch - GRAZE_HEAD_PITCH).abs() <= 1e-6 {
                saw_down = true;
            }
            if goal.completed_bouts > 0 {
                break;
            }
        }
        assert!(saw_down, "head pitched down at 0.85 during bout");
        assert_eq!(goal.completed_bouts, 1);
        assert!(goal.take_just_completed(), "completion hook latched");
        assert!(!goal.take_just_completed(), "hook latch consumed");
        assert!(
            approx(f64::from(ctx.head_pitch), 0.0, 1e-12),
            "head raised at bout end"
        );
    }

    #[test]
    fn graze_cooldown_gates_reentry_for_600_ticks() {
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(5);
        let mut goal = Graze::new();
        let mut ctx = AiContext::with_rng(&mut e, &mut rng);
        ctx.standing_on_grass = true;
        // Drive first bout to completion.
        let mut t = 0u64;
        while goal.completed_bouts == 0 && t < 200 {
            ctx.tick_count = t;
            if goal.can_use(&ctx) {
                goal.tick(&mut ctx);
            }
            t += 1;
        }
        assert_eq!(goal.completed_bouts, 1);
        assert!(!goal.can_use(&ctx), "cooldown blocks immediate re-entry");
        assert_eq!(
            goal.next_eligible_tick,
            ctx.tick_count + GRAZE_COOLDOWN_TICKS
        );
        ctx.tick_count = goal.next_eligible_tick - 1;
        assert!(!goal.can_use(&ctx));
        ctx.tick_count = goal.next_eligible_tick;
        assert!(goal.can_use(&ctx), "eligible again at +600");
    }

    #[test]
    fn graze_aborts_without_completion_when_leaving_grass() {
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(5);
        let mut goal = Graze::new();
        let mut ctx = AiContext::with_rng(&mut e, &mut rng);
        ctx.standing_on_grass = true;
        for t in 0..5u64 {
            ctx.tick_count = t;
            goal.tick(&mut ctx);
        }
        assert!(goal.active);
        assert!(approx(
            f64::from(ctx.head_pitch),
            f64::from(GRAZE_HEAD_PITCH),
            1e-6
        ));
        ctx.standing_on_grass = false;
        ctx.tick_count = 5;
        goal.tick(&mut ctx);
        assert!(!goal.active);
        assert_eq!(goal.completed_bouts, 0);
        assert!(approx(f64::from(ctx.head_pitch), 0.0, 1e-12));
    }

    #[test]
    fn tempt_engages_with_wheat_disengages_at_stop_and_rejects_wrong() {
        // Direct existing-Tempt behaviour at factory-like speed.
        let mut tempt = Tempt::new(ITEM_WHEAT, TEMPT_STOP_DIST);
        tempt.speed = 0.25;
        let mut e = grounded_entity();
        let mut ctx = AiContext::new(&mut e);
        ctx.target = Some([10.0, 64.0, 0.0]);

        ctx.held_item = None;
        assert!(!tempt.can_use(&ctx), "no item: inactive");
        ctx.held_item = Some(ITEM_CARROT);
        assert!(!tempt.can_use(&ctx), "wrong item: inactive");
        ctx.held_item = Some(ITEM_WHEAT);
        ctx.target = None;
        assert!(!tempt.can_use(&ctx), "no target: inactive");
        ctx.target = Some([10.0, 64.0, 0.0]);
        assert!(tempt.can_use(&ctx), "wheat at 10 blocks: engages");

        // Walk the simulated bridge until Tempt disengages at stop_dist.
        let mut guard = 0;
        while tempt.can_use(&ctx) && guard < 200 {
            tempt.tick(&mut ctx);
            step_pos(ctx.entity);
            guard += 1;
            assert!(ctx.entity.vel[0] > 0.0, "approaches holder at +x");
            assert!(approx(vel_xz_mag(ctx.entity), 0.25, 1e-9));
        }
        assert!(!tempt.can_use(&ctx), "disengaged at stop distance");
        let d = (10.0 - ctx.entity.pos[0]).abs();
        assert!(
            d <= f64::from(TEMPT_STOP_DIST) + 1e-9,
            "stopped within stop_dist, d={d}"
        );
        assert!(d > 1.5, "never closes past 1.5 blocks, d={d}");
    }

    #[test]
    fn panic_goal_flees_attacker_magnitude_and_flag_expiry() {
        let mut panic = Panic::new(PANIC_SPEED);
        let mut e = grounded_entity();
        let mut ctx = AiContext::new(&mut e);
        ctx.attacker_pos = Some([5.0, 64.0, 0.0]);
        ctx.hurt_recently = false;
        assert!(!panic.can_use(&ctx), "not hurt: inactive");
        ctx.hurt_recently = true;
        assert!(panic.can_use(&ctx));
        panic.tick(&mut ctx);
        assert!(ctx.entity.vel[0] < 0.0, "flees attacker at +x");
        assert!(approx(vel_xz_mag(ctx.entity), f64::from(PANIC_SPEED), 1e-9));
        ctx.hurt_recently = false; // bridge panic window elapsed
        assert!(!panic.can_use(&ctx), "expired: inactive");
    }

    #[test]
    fn swim_reuse_stub_velocity_pinned() {
        // Existing Swim sets vel_y=0.12; the FIXA2 liquid drag is the I3
        // bridge's post-move rule (spec §5.3), not this goal's job.
        let mut swim = Swim;
        let mut e = grounded_entity();
        let mut ctx = AiContext::new(&mut e);
        assert!(!swim.can_use(&ctx));
        ctx.in_water = true;
        assert!(swim.can_use(&ctx));
        swim.tick(&mut ctx);
        assert!(approx(ctx.entity.vel[1], 0.12, 1e-12));
    }

    #[test]
    fn followparent_reuse_inert_without_parent() {
        let mut follow = FollowParent;
        let mut e = grounded_entity();
        let mut ctx = AiContext::new(&mut e);
        ctx.is_baby = true;
        assert!(!follow.can_use(&ctx), "parent_pos=None (Wave 4): inert");
        ctx.parent_pos = Some([0.0, 64.0, -20.0]);
        assert!(follow.can_use(&ctx));
        follow.tick(&mut ctx);
        assert!(ctx.entity.vel[2] < 0.0, "trails parent");
        ctx.parent_pos = Some([0.0, 64.0, 2.0]);
        assert!(!follow.can_use(&ctx), "within 3 blocks: inactive");
        ctx.is_baby = false;
        ctx.parent_pos = Some([0.0, 64.0, -20.0]);
        assert!(!follow.can_use(&ctx), "adult: inactive");
    }

    fn seeded_sequence(seed: i64) -> Vec<(f32, f32)> {
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(seed);
        let mut wander = WanderLand::new(WALK);
        let mut idle = IdleLook::new();
        let mut ctx = AiContext::with_rng(&mut e, &mut rng);
        let mut out = Vec::new();
        for t in 0..300u64 {
            ctx.tick_count = t;
            ctx.ahead_blocked = false;
            if wander.can_use(&ctx) {
                wander.tick(&mut ctx);
                step_pos(ctx.entity);
            } else if idle.can_use(&ctx) {
                idle.tick(&mut ctx);
            }
            out.push((wander.heading_deg, ctx.head_yaw_add));
        }
        out
    }

    #[test]
    fn determinism_same_seed_identical_sequence() {
        assert_eq!(seeded_sequence(42), seeded_sequence(42));
    }

    #[test]
    fn determinism_different_seed_diverges() {
        assert_ne!(seeded_sequence(42), seeded_sequence(43));
    }

    // -- Wave 5: HopMove ---------------------------------------------------

    fn hop_phase_goal(speed: f32, heading_deg: f32) -> HopMove {
        let mut g = HopMove::new(speed);
        g.started = true;
        g.resting = false;
        g.ticks_left = 30;
        g.heading_deg = heading_deg;
        g
    }

    #[test]
    fn hopmove_first_tick_crouches_in_range_then_hops_at_expiry() {
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(42);
        let mut goal = HopMove::new(0.3);
        let mut ctx = AiContext::with_rng(&mut e, &mut rng);
        ctx.tick_count = 0;
        assert!(goal.can_use(&ctx));
        goal.tick(&mut ctx);
        assert!(goal.resting, "cycle starts crouched");
        assert_eq!(goal.ticks_left, 0);
        assert!(
            (HOP_CROUCH_MIN_TICKS..=HOP_CROUCH_MAX_TICKS).contains(&goal.rest_ticks_left),
            "crouch {} in 20..=60",
            goal.rest_ticks_left
        );
        assert!(
            approx(ctx.entity.vel[0], 0.0, 1e-12) && approx(ctx.entity.vel[2], 0.0, 1e-12),
            "crouch vel={:?}",
            ctx.entity.vel
        );
        ctx.tick_count = 1;
        assert!(!goal.can_use(&ctx), "crouch rest: LOOK goals may run");
        ctx.tick_count = goal.rest_until_tick - 1;
        assert!(!goal.can_use(&ctx));
        ctx.tick_count = goal.rest_until_tick;
        assert!(goal.can_use(&ctx), "crouch expires at rest_until_tick");
        // Expired crouch falls straight into a grounded hop.
        goal.tick(&mut ctx);
        assert!(!goal.resting);
        assert!(
            approx(ctx.entity.vel[1], HOP_VEL_Y, 1e-12),
            "first hop tick launches, vel={:?}",
            ctx.entity.vel
        );
        assert!(approx(vel_xz_mag(ctx.entity), f64::from(0.3_f32), 1e-9));
        ctx.in_water = true;
        assert!(!goal.can_use(&ctx), "hop never runs in water");
    }

    #[test]
    fn hopmove_grounded_hop_sets_vel_y_and_heading_speed() {
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(1);
        let mut goal = hop_phase_goal(0.3, -90.0); // yaw -90 => +x
        let mut ctx = AiContext::with_rng(&mut e, &mut rng);
        ctx.tick_count = 5;
        goal.tick(&mut ctx);
        assert!(
            approx(ctx.entity.vel[1], HOP_VEL_Y, 1e-12),
            "vel_y={}",
            ctx.entity.vel[1]
        );
        assert!(
            approx(ctx.entity.vel[0], f64::from(0.3_f32), 1e-9),
            "east at full hop speed: {:?}",
            ctx.entity.vel
        );
        assert!(approx(ctx.entity.vel[2], 0.0, 1e-9));
        assert!(approx(f64::from(ctx.entity.yaw), -90.0, 1e-6));
        assert_eq!(goal.ticks_left, 29, "bout clock advanced one tick");
    }

    #[test]
    fn hopmove_airborne_drifts_at_035_and_leaves_vel_y() {
        let mut e = grounded_entity();
        e.on_ground = false;
        e.vel = [0.0, -0.2, 0.0];
        let mut rng = JavaRandom::new(1);
        let mut goal = hop_phase_goal(0.3, -90.0);
        let mut ctx = AiContext::with_rng(&mut e, &mut rng);
        ctx.tick_count = 6;
        assert!(goal.can_use(&ctx), "hop goal stays usable mid-arc");
        goal.tick(&mut ctx);
        assert!(
            approx(ctx.entity.vel[1], -0.2, 1e-12),
            "airborne vel_y untouched (bridge gravity owns it): {}",
            ctx.entity.vel[1]
        );
        assert!(
            approx(
                vel_xz_mag(ctx.entity),
                f64::from(0.3_f32) * HOP_AIR_DRIFT_FACTOR,
                1e-9
            ),
            "air drift magnitude: {:?}",
            ctx.entity.vel
        );
        assert!(ctx.entity.vel[0] > 0.0, "drift continues toward +x heading");
    }

    #[test]
    fn hopmove_arc_rises_lands_and_displaces_under_bridge_gravity() {
        // Simulate the animals.rs dry bridge step around the goal:
        // scheduler, then vy=(vy-G)*drag pre-move, integrate, floor
        // clamp sets on_ground.
        let mut e = grounded_entity(); // feet y=64, on_ground
        let mut rng = JavaRandom::new(9);
        let mut goal = hop_phase_goal(0.3, -90.0);
        let mut ctx = AiContext::with_rng(&mut e, &mut rng);
        let floor_y = 64.0;
        let mut max_y = floor_y;
        let mut airborne_ticks = 0u32;
        let mut landed_again = false;
        let mut saw_crouch_after_bout = false;
        let mut x_at_first_landing = 0.0f64;
        let mut first_arc_airborne = 0u32;
        for t in 0..80u64 {
            ctx.tick_count = t;
            ctx.ahead_blocked = false;
            if goal.can_use(&ctx) {
                goal.tick(&mut ctx);
            }
            if goal.resting {
                saw_crouch_after_bout = true;
            }
            ctx.entity.vel[1] = (ctx.entity.vel[1] - GRAVITY_PER_TICK) * GRAVITY_DRAG;
            ctx.entity.pos[0] += ctx.entity.vel[0];
            ctx.entity.pos[1] += ctx.entity.vel[1];
            ctx.entity.pos[2] += ctx.entity.vel[2];
            if ctx.entity.pos[1] > floor_y {
                ctx.entity.on_ground = false;
                if ctx.entity.pos[1] > max_y {
                    max_y = ctx.entity.pos[1];
                }
                airborne_ticks += 1;
            } else {
                ctx.entity.pos[1] = floor_y;
                if ctx.entity.vel[1] < 0.0 {
                    ctx.entity.vel[1] = 0.0;
                }
                ctx.entity.on_ground = true;
                if airborne_ticks > 0 && !landed_again {
                    landed_again = true;
                    x_at_first_landing = ctx.entity.pos[0];
                    first_arc_airborne = airborne_ticks;
                }
            }
        }
        assert!(
            max_y > floor_y + 0.5 && max_y < floor_y + 1.1,
            "hop arc apex {max_y} (0.42 launch under bridge gravity)"
        );
        assert!(landed_again, "arc lands back on the floor");
        assert!(
            (5..=20).contains(&first_arc_airborne),
            "first arc airborne ticks {first_arc_airborne}"
        );
        assert!(
            x_at_first_landing > 0.8,
            "grounded hop + air drift displaces +x, x={x_at_first_landing}"
        );
        assert!(
            saw_crouch_after_bout,
            "bout expiry enters the next crouch rest"
        );
    }

    #[test]
    fn hopmove_blocked_ahead_turns_away_without_hopping() {
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(11);
        let mut goal = hop_phase_goal(0.3, 10.0);
        let mut ctx = AiContext::with_rng(&mut e, &mut rng);
        ctx.tick_count = 3;
        ctx.ahead_blocked = true;
        goal.tick(&mut ctx);
        assert!(
            (goal.heading_deg - 10.0).abs() > 1e-6,
            "turned away from blocked heading 10 -> {}",
            goal.heading_deg
        );
        assert!(
            approx(ctx.entity.vel[1], 0.0, 1e-12),
            "no hop launched into the block"
        );
        assert!(approx(ctx.entity.vel[0], 0.0, 1e-12) && approx(ctx.entity.vel[2], 0.0, 1e-12));
        assert_eq!(
            goal.ticks_left, 30,
            "bout clock does not advance while blocked"
        );
        assert!(approx(
            f64::from(ctx.entity.yaw),
            f64::from(goal.heading_deg),
            1e-6
        ));
    }

    #[test]
    fn hopmove_bout_expiry_enters_crouch() {
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(4);
        let mut goal = hop_phase_goal(0.3, -90.0);
        goal.ticks_left = 1;
        let mut ctx = AiContext::with_rng(&mut e, &mut rng);
        ctx.tick_count = 2;
        goal.tick(&mut ctx);
        assert!(goal.resting, "last hop tick expires into crouch");
        assert_eq!(goal.ticks_left, 0);
        assert!(
            (HOP_CROUCH_MIN_TICKS..=HOP_CROUCH_MAX_TICKS).contains(&goal.rest_ticks_left),
            "crouch {} in 20..=60",
            goal.rest_ticks_left
        );
        assert!(
            approx(ctx.entity.vel[0], 0.0, 1e-12) && approx(ctx.entity.vel[2], 0.0, 1e-12),
            "crouch zeroes horizontal velocity"
        );
        assert!(!goal.can_use(&ctx));
    }

    // -- Wave 5: SquidSwim --------------------------------------------------

    #[test]
    fn squidswim_dry_unusable_then_rise_velocities() {
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(99);
        let mut goal = SquidSwim::new();
        let mut ctx = AiContext::with_rng(&mut e, &mut rng);
        assert!(!goal.can_use(&ctx), "dry squid: goal unusable");
        ctx.in_water = true;
        assert!(goal.can_use(&ctx));
        ctx.tick_count = 0;
        goal.tick(&mut ctx);
        assert!(goal.rising, "first phase is rise");
        assert!(approx(ctx.entity.vel[1], SQUID_RISE_VEL_Y, 1e-12));
        assert!(
            approx(vel_xz_mag(ctx.entity), f64::from(SQUID_RISE_SPEED), 1e-9),
            "rise heading speed: {:?}",
            ctx.entity.vel
        );
        assert!(
            (SQUID_RISE_MIN_TICKS - 1..=SQUID_RISE_MAX_TICKS - 1).contains(&goal.ticks_left),
            "rise ticks_left {} after first tick",
            goal.ticks_left
        );
    }

    #[test]
    fn squidswim_phase_runs_match_spec_ranges() {
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(7);
        let mut goal = SquidSwim::new();
        let mut ctx = AiContext::with_rng(&mut e, &mut rng);
        ctx.in_water = true;
        // Run-length encode (rising, run_len) over 600 wet ticks.
        let mut runs: Vec<(bool, u32)> = Vec::new();
        for t in 0..600u64 {
            ctx.tick_count = t;
            assert!(goal.can_use(&ctx));
            goal.tick(&mut ctx);
            let (want_vy, want_speed) = if goal.rising {
                (SQUID_RISE_VEL_Y, f64::from(SQUID_RISE_SPEED))
            } else {
                (SQUID_SINK_VEL_Y, f64::from(SQUID_SINK_SPEED))
            };
            assert!(
                approx(ctx.entity.vel[1], want_vy, 1e-12),
                "tick {t} rising={} vel_y={}",
                goal.rising,
                ctx.entity.vel[1]
            );
            assert!(approx(vel_xz_mag(ctx.entity), want_speed, 1e-9), "tick {t}");
            match runs.last_mut() {
                Some((rising, len)) if *rising == goal.rising => *len += 1,
                _ => runs.push((goal.rising, 1)),
            }
        }
        assert!(runs.len() >= 3, "alternating phases over 600t: {runs:?}");
        assert!(runs[0].0, "starts rising");
        assert!(
            (SQUID_RISE_MIN_TICKS..=SQUID_RISE_MAX_TICKS).contains(&runs[0].1),
            "first rise run {} in 10..=30",
            runs[0].1
        );
        assert!(!runs[1].0, "second phase sinks");
        assert!(
            (SQUID_SINK_MIN_TICKS..=SQUID_SINK_MAX_TICKS).contains(&runs[1].1),
            "first sink run {} in 20..=60",
            runs[1].1
        );
        assert!(runs[2].0, "third phase rises again");
        assert!(
            (SQUID_RISE_MIN_TICKS..=SQUID_RISE_MAX_TICKS).contains(&runs[2].1),
            "second rise run {} in 10..=30",
            runs[2].1
        );
    }

    #[test]
    fn squidswim_sink_fires_at_any_depth_no_surface_seeking() {
        for y in [8.0, 64.0, 200.0] {
            let mut e = grounded_entity();
            e.pos = [0.0, y, 0.0];
            let mut rng = JavaRandom::new(5);
            let mut goal = SquidSwim::new();
            let mut ctx = AiContext::with_rng(&mut e, &mut rng);
            ctx.in_water = true;
            let mut sank = false;
            for t in 0..100u64 {
                ctx.tick_count = t;
                goal.tick(&mut ctx);
                if !goal.rising {
                    sank = true;
                    assert!(approx(ctx.entity.vel[1], SQUID_SINK_VEL_Y, 1e-12));
                    break;
                }
            }
            assert!(sank, "sink phase must arrive at depth y={y}");
        }
    }

    // -- Wave 5: scheduler rows (squid, wild wolf) --------------------------

    #[test]
    fn squid_scheduler_squidswim_first_watchclosest_second() {
        let mut sched = squid_scheduler();
        assert_eq!(sched.goals.len(), 2, "SquidSwim, WatchClosest");
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(3);
        let (idx, vel) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.in_water = true;
            ctx.tick_count = 0;
        });
        assert_eq!(idx, Some(0), "SquidSwim first in water");
        assert!(approx(vel[1], SQUID_RISE_VEL_Y, 1e-12), "rise: {vel:?}");
        e.vel = [0.0; 3];
        let (idx, _) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.in_water = false;
            ctx.nearby_entities = vec![[3.0, 64.0, 0.0]];
            ctx.tick_count = 1;
        });
        assert_eq!(idx, Some(1), "WatchClosest second on dry land");
        assert!(
            approx(f64::from(e.yaw), -90.0, 1e-6),
            "faces +x neighbour, yaw={}",
            e.yaw
        );
    }

    #[test]
    fn wolf_wild_scheduler_priority_attack_wander_no_panic() {
        // §7.2 wild row: Swim0 PreyAttack1 WanderLand2 IdleLook3
        // WatchClosest4 (Wave 6: PreyAttack at the old
        // AttackOnCollide slot). No Panic/Tempt/FollowParent.
        let mut sched = wolf_wild_scheduler(WALK, 0.3, 4.0);
        assert_eq!(sched.goals.len(), 5);
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(42);
        // Swim still beats the attack in water.
        let (idx, vel) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.in_water = true;
            ctx.target = Some([10.0, 64.0, 0.0]);
            ctx.tick_count = 0;
        });
        assert_eq!(idx, Some(0), "Swim");
        assert!(approx(vel[1], 0.12, 1e-12));
        // Prey (ctx.target, bridge-set per §6.1.2) at 10 blocks:
        // PreyAttack chases at attack speed, no damage yet.
        let (idx, vel) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.target = Some([10.0, 64.0, 0.0]);
            ctx.tick_count = 1;
        });
        assert_eq!(idx, Some(1), "PreyAttack");
        assert!(vel[0] > 0.0, "chases prey at +x: {vel:?}");
        let attack_mag = (vel[0] * vel[0] + vel[2] * vel[2]).sqrt();
        assert!(
            approx(attack_mag, f64::from(0.3_f32), 1e-9),
            "attack speed: {vel:?}"
        );
        // Prey inside melee range: reused damage accounting fires.
        {
            let mut ctx = AiContext::with_rng(&mut e, &mut rng);
            ctx.target = Some([1.5, 64.0, 0.0]);
            ctx.tick_count = 2;
            let idx = sched.tick(&mut ctx);
            assert_eq!(idx, Some(1));
            assert!(
                approx(f64::from(ctx.damage_dealt), 4.0, 1e-12),
                "PreyAttack inner AttackOnCollide damage reuse, got {}",
                ctx.damage_dealt
            );
        }
        e.vel = [0.0; 3];
        // Hurt with attacker set but no target: the wild table has
        // no Panic goal, so WanderLand runs (index 2).
        let (idx, vel) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.hurt_recently = true;
            ctx.attacker_pos = Some([5.0, 64.0, 0.0]);
            ctx.target = None;
            ctx.tick_count = 3;
        });
        assert_eq!(idx, Some(2), "WanderLand (no Panic in wild-wolf row)");
        let mag = (vel[0] * vel[0] + vel[2] * vel[2]).sqrt();
        assert!(approx(mag, f64::from(WALK), 1e-9), "wander at walk speed");
    }

    #[test]
    fn hop_squid_determinism_same_seed_identical_different_seed_diverges() {
        fn sequence(seed: i64) -> Vec<(f32, f64, f32, f64)> {
            let mut e1 = grounded_entity();
            let mut e2 = grounded_entity();
            let mut rng = JavaRandom::new(seed);
            let mut hop = HopMove::new(0.3);
            let mut squid = SquidSwim::new();
            let mut out = Vec::new();
            for t in 0..300u64 {
                let hop_state = {
                    let mut c = AiContext::with_rng(&mut e1, &mut rng);
                    c.tick_count = t;
                    if hop.can_use(&c) {
                        hop.tick(&mut c);
                    }
                    (hop.heading_deg, c.entity.vel[1])
                };
                let squid_state = {
                    let mut c = AiContext::with_rng(&mut e2, &mut rng);
                    c.tick_count = t;
                    c.in_water = true;
                    if squid.can_use(&c) {
                        squid.tick(&mut c);
                    }
                    (squid.heading_deg, c.entity.vel[1])
                };
                out.push((hop_state.0, hop_state.1, squid_state.0, squid_state.1));
            }
            out
        }
        assert_eq!(sequence(42), sequence(42), "same seed: identical");
        assert_ne!(sequence(42), sequence(43), "different seed: diverges");
    }

    // -- Wave 5: AvoidPlayer ------------------------------------------------

    #[test]
    fn avoidplayer_triggers_under_6_with_sneak_fish_exception() {
        let mut goal = AvoidPlayer::new(AVOID_PLAYER_RANGE, 0.38, &[349, 460]);
        let mut e = grounded_entity();
        let mut ctx = AiContext::new(&mut e);
        // No player known: never usable.
        assert!(!goal.can_use(&ctx));
        // Player at dist 5 (3-4-5 triangle): flees away from them.
        ctx.player_pos = Some([3.0, 64.0, 4.0]);
        assert!(goal.can_use(&ctx), "dist 5 < 6 engages");
        goal.tick(&mut ctx);
        assert!(
            ctx.entity.vel[0] < 0.0 && ctx.entity.vel[2] < 0.0,
            "flees away from player at +x+z: {:?}",
            ctx.entity.vel
        );
        assert!(approx(vel_xz_mag(ctx.entity), f64::from(0.38_f32), 1e-9));
        // Boundary: dist exactly 6.0 does not engage (spec < 6.0).
        ctx.player_pos = Some([6.0, 64.0, 0.0]);
        assert!(!goal.can_use(&ctx), "dist == 6.0: outside trigger");
        ctx.player_pos = Some([5.9, 64.0, 0.0]);
        assert!(goal.can_use(&ctx), "dist 5.9 engages");
        // Sneak-approach exception: sneaking + fish => no flee.
        ctx.player_pos = Some([3.0, 64.0, 4.0]);
        ctx.player_sneaking = true;
        ctx.held_item = Some(349);
        assert!(!goal.can_use(&ctx), "sneaking with fish: approach allowed");
        ctx.held_item = Some(460);
        assert!(!goal.can_use(&ctx), "raw salmon also counts as fish");
        // Sneaking without fish still flees.
        ctx.held_item = None;
        assert!(goal.can_use(&ctx), "sneak alone does not suppress flee");
        ctx.held_item = Some(296);
        assert!(goal.can_use(&ctx), "wrong item does not suppress flee");
        // Fish without sneaking still flees.
        ctx.player_sneaking = false;
        ctx.held_item = Some(349);
        assert!(goal.can_use(&ctx), "fish alone does not suppress flee");
    }

    // -- Wave 5: FollowOwner ------------------------------------------------

    #[test]
    fn followowner_stops_at_25_and_sitting_blocks() {
        let mut goal = FollowOwner::new(0.3);
        assert!(approx(
            f64::from(goal.stop_dist),
            f64::from(FOLLOW_OWNER_STOP_DIST),
            1e-12
        ));
        let mut e = grounded_entity();
        let mut ctx = AiContext::new(&mut e);
        assert!(!goal.can_use(&ctx), "no owner position: inactive");
        ctx.player_pos = Some([10.0, 64.0, 0.0]);
        assert!(goal.can_use(&ctx), "owner 10 away: follows");
        goal.tick(&mut ctx);
        assert!(
            ctx.entity.vel[0] > 0.0,
            "moves toward owner at +x: {:?}",
            ctx.entity.vel
        );
        assert!(approx(vel_xz_mag(ctx.entity), f64::from(0.3_f32), 1e-9));
        // Stop boundary: > 2.5 follows, == 2.5 does not.
        ctx.player_pos = Some([2.5, 64.0, 0.0]);
        assert!(!goal.can_use(&ctx), "at stop distance: stands");
        ctx.player_pos = Some([2.6, 64.0, 0.0]);
        assert!(goal.can_use(&ctx), "just past stop distance: follows");
        // Sitting blocks follow at any distance.
        ctx.player_pos = Some([10.0, 64.0, 0.0]);
        ctx.sitting = true;
        assert!(!goal.can_use(&ctx), "sitting blocks follow");
        ctx.sitting = false;
        assert!(goal.can_use(&ctx));
    }

    // -- Wave 5: MateNear ---------------------------------------------------

    #[test]
    fn matenear_engages_only_in_love_with_mate_pos() {
        let mut goal = MateNear::new(0.25);
        assert_eq!(goal.mutex(), MUTEX_MOVE | MUTEX_LOOK);
        let mut e = grounded_entity();
        let mut ctx = AiContext::new(&mut e);
        ctx.mate_pos = Some([5.0, 64.0, 0.0]);
        ctx.love_ticks = 0;
        assert!(!goal.can_use(&ctx), "not in love: inactive");
        ctx.love_ticks = 600;
        assert!(goal.can_use(&ctx), "in love with a mate in range: engages");
        goal.tick(&mut ctx);
        assert!(
            ctx.entity.vel[0] > 0.0,
            "approaches mate at +x: {:?}",
            ctx.entity.vel
        );
        assert!(approx(vel_xz_mag(ctx.entity), f64::from(0.25_f32), 1e-9));
        ctx.mate_pos = None;
        assert!(!goal.can_use(&ctx), "no mate in range: inactive");
        ctx.love_ticks = 0;
        ctx.mate_pos = Some([5.0, 64.0, 0.0]);
        assert!(!goal.can_use(&ctx), "love expired: inactive again");
    }

    #[test]
    fn scheduler_matenear_beats_tempt_only_in_love() {
        let mut sched = species_scheduler(&params(AnimalKind::Cow));
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(42);
        // In love with a mate nearby + tempt holder present:
        // MateNear (index 2) wins over Tempt (index 3).
        let (idx, vel) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.love_ticks = 600;
            ctx.mate_pos = Some([-8.0, 64.0, 0.0]);
            ctx.held_item = Some(ITEM_WHEAT);
            ctx.target = Some([10.0, 64.0, 0.0]);
            ctx.tick_count = 0;
        });
        assert_eq!(idx, Some(2), "MateNear");
        assert!(vel[0] < 0.0, "heads to the mate at -x: {vel:?}");
        // Same setup without love: Tempt runs instead.
        let mut sched = species_scheduler(&params(AnimalKind::Cow));
        let mut e = grounded_entity();
        let (idx, vel) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.love_ticks = 0;
            ctx.mate_pos = Some([-8.0, 64.0, 0.0]);
            ctx.held_item = Some(ITEM_WHEAT);
            ctx.target = Some([10.0, 64.0, 0.0]);
            ctx.tick_count = 1;
        });
        assert_eq!(idx, Some(3), "Tempt (MateNear gated by love)");
        assert!(vel[0] > 0.0, "heads to holder at +x: {vel:?}");
    }

    // -- Wave 5: BatFlutter -------------------------------------------------

    #[test]
    fn batflutter_hang_entry_hold_and_provoked_flight() {
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(3);
        let mut goal = BatFlutter::new();
        let mut ctx = AiContext::with_rng(&mut e, &mut rng);
        ctx.ceiling_dist = 1.5;
        ctx.tick_count = 0;
        assert!(goal.can_use(&ctx), "never-flown bat under close ceiling");
        goal.tick(&mut ctx);
        assert!(ctx.hanging, "hang entry flags hanging for the bridge snap");
        assert_eq!(ctx.entity.vel, [0.0; 3], "hang vel is zero");
        // Stable hang yields the scheduler tick to LOOK goals.
        assert!(!goal.can_use(&ctx), "stable hang rests can_use");
        ctx.tick_count = 1;
        goal.tick(&mut ctx);
        assert!(ctx.hanging && ctx.entity.vel == [0.0; 3], "hang holds");
        // Provoked: player inside 4.0 breaks the hang into flight.
        ctx.player_pos = Some([3.0, 64.0, 0.0]);
        assert!(goal.can_use(&ctx), "provoked hang becomes usable again");
        ctx.tick_count = 5;
        goal.tick(&mut ctx);
        assert!(!ctx.hanging, "provoked: flight, not hang");
        assert!(
            approx(vel_xz_mag(ctx.entity), f64::from(BAT_FLY_SPEED), 1e-9),
            "flight horizontal speed: {:?}",
            ctx.entity.vel
        );
        assert!(goal.has_flown && goal.flight_ticks >= 1);
    }

    #[test]
    fn batflutter_vel_y_sin_pattern_and_ceiling_clamp() {
        let mut e = grounded_entity();
        e.on_ground = false;
        let mut rng = JavaRandom::new(8);
        let mut goal = BatFlutter::new();
        goal.has_flown = true;
        goal.flight_ticks = 50;
        let mut ctx = AiContext::with_rng(&mut e, &mut rng);
        ctx.ceiling_dist = BAT_CEILING_NONE;
        ctx.tick_count = 5;
        goal.tick(&mut ctx);
        let expect = (5.0_f64 * 0.3).sin() * BAT_VEL_Y_AMPLITUDE;
        assert!(
            approx(ctx.entity.vel[1], expect, 1e-12),
            "unclamped sin bob: {} vs {expect}",
            ctx.entity.vel[1]
        );
        // Ceiling 0.55 blocks above the head: upward bob clamps to
        // ceiling_dist - 0.5 margin (head top must stay 0.5 clear).
        ctx.ceiling_dist = 0.55;
        ctx.tick_count = 5; // sin(1.5) ~ +0.997: raw vel_y ~ +0.0598
        goal.tick(&mut ctx);
        assert!(
            approx(ctx.entity.vel[1], 0.05, 1e-6),
            "ceiling-clamped vel_y: {}",
            ctx.entity.vel[1]
        );
    }

    #[test]
    fn batflutter_rehang_only_after_100_flight_ticks_close_ceiling_bout() {
        let mut e = grounded_entity();
        e.on_ground = false;
        let mut rng = JavaRandom::new(13);
        let mut goal = BatFlutter::new();
        goal.has_flown = true;
        let mut ctx = AiContext::with_rng(&mut e, &mut rng);
        ctx.tick_count = 10;
        // Too early: 50 flight ticks < 100 gate -> keeps flying,
        // bout timer re-rolls into 40..=120.
        goal.flight_ticks = 50;
        goal.bout_ticks_left = 0;
        ctx.ceiling_dist = 1.0;
        goal.tick(&mut ctx);
        assert!(!ctx.hanging, "early re-hang refused");
        assert!(
            (BAT_BOUT_MIN_TICKS..=BAT_BOUT_MAX_TICKS).contains(&goal.bout_ticks_left),
            "bout re-rolled: {}",
            goal.bout_ticks_left
        );
        // Eligible: >=100 flight ticks, ceiling < 1.2, bout expired.
        goal.flight_ticks = 100;
        goal.bout_ticks_left = 0;
        ctx.ceiling_dist = 1.0;
        goal.tick(&mut ctx);
        assert!(ctx.hanging, "eligible re-hang lands");
        assert_eq!(ctx.entity.vel, [0.0; 3]);
        assert_eq!(goal.flight_ticks, 0, "flight clock resets on hang");
        // Open sky never re-hangs, however long the flight.
        let mut goal2 = BatFlutter::new();
        goal2.has_flown = true;
        goal2.flight_ticks = 500;
        goal2.bout_ticks_left = 0;
        ctx.hanging = false;
        ctx.ceiling_dist = 10.0;
        goal2.tick(&mut ctx);
        assert!(!ctx.hanging, "no ceiling, no hang");
        assert!(approx(
            vel_xz_mag(ctx.entity),
            f64::from(BAT_FLY_SPEED),
            1e-9
        ));
    }

    #[test]
    fn batflutter_determinism_same_seed_identical_headings() {
        fn headings(seed: i64) -> Vec<f32> {
            let mut e = grounded_entity();
            e.on_ground = false;
            let mut rng = JavaRandom::new(seed);
            let mut goal = BatFlutter::new();
            goal.has_flown = true;
            let mut ctx = AiContext::with_rng(&mut e, &mut rng);
            ctx.ceiling_dist = BAT_CEILING_NONE;
            let mut out = Vec::new();
            for t in 0..200u64 {
                ctx.tick_count = t;
                goal.tick(&mut ctx);
                out.push(goal.heading_deg);
            }
            out
        }
        assert_eq!(headings(7), headings(7));
        assert_ne!(headings(7), headings(8));
    }

    // -- Wave 5: §7.2 scheduler tables --------------------------------------

    #[test]
    fn scheduler_counts_all_14_kinds_wild_rows() {
        // Index-pinned §7.2 goal counts (wild rows via
        // species_scheduler): derivation per kind in the factory
        // docs table.
        let expected: [(AnimalKind, usize); 14] = [
            (AnimalKind::Pig, 9),
            (AnimalKind::Sheep, 9),
            (AnimalKind::Cow, 8),
            (AnimalKind::Chicken, 10),
            (AnimalKind::Rabbit, 12),
            (AnimalKind::Horse, 9),
            (AnimalKind::Donkey, 10),
            (AnimalKind::Mule, 8),
            (AnimalKind::SkeletonHorse, 7),
            (AnimalKind::ZombieHorse, 7),
            (AnimalKind::Wolf, 5),
            (AnimalKind::Ocelot, 9),
            (AnimalKind::Squid, 2),
            (AnimalKind::Bat, 2),
        ];
        for (kind, want) in expected {
            assert_eq!(
                species_scheduler(&params(kind)).goals.len(),
                want,
                "wild count for {kind:?}"
            );
        }
        // Tamed rows.
        assert_eq!(
            tamed_scheduler(&params(AnimalKind::Wolf)).goals.len(),
            6,
            "wolf tamed: Swim PreyAttack FollowOwner Wander Idle Watch"
        );
        assert_eq!(
            tamed_scheduler(&params(AnimalKind::Ocelot)).goals.len(),
            9,
            "ocelot tamed: Swim PreyAttack FollowOwner MateNear Tempt2 Wander Idle Watch"
        );
        // Non-swapping kinds fall back to the wild row.
        assert_eq!(
            tamed_scheduler(&params(AnimalKind::Horse)).goals.len(),
            species_scheduler(&params(AnimalKind::Horse)).goals.len()
        );
    }

    #[test]
    fn scheduler_rabbit_hopmove_at_index_8() {
        // Rabbit (12 goals, R2 C2 KillerBunnyAttack at 2): Swim0
        // Panic1 KillerBunnyAttack2 MateNear3 Tempt4 Tempt5 Tempt6
        // FollowParent7 HopMove8 IdleLook9 WatchClosest10 Graze11.
        let mut sched = species_scheduler(&params(AnimalKind::Rabbit));
        assert_eq!(sched.goals.len(), 12);
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(42);
        let (idx, vel) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.tick_count = 0;
        });
        assert_eq!(idx, Some(8), "HopMove enters crouch on its first tick");
        assert!(
            approx(vel[0], 0.0, 1e-12) && approx(vel[2], 0.0, 1e-12),
            "first hop tick is the crouch: {vel:?}"
        );
        // Tempt (carrot 391) beats HopMove.
        let mut sched = species_scheduler(&params(AnimalKind::Rabbit));
        let mut e = grounded_entity();
        let (idx, _) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.held_item = Some(391);
            ctx.target = Some([10.0, 64.0, 0.0]);
            ctx.tick_count = 1;
        });
        assert_eq!(idx, Some(4), "first rabbit Tempt (carrot)");
        // Panic still beats everything after Swim for a hurt rabbit.
        let mut sched = species_scheduler(&params(AnimalKind::Rabbit));
        let mut e = grounded_entity();
        let (idx, _) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.hurt_recently = true;
            ctx.attacker_pos = Some([5.0, 64.0, 0.0]);
            ctx.tick_count = 2;
        });
        assert_eq!(idx, Some(1), "Panic");
    }

    // -- Wave 5 R2 C2: KillerBunnyAttack ------------------------------------

    #[test]
    fn killer_bunny_attack_engages_only_with_flag_and_target_no_rng() {
        let mut goal = KillerBunnyAttack::new(0.25, KILLER_BUNNY_ATTACK_DAMAGE);
        assert_eq!(goal.mutex(), MUTEX_MOVE | MUTEX_LOOK);
        assert!(approx(
            f64::from(goal.inner.damage),
            f64::from(KILLER_BUNNY_ATTACK_DAMAGE),
            1e-12
        ));
        assert!(approx(
            f64::from(KillerBunnyAttack::default().inner.damage),
            1.0,
            1e-12
        ));
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(42);
        let mut ctx = AiContext::with_rng(&mut e, &mut rng);
        assert!(!ctx.killer_bunny, "new()/with_rng default is false");
        let seed = |c: &AiContext| c.rng.as_deref().unwrap().raw_seed();
        // Normal rabbit (flag false) with a target: never engages,
        // and probing it draws no RNG.
        ctx.target = Some([10.0, 64.0, 0.0]);
        let before = seed(&ctx);
        assert!(!goal.can_use(&ctx), "flag false: inactive even with target");
        assert_eq!(seed(&ctx), before, "can_use consumed no RNG draw");
        // Killer flag without a target: never engages, no draw.
        ctx.killer_bunny = true;
        ctx.target = None;
        assert!(!goal.can_use(&ctx), "no target: inactive");
        assert_eq!(seed(&ctx), before, "can_use consumed no RNG draw");
        // Flag + target: engages; delegation chases at goal speed,
        // deals no damage at 10 blocks, and draws no RNG.
        ctx.target = Some([10.0, 64.0, 0.0]);
        assert!(goal.can_use(&ctx), "flag + target: engages");
        assert_eq!(seed(&ctx), before, "can_use consumed no RNG draw");
        goal.tick(&mut ctx);
        assert!(
            ctx.entity.vel[0] > 0.0,
            "chases target at +x: {:?}",
            ctx.entity.vel
        );
        assert!(approx(vel_xz_mag(ctx.entity), 0.25, 1e-9), "attack speed");
        assert!(
            approx(f64::from(ctx.damage_dealt), 0.0, 1e-12),
            "out of melee range"
        );
        assert_eq!(seed(&ctx), before, "delegated tick consumed no RNG draw");
        // Inside melee range: inner AttackOnCollide damage + 20t
        // cooldown are reused unchanged (second tick deals nothing).
        ctx.target = Some([1.0, 64.0, 0.0]);
        goal.tick(&mut ctx);
        assert!(
            approx(
                f64::from(ctx.damage_dealt),
                f64::from(KILLER_BUNNY_ATTACK_DAMAGE),
                1e-12
            ),
            "melee damage via delegation, got {}",
            ctx.damage_dealt
        );
        assert_eq!(
            goal.inner.cooldown, 20,
            "inner AttackOnCollide cooldown reused"
        );
        goal.tick(&mut ctx);
        assert!(
            approx(
                f64::from(ctx.damage_dealt),
                f64::from(KILLER_BUNNY_ATTACK_DAMAGE),
                1e-12
            ),
            "cooldown blocks immediate second hit"
        );
        assert_eq!(seed(&ctx), before, "melee ticks consumed no RNG draws");
    }

    #[test]
    fn scheduler_rabbit_killer_bunny_at_index_2_normal_rabbit_never() {
        // Killer bunny: flag + bridge player target => index 2,
        // chases at the factory attack speed (rabbit 0.20 x 1.25).
        let mut sched = species_scheduler(&params(AnimalKind::Rabbit));
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(42);
        let (idx, vel) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.killer_bunny = true;
            ctx.target = Some([10.0, 64.0, 0.0]);
            ctx.tick_count = 0;
        });
        assert_eq!(idx, Some(2), "KillerBunnyAttack after Panic");
        assert!(vel[0] > 0.0, "chases player target at +x: {vel:?}");
        assert!(approx(vel_xz_mag(&e), 0.25, 1e-9), "factory attack speed");
        // Melee via the scheduler: delegated damage lands in the ctx.
        {
            let mut ctx = AiContext::with_rng(&mut e, &mut rng);
            ctx.killer_bunny = true;
            ctx.target = Some([1.0, 64.0, 0.0]);
            ctx.tick_count = 1;
            assert_eq!(sched.tick(&mut ctx), Some(2));
            assert!(approx(
                f64::from(ctx.damage_dealt),
                f64::from(KILLER_BUNNY_ATTACK_DAMAGE),
                1e-12
            ));
        }
        // Panic (index 1) still beats the attack when hurt.
        let mut sched = species_scheduler(&params(AnimalKind::Rabbit));
        let mut e = grounded_entity();
        let (idx, _) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.killer_bunny = true;
            ctx.hurt_recently = true;
            ctx.attacker_pos = Some([5.0, 64.0, 0.0]);
            ctx.target = Some([10.0, 64.0, 0.0]);
            ctx.tick_count = 2;
        });
        assert_eq!(idx, Some(1), "Panic beats KillerBunnyAttack");
        // Normal rabbit: flag stays at its false default even with a
        // target present, so the extra goal never engages and the
        // scheduler falls through to HopMove (index 8).
        let mut sched = species_scheduler(&params(AnimalKind::Rabbit));
        let mut e = grounded_entity();
        let (idx, vel) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.target = Some([10.0, 64.0, 0.0]);
            ctx.tick_count = 0;
        });
        assert_eq!(idx, Some(8), "normal rabbit falls through to HopMove");
        assert!(
            approx(vel[0], 0.0, 1e-12) && approx(vel[2], 0.0, 1e-12),
            "HopMove first tick crouches, no attack chase: {vel:?}"
        );
    }

    #[test]
    fn scheduler_horse_family_matenear_only_horse_donkey() {
        // Horse in love: MateNear index 2.
        let mut sched = species_scheduler(&params(AnimalKind::Horse));
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(42);
        let (idx, _) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.love_ticks = 600;
            ctx.mate_pos = Some([5.0, 64.0, 0.0]);
        });
        assert_eq!(idx, Some(2), "horse MateNear");
        // Mule (sterile): no MateNear — golden-carrot tempt is index 2.
        let mut sched = species_scheduler(&params(AnimalKind::Mule));
        let mut e = grounded_entity();
        let (idx, _) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.love_ticks = 600;
            ctx.mate_pos = Some([5.0, 64.0, 0.0]);
            ctx.held_item = Some(396);
            ctx.target = Some([10.0, 64.0, 0.0]);
        });
        assert_eq!(idx, Some(2), "mule Tempt (no MateNear row segment)");
        // Skeleton horse: no tempt foods and no MateNear — a love
        // ctx with food held falls through to WanderLand (its only
        // MOVE goal left): Swim0 Panic1 FollowParent2 WanderLand3.
        let mut sched = species_scheduler(&params(AnimalKind::SkeletonHorse));
        let mut e = grounded_entity();
        let (idx, _) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.love_ticks = 600;
            ctx.mate_pos = Some([5.0, 64.0, 0.0]);
            ctx.held_item = Some(396);
            ctx.target = Some([10.0, 64.0, 0.0]);
            ctx.tick_count = 0;
        });
        assert_eq!(idx, Some(3), "skeleton horse WanderLand");
    }

    #[test]
    fn scheduler_ocelot_wild_avoid_vs_sneak_tempt_and_tamed_swap() {
        // Wild row (9 goals): Swim0 AvoidPlayer1 Panic2 Tempt3
        // Tempt4 PreyAttack5 WanderLand6 IdleLook7 WatchClosest8.
        let mut sched = species_scheduler(&params(AnimalKind::Ocelot));
        assert_eq!(sched.goals.len(), 9);
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(42);
        // Player at 5 blocks, empty hand: AvoidPlayer (index 1)
        // flees before Panic/Tempt can run.
        let (idx, vel) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.player_pos = Some([5.0, 64.0, 0.0]);
        });
        assert_eq!(idx, Some(1), "AvoidPlayer");
        assert!(vel[0] < 0.0, "flees player at +x: {vel:?}");
        // Sneaking with fish + bridge tempt target: AvoidPlayer
        // stands down and Tempt (index 3) approaches.
        let mut sched = species_scheduler(&params(AnimalKind::Ocelot));
        let mut e = grounded_entity();
        let (idx, vel) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.player_pos = Some([5.0, 64.0, 0.0]);
            ctx.player_sneaking = true;
            ctx.held_item = Some(349);
            ctx.target = Some([5.0, 64.0, 0.0]);
        });
        assert_eq!(idx, Some(3), "sneak+fish: Tempt approaches");
        assert!(vel[0] > 0.0, "approaches held fish at +x: {vel:?}");
        // Tamed swap: index 1 is now PreyAttack (needs a
        // target), and FollowOwner sits at index 2.
        let mut sched = tamed_scheduler(&params(AnimalKind::Ocelot));
        let mut e = grounded_entity();
        let (idx, _) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.player_pos = Some([5.0, 64.0, 0.0]);
        });
        assert_eq!(idx, Some(2), "tamed ocelot FollowOwner at 2");
        let mut sched = tamed_scheduler(&params(AnimalKind::Wolf));
        let mut e = grounded_entity();
        let (idx, vel) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.player_pos = Some([10.0, 64.0, 0.0]);
            ctx.sitting = false;
        });
        assert_eq!(idx, Some(2), "tamed wolf FollowOwner at 2");
        assert!(vel[0] > 0.0, "follows owner at +x: {vel:?}");
        // Sitting tamed wolf: FollowOwner blocked, no target =>
        // falls to WanderLand (index 3 in the tamed row).
        let mut sched = tamed_scheduler(&params(AnimalKind::Wolf));
        let mut e = grounded_entity();
        let (idx, _) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.player_pos = Some([10.0, 64.0, 0.0]);
            ctx.sitting = true;
            ctx.tick_count = 0;
        });
        assert_eq!(idx, Some(3), "sitting: WanderLand (FollowOwner gated)");
    }

    #[test]
    fn scheduler_bat_and_squid_species_rows() {
        // Bat: BatFlutter0 WatchClosest1.
        let mut sched = species_scheduler(&params(AnimalKind::Bat));
        assert_eq!(sched.goals.len(), 2);
        let mut e = grounded_entity();
        e.on_ground = false;
        let mut rng = JavaRandom::new(21);
        let (idx, vel) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.ceiling_dist = 16.0;
            ctx.tick_count = 5;
        });
        assert_eq!(idx, Some(0), "BatFlutter flies in open sky");
        let mag = (vel[0] * vel[0] + vel[2] * vel[2]).sqrt();
        assert!(
            approx(mag, f64::from(BAT_FLY_SPEED), 1e-9),
            "flight speed via scheduler: {vel:?}"
        );
        // Squid species row delegates to squid_scheduler (index 0
        // SquidSwim in water, already pinned on the primitive).
        let mut sched = species_scheduler(&params(AnimalKind::Squid));
        assert_eq!(sched.goals.len(), 2);
        let mut e = grounded_entity();
        let (idx, vel) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.in_water = true;
            ctx.tick_count = 0;
        });
        assert_eq!(idx, Some(0), "SquidSwim via species_scheduler");
        assert!(approx(vel[1], SQUID_RISE_VEL_Y, 1e-12));
    }

    // -- Wave 6: edge-aware wander ------------------------------------------

    #[test]
    fn wanderland_out_of_bounds_repick_zero_vel_existing_draws_only() {
        // Fake ctx: no wall ahead (`ahead_blocked` false throughout),
        // only the walk-bounds probe fires — turn-away must still run.
        let mut e = grounded_entity();
        e.yaw = 10.0;
        let mut rng = JavaRandom::new(42);
        let mut goal = WanderLand::new(WALK);
        let mut ctx = AiContext::with_rng(&mut e, &mut rng);
        ctx.tick_count = 0;
        ctx.ahead_blocked = false;
        ctx.ahead_out_of_bounds = true;
        assert!(goal.can_use(&ctx), "bounds edge does not block can_use");
        goal.tick(&mut ctx);
        // Replicate the existing draw discipline exactly: begin_bout
        // heading float + bout-length int_bound, then the shared
        // repick loop (≤8 heading floats, +137° fallback).
        let mut expect = JavaRandom::new(42);
        let begin_heading = expect.next_float() * 360.0;
        let bout = 40 + (expect.next_int_bound(81) as u32);
        let mut repicked = norm360(begin_heading + 137.0);
        for _ in 0..8 {
            let cand = expect.next_float() * 360.0;
            if (cand - begin_heading).abs() > 1e-6 {
                repicked = cand;
                break;
            }
        }
        assert!(
            (goal.heading_deg - begin_heading).abs() > 1e-6,
            "out-of-bounds tick must repick away from bout heading {begin_heading}, got {}",
            goal.heading_deg
        );
        assert!(
            approx(f64::from(goal.heading_deg), f64::from(repicked), 1e-6),
            "repick uses the existing heading draw: {} vs replicated {repicked}",
            goal.heading_deg
        );
        assert_eq!(
            ctx.rng.as_deref().unwrap().raw_seed(),
            expect.raw_seed(),
            "out-of-bounds repick consumed exactly the existing heading draws"
        );
        assert!(
            approx(ctx.entity.vel[0], 0.0, 1e-12) && approx(ctx.entity.vel[2], 0.0, 1e-12),
            "out-of-bounds tick must not walk, vel={:?}",
            ctx.entity.vel
        );
        assert_eq!(
            goal.ticks_left, bout,
            "bout clock frozen while out of bounds"
        );
        assert!(approx(
            f64::from(ctx.entity.yaw),
            f64::from(goal.heading_deg),
            1e-6
        ));
        // Probe clears: walk resumes along the repicked heading and
        // the bout clock advances again.
        ctx.tick_count = 1;
        ctx.ahead_out_of_bounds = false;
        goal.tick(&mut ctx);
        assert!(approx(vel_xz_mag(ctx.entity), f64::from(WALK), 1e-9));
        assert_eq!(
            goal.ticks_left,
            bout - 1,
            "bout clock resumes after the edge"
        );
    }

    #[test]
    fn hopmove_out_of_bounds_grounded_turns_away_airborne_committed() {
        // Grounded: same turn-away as ahead_blocked, no wall probe set.
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(11);
        let mut goal = hop_phase_goal(0.3, 10.0);
        let mut ctx = AiContext::with_rng(&mut e, &mut rng);
        ctx.tick_count = 3;
        ctx.ahead_blocked = false;
        ctx.ahead_out_of_bounds = true;
        goal.tick(&mut ctx);
        assert!(
            (goal.heading_deg - 10.0).abs() > 1e-6,
            "grounded out-of-bounds must repick away from 10, got {}",
            goal.heading_deg
        );
        assert!(
            approx(ctx.entity.vel[1], 0.0, 1e-12),
            "no hop launched toward the bounds edge: {:?}",
            ctx.entity.vel
        );
        assert!(approx(ctx.entity.vel[0], 0.0, 1e-12) && approx(ctx.entity.vel[2], 0.0, 1e-12));
        assert_eq!(
            goal.ticks_left, 30,
            "bout clock does not advance at the edge"
        );
        assert!(approx(
            f64::from(ctx.entity.yaw),
            f64::from(goal.heading_deg),
            1e-6
        ));
        // No-rng fallback: deterministic +137° turn, zero draws exist
        // to consume (existing WanderLand-parity fallback).
        let mut e2 = grounded_entity();
        let mut goal2 = hop_phase_goal(0.3, 10.0);
        let mut ctx2 = AiContext::new(&mut e2);
        ctx2.tick_count = 3;
        ctx2.ahead_out_of_bounds = true;
        goal2.tick(&mut ctx2);
        assert!(
            approx(f64::from(goal2.heading_deg), 147.0, 1e-6),
            "no-rng repick fallback is +137° (10 -> 147), got {}",
            goal2.heading_deg
        );
        // Airborne: the arc is committed — probe ignored entirely.
        let mut e3 = grounded_entity();
        e3.on_ground = false;
        e3.vel = [0.0, -0.2, 0.0];
        let mut rng3 = JavaRandom::new(11);
        let mut goal3 = hop_phase_goal(0.3, 10.0);
        let mut ctx3 = AiContext::with_rng(&mut e3, &mut rng3);
        ctx3.tick_count = 4;
        ctx3.ahead_out_of_bounds = true;
        goal3.tick(&mut ctx3);
        assert!(
            approx(f64::from(goal3.heading_deg), 10.0, 1e-12),
            "airborne heading unchanged at a bounds edge, got {}",
            goal3.heading_deg
        );
        assert!(
            approx(ctx3.entity.vel[1], -0.2, 1e-12),
            "airborne vel_y untouched: {:?}",
            ctx3.entity.vel
        );
        assert!(approx(
            vel_xz_mag(ctx3.entity),
            f64::from(0.3_f32) * HOP_AIR_DRIFT_FACTOR,
            1e-9
        ));
        assert_eq!(goal3.ticks_left, 29, "airborne bout clock advances");
    }

    // -- Wave 6: PreyAttack ---------------------------------------------------

    #[test]
    fn preyattack_delegates_chase_melee_cooldown_zero_rng() {
        let mut goal = PreyAttack::new(0.3, 4.0);
        assert_eq!(goal.mutex(), MUTEX_MOVE, "delegates AttackOnCollide mutex");
        assert!(approx(
            f64::from(goal.inner.speed),
            f64::from(0.3_f32),
            1e-12
        ));
        assert!(approx(f64::from(goal.inner.damage), 4.0, 1e-12));
        assert!(approx(PREY_STALL_PROGRESS_EPSILON, 0.05, 1e-12));
        assert_eq!(PREY_STALL_LIMIT_TICKS, 200);
        assert_eq!(PREY_STALL_COOLDOWN_TICKS, 100);
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(42);
        let mut ctx = AiContext::with_rng(&mut e, &mut rng);
        let seed = |c: &AiContext| c.rng.as_deref().unwrap().raw_seed();
        let before = seed(&ctx);
        ctx.target = Some([10.0, 64.0, 0.0]);
        ctx.tick_count = 0;
        assert!(goal.can_use(&ctx), "target present: engages");
        assert_eq!(seed(&ctx), before, "can_use consumed no RNG draw");
        goal.tick(&mut ctx);
        assert!(
            ctx.entity.vel[0] > 0.0,
            "chases prey at +x: {:?}",
            ctx.entity.vel
        );
        assert!(
            approx(vel_xz_mag(ctx.entity), f64::from(0.3_f32), 1e-9),
            "attack speed"
        );
        assert!(
            approx(f64::from(ctx.damage_dealt), 0.0, 1e-12),
            "out of melee"
        );
        assert_eq!(seed(&ctx), before, "chase tick consumed no RNG draw");
        // Melee: inner damage + 20t cooldown reused unchanged.
        ctx.target = Some([1.0, 64.0, 0.0]);
        ctx.tick_count = 1;
        goal.tick(&mut ctx);
        assert!(
            approx(f64::from(ctx.damage_dealt), 4.0, 1e-12),
            "melee damage via delegation, got {}",
            ctx.damage_dealt
        );
        assert_eq!(goal.inner.cooldown, 20, "inner AttackOnCollide cooldown");
        ctx.tick_count = 2;
        goal.tick(&mut ctx);
        assert!(
            approx(f64::from(ctx.damage_dealt), 4.0, 1e-12),
            "inner cooldown blocks the immediate second hit"
        );
        assert_eq!(seed(&ctx), before, "melee ticks consumed no RNG draws");
        // No target: inactive (inner AttackOnCollide gate).
        ctx.target = None;
        assert!(!goal.can_use(&ctx));
        assert_eq!(seed(&ctx), before);
    }

    #[test]
    fn preyattack_stall_timeout_cooldown_then_resume() {
        let mut goal = PreyAttack::new(0.3, 4.0);
        let mut e = grounded_entity(); // pos [0,64,0], never stepped: stuck chase
        let mut rng = JavaRandom::new(42);
        let mut ctx = AiContext::with_rng(&mut e, &mut rng);
        let seed = |c: &AiContext| c.rng.as_deref().unwrap().raw_seed();
        let before = seed(&ctx);
        ctx.target = Some([10.0, 64.0, 0.0]);
        // Tick 0 counts as progress (last_dist=+inf baseline); ticks
        // 1..=200 accumulate since_progress 1..=200 without triggering.
        for t in 0..=200u64 {
            ctx.tick_count = t;
            assert!(goal.can_use(&ctx), "tick {t} still engaging");
            goal.tick(&mut ctx);
            assert!(
                approx(ctx.entity.vel[0], f64::from(0.3_f32), 1e-9),
                "tick {t} delegates chase toward the stuck target: {:?}",
                ctx.entity.vel
            );
            assert_eq!(
                goal.since_progress, t as u32,
                "no-progress counter at tick {t}"
            );
            assert_eq!(
                goal.cooldown_until_tick, 0,
                "no cooldown before the trigger"
            );
            assert_eq!(goal.cooldown_ticks_left, 0);
        }
        // Tick 201: since would reach 201 > 200 — stall trigger.
        ctx.tick_count = 201;
        goal.tick(&mut ctx);
        assert!(
            approx(ctx.entity.vel[0], 0.0, 1e-12) && approx(ctx.entity.vel[2], 0.0, 1e-12),
            "trigger tick zeroes horizontal velocity: {:?}",
            ctx.entity.vel
        );
        assert_eq!(goal.since_progress, 0, "tracker reset on trigger");
        assert!(
            goal.last_dist.is_infinite(),
            "tracker baseline reset on trigger"
        );
        assert_eq!(
            goal.cooldown_until_tick, 301,
            "cooldown_until = trigger tick + 100"
        );
        assert_eq!(goal.cooldown_ticks_left, PREY_STALL_COOLDOWN_TICKS);
        assert_eq!(seed(&ctx), before, "stall ticks consumed no RNG draws");
        // Cooldown suppresses even a melee-range target: a direct
        // tick deals no damage and only zeroes velocity.
        ctx.target = Some([1.0, 64.0, 0.0]);
        ctx.tick_count = 250;
        assert!(
            !goal.can_use(&ctx),
            "can_use false inside the stall cooldown"
        );
        goal.tick(&mut ctx);
        assert!(
            approx(f64::from(ctx.damage_dealt), 0.0, 1e-12),
            "no melee damage during stall cooldown, got {}",
            ctx.damage_dealt
        );
        assert!(
            approx(ctx.entity.vel[0], 0.0, 1e-12) && approx(ctx.entity.vel[2], 0.0, 1e-12),
            "direct cooldown tick keeps velocity zeroed: {:?}",
            ctx.entity.vel
        );
        ctx.target = Some([10.0, 64.0, 0.0]);
        ctx.tick_count = 300;
        assert!(!goal.can_use(&ctx), "still cooling at trigger+99");
        // Resume exactly at expiry: delegates the chase again.
        ctx.tick_count = 301;
        assert!(goal.can_use(&ctx), "cooldown expires at tick+100");
        goal.tick(&mut ctx);
        assert!(
            approx(ctx.entity.vel[0], f64::from(0.3_f32), 1e-9),
            "resume tick delegates chase again: {:?}",
            ctx.entity.vel
        );
        assert_eq!(goal.cooldown_until_tick, 0, "cooldown cleared on resume");
        assert_eq!(goal.cooldown_ticks_left, 0);
        assert_eq!(goal.since_progress, 0, "fresh baseline counts as progress");
        assert_eq!(seed(&ctx), before, "cooldown/resume consumed no RNG draws");
    }

    #[test]
    fn preyattack_progress_epsilon_target_loss_and_sustained_close() {
        // Epsilon boundary (0.05, per-tick): a 0.04 decrease does not
        // count, a following 0.06 decrease resets the counter.
        let mut goal = PreyAttack::new(0.3, 4.0);
        goal.last_dist = 10.0;
        goal.since_progress = 7;
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(1);
        let mut ctx = AiContext::with_rng(&mut e, &mut rng);
        ctx.target = Some([9.96, 64.0, 0.0]);
        ctx.tick_count = 0;
        goal.tick(&mut ctx);
        assert_eq!(goal.since_progress, 8, "0.04 decrease is not progress");
        assert!(approx(goal.last_dist, 9.96, 1e-9));
        ctx.target = Some([9.90, 64.0, 0.0]);
        ctx.tick_count = 1;
        goal.tick(&mut ctx);
        assert_eq!(goal.since_progress, 0, "0.06 decrease resets the counter");
        ctx.tick_count = 2;
        goal.tick(&mut ctx);
        assert_eq!(
            goal.since_progress, 1,
            "unchanged distance accumulates again"
        );

        // Sustained closing never arms the cooldown (entity steps
        // into each delegated velocity; arrival oscillates around
        // the target with progress on alternating ticks).
        let mut g2 = PreyAttack::new(0.3, 4.0);
        let mut e2 = grounded_entity();
        let mut rng2 = JavaRandom::new(2);
        let mut c2 = AiContext::with_rng(&mut e2, &mut rng2);
        c2.target = Some([10.0, 64.0, 0.0]);
        for t in 0..300u64 {
            c2.tick_count = t;
            assert!(g2.can_use(&c2), "closing chase stays engaged at tick {t}");
            g2.tick(&mut c2);
            assert_eq!(
                g2.cooldown_ticks_left, 0,
                "no stall cooldown while closing, tick {t}"
            );
            assert_eq!(g2.cooldown_until_tick, 0, "tick {t}");
            step_pos(c2.entity);
        }

        // Target loss resets the tracker (fresh +inf baseline next).
        let mut g3 = PreyAttack::new(0.3, 4.0);
        let mut e3 = grounded_entity();
        let mut rng3 = JavaRandom::new(3);
        let mut c3 = AiContext::with_rng(&mut e3, &mut rng3);
        c3.target = Some([10.0, 64.0, 0.0]);
        for t in 0..50u64 {
            c3.tick_count = t;
            g3.tick(&mut c3);
        }
        assert_eq!(g3.since_progress, 49, "50 stuck ticks accumulate 0..49");
        c3.target = None;
        c3.tick_count = 50;
        g3.tick(&mut c3);
        assert_eq!(g3.since_progress, 0, "target loss resets the counter");
        assert!(
            g3.last_dist.is_infinite(),
            "target loss resets the baseline"
        );
        c3.target = Some([5.0, 64.0, 0.0]);
        c3.tick_count = 51;
        g3.tick(&mut c3);
        assert_eq!(
            g3.since_progress, 0,
            "new target first tick counts as progress"
        );
        assert!(approx(g3.last_dist, 5.0, 1e-9));
    }

    #[test]
    fn prey_rows_use_preattack_at_same_indices_counts_unchanged() {
        // Counts pinned (same slots the plain AttackOnCollide held).
        assert_eq!(species_scheduler(&params(AnimalKind::Wolf)).goals.len(), 5);
        assert_eq!(tamed_scheduler(&params(AnimalKind::Wolf)).goals.len(), 6);
        assert_eq!(
            species_scheduler(&params(AnimalKind::Ocelot)).goals.len(),
            9
        );
        assert_eq!(tamed_scheduler(&params(AnimalKind::Ocelot)).goals.len(), 9);
        // Wave 6 §7.2: Mooshroom row = cow row exactly (same count,
        // no Graze) — first idle tick reaches WanderLand at index 5.
        assert_eq!(
            species_scheduler(&params(AnimalKind::Mooshroom))
                .goals
                .len(),
            species_scheduler(&params(AnimalKind::Cow)).goals.len(),
            "mooshroom scheduler = cow scheduler"
        );
        let mut sched = species_scheduler(&params(AnimalKind::Mooshroom));
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(42);
        let (idx, _) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.tick_count = 0;
        });
        assert_eq!(idx, Some(5), "mooshroom WanderLand at the cow index 5");
        // Wild wolf: PreyAttack at index 1 chases at attack speed.
        let mut sched = species_scheduler(&params(AnimalKind::Wolf));
        let mut e = grounded_entity();
        let mut rng = JavaRandom::new(42);
        let expect = f64::from(attack_speed(&params(AnimalKind::Wolf)));
        let (idx, vel) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.target = Some([10.0, 64.0, 0.0]);
            ctx.tick_count = 0;
        });
        assert_eq!(idx, Some(1), "wild wolf PreyAttack");
        assert!(vel[0] > 0.0, "chases prey at +x: {vel:?}");
        assert!(
            approx((vel[0] * vel[0] + vel[2] * vel[2]).sqrt(), expect, 1e-9),
            "wild wolf attack speed {expect}: {vel:?}"
        );
        // Tamed wolf: PreyAttack still index 1 (before FollowOwner).
        let mut sched = tamed_scheduler(&params(AnimalKind::Wolf));
        let mut e = grounded_entity();
        let (idx, vel) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.target = Some([10.0, 64.0, 0.0]);
            ctx.tick_count = 0;
        });
        assert_eq!(idx, Some(1), "tamed wolf PreyAttack");
        assert!(vel[0] > 0.0, "chases prey at +x: {vel:?}");
        // Wild ocelot: PreyAttack at index 5 (after Swim, AvoidPlayer,
        // Panic, Tempt×2) when no flee/fish goal claims the tick.
        let mut sched = species_scheduler(&params(AnimalKind::Ocelot));
        let mut e = grounded_entity();
        let expect = f64::from(attack_speed(&params(AnimalKind::Ocelot)));
        let (idx, vel) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.target = Some([10.0, 64.0, 0.0]);
            ctx.tick_count = 0;
        });
        assert_eq!(idx, Some(5), "wild ocelot PreyAttack");
        assert!(vel[0] > 0.0, "chases prey at +x: {vel:?}");
        assert!(
            approx((vel[0] * vel[0] + vel[2] * vel[2]).sqrt(), expect, 1e-9),
            "wild ocelot attack speed {expect}: {vel:?}"
        );
        // Tamed ocelot: PreyAttack at index 1 (before FollowOwner).
        let mut sched = tamed_scheduler(&params(AnimalKind::Ocelot));
        let mut e = grounded_entity();
        let (idx, _) = sched_tick(&mut sched, &mut e, &mut rng, |ctx| {
            ctx.target = Some([10.0, 64.0, 0.0]);
            ctx.tick_count = 0;
        });
        assert_eq!(idx, Some(1), "tamed ocelot PreyAttack");
    }

    #[test]
    fn preyattack_probes_leave_nonprey_seed_sequence_unchanged() {
        // Interleave a prey chase (can_use + tick, own entity) into
        // the non-prey WanderLand/IdleLook seeded sequence on the
        // SAME rng stream: PreyAttack draws zero RNG, so the
        // sequence must be bit-identical to the unprobed one.
        fn with_prey_probes(seed: i64) -> Vec<(f32, f32)> {
            let mut e = grounded_entity();
            let mut prey_e = grounded_entity();
            let mut rng = JavaRandom::new(seed);
            let mut wander = WanderLand::new(WALK);
            let mut idle = IdleLook::new();
            let mut prey = PreyAttack::new(0.3, 4.0);
            let mut out = Vec::new();
            // Carried across per-iteration ctxs, mirroring
            // `seeded_sequence`'s single reused ctx (its
            // head_yaw_add persists through wander ticks).
            let mut head_yaw_add = 0.0f32;
            for t in 0..300u64 {
                // Per-iteration ctx so its rng borrow ends before
                // the prey probe borrows the same stream.
                let tup = {
                    let mut ctx = AiContext::with_rng(&mut e, &mut rng);
                    ctx.tick_count = t;
                    ctx.ahead_blocked = false;
                    ctx.ahead_out_of_bounds = false;
                    ctx.head_yaw_add = head_yaw_add;
                    if wander.can_use(&ctx) {
                        wander.tick(&mut ctx);
                        step_pos(ctx.entity);
                    } else if idle.can_use(&ctx) {
                        idle.tick(&mut ctx);
                    }
                    head_yaw_add = ctx.head_yaw_add;
                    (wander.heading_deg, ctx.head_yaw_add)
                };
                {
                    let mut pc = AiContext::with_rng(&mut prey_e, &mut rng);
                    pc.tick_count = t;
                    pc.target = Some([10.0, 64.0, 0.0]);
                    assert!(prey.can_use(&pc), "prey probe engages at tick {t}");
                    prey.tick(&mut pc);
                    step_pos(pc.entity);
                }
                out.push(tup);
            }
            out
        }
        for seed in [42_i64, 777] {
            assert_eq!(
                with_prey_probes(seed),
                seeded_sequence(seed),
                "seed {seed}: PreyAttack probes must not perturb the non-prey sequence"
            );
        }
    }
}
