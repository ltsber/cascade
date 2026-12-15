//! Wave 4 (I4) — passive-animal AI goals + species scheduler factory.
//!
//! Spec: `docs/waves/wave-04-spec.md` §6 (factory/priorities), §5 (frozen
//! additive `AiContext` probe/pose fields: `ahead_blocked`,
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
//! | `Mate` / `AvoidEntity` / attacks | no | Out of Wave-4 scope (breeding/hostiles are later waves). |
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
//!   the new heading. A stuck check (commanded to move, on ground, next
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
    AiContext, AiScheduler, FollowParent, Goal, Panic, Swim, Tempt, WatchClosest, MUTEX_LOOK,
    MUTEX_MOVE,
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

/// Species tempt-food table (mirrors the `tempt_foods` the I5/I6
/// `SpeciesParams` consts carry; single source for goal-level callers).
pub fn tempt_foods_for(kind: AnimalKind) -> &'static [u16] {
    match kind {
        AnimalKind::Pig => PIG_TEMPT_FOODS,
        AnimalKind::Sheep => SHEEP_TEMPT_FOODS,
        AnimalKind::Cow => COW_TEMPT_FOODS,
        AnimalKind::Chicken => CHICKEN_TEMPT_FOODS,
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
        let cur = self.heading_deg;
        for _ in 0..8 {
            let cand = pick_heading(ctx.rng.as_deref_mut(), cur);
            if (cand - cur).abs() > 1e-6 {
                self.heading_deg = cand;
                return;
            }
        }
        self.heading_deg = norm360(cur + 137.0);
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
        // Water/solid edge ahead for the *current* yaw: turn away and do
        // not walk this tick. The bout clock does not advance while
        // blocked, so the (new) heading walk resumes when the bridge
        // probe clears on a later tick.
        if ctx.ahead_blocked {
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
/// layer (see module docs).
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
            self.cooldown_ticks_left = GRAZE_COOLDOWN_TICKS as u32;
            self.next_eligible_tick = ctx.tick_count + GRAZE_COOLDOWN_TICKS;
            ctx.head_pitch = 0.0;
        }
    }
}

// ---------------------------------------------------------------------------
// Species scheduler factory (spec §6)
// ---------------------------------------------------------------------------

/// Build the scheduler from primitive species values (see
/// [`species_scheduler`] for the `SpeciesParams` entry point).
///
/// Priority order (index 0 first, spec §6):
/// `Swim`, `Panic`, one `Tempt` per food, `FollowParent`, `WanderLand`,
/// `IdleLook`, `WatchClosest{6.0}`, then `Graze` iff `graze_enabled`.
pub fn build_scheduler(
    walk_speed: f32,
    panic_speed: f32,
    tempt_foods: &[u16],
    graze_enabled: bool,
) -> AiScheduler {
    let mut sched = AiScheduler::new();
    sched.add_goal(Box::new(Swim));
    sched.add_goal(Box::new(Panic::new(panic_speed)));
    for &food in tempt_foods {
        let mut tempt = Tempt::new(food, TEMPT_STOP_DIST);
        tempt.speed = walk_speed * TEMPT_SPEED_FACTOR;
        sched.add_goal(Box::new(tempt));
    }
    sched.add_goal(Box::new(FollowParent));
    sched.add_goal(Box::new(WanderLand::new(walk_speed)));
    sched.add_goal(Box::new(IdleLook::new()));
    sched.add_goal(Box::new(WatchClosest::new(WATCH_RANGE)));
    if graze_enabled {
        sched.add_goal(Box::new(Graze::new()));
    }
    sched
}

/// Spec §6 factory: priority order and speeds/footprints straight from
/// the species params. Graze is enabled only for sheep.
pub fn species_scheduler(p: &SpeciesParams) -> AiScheduler {
    build_scheduler(
        p.walk_speed,
        p.panic_speed,
        p.tempt_foods,
        p.kind == AnimalKind::Sheep,
    )
}

/// Convenience for callers holding only the kind (uses the food table
/// above and the sheep graze flag). Speeds must still be supplied.
pub fn scheduler_for_kind(kind: AnimalKind, walk_speed: f32, panic_speed: f32) -> AiScheduler {
    build_scheduler(
        walk_speed,
        panic_speed,
        tempt_foods_for(kind),
        kind == AnimalKind::Sheep,
    )
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::Entity;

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
        // Swim, Panic, Tempt*n, FollowParent, WanderLand, IdleLook,
        // WatchClosest = 6 + n; sheep adds Graze.
        assert_eq!(species_scheduler(&params(AnimalKind::Cow)).goals.len(), 7);
        assert_eq!(
            species_scheduler(&params(AnimalKind::Sheep)).goals.len(),
            8 // 1 food + Graze last
        );
        assert_eq!(species_scheduler(&params(AnimalKind::Pig)).goals.len(), 8);
        assert_eq!(
            species_scheduler(&params(AnimalKind::Chicken)).goals.len(),
            9
        );
        assert_eq!(
            build_scheduler(WALK, PANIC_SPEED, COW_TEMPT_FOODS, true)
                .goals
                .len(),
            8
        );
        assert_eq!(
            scheduler_for_kind(AnimalKind::Sheep, WALK, PANIC_SPEED)
                .goals
                .len(),
            8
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
        assert_eq!(idx, Some(2)); // Tempt (cow: single food)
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
        assert_eq!(idx, Some(3)); // FollowParent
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
        assert_eq!(idx, Some(4)); // WanderLand (cow)
        let mag = (vel[0] * vel[0] + vel[2] * vel[2]).sqrt();
        let expect = f64::from(params(AnimalKind::Cow).walk_speed);
        assert!(approx(mag, expect, 1e-9), "wander at walk speed");
    }

    #[test]
    fn scheduler_pig_tempt_carrot_and_potato_wheat_control() {
        // Pig indices: Swim0 Panic1 Tempt(carrot)2 Tempt(potato)3
        // FollowParent4 WanderLand5 ...
        for (item, expect_idx) in [(ITEM_CARROT, Some(2)), (ITEM_POTATO, Some(3))] {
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
        assert_eq!(idx, Some(5)); // falls through to WanderLand
    }

    #[test]
    fn scheduler_chicken_tempt_each_seed() {
        // Chicken indices: Tempt at 2 (295), 3 (361), 4 (362).
        for (item, expect_idx) in [
            (ITEM_WHEAT_SEEDS, Some(2)),
            (ITEM_PUMPKIN_SEEDS, Some(3)),
            (ITEM_MELON_SEEDS, Some(4)),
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
        assert_eq!(idx, Some(4)); // WanderLand again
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
            if idx == Some(4) {
                saw_wander = true;
            }
            if idx == Some(5) {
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
}
