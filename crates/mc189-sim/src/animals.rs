//! Wave-4 animal framework (spec §5, implementer I3): spawn/hurt/tick for
//! pig/sheep/cow/chicken on top of the existing entity, goal and collision
//! systems. Nothing here forks those systems: animals own an [`Entity`]
//! (degrees yaw), an [`AiScheduler`] and wrapper-only state (age, hurt /
//! panic timers, love, egg timer, pose outputs, probe results); movement
//! is integrated by mirroring each animal into a temporary
//! [`PlayerBody`] (radians) and calling [`crate::collision::move_entity`].
//!
//! Tick bridge (spec §5 steps 1–7, frozen numbers):
//! 1. Probe the world per animal (`in_water` = any overlapped block
//!    `is_liquid`; `standing_on_grass` = block below feet is id 2;
//!    `ahead_blocked` = solid-or-liquid block 1.0 ahead of the feet
//!    centre at feet level, along yaw) and build an [`AiContext`]
//!    (`hurt_recently = panic_ticks > 0`, attacker from the stored hurt,
//!    `target = Some(player_pos)` iff the held item is a tempt food,
//!    `parent_pos = None` in Wave 4, `is_baby`/`love_ticks` copied).
//! 2. Run the animal's scheduler (goals are I4's `animal_goals` factory;
//!    a freshly spawned animal has an empty scheduler until the caller
//!    installs one).
//! 3. Vertical: dry gravity is applied *pre-move* as
//!    `vy = (vy - GRAVITY_PER_TICK) * GRAVITY_DRAG`, chicken fall clamp
//!    `vy >= -fall_clamp` while falling, then the `PlayerBody` mirror
//!    move; in water the post-move rule `vy = vy * WATER_DRAG -
//!    LIQUID_GRAVITY_PER_TICK` applies instead (FIXA2 constants reused
//!    from `player`, never re-declared). `on_ground => vy = 0`, then the
//!    player-parity small-`|vy|` snap (`SMALL_VY_SNAP`).
//! 4. Jump assist: `collided_horizontally && on_ground` after a tick in
//!    which a MOVE goal ran arms a one-tick `jump_pending` flag; the next
//!    tick sets `vy = JUMP_VELOCITY` pre-move (1-block ledges; the 0.6
//!    collision step assist already handles slabs). Liquid wins over the
//!    jump, mirroring `PlayerBody::tick`.
//! 5. `walk_phase += horiz_dist * 5.2`; timers count down (`panic_ticks`
//!    window [`PANIC_WINDOW_TICKS`]); chicken egg timer fires
//!    [`AnimalEvent::LayEgg`] and resets.
//! 6. Death (`health <= 0`) emits [`AnimalEvent::Died`] and removes the
//!    animal at the end of its tick; otherwise
//!    [`crate::entities::can_despawn`] decides (its RNG-draw contract is
//!    untouched: one `next_int_bound(800)` draw iff non-persistent and
//!    `32 < dist <= 128`, exactly once per living animal per tick, in
//!    spawn order; a dead animal consumes no despawn draw).
//!
//! Determinism (F5): one [`JavaRandom`] per [`AnimalWorld`], seeded in
//! [`AnimalWorld::new`]; goals, egg resets and despawn draws all draw
//! from that single stream in spawn order, so same seed + same world +
//! same inputs ⇒ same trajectories.
//!
//! Deviations forced by this brief (flagged for the integrator / R2):
//! - The brief forbids editing `entities.rs`, so the spec §5 additive
//!   `AiContext` fields were added by the integrator after I3 landed;
//!   the bridge now copies probes `AnimalState -> AiContext` before the
//!   scheduler and pose outputs back after (step 2). Everything else in
//!   step 1 uses existing `AiContext` fields verbatim.
//! - `ahead_blocked` probe distance: spec §5 says both "2-ahead probe"
//!   and "at feet+1 ahead". Implemented as 1.0 block ahead of the feet
//!   centre at feet level ([`AHEAD_PROBE_DIST`]) — one block beyond the
//!   leading footprint for Wave-4 sizes, and the feet row is what a
//!   1-deep pool or 1-block wall occupies. R2 to confirm.
//! - Baby AABB scales *both* width and height by `baby_scale` (spec
//!   step 3 shorthand shows only height; §5 "Baby: AABB ×0.5" governs).
//! - [`AnimalEvent`] is exactly the spec §5 enum: there is no spawn or
//!   love variant (spawn returns the id; love is wrapper countdown
//!   state, inert in Wave 4).

use crate::collision::move_entity;
use crate::entities::{can_despawn, dist, AiContext, AiScheduler, Entity, MUTEX_MOVE};
use crate::player::{
    BlockWorld, PlayerBody, GRAVITY_DRAG, GRAVITY_PER_TICK, JUMP_VELOCITY, LIQUID_GRAVITY_PER_TICK,
    SMALL_VY_SNAP, WATER_DRAG,
};
use mc189_java_math::JavaRandom;

/// Ticks the panic (flee) window stays armed after a hurt (candidate,
/// spec §5 step 6 — frozen after R3).
pub const PANIC_WINDOW_TICKS: u32 = 30;
/// Ticks the hurt flash (`hurt_ticks`) stays visible after a hurt.
pub const HURT_FLASH_TICKS: u32 = 10;
/// `walk_phase` advance per block of horizontal travel (spec §5 step 5).
pub const WALK_PHASE_PER_BLOCK: f64 = 5.2;
/// `ahead_blocked` probe distance ahead of the feet centre (see module
/// docs for the spec-wording resolution).
pub const AHEAD_PROBE_DIST: f64 = 1.0;
/// Chicken egg timer: `EGG_TIMER_BASE + rng.next_int_bound(EGG_TIMER_BOUND)`
/// at spawn and after each lay (spec §5 step 6).
pub const EGG_TIMER_BASE: u32 = 6000;
pub const EGG_TIMER_BOUND: i32 = 6000;

/// The four Wave-4 species. Spawn ids 90..=93 (`crate::entities` MOB_TABLE).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AnimalKind {
    Pig,
    Sheep,
    Cow,
    Chicken,
}

impl AnimalKind {
    /// SpawnMob type id (wire `0x0F` namespace).
    pub fn spawn_type(&self) -> u16 {
        match self {
            AnimalKind::Pig => 90,
            AnimalKind::Sheep => 91,
            AnimalKind::Cow => 92,
            AnimalKind::Chicken => 93,
        }
    }

    /// The canonical [`SpeciesParams`] for this kind.
    pub fn params(&self) -> &'static SpeciesParams {
        match self {
            AnimalKind::Pig => &PIG_PARAMS,
            AnimalKind::Sheep => &SHEEP_PARAMS,
            AnimalKind::Cow => &COW_PARAMS,
            AnimalKind::Chicken => &CHICKEN_PARAMS,
        }
    }

    /// All Wave-4 kinds, in spawn-id order.
    pub fn all() -> [AnimalKind; 4] {
        [
            AnimalKind::Pig,
            AnimalKind::Sheep,
            AnimalKind::Cow,
            AnimalKind::Chicken,
        ]
    }
}

/// Per-species tuning (spec §5). Width/height are the MOB_TABLE sizes;
/// health RECALL-HIGH (pig 10 / sheep 8 / cow 10 / chicken 4); speeds are
/// F7 goal-native candidates (walk ≈0.20–0.24, panic ≈0.33–0.38
/// blocks/tick displacement); tempt foods are raw 1.8.9 item ids.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpeciesParams {
    pub kind: AnimalKind,
    pub spawn_type: u16,
    pub width: f32,
    pub height: f32,
    pub health: f32,
    pub walk_speed: f32,
    pub panic_speed: f32,
    pub tempt_foods: &'static [u16],
    /// Terminal fall speed clamp (chicken 0.12, others 0 = unclamped).
    pub fall_clamp: f32,
    /// Baby AABB scale (0.5 for all Wave-4 species).
    pub baby_scale: f32,
}

/// Pig: 0.9×0.9, health 10, foods carrot 391 / potato 392.
pub const PIG_PARAMS: SpeciesParams = SpeciesParams {
    kind: AnimalKind::Pig,
    spawn_type: 90,
    width: 0.9,
    height: 0.9,
    health: 10.0,
    walk_speed: 0.22,
    panic_speed: 0.35,
    tempt_foods: &[391, 392],
    fall_clamp: 0.0,
    baby_scale: 0.5,
};

/// Sheep: 0.9×1.3, health 8, food wheat 296.
pub const SHEEP_PARAMS: SpeciesParams = SpeciesParams {
    kind: AnimalKind::Sheep,
    spawn_type: 91,
    width: 0.9,
    height: 1.3,
    health: 8.0,
    walk_speed: 0.20,
    panic_speed: 0.33,
    tempt_foods: &[296],
    fall_clamp: 0.0,
    baby_scale: 0.5,
};

/// Cow: 0.9×1.3, health 10, food wheat 296.
pub const COW_PARAMS: SpeciesParams = SpeciesParams {
    kind: AnimalKind::Cow,
    spawn_type: 92,
    width: 0.9,
    height: 1.3,
    health: 10.0,
    walk_speed: 0.21,
    panic_speed: 0.34,
    tempt_foods: &[296],
    fall_clamp: 0.0,
    baby_scale: 0.5,
};

/// Chicken: 0.4×0.7, health 4, foods wheat seeds 295 / pumpkin seeds 361 /
/// melon seeds 362, fall clamp 0.12.
pub const CHICKEN_PARAMS: SpeciesParams = SpeciesParams {
    kind: AnimalKind::Chicken,
    spawn_type: 93,
    width: 0.4,
    height: 0.7,
    health: 4.0,
    walk_speed: 0.24,
    panic_speed: 0.38,
    tempt_foods: &[295, 361, 362],
    fall_clamp: 0.12,
    baby_scale: 0.5,
};

/// One live animal: the shared [`Entity`] plus wrapper state that must
/// not go on `Entity` (spec §1.1: prefer wrapper, never edit `Entity`).
pub struct AnimalState {
    pub entity: Entity,
    pub params: &'static SpeciesParams,
    pub scheduler: AiScheduler,
    pub is_baby: bool,
    pub age_ticks: u32,
    /// Hurt-flash countdown (render tint); set to [`HURT_FLASH_TICKS`] by
    /// [`AnimalWorld::hurt`].
    pub hurt_ticks: u32,
    /// Panic (flee) window countdown; `hurt_recently` in the AI context
    /// is `panic_ticks > 0`.
    pub panic_ticks: u32,
    pub walk_phase: f64,
    /// Position before this tick's move (updated each tick by the bridge).
    pub prev_pos: [f64; 3],
    /// Chicken only; 0 for other species. Counts down to a lay event.
    pub egg_timer: u32,
    pub sheared: bool,
    /// Love-mode countdown (Wave 5 breeding wires the behaviour; Wave 4
    /// only counts it down and copies it into `AiContext`).
    pub love_ticks: u32,
    /// Attacker position stored by the last [`AnimalWorld::hurt`];
    /// cleared when the panic window expires.
    pub attacker_pos: Option<[f64; 3]>,
    /// Horizontal collision from the last bridge move (jump-assist input).
    pub collided_horizontally: bool,
    /// Vertical collision from the last bridge move.
    pub collided_vertically: bool,
    /// Pose outputs written by goals (spec §5 additive ctx fields live
    /// here until the integrator adds them to `AiContext` — see module
    /// docs); read by [`AnimalWorld::render_states`].
    pub head_yaw_add: f32,
    pub head_pitch: f32,
    /// World probe from the last tick (see module docs).
    pub standing_on_grass: bool,
    /// World probe from the last tick (see module docs).
    pub ahead_blocked: bool,
    /// Jump assist armed by last tick's move; consumed at the start of
    /// the next tick's vertical step. Bridge-internal.
    pub jump_pending: bool,
    /// Forces a [`AnimalEvent::Shear`] on the next tick even if `sheared`
    /// did not edge (explicit shear hooks set this; the edge detector on
    /// `sheared` covers hooks that only flip the flag).
    pub pending_shear: bool,
    /// `sheared` as last seen by the bridge (edge detection).
    pub shear_seen: bool,
}

impl AnimalState {
    /// Species kind (shortcut for `params.kind`).
    pub fn kind(&self) -> AnimalKind {
        self.params.kind
    }

    fn scale(&self) -> f32 {
        if self.is_baby {
            self.params.baby_scale
        } else {
            1.0
        }
    }

    /// Collision width (baby-scaled). This is the width mirrored into
    /// the bridge `PlayerBody`.
    pub fn effective_width(&self) -> f32 {
        self.params.width * self.scale()
    }

    /// Collision height (baby-scaled).
    pub fn effective_height(&self) -> f32 {
        self.params.height * self.scale()
    }
}

/// Events emitted by [`AnimalWorld::tick`] (spec §5 enum, verbatim).
/// `Hurt` events queued by [`AnimalWorld::hurt`] between ticks are
/// returned by the next tick, ahead of that tick's own events.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AnimalEvent {
    Hurt { id: u32, amount: f32 },
    Died { id: u32, kind: AnimalKind },
    Ambient { id: u32 },
    LayEgg { id: u32, pos: [f64; 3] },
    Shear { id: u32 },
}

/// Snapshot for the renderer (spec §5): pose inputs only, no scheduler
/// or entity references.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnimalRenderState {
    pub kind: AnimalKind,
    pub pos: [f64; 3],
    pub yaw_deg: f32,
    pub walk_phase: f64,
    pub head_yaw: f32,
    pub head_pitch: f32,
    pub is_baby: bool,
    pub hurt_ticks: u32,
    /// Airborne and moving down (`!on_ground && vel_y < 0`).
    pub falling: bool,
    /// World tick the snapshot was taken at (last completed tick).
    pub tick: u64,
    pub sheared: bool,
}

/// All live animals plus the single shared RNG stream (F5).
pub struct AnimalWorld {
    animals: Vec<AnimalState>,
    next_id: u32,
    rng: JavaRandom,
    tick_count: u64,
    pending_events: Vec<AnimalEvent>,
}

impl AnimalWorld {
    /// Empty world; ids start at 1; the RNG stream starts at `seed`.
    pub fn new(seed: i64) -> Self {
        Self {
            animals: Vec::new(),
            next_id: 1,
            rng: JavaRandom::new(seed),
            tick_count: 0,
            pending_events: Vec::new(),
        }
    }

    /// Spawn an animal of `params` at feet-centre `pos`. The entity's
    /// health/size come from `params` (sizes are the MOB_TABLE values —
    /// see the consts); babies get the `baby_scale` AABB via the bridge.
    /// Chicken spawn draws one `next_int_bound(6000)` for the initial egg
    /// timer (6000 + draw); other species draw nothing. The scheduler
    /// starts empty — install goals via [`AnimalState::scheduler`]
    /// (obtained through [`AnimalWorld::get_mut`]).
    pub fn spawn(&mut self, params: &'static SpeciesParams, pos: [f64; 3], baby: bool) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        let mut entity = Entity::mob(id, params.spawn_type, pos);
        entity.health = params.health;
        entity.width = params.width;
        entity.height = params.height;
        entity.eye_height = params.height * 0.85;
        let egg_timer = if params.kind == AnimalKind::Chicken {
            EGG_TIMER_BASE + self.rng.next_int_bound(EGG_TIMER_BOUND) as u32
        } else {
            0
        };
        self.animals.push(AnimalState {
            entity,
            params,
            scheduler: AiScheduler::new(),
            is_baby: baby,
            age_ticks: 0,
            hurt_ticks: 0,
            panic_ticks: 0,
            walk_phase: 0.0,
            prev_pos: pos,
            egg_timer,
            sheared: false,
            love_ticks: 0,
            attacker_pos: None,
            collided_horizontally: false,
            collided_vertically: false,
            head_yaw_add: 0.0,
            head_pitch: 0.0,
            standing_on_grass: false,
            ahead_blocked: false,
            jump_pending: false,
            pending_shear: false,
            shear_seen: false,
        });
        id
    }

    /// Apply `amount` damage to animal `id`. Returns false (no event, no
    /// state change) if there is no such animal or it is already dead
    /// pending removal. On a hit: health drops, hurt flash and the
    /// [`PANIC_WINDOW_TICKS`] panic window arm (positive amounts only),
    /// `attacker` is stored for the panic goal, and a
    /// [`AnimalEvent::Hurt`] is queued for the next [`AnimalWorld::tick`].
    /// Death itself is processed by the next tick (spec §5 step 7).
    pub fn hurt(&mut self, id: u32, amount: f32, attacker: Option<[f64; 3]>) -> bool {
        let Some(state) = self.animals.iter_mut().find(|a| a.entity.id == id) else {
            return false;
        };
        if state.entity.health <= 0.0 {
            return false;
        }
        state.entity.health -= amount;
        state.hurt_ticks = HURT_FLASH_TICKS;
        if amount > 0.0 {
            state.panic_ticks = PANIC_WINDOW_TICKS;
        }
        state.attacker_pos = attacker;
        self.pending_events.push(AnimalEvent::Hurt { id, amount });
        true
    }

    /// Advance every animal one tick (see module docs for the bridge).
    /// `player_pos` drives tempt targeting and despawn distance;
    /// `player_held_item` is the raw item id in the player's hand, if any.
    pub fn tick(
        &mut self,
        world: &dyn BlockWorld,
        player_pos: [f64; 3],
        player_held_item: Option<u16>,
    ) -> Vec<AnimalEvent> {
        self.tick_count += 1;
        let tick_count = self.tick_count;
        let mut events = std::mem::take(&mut self.pending_events);

        // Disjoint-borrow split: scheduler/entity (in `animals`) and the
        // shared RNG stream evolve together per animal.
        let animals = &mut self.animals;
        let rng = &mut self.rng;
        let mut i = 0usize;
        while i < animals.len() {
            // Dead pending removal (killed by `hurt` between ticks):
            // emit Died, remove, consume no despawn draw.
            if animals[i].entity.health <= 0.0 {
                let dead = animals.remove(i);
                events.push(AnimalEvent::Died {
                    id: dead.entity.id,
                    kind: dead.params.kind,
                });
                continue;
            }

            let id = animals[i].entity.id;
            let params = animals[i].params;
            let is_baby = animals[i].is_baby;
            let love_ticks = animals[i].love_ticks;
            let panic_ticks = animals[i].panic_ticks;
            let attacker_pos = animals[i].attacker_pos;
            let eff_w = animals[i].effective_width();
            let eff_h = animals[i].effective_height();
            let pos_before = animals[i].entity.pos;
            let yaw_deg = animals[i].entity.yaw;

            // -- Step 1: world probes + AiContext -------------------------
            let in_water = overlapped_liquid(world, pos_before, eff_w, eff_h);
            let standing_on_grass = block_below_is_grass(world, pos_before);
            let ahead_blocked = ahead_is_blocked(world, pos_before, yaw_deg);
            let nearby: Vec<[f64; 3]> = animals
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .map(|(_, a)| a.entity.pos)
                .collect();
            animals[i].standing_on_grass = standing_on_grass;
            animals[i].ahead_blocked = ahead_blocked;
            animals[i].prev_pos = pos_before;

            let tempt_hit = player_held_item.is_some_and(|item| params.tempt_foods.contains(&item));
            // -- Step 2: scheduler ----------------------------------------
            let move_goal_ran = {
                // Integrator wiring (spec §5): probes computed this tick
                // (state fields, set above) flow into AiContext; pose
                // outputs (head_yaw_add/head_pitch) flow back after.
                let (probe_ahead, probe_grass, pose_yaw, pose_pitch) = {
                    let s = &animals[i];
                    (
                        s.ahead_blocked,
                        s.standing_on_grass,
                        s.head_yaw_add,
                        s.head_pitch,
                    )
                };
                let state = &mut animals[i];
                let entity = &mut state.entity;
                let scheduler = &mut state.scheduler;
                let mut ctx = AiContext::with_rng(entity, rng);
                ctx.ahead_blocked = probe_ahead;
                ctx.standing_on_grass = probe_grass;
                ctx.head_yaw_add = pose_yaw;
                ctx.head_pitch = pose_pitch;
                ctx.target = if tempt_hit { Some(player_pos) } else { None };
                ctx.held_item = player_held_item;
                ctx.nearby_entities = nearby;
                ctx.tick_count = tick_count;
                ctx.in_water = in_water;
                ctx.hurt_recently = panic_ticks > 0;
                ctx.attacker_pos = if panic_ticks > 0 { attacker_pos } else { None };
                ctx.parent_pos = None; // Wave 4: no breeding yet (spec §5)
                ctx.is_baby = is_baby;
                ctx.love_ticks = love_ticks;
                let ran = scheduler.tick(&mut ctx);
                let pose_out = (ctx.head_yaw_add, ctx.head_pitch);
                drop(ctx);
                state.head_yaw_add = pose_out.0;
                state.head_pitch = pose_out.1;
                ran.is_some_and(|idx| {
                    scheduler
                        .goals
                        .get(idx)
                        .is_some_and(|g| g.mutex() & MUTEX_MOVE != 0)
                })
            };

            // -- Step 3: vertical + PlayerBody bridge move -----------------
            {
                let state = &mut animals[i];
                if !in_water {
                    if state.jump_pending {
                        state.entity.vel[1] = JUMP_VELOCITY;
                    } else {
                        state.entity.vel[1] =
                            (state.entity.vel[1] - GRAVITY_PER_TICK) * GRAVITY_DRAG;
                    }
                }
                state.jump_pending = false;
                clamp_fall(state, params.fall_clamp);

                let mut body = PlayerBody::new(state.entity.pos);
                body.vel = state.entity.vel;
                body.yaw = state.entity.yaw.to_radians(); // deg -> rad
                body.pitch = state.entity.pitch.to_radians();
                body.width = eff_w;
                body.height = eff_h;
                body.eye_height = eff_h * 0.85;
                body.on_ground = state.entity.on_ground;
                body.in_water = in_water;
                move_entity(&mut body, world);

                state.entity.pos = body.pos;
                state.entity.on_ground = body.on_ground;
                state.entity.yaw = body.yaw_degrees(); // rad -> deg, plain round-trip
                state.entity.pitch = body.pitch.to_degrees();
                state.collided_horizontally = body.collided_horizontally;
                state.collided_vertically = body.collided_vertically;

                if in_water {
                    state.entity.vel[1] =
                        state.entity.vel[1] * WATER_DRAG - LIQUID_GRAVITY_PER_TICK;
                }
                clamp_fall(state, params.fall_clamp);
                if state.entity.on_ground {
                    state.entity.vel[1] = 0.0;
                }
                if state.entity.vel[1].abs() < SMALL_VY_SNAP {
                    state.entity.vel[1] = 0.0;
                }

                // -- Step 4: jump assist armed for next tick -------------
                state.jump_pending = !in_water
                    && state.collided_horizontally
                    && state.entity.on_ground
                    && move_goal_ran;

                // -- Step 5 (half): walk phase ---------------------------
                let dx = state.entity.pos[0] - pos_before[0];
                let dz = state.entity.pos[2] - pos_before[2];
                state.walk_phase += (dx * dx + dz * dz).sqrt() * WALK_PHASE_PER_BLOCK;
            }

            // -- Steps 5–6: timers, egg, shear, death ---------------------
            let mut remove = false;
            {
                let state = &mut animals[i];
                state.age_ticks = state.age_ticks.saturating_add(1);
                state.hurt_ticks = state.hurt_ticks.saturating_sub(1);
                if state.panic_ticks > 0 {
                    state.panic_ticks -= 1;
                    if state.panic_ticks == 0 {
                        state.attacker_pos = None;
                    }
                }
                state.love_ticks = state.love_ticks.saturating_sub(1);

                if state.pending_shear || (state.sheared && !state.shear_seen) {
                    events.push(AnimalEvent::Shear { id });
                    state.pending_shear = false;
                }
                state.shear_seen = state.sheared;

                if params.kind == AnimalKind::Chicken {
                    if state.egg_timer > 0 {
                        state.egg_timer -= 1;
                    }
                    if state.egg_timer == 0 {
                        events.push(AnimalEvent::LayEgg {
                            id,
                            pos: state.entity.pos,
                        });
                        state.egg_timer =
                            EGG_TIMER_BASE + rng.next_int_bound(EGG_TIMER_BOUND) as u32;
                    }
                }

                if state.entity.health <= 0.0 {
                    events.push(AnimalEvent::Died {
                        id,
                        kind: params.kind,
                    });
                    remove = true;
                }
            }
            if remove {
                animals.remove(i);
                continue;
            }

            // -- Step 7: despawn (contract in `entities::can_despawn`) --c
            let d = dist(animals[i].entity.pos, player_pos);
            let persistent = animals[i].entity.is_persistent();
            if can_despawn(d, persistent, rng) {
                animals.remove(i);
                continue;
            }
            i += 1;
        }
        events
    }

    /// Render snapshots within `radius` blocks of `cam` (Euclidean,
    /// inclusive), in spawn order. Negative radius yields nothing.
    pub fn render_states(&self, cam: [f64; 3], radius: f64) -> Vec<AnimalRenderState> {
        if radius < 0.0 {
            return Vec::new();
        }
        let r2 = radius * radius;
        self.animals
            .iter()
            .filter(|a| {
                let dx = a.entity.pos[0] - cam[0];
                let dy = a.entity.pos[1] - cam[1];
                let dz = a.entity.pos[2] - cam[2];
                dx * dx + dy * dy + dz * dz <= r2
            })
            .map(|a| AnimalRenderState {
                kind: a.params.kind,
                pos: a.entity.pos,
                yaw_deg: a.entity.yaw,
                walk_phase: a.walk_phase,
                head_yaw: a.head_yaw_add,
                head_pitch: a.head_pitch,
                is_baby: a.is_baby,
                hurt_ticks: a.hurt_ticks,
                falling: !a.entity.on_ground && a.entity.vel[1] < 0.0,
                tick: self.tick_count,
                sheared: a.sheared,
            })
            .collect()
    }

    pub fn len(&self) -> usize {
        self.animals.len()
    }

    pub fn is_empty(&self) -> bool {
        self.animals.is_empty()
    }

    pub fn get(&self, id: u32) -> Option<&AnimalState> {
        self.animals.iter().find(|a| a.entity.id == id)
    }

    /// Mutable access (scheduler installation, `persistence_required`
    /// for debug spawns, test hooks). Additive beyond spec §5's frozen
    /// list; I7 needs it to mark showcase animals persistent.
    pub fn get_mut(&mut self, id: u32) -> Option<&mut AnimalState> {
        self.animals.iter_mut().find(|a| a.entity.id == id)
    }

    /// Number of completed [`AnimalWorld::tick`] calls.
    pub fn tick_count(&self) -> u64 {
        self.tick_count
    }
}

/// Test/debug hook (spec §8 assigns the canonical copy to I6's file; this
/// is the same one-liner so I3's own tests do not reach into privates
/// from outside the module — in-file tests use it too).
pub fn debug_set_egg_timer(state: &mut AnimalState, t: u32) {
    state.egg_timer = t;
}

fn clamp_fall(state: &mut AnimalState, fall_clamp: f32) {
    if fall_clamp > 0.0 {
        let limit = -f64::from(fall_clamp);
        if state.entity.vel[1] < limit {
            state.entity.vel[1] = limit;
        }
    }
}

/// Any block overlapped by the AABB (feet-centre `pos`, `width`×`height`)
/// reports `is_liquid` — the spec §5 step-1 probe.
fn overlapped_liquid(world: &dyn BlockWorld, pos: [f64; 3], width: f32, height: f32) -> bool {
    const EPS: f64 = 1e-7;
    let half = f64::from(width) * 0.5;
    let min = [pos[0] - half, pos[1], pos[2] - half];
    let max = [pos[0] + half, pos[1] + f64::from(height), pos[2] + half];
    let (x0, x1) = (min[0].floor() as i32, (max[0] - EPS).floor() as i32);
    let (y0, y1) = (min[1].floor() as i32, (max[1] - EPS).floor() as i32);
    let (z0, z1) = (min[2].floor() as i32, (max[2] - EPS).floor() as i32);
    for bx in x0..=x1 {
        for by in y0..=y1 {
            for bz in z0..=z1 {
                if world.is_liquid(bx, by, bz) {
                    return true;
                }
            }
        }
    }
    false
}

/// Block directly below the feet centre is grass (id 2). The `-0.01`
/// follows `player::support_slipperiness`: feet exactly on a boundary
/// resolve to the supporting block below.
fn block_below_is_grass(world: &dyn BlockWorld, pos: [f64; 3]) -> bool {
    let bx = pos[0].floor() as i32;
    let by = (pos[1] - 0.01).floor() as i32;
    let bz = pos[2].floor() as i32;
    world.block_at(bx, by, bz).id().get() == 2
}

/// Solid-or-liquid block at feet level, [`AHEAD_PROBE_DIST`] ahead of the
/// feet centre along yaw (0° = +z, forward = `(-sin, cos)`).
fn ahead_is_blocked(world: &dyn BlockWorld, pos: [f64; 3], yaw_deg: f32) -> bool {
    let yaw = f64::from(yaw_deg).to_radians();
    let px = pos[0] - yaw.sin() * AHEAD_PROBE_DIST;
    let pz = pos[2] + yaw.cos() * AHEAD_PROBE_DIST;
    let bx = px.floor() as i32;
    let by = pos[1].floor() as i32;
    let bz = pz.floor() as i32;
    if world.is_liquid(bx, by, bz) {
        return true;
    }
    !crate::collision::collision_boxes(world.block_at(bx, by, bz), bx, by, bz).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::{EntityKind, Goal, Wander, MUTEX_MOVE};
    use mc189_core::{BlockId, BlockState};
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::rc::Rc;

    /// Procedural flat world: stone below, grass top block at y=63
    /// (surface top y=64), air above; unbounded in x/z.
    struct FlatWorld;

    impl BlockWorld for FlatWorld {
        fn block_at(&self, _x: i32, y: i32, _z: i32) -> BlockState {
            if y < 63 {
                BlockState::new(BlockId(1), 0)
            } else if y == 63 {
                BlockState::new(BlockId(2), 0) // grass
            } else {
                BlockState::AIR
            }
        }
    }

    /// Sparse map world for ledge / probe / pool fixtures.
    struct MapWorld {
        blocks: HashMap<(i32, i32, i32), BlockState>,
    }

    impl MapWorld {
        fn new() -> Self {
            Self {
                blocks: HashMap::new(),
            }
        }
        fn put(&mut self, x: i32, y: i32, z: i32, id: u8) {
            self.blocks
                .insert((x, y, z), BlockState::new(BlockId(id), 0));
        }
        /// Stone floor with top surface at `top_y` over x/z in range.
        fn floor(&mut self, top_y: i32, x0: i32, x1: i32, z0: i32, z1: i32) {
            for x in x0..=x1 {
                for z in z0..=z1 {
                    self.put(x, top_y - 1, z, 1);
                }
            }
        }
    }

    impl BlockWorld for MapWorld {
        fn block_at(&self, x: i32, y: i32, z: i32) -> BlockState {
            self.blocks
                .get(&(x, y, z))
                .copied()
                .unwrap_or(BlockState::AIR)
        }
    }

    const PLAYER_NEAR: [f64; 3] = [0.5, 64.0, 0.5];

    fn tick_n(w: &mut AnimalWorld, world: &dyn BlockWorld, n: usize) -> Vec<AnimalEvent> {
        let mut all = Vec::new();
        for _ in 0..n {
            all.extend(w.tick(world, PLAYER_NEAR, None));
        }
        all
    }

    #[test]
    fn species_params_match_mob_table() {
        for kind in AnimalKind::all() {
            let p = kind.params();
            assert_eq!(p.kind, kind);
            assert_eq!(p.spawn_type, kind.spawn_type());
            assert_eq!(
                crate::entities::mob_size(p.spawn_type),
                Some((p.width, p.height)),
                "{kind:?} size must be the MOB_TABLE size"
            );
            assert_eq!(p.baby_scale, 0.5);
        }
        assert_eq!(PIG_PARAMS.health, 10.0);
        assert_eq!(SHEEP_PARAMS.health, 8.0);
        assert_eq!(COW_PARAMS.health, 10.0);
        assert_eq!(CHICKEN_PARAMS.health, 4.0);
        assert_eq!(PIG_PARAMS.tempt_foods, &[391, 392]);
        assert_eq!(SHEEP_PARAMS.tempt_foods, &[296]);
        assert_eq!(COW_PARAMS.tempt_foods, &[296]);
        assert_eq!(CHICKEN_PARAMS.tempt_foods, &[295, 361, 362]);
        assert_eq!(CHICKEN_PARAMS.fall_clamp, 0.12);
        assert_eq!(PIG_PARAMS.fall_clamp, 0.0);
        assert_eq!(SHEEP_PARAMS.fall_clamp, 0.0);
        assert_eq!(COW_PARAMS.fall_clamp, 0.0);
    }

    #[test]
    fn spawn_settles_on_ground() {
        let world = FlatWorld;
        for kind in AnimalKind::all() {
            let mut w = AnimalWorld::new(7);
            let id = w.spawn(kind.params(), [0.5, 64.0, 0.5], false);
            assert_eq!(w.len(), 1);
            let a = w.get(id).expect("spawned");
            assert_eq!(a.entity.health, kind.params().health);
            assert_eq!(a.entity.kind, EntityKind::Mob(kind.spawn_type()));
            tick_n(&mut w, &world, 5);
            let a = w.get(id).expect("still alive");
            assert_eq!(a.entity.pos, [0.5, 64.0, 0.5], "{kind:?} rest pos");
            assert!(a.entity.on_ground, "{kind:?} must settle on_ground");
            assert_eq!(a.entity.vel, [0.0; 3]);
            assert_eq!(a.age_ticks, 5);
            assert_eq!(w.tick_count(), 5);
        }
    }

    #[test]
    fn gravity_fall_to_floor() {
        let world = FlatWorld;
        let mut w = AnimalWorld::new(11);
        let id = w.spawn(&PIG_PARAMS, [0.5, 70.0, 0.5], false);
        tick_n(&mut w, &world, 3);
        let a = w.get(id).unwrap();
        assert!(
            a.entity.pos[1] < 70.0,
            "must be falling: {:?}",
            a.entity.pos
        );
        assert!(!a.entity.on_ground);
        assert!(a.entity.vel[1] < -0.2, "vy {:?}", a.entity.vel);
        tick_n(&mut w, &world, 60);
        let a = w.get(id).unwrap();
        assert_eq!(a.entity.pos[1], 64.0);
        assert!(a.entity.on_ground);
        assert_eq!(a.entity.vel[1], 0.0);
    }

    #[test]
    fn baby_scale_aabb() {
        let world = FlatWorld;
        let mut w = AnimalWorld::new(3);
        let adult = w.spawn(&PIG_PARAMS, [0.5, 64.0, 0.5], false);
        let baby = w.spawn(&PIG_PARAMS, [2.5, 64.0, 0.5], true);
        let (ad, ba) = (w.get(adult).unwrap(), w.get(baby).unwrap());
        assert_eq!((ad.effective_width(), ad.effective_height()), (0.9, 0.9));
        assert!(
            (ba.effective_width() - 0.45).abs() < 1e-6
                && (ba.effective_height() - 0.45).abs() < 1e-6,
            "baby AABB {}x{}",
            ba.effective_width(),
            ba.effective_height()
        );
        // Baby chicken scales from its own species size.
        let chick = w.spawn(&CHICKEN_PARAMS, [4.5, 64.0, 0.5], true);
        let c = w.get(chick).unwrap();
        assert!(
            (c.effective_width() - 0.2).abs() < 1e-6 && (c.effective_height() - 0.35).abs() < 1e-6,
            "baby chicken AABB {}x{}",
            c.effective_width(),
            c.effective_height()
        );
        // Baby settles on the same floor (feet pos identical).
        tick_n(&mut w, &world, 5);
        assert_eq!(w.get(baby).unwrap().entity.pos[1], 64.0);
        assert!(w.get(baby).unwrap().entity.on_ground);
        let rs = w.render_states([0.5, 64.0, 0.5], 100.0);
        assert!(rs.iter().any(|r| r.is_baby && r.kind == AnimalKind::Pig));
    }

    #[test]
    fn hurt_panic_window_then_expiry_and_death_removal() {
        let world = FlatWorld;
        let mut w = AnimalWorld::new(21);
        let id = w.spawn(&PIG_PARAMS, [0.5, 64.0, 0.5], false);
        assert!(!w.hurt(9999, 1.0, None), "unknown id");

        assert!(w.hurt(id, 4.0, Some([2.5, 64.0, 0.5])));
        {
            let a = w.get(id).unwrap();
            assert_eq!(a.entity.health, 6.0);
            assert_eq!(a.panic_ticks, PANIC_WINDOW_TICKS);
            assert_eq!(a.hurt_ticks, HURT_FLASH_TICKS);
            assert_eq!(a.attacker_pos, Some([2.5, 64.0, 0.5]));
        }
        // Queued Hurt event rides the next tick.
        let ev = w.tick(&world, PLAYER_NEAR, None);
        assert_eq!(ev, vec![AnimalEvent::Hurt { id, amount: 4.0 }]);
        assert_eq!(w.get(id).unwrap().panic_ticks, PANIC_WINDOW_TICKS - 1);

        // Window expires after the remaining ticks; attacker clears.
        tick_n(&mut w, &world, PANIC_WINDOW_TICKS as usize);
        let a = w.get(id).unwrap();
        assert_eq!(a.panic_ticks, 0);
        assert_eq!(a.attacker_pos, None);
        assert_eq!(a.hurt_ticks, 0);

        // Lethal hurt: still present until the tick processes death.
        assert!(w.hurt(id, 999.0, Some([2.5, 64.0, 0.5])));
        assert!(w.get(id).is_some());
        let ev = w.tick(&world, PLAYER_NEAR, None);
        assert!(
            ev.contains(&AnimalEvent::Hurt { id, amount: 999.0 }),
            "{ev:?}"
        );
        assert!(
            ev.contains(&AnimalEvent::Died {
                id,
                kind: AnimalKind::Pig
            }),
            "{ev:?}"
        );
        assert_eq!(w.len(), 0);
        assert!(w.get(id).is_none());
        assert!(!w.hurt(id, 1.0, None), "dead id no longer hurt-able");
    }

    #[test]
    fn chicken_fall_clamp_limits_terminal_velocity() {
        let world = FlatWorld;
        let mut w = AnimalWorld::new(5);
        let chicken = w.spawn(&CHICKEN_PARAMS, [0.5, 90.0, 0.5], false);
        let pig = w.spawn(&PIG_PARAMS, [2.5, 90.0, 0.5], false);
        tick_n(&mut w, &world, 10);
        let c = w.get(chicken).unwrap();
        let p = w.get(pig).unwrap();
        assert!(!c.entity.on_ground && !p.entity.on_ground);
        assert!(
            (c.entity.vel[1] + 0.12).abs() < 1e-6,
            "chicken vy {} must clamp at -0.12",
            c.entity.vel[1]
        );
        assert!(
            p.entity.vel[1] < -0.5,
            "pig vy {} unclamped",
            p.entity.vel[1]
        );
        assert!(
            c.entity.pos[1] > p.entity.pos[1],
            "chicken falls slower: chicken {} vs pig {}",
            c.entity.pos[1],
            p.entity.pos[1]
        );
        // Chicken eventually lands gently on the floor.
        tick_n(&mut w, &world, 300);
        let c = w.get(chicken).unwrap();
        assert_eq!(c.entity.pos[1], 64.0);
        assert!(c.entity.on_ground);
    }

    #[test]
    fn egg_timer_fires_lay_egg_event() {
        let world = FlatWorld;
        let mut w = AnimalWorld::new(9);
        let id = w.spawn(&CHICKEN_PARAMS, [0.5, 64.0, 0.5], false);
        let initial = w.get(id).unwrap().egg_timer;
        assert!(
            (EGG_TIMER_BASE..EGG_TIMER_BASE + 6000).contains(&initial),
            "initial egg timer {initial}"
        );
        // Non-chicken spawn draws/times nothing.
        let pig = w.spawn(&PIG_PARAMS, [2.5, 64.0, 0.5], false);
        assert_eq!(w.get(pig).unwrap().egg_timer, 0);

        debug_set_egg_timer(w.get_mut(id).unwrap(), 2);
        let ev1 = w.tick(&world, PLAYER_NEAR, None);
        assert!(
            !ev1.iter().any(|e| matches!(e, AnimalEvent::LayEgg { .. })),
            "no egg after 1 tick: {ev1:?}"
        );
        let ev2 = w.tick(&world, PLAYER_NEAR, None);
        let pos = w.get(id).unwrap().entity.pos;
        assert!(
            ev2.contains(&AnimalEvent::LayEgg { id, pos }),
            "egg event with pos: {ev2:?} pos {pos:?}"
        );
        let reset = w.get(id).unwrap().egg_timer;
        assert!(
            (EGG_TIMER_BASE..EGG_TIMER_BASE + 6000).contains(&reset),
            "reset egg timer {reset}"
        );
    }

    /// First seed whose first `next_int_bound(800)` draw is/isn't 0
    /// (mirrors the entities.rs despawn-contract test helper).
    fn seed_with_first_despawn_draw_zero(want_zero: bool) -> i64 {
        (0..100_000)
            .find(|&s| (JavaRandom::new(s).next_int_bound(800) == 0) == want_zero)
            .expect("seed search")
    }

    #[test]
    fn despawn_far_entity_and_rng_contract() {
        let world = FlatWorld;
        // Instant band (>128), non-persistent: gone in one tick.
        let mut w = AnimalWorld::new(42);
        let far = w.spawn(&PIG_PARAMS, [0.5, 64.0, 0.5], false);
        w.tick(&world, [200.0, 64.0, 0.5], None);
        assert!(w.get(far).is_none(), "far animal must despawn instantly");
        assert!(w.is_empty());

        // Persistent animal never despawns, however far.
        let mut w = AnimalWorld::new(42);
        let keep = w.spawn(&PIG_PARAMS, [0.5, 64.0, 0.5], false);
        w.get_mut(keep).unwrap().entity.persistence_required = true;
        tick_n(&mut w, &world, 3);
        // tick_n uses PLAYER_NEAR; explicitly tick far too:
        for _ in 0..3 {
            w.tick(&world, [500.0, 64.0, 0.5], None);
        }
        assert!(w.get(keep).is_some(), "persistent animal must stay");

        // Near (<=32): never despawns.
        let mut w = AnimalWorld::new(42);
        let near = w.spawn(&PIG_PARAMS, [0.5, 64.0, 0.5], false);
        w.tick(&world, [20.5, 64.0, 0.5], None);
        assert!(w.get(near).is_some());

        // Random band (32<dist<=128), pig spawn+empty scheduler draw
        // nothing before the despawn check, so the first draw decides:
        // seed -> 0 despawns at 64 blocks, nonzero does not.
        let zero = seed_with_first_despawn_draw_zero(true);
        let mut w = AnimalWorld::new(zero);
        let id = w.spawn(&PIG_PARAMS, [0.5, 64.0, 0.5], false);
        w.tick(&world, [64.5, 64.0, 0.5], None);
        assert!(w.get(id).is_none(), "draw-0 seed must despawn in band");

        let nonzero = seed_with_first_despawn_draw_zero(false);
        let mut w = AnimalWorld::new(nonzero);
        let id = w.spawn(&PIG_PARAMS, [0.5, 64.0, 0.5], false);
        w.tick(&world, [64.5, 64.0, 0.5], None);
        assert!(w.get(id).is_some(), "nonzero draw must not despawn");
    }

    #[test]
    fn determinism_same_seed_same_trajectory() {
        let world = FlatWorld;
        let run = |seed: i64| -> ([f64; 3], f64, u32) {
            let mut w = AnimalWorld::new(seed);
            let pig = w.spawn(&PIG_PARAMS, [0.5, 64.0, 0.5], false);
            let chick = w.spawn(&CHICKEN_PARAMS, [4.5, 64.0, 0.5], false);
            w.get_mut(pig)
                .unwrap()
                .scheduler
                .add_goal(Box::new(Wander::new(0.2)));
            w.get_mut(chick)
                .unwrap()
                .scheduler
                .add_goal(Box::new(Wander::new(0.2)));
            for _ in 0..200 {
                w.tick(&world, PLAYER_NEAR, None);
            }
            let p = w.get(pig).unwrap();
            // Chicken involved RNG draws (spawn egg timer) before the
            // pig's wander draws in spawn order — both worlds share the
            // exact stream, so trajectories must still match bit-for-bit.
            (p.entity.pos, p.walk_phase, p.age_ticks)
        };
        let a = run(1234);
        let b = run(1234);
        assert_eq!(a, b, "same seed must reproduce the trajectory exactly");
        assert_eq!(a.2, 200);
        assert!(a.1 > 0.0, "wander must advance walk_phase: {}", a.1);
    }

    /// Goal recording what the bridge put in the context (tempt wiring).
    type CtxSeen = Rc<RefCell<Vec<(bool, Option<u16>)>>>;
    struct CtxRecorder {
        seen: CtxSeen,
    }
    impl Goal for CtxRecorder {
        fn mutex(&self) -> u8 {
            MUTEX_MOVE
        }
        fn can_use(&mut self, _ctx: &AiContext) -> bool {
            true
        }
        fn tick(&mut self, ctx: &mut AiContext) {
            self.seen
                .borrow_mut()
                .push((ctx.target.is_some(), ctx.held_item));
        }
    }

    #[test]
    fn tempt_target_wiring() {
        let world = FlatWorld;
        let seen = Rc::new(RefCell::new(Vec::new()));
        let mut w = AnimalWorld::new(2);
        let pig = w.spawn(&PIG_PARAMS, [0.5, 64.0, 0.5], false);
        w.get_mut(pig)
            .unwrap()
            .scheduler
            .add_goal(Box::new(CtxRecorder {
                seen: Rc::clone(&seen),
            }));
        // Right food (carrot 391): target set + held passed through.
        w.tick(&world, PLAYER_NEAR, Some(391));
        // Wrong item (wheat 296 for a pig): no target, held still visible.
        w.tick(&world, PLAYER_NEAR, Some(296));
        // Empty hand.
        w.tick(&world, PLAYER_NEAR, None);
        assert_eq!(
            *seen.borrow(),
            vec![(true, Some(391)), (false, Some(296)), (false, None)]
        );
    }

    /// Goal that walks +x at fixed speed (ledge fixture).
    struct WalkEast;
    impl Goal for WalkEast {
        fn mutex(&self) -> u8 {
            MUTEX_MOVE
        }
        fn can_use(&mut self, ctx: &AiContext) -> bool {
            ctx.entity.on_ground
        }
        fn tick(&mut self, ctx: &mut AiContext) {
            ctx.entity.yaw = -90.0; // face +x (east)
            ctx.entity.vel[0] = 0.2;
            ctx.entity.vel[2] = 0.0;
        }
    }

    #[test]
    fn one_block_ledge_jump_assist() {
        let mut map = MapWorld::new();
        map.floor(64, -4, 8, -2, 2);
        map.put(2, 64, 0, 1); // 1-block step, top at y=65
        let mut w = AnimalWorld::new(8);
        let id = w.spawn(&PIG_PARAMS, [0.5, 64.0, 0.5], false);
        w.get_mut(id)
            .unwrap()
            .scheduler
            .add_goal(Box::new(WalkEast));
        let mut climbed = false;
        for _ in 0..120 {
            w.tick(&map, PLAYER_NEAR, None);
            let a = w.get(id).unwrap();
            if a.entity.pos[0] > 2.5 && (a.entity.pos[1] - 65.0).abs() < 1e-9 {
                climbed = true;
                break;
            }
        }
        let a = w.get(id).unwrap();
        assert!(
            climbed,
            "jump assist must cross the 1-block ledge, final pos {:?}",
            a.entity.pos
        );
        assert!(a.entity.on_ground);
    }

    #[test]
    fn water_post_move_drag_and_probes() {
        // Deep pool: stone bed top y=64, water blocks y=64..80.
        let mut map = MapWorld::new();
        map.floor(64, -3, 3, -3, 3);
        for x in -3..=3 {
            for z in -3..=3 {
                for y in 64..80 {
                    map.put(x, y, z, 9);
                }
            }
        }
        let mut w = AnimalWorld::new(6);
        let id = w.spawn(&PIG_PARAMS, [0.5, 75.0, 0.5], false);
        w.tick(&map, PLAYER_NEAR, None);
        {
            let a = w.get(id).unwrap();
            // Submerged at tick start: no dry gravity pre-move, post-move
            // vy = 0 * WATER_DRAG - LIQUID_GRAVITY_PER_TICK.
            assert!(
                (a.entity.vel[1] + LIQUID_GRAVITY_PER_TICK).abs() < 1e-12,
                "vy {} after first submerged tick",
                a.entity.vel[1]
            );
            assert!(!a.entity.on_ground);
        }
        tick_n(&mut w, &map, 60);
        let a = w.get(id).unwrap();
        // Sinking toward the water fixed point -0.1/tick (no Swim goal
        // installed here), still above the bed.
        assert!(
            a.entity.vel[1] < -0.08 && a.entity.vel[1] > -0.11,
            "vy {}",
            a.entity.vel[1]
        );
        assert!(
            a.entity.pos[1] > 65.0 && a.entity.pos[1] < 75.0,
            "pos {:?}",
            a.entity.pos
        );

        // Probes on dry grass facing a wall: floor top 64 is grass id 2
        // at y=63 (custom), wall block one ahead at feet level.
        let mut map = MapWorld::new();
        for x in -3..=3 {
            for z in -2..=2 {
                map.put(x, 63, z, 2);
            }
        }
        map.put(1, 64, 0, 1); // wall east of spawn column
        let mut w = AnimalWorld::new(6);
        let id = w.spawn(&PIG_PARAMS, [0.5, 64.0, 0.5], false);
        w.get_mut(id).unwrap().entity.yaw = -90.0; // face +x toward wall
        w.tick(&map, PLAYER_NEAR, None);
        let a = w.get(id).unwrap();
        assert!(a.standing_on_grass, "grass below feet");
        assert!(a.ahead_blocked, "wall 1.0 ahead at feet level");
        assert_eq!(
            a.entity.yaw, -90.0,
            "deg->rad->deg round-trip must be lossless here"
        );
    }

    #[test]
    fn render_states_cull_and_fields() {
        let world = FlatWorld;
        let mut w = AnimalWorld::new(4);
        let pig = w.spawn(&PIG_PARAMS, [0.5, 64.0, 0.5], false);
        w.spawn(&SHEEP_PARAMS, [50.5, 64.0, 0.5], false);
        tick_n(&mut w, &world, 2);
        let near = w.render_states([0.5, 64.0, 0.5], 10.0);
        assert_eq!(near.len(), 1);
        assert_eq!(near[0].kind, AnimalKind::Pig);
        assert_eq!(near[0].tick, 2);
        assert!(!near[0].falling);
        assert!(w.render_states([0.5, 64.0, 0.5], -1.0).is_empty());
        let _ = pig;
    }

    #[test]
    fn shear_event_on_flag_edge() {
        let world = FlatWorld;
        let mut w = AnimalWorld::new(14);
        let id = w.spawn(&SHEEP_PARAMS, [0.5, 64.0, 0.5], false);
        // External hook flips only `sheared` (I5's stub shape).
        w.get_mut(id).unwrap().sheared = true;
        let ev = w.tick(&world, PLAYER_NEAR, None);
        assert!(ev.contains(&AnimalEvent::Shear { id }), "{ev:?}");
        assert!(w.get(id).unwrap().sheared);
        // No repeat while it stays sheared.
        let ev = w.tick(&world, PLAYER_NEAR, None);
        assert!(!ev.contains(&AnimalEvent::Shear { id }), "{ev:?}");
        // Regrow + shear again re-emits.
        w.get_mut(id).unwrap().sheared = false;
        w.tick(&world, PLAYER_NEAR, None);
        w.get_mut(id).unwrap().sheared = true;
        let ev = w.tick(&world, PLAYER_NEAR, None);
        assert!(ev.contains(&AnimalEvent::Shear { id }), "{ev:?}");
    }
}
