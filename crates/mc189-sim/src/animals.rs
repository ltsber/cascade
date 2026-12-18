//! Animal framework: spawn/hurt/tick for
//! pig/sheep/cow/chicken on top of the existing entity, goal and collision
//! systems. Nothing here forks those systems: animals own an [`Entity`]
//! (degrees yaw), an [`AiScheduler`] and wrapper-only state (age, hurt /
//! panic timers, love, egg timer, pose outputs, probe results); movement
//! is integrated by mirroring each animal into a temporary
//! [`PlayerBody`] (radians) and calling [`crate::collision::move_entity`].
//!
//! Tick bridge (steps 1–7, frozen numbers):
//! 1. Probe the world per animal (`in_water` = any overlapped block
//!    `is_liquid`; `standing_on_grass` = block below feet is id 2;
//!    `ahead_blocked` = solid-or-liquid block 1.0 ahead of the feet
//!    centre at feet level, along yaw; `ceiling_dist` = distance from
//!    the head top to the first solid block above, capped at 16.0 —
//!    measured only for the bat kind and `Flight` movers, every other
//!    species keeps the 16.0 no-hit default; see
//!    [`species_probe_mask`])
//!    and build an [`AiContext`] (`hurt_recently = panic_ticks > 0`,
//!    attacker from the stored hurt, tempt target iff the held item
//!    is a tempt food and the species sneak gate passes, live
//!    `parent_pos` via `parent_id`, `mate_pos`/`prey_pos` bridge-
//!    computed, `is_baby`/`love_ticks` copied).
//! 2. Run the animal's scheduler (goals come from the `animal_goals`
//!    factory;
//!    a freshly spawned animal has an empty scheduler until the caller
//!    installs one).
//! 3. Vertical: dry gravity is applied *pre-move* as
//!    `vy = (vy - GRAVITY_PER_TICK) * GRAVITY_DRAG`, chicken fall clamp
//!    `vy >= -fall_clamp` while falling, then the `PlayerBody` mirror
//!    move; in water the post-move rule `vy = vy * WATER_DRAG -
//!    LIQUID_GRAVITY_PER_TICK` applies instead (the liquid constants reused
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
//! Bridge additions (tick order otherwise):
//! movers ([`Mover::Land`] = path verbatim, [`Mover::Squid`] = land
//! path in dry / liquid drag in water with its goal owning `vel_y`,
//! [`Mover::Flight`] = no gravity pre-move and no liquid drag, goal
//! owns all velocity, hanging bats snapped under their ceiling);
//! sitting animals skip the scheduler with horizontal velocity zeroed;
//! `ctx.damage_dealt` is applied to the nearest animal at the target
//! (or reported player-only for the killer bunny); post-move tamed
//! wolf/ocelot teleport past 32 blocks, baby growth, wool regrow and
//! anger countdown; a breeding sweep after the per-animal loop; and
//! tamed animals never despawn (skipping the despawn draw — the one
//! documented stream change).
//!
//! Bridge additions: optional walk
//! bounds ([`AnimalTickInput::walk_bounds`]; `tick` passes `None`, so
//! the path is bit-identical) feed the `ahead_out_of_bounds`
//! probe — the point 2.0 blocks ahead along yaw is outside the rect —
//! copied into `AiContext` pre-scheduler, and clamp the tamed
//! teleport destination xz into the rect inset by 1.0 (degenerate
//! rect ⇒ clamp skipped). Render snapshots gain `health_frac`.
//! The mooshroom is a cow-valued Land kind whose bowl /
//! shears interactions queue the reused `Milked` / `Shear` events.
//!
//! Additions (live-spawn fixes, sim side only):
//! - Sheep graze completion (the `Graze` goal's `arrows_fired`
//!   side-channel, see `animal_goals::Graze`) queues a
//!   [`PendingBlockChange`] grass→dirt conversion when the block
//!   below the sheep is grass id 2 meta 0; the caller drains
//!   ([`AnimalWorld::take_pending_block_changes`]) and applies it
//!   (play.rs: `set_block_and_relight` — integrator hook).
//! - Chicken `LayEgg` also records a [`DroppedItem`] egg (item 344)
//!   with pickup delay / despawn countdown; the caller collects via
//!   [`AnimalWorld::collect_dropped_items`] (play.rs inventory hook:
//!   integrator's). Item records are sim-side only — `EntityKind::Item`
//!   materialisation is the caller's.
//! - Void guard: after the bridge move, an animal strictly below
//!   [`VOID_DESPAWN_Y`] while airborne is removed silently (no
//!   event, no despawn draw — the dead-animal precedent), so
//!   headless/director spawns that fall through unloaded edges do
//!   not fall forever. Play's `y < -32` hurt sweep remains as the
//!   live backstop. No new RNG draws anywhere in these additions.
//!
//! Determinism: one [`JavaRandom`] per [`AnimalWorld`], seeded in
//! [`AnimalWorld::new`]; goals, egg resets and despawn draws all draw
//! from that single stream in spawn order, so same seed + same world +
//! same inputs ⇒ same trajectories.
//!
//! Deviations forced by this brief (flagged for the integrator):
//! - `ahead_blocked` probe distance: the text says both "2-ahead probe"
//!   and "at feet+1 ahead". Implemented as 1.0 block ahead of the feet
//!   centre at feet level ([`AHEAD_PROBE_DIST`]) — one block beyond the
//!   leading footprint for the base sizes, and the feet row is what a
//!   1-deep pool or 1-block wall occupies.
//! - Baby AABB scales *both* width and height by one continuous scale
//!   (step 3 shorthand shows only height; "Baby: AABB ×0.5"
//!   governs; the scale is continuous in growth).
//! - Clarifications adopted where the text is ambiguous
//!   (each pinned by an in-file test): tamed retaliation target
//!   applies to tamed wolf *and* ocelot; the
//!   breeding sweep additionally requires non-empty `breed_foods`
//!   (sterile kinds never breed); horse food-roll outcomes keep
//!   the food outcome when one exists; the `None` vs
//!   `NotApplicable` interact split is documented on
//!   [`InteractOutcome`]; `Mover::Flight` adds no velocity damping
//!   (the goal owns all velocity).

use crate::collision::{has_collision, move_entity_with_cursor, SectionCursor};
use crate::combat::{hurt_window, knockback_velocity, sprint_knockback_velocity, HurtWindow};
use crate::drop_store::DropStore;
use crate::entities::{can_despawn, dist, AiContext, AiScheduler, Entity, MUTEX_MOVE};
use crate::inventory::ItemStack;
use crate::player::{
    BlockWorld, PlayerBody, GRAVITY_DRAG, GRAVITY_PER_TICK, JUMP_VELOCITY, LIQUID_GRAVITY_PER_TICK,
    SMALL_VY_SNAP, WATER_DRAG,
};
use mc189_core::{BlockId, BlockState};
use mc189_java_math::JavaRandom;
use std::collections::HashMap;

/// Ticks the panic (flee) window stays armed after a hurt (candidate,
/// frozen after step 6).
pub const PANIC_WINDOW_TICKS: u32 = 30;
/// Ticks the hurt flash (`hurt_ticks`) stays visible after a hurt.
pub const HURT_FLASH_TICKS: u32 = 10;
/// Ticks a landed player hit's knockback velocity overrides the goal
/// velocity in the bridge move (step 3). Vanilla has no such timer
/// (motion just persists); the window exists because the scheduler
/// rewrites horizontal velocity every tick, so the knockback must be
/// re-asserted — decaying with ground/air friction — until it fades.
pub const KNOCKBACK_TICKS: u32 = 12;
/// `walk_phase` advance per block of horizontal travel (step 5).
pub const WALK_PHASE_PER_BLOCK: f64 = 5.2;
/// `ahead_blocked` probe distance ahead of the feet centre (see module
/// docs above).
pub const AHEAD_PROBE_DIST: f64 = 1.0;
/// Chicken egg timer: `EGG_TIMER_BASE + rng.next_int_bound(EGG_TIMER_BOUND)`
/// at spawn and after each lay (step 6).
pub const EGG_TIMER_BASE: u32 = 6000;
pub const EGG_TIMER_BOUND: i32 = 6000;

/// Love-mode duration set by feeding a breed food.
pub const BREED_LOVE_TICKS: u32 = 600;
/// Post-birth parent cooldown before either parent can breed again.
pub const BREED_COOLDOWN_TICKS: u32 = 6000;
/// Ticks from shearing to wool regrowth.
pub const WOOL_REGROW_TICKS: u32 = 6000;
/// Anger window after a wolf/ocelot is hurt with an attacker.
pub const ANGRY_TICKS: u32 = 100;
/// Tamed wolf/ocelot teleport distance: past this (strictly greater)
/// from the player they teleport beside the player (frozen candidate
/// 32.0).
pub const TELEPORT_DIST: f64 = 32.0;
/// Killer-bunny player-target range.
pub const KILLER_BUNNY_RANGE: f64 = 16.0;
/// `mate_pos` search range.
pub const MATE_RANGE: f64 = 8.0;
/// Breeding-sweep pair range.
pub const BREED_RANGE: f64 = 2.0;
/// Ceiling probe cap in blocks.
pub const CEILING_PROBE_CAP: f32 = 16.0;
/// Probe bit for the ceiling scan (bat row only: `ceiling_dist` is
/// read solely by the bat flight goal, and the hanging snap keys off
/// the flight mover; every other species ships goals that never read
/// either, so their ceiling inputs stay at the no-hit defaults).
///
/// Eligibility is keyed on [`AnimalKind`] (plus the `Flight` mover in
/// the tick bridge), not on [`SpeciesParams`] or on goals installed
/// by the caller: a custom non-bat, non-flight species with a custom
/// ceiling-reading goal receives the 16.0 no-hit default rather than
/// a measured distance. There is no per-species opt-in.
pub const PROBE_CEILING: u8 = 1;
/// Species probe mask: which step-1 world probes a species needs.
/// Keyed on kind alone — see [`PROBE_CEILING`] for the ceiling
/// probe's bat/flight-only eligibility.
pub const fn species_probe_mask(kind: AnimalKind) -> u8 {
    match kind {
        AnimalKind::Bat => PROBE_CEILING,
        _ => 0,
    }
}
/// Radius (blocks, 3D inclusive) of the section-index neighbour
/// list handed to goals as `nearby_entities`. This is a hard cap on
/// the list the bridge fills: animals farther than 16.0 blocks are
/// absent from it, in spawn order within the cap, and indices into
/// the list are positions within that capped subset. Every shipped
/// consumer of that list gates on a range well inside it
/// (`WatchClosest` 6.0, legacy `Mate` 8.0), and the bridge's own
/// mate/prey searches use their explicit ranges (≤16.0) against the
/// same index. A caller-installed goal configured with a range
/// beyond 16.0 (e.g. `WatchClosest::new(32.0)`) therefore never sees
/// targets past the cap through `nearby_entities`/`nearest_nearby`.
pub const NEARBY_QUERY_RADIUS: f64 = 16.0;

/// 16×16×16 section coordinates of a position (floor per axis).
pub type SectionKey = (i32, i32, i32);

fn section_key_of(pos: [f64; 3]) -> SectionKey {
    (
        (pos[0].floor() as i32) >> 4,
        (pos[1].floor() as i32) >> 4,
        (pos[2].floor() as i32) >> 4,
    )
}

/// Fast deterministic hasher for the spatial-index maps (FxHash
/// algorithm): integer keys hash in a few ALU ops instead of SipHash.
/// Safe here because no map iteration order ever reaches sim output
/// — queries reduce candidates by `(dist, spawn index)` explicitly.
#[derive(Default)]
struct FxHasher {
    hash: u64,
}

const FX_SEED: u64 = 0x51_7c_c1_b7_27_22_0a_95;

impl FxHasher {
    #[inline]
    fn add(&mut self, w: u64) {
        self.hash = (self.hash.rotate_left(5) ^ w).wrapping_mul(FX_SEED);
    }
}

impl std::hash::Hasher for FxHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.hash
    }
    #[inline]
    fn write(&mut self, mut bytes: &[u8]) {
        while bytes.len() >= 8 {
            self.add(u64::from_le_bytes(bytes[..8].try_into().unwrap()));
            bytes = &bytes[8..];
        }
        if bytes.len() >= 4 {
            self.add(u64::from(u32::from_le_bytes(
                bytes[..4].try_into().unwrap(),
            )));
            bytes = &bytes[4..];
        }
        for &b in bytes {
            self.add(u64::from(b));
        }
    }
    #[inline]
    fn write_u8(&mut self, i: u8) {
        self.add(u64::from(i));
    }
    #[inline]
    fn write_u16(&mut self, i: u16) {
        self.add(u64::from(i));
    }
    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.add(u64::from(i));
    }
    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.add(i);
    }
    #[inline]
    fn write_usize(&mut self, i: usize) {
        self.add(i as u64);
    }
    #[inline]
    fn write_i32(&mut self, i: i32) {
        self.add(u64::from(i as u32));
    }
    #[inline]
    fn write_i64(&mut self, i: i64) {
        self.add(i as u64);
    }
}

/// Index map with the fast deterministic hasher above.
type FastMap<K, V> = HashMap<K, V, std::hash::BuildHasherDefault<FxHasher>>;

/// Raw 1.8.9 item ids used by [`AnimalWorld::interact`].
pub const ITEM_BUCKET: u16 = 325;
pub const ITEM_SADDLE: u16 = 329;
pub const ITEM_SHEARS: u16 = 359;
pub const ITEM_DYE: u16 = 351;
pub const ITEM_BONE: u16 = 352;
pub const ITEM_RAW_FISH: u16 = 349;
/// Horse armor tiers: iron 418 -> 1, gold 420 -> 2, diamond 419 -> 3
/// (`armor` values).
pub const ITEM_HORSE_ARMOR_IRON: u16 = 418;
pub const ITEM_HORSE_ARMOR_GOLD: u16 = 420;
pub const ITEM_HORSE_ARMOR_DIAMOND: u16 = 419;
/// Mooshroom items (frozen ids): bowl 320
/// used on an adult mooshroom yields mushroom stew 282; shearing an
/// adult mooshroom drops (caller-side) 5 × red mushroom 40.
pub const ITEM_BOWL: u16 = 320;
pub const ITEM_RED_MUSHROOM: u16 = 40;
pub const ITEM_MUSHROOM_STEW: u16 = 282;
/// Egg item id (raw 1.8.9 `item.egg`) recorded by [`DroppedItem`] on
/// a chicken lay.
pub const ITEM_EGG: u16 = 344;
/// Ticks a freshly laid egg record waits before it can be picked up
/// (alias of [`crate::drop_store::DROP_PICKUP_DELAY`]).
pub const EGG_PICKUP_DELAY_TICKS: u32 = crate::drop_store::DROP_PICKUP_DELAY;
/// Ticks a dropped-item record lives before it expires (alias of
/// [`crate::drop_store::DROP_DESPAWN_TICKS`], 5 minutes).
pub const DROPPED_ITEM_DESPAWN_TICKS: u32 = crate::drop_store::DROP_DESPAWN_TICKS;
/// Horizontal pickup radius (blocks, inclusive) for dropped eggs
/// (alias of [`crate::drop_store::DROP_PICKUP_RADIUS`]).
pub const DROPPED_ITEM_PICKUP_RADIUS: f64 = crate::drop_store::DROP_PICKUP_RADIUS;
/// Void guard line: an airborne animal strictly below this y is
/// removed silently after the bridge move (no ground exists below
/// the 1.8.9 build height; see module docs).
pub const VOID_DESPAWN_Y: f64 = 0.0;
/// Grass block id / meta a sheep graze converts, and the dirt
/// replacement (raw 1.8.9 ids).
pub const BLOCK_GRASS_ID: u16 = 2;
pub const BLOCK_DIRT_ID: u16 = 3;

/// How the bridge integrates movement for a species.
/// `Land` is the path verbatim; `Squid` is the land path in dry
/// air and the liquid-drag path in water (its goal owns `vel_y`, no
/// extra branch); `Flight` skips gravity pre-move and liquid drag
/// entirely (the goal owns all velocity, collision still applies).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mover {
    #[default]
    Land,
    Squid,
    Flight,
}

/// All species. Spawn ids follow `crate::entities` MOB_TABLE; the
/// horse family (horse/donkey/mule/skeleton/zombie) shares spawn id
/// 100 and is distinguished by kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AnimalKind {
    Pig,
    Sheep,
    Cow,
    Chicken,
    Bat,
    Squid,
    Wolf,
    Mooshroom,
    Ocelot,
    Horse,
    Donkey,
    Mule,
    SkeletonHorse,
    ZombieHorse,
    Rabbit,
}

impl AnimalKind {
    /// SpawnMob type id (wire `0x0F` namespace).
    pub fn spawn_type(&self) -> u16 {
        match self {
            AnimalKind::Pig => 90,
            AnimalKind::Sheep => 91,
            AnimalKind::Cow => 92,
            AnimalKind::Chicken => 93,
            AnimalKind::Bat => 65,
            AnimalKind::Squid => 94,
            AnimalKind::Wolf => 95,
            AnimalKind::Mooshroom => 96,
            AnimalKind::Ocelot => 98,
            AnimalKind::Horse
            | AnimalKind::Donkey
            | AnimalKind::Mule
            | AnimalKind::SkeletonHorse
            | AnimalKind::ZombieHorse => 100,
            AnimalKind::Rabbit => 101,
        }
    }

    /// The canonical [`SpeciesParams`] for this kind (single home:
    /// this module).
    pub fn params(&self) -> &'static SpeciesParams {
        match self {
            AnimalKind::Pig => &PIG_PARAMS,
            AnimalKind::Sheep => &SHEEP_PARAMS,
            AnimalKind::Cow => &COW_PARAMS,
            AnimalKind::Chicken => &CHICKEN_PARAMS,
            AnimalKind::Bat => &BAT_PARAMS,
            AnimalKind::Squid => &SQUID_PARAMS,
            AnimalKind::Wolf => &WOLF_PARAMS,
            AnimalKind::Mooshroom => &MOOSHROOM_PARAMS,
            AnimalKind::Ocelot => &OCELOT_PARAMS,
            AnimalKind::Horse => &HORSE_PARAMS,
            AnimalKind::Donkey => &DONKEY_PARAMS,
            AnimalKind::Mule => &MULE_PARAMS,
            AnimalKind::SkeletonHorse => &SKELETON_HORSE_PARAMS,
            AnimalKind::ZombieHorse => &ZOMBIE_HORSE_PARAMS,
            AnimalKind::Rabbit => &RABBIT_PARAMS,
        }
    }

    /// All 15 kinds, in spawn-id order (horse-family variants share
    /// spawn id 100 and stay grouped).
    pub fn all() -> [AnimalKind; 15] {
        [
            AnimalKind::Bat,
            AnimalKind::Pig,
            AnimalKind::Sheep,
            AnimalKind::Cow,
            AnimalKind::Chicken,
            AnimalKind::Squid,
            AnimalKind::Wolf,
            AnimalKind::Mooshroom,
            AnimalKind::Ocelot,
            AnimalKind::Horse,
            AnimalKind::Donkey,
            AnimalKind::Mule,
            AnimalKind::SkeletonHorse,
            AnimalKind::ZombieHorse,
            AnimalKind::Rabbit,
        ]
    }
}

/// Per-species tuning (+ additive fields, appended
/// in the defined order). Width/height are the MOB_TABLE sizes; health
/// HIGH; speeds are goal-native candidates (walk
/// ≈0.20–0.24, panic ≈0.33–0.38 blocks/tick displacement); foods are
/// raw 1.8.9 item ids. These consts are the single home for
/// species params — no duplicate copies for new species.
///
/// Two bridge behaviours are not governed by these params: the
/// goal-facing `nearby_entities` list is capped at
/// [`NEARBY_QUERY_RADIUS`] regardless of species (the separate
/// `prey_pos` search instead uses `aggro_range`), and ceiling-probe
/// eligibility follows [`species_probe_mask`] on `kind` plus the
/// `Flight` mover — bat/flight only, with no opt-in field here; see
/// [`PROBE_CEILING`].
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
    /// Baby AABB base scale (0.5 for all species).
    pub baby_scale: f32,
    // -- additions (appended order) -------------------
    /// Bridge movement mode.
    pub mover: Mover,
    /// Love-mode (and baby-growth) foods; empty = never breeds.
    pub breed_foods: &'static [u16],
    /// Kinds this species hunts (empty except wolf/ocelot; the
    /// killer bunny is variant+named driven, not here).
    pub prey_kinds: &'static [AnimalKind],
    /// Prey aggro range in blocks; 0 = never aggros prey.
    pub aggro_range: f32,
    /// `(item, hp restored)` heal foods.
    pub heal_foods: &'static [(u16, f32)],
    /// Tame item (`None` for horse family — tame is the
    /// empty-hand/food attempt, whose base chance is `tame_chance`).
    pub tame_item: Option<u16>,
    /// Per-attempt tame roll (wolf/ocelot 1/3; horse-family base 0.25
    /// for the growing formula).
    pub tame_chance: f32,
    /// Tempt requires the player to be sneaking (ocelot only).
    pub tempt_requires_sneak: bool,
    /// Baby -> adult timer in ticks (24000 for all species here).
    pub growth_ticks: u32,
    /// Entity sprite dimensions for the renderer.
    pub tex_w: u32,
    pub tex_h: u32,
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
    mover: Mover::Land,
    breed_foods: &[391, 392],
    prey_kinds: &[],
    aggro_range: 0.0,
    heal_foods: &[],
    tame_item: None,
    tame_chance: 0.0,
    tempt_requires_sneak: false,
    growth_ticks: 24000,
    tex_w: 64,
    tex_h: 32,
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
    mover: Mover::Land,
    breed_foods: &[296],
    prey_kinds: &[],
    aggro_range: 0.0,
    heal_foods: &[],
    tame_item: None,
    tame_chance: 0.0,
    tempt_requires_sneak: false,
    growth_ticks: 24000,
    tex_w: 64,
    tex_h: 32,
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
    mover: Mover::Land,
    breed_foods: &[296],
    prey_kinds: &[],
    aggro_range: 0.0,
    heal_foods: &[],
    tame_item: None,
    tame_chance: 0.0,
    tempt_requires_sneak: false,
    growth_ticks: 24000,
    tex_w: 64,
    tex_h: 32,
};

/// Mooshroom: cow values (0.9×1.3, health 10, wheat 296 tempt/breed,
/// walk 0.21, panic 0.34), spawn type 96, sprite 64×32, Land mover
/// (frozen). No variant: `variant`/`markings` stay 0
/// for spawns through [`AnimalWorld::spawn`].
pub const MOOSHROOM_PARAMS: SpeciesParams = SpeciesParams {
    kind: AnimalKind::Mooshroom,
    spawn_type: 96,
    width: 0.9,
    height: 1.3,
    health: 10.0,
    walk_speed: 0.21,
    panic_speed: 0.34,
    tempt_foods: &[296],
    fall_clamp: 0.0,
    baby_scale: 0.5,
    mover: Mover::Land,
    breed_foods: &[296],
    prey_kinds: &[],
    aggro_range: 0.0,
    heal_foods: &[],
    tame_item: None,
    tame_chance: 0.0,
    tempt_requires_sneak: false,
    growth_ticks: 24000,
    tex_w: 64,
    tex_h: 32,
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
    mover: Mover::Land,
    breed_foods: &[295, 361, 362],
    prey_kinds: &[],
    aggro_range: 0.0,
    heal_foods: &[],
    tame_item: None,
    tame_chance: 0.0,
    tempt_requires_sneak: false,
    growth_ticks: 24000,
    tex_w: 64,
    tex_h: 32,
};

/// Heal foods shared by the living horse family:
/// wheat 296 -> 1, sugar 353 -> 2, apple 260 -> 3, golden carrot
/// 396 -> 4, golden apple 322 -> 10.
const HORSE_HEAL_FOODS: &[(u16, f32)] =
    &[(296, 1.0), (353, 2.0), (260, 3.0), (396, 4.0), (322, 10.0)];
/// Base chance for the horse attempt formula
/// `p = min(0.85, base + 0.05 * tame_attempts)`.
const HORSE_TAME_BASE_CHANCE: f32 = 0.25;

/// Rabbit: 0.6×0.7, health 3, tempt carrot 391 / golden carrot 396 /
/// dandelion 37, breed carrot/golden carrot.
pub const RABBIT_PARAMS: SpeciesParams = SpeciesParams {
    kind: AnimalKind::Rabbit,
    spawn_type: 101,
    width: 0.6,
    height: 0.7,
    health: 3.0,
    walk_speed: 0.20,
    panic_speed: 0.45,
    tempt_foods: &[391, 396, 37],
    fall_clamp: 0.0,
    baby_scale: 0.5,
    mover: Mover::Land,
    breed_foods: &[391, 396],
    prey_kinds: &[],
    aggro_range: 0.0,
    heal_foods: &[],
    tame_item: None,
    tame_chance: 0.0,
    tempt_requires_sneak: false,
    growth_ticks: 24000,
    tex_w: 64,
    tex_h: 32,
};

/// Horse: 1.4×1.6, health 20, tempt golden carrot 396, breed
/// wheat/sugar/apple/golden apple/golden carrot.
pub const HORSE_PARAMS: SpeciesParams = SpeciesParams {
    kind: AnimalKind::Horse,
    spawn_type: 100,
    width: 1.4,
    height: 1.6,
    health: 20.0,
    walk_speed: 0.22,
    panic_speed: 0.35,
    tempt_foods: &[396],
    fall_clamp: 0.0,
    baby_scale: 0.5,
    mover: Mover::Land,
    breed_foods: &[296, 353, 260, 322, 396],
    prey_kinds: &[],
    aggro_range: 0.0,
    heal_foods: HORSE_HEAL_FOODS,
    tame_item: None,
    tame_chance: HORSE_TAME_BASE_CHANCE,
    tempt_requires_sneak: false,
    growth_ticks: 24000,
    tex_w: 128,
    tex_h: 128,
};

/// Donkey: as horse, tempt golden carrot/golden apple, breed
/// golden apple/golden carrot.
pub const DONKEY_PARAMS: SpeciesParams = SpeciesParams {
    kind: AnimalKind::Donkey,
    spawn_type: 100,
    width: 1.4,
    height: 1.6,
    health: 20.0,
    walk_speed: 0.22,
    panic_speed: 0.35,
    tempt_foods: &[396, 322],
    fall_clamp: 0.0,
    baby_scale: 0.5,
    mover: Mover::Land,
    breed_foods: &[322, 396],
    prey_kinds: &[],
    aggro_range: 0.0,
    heal_foods: HORSE_HEAL_FOODS,
    tame_item: None,
    tame_chance: HORSE_TAME_BASE_CHANCE,
    tempt_requires_sneak: false,
    growth_ticks: 24000,
    tex_w: 128,
    tex_h: 128,
};

/// Mule: as horse, sterile — no breed foods.
pub const MULE_PARAMS: SpeciesParams = SpeciesParams {
    kind: AnimalKind::Mule,
    spawn_type: 100,
    width: 1.4,
    height: 1.6,
    health: 20.0,
    walk_speed: 0.22,
    panic_speed: 0.35,
    tempt_foods: &[396],
    fall_clamp: 0.0,
    baby_scale: 0.5,
    mover: Mover::Land,
    breed_foods: &[],
    prey_kinds: &[],
    aggro_range: 0.0,
    heal_foods: HORSE_HEAL_FOODS,
    tame_item: None,
    tame_chance: HORSE_TAME_BASE_CHANCE,
    tempt_requires_sneak: false,
    growth_ticks: 24000,
    tex_w: 128,
    tex_h: 128,
};

/// Skeleton horse: 1.4×1.6, health 15, undead — no breed/tame/heal
/// interaction.
pub const SKELETON_HORSE_PARAMS: SpeciesParams = SpeciesParams {
    kind: AnimalKind::SkeletonHorse,
    spawn_type: 100,
    width: 1.4,
    height: 1.6,
    health: 15.0,
    walk_speed: 0.22,
    panic_speed: 0.35,
    tempt_foods: &[],
    fall_clamp: 0.0,
    baby_scale: 0.5,
    mover: Mover::Land,
    breed_foods: &[],
    prey_kinds: &[],
    aggro_range: 0.0,
    heal_foods: &[],
    tame_item: None,
    tame_chance: 0.0,
    tempt_requires_sneak: false,
    growth_ticks: 24000,
    tex_w: 128,
    tex_h: 128,
};

/// Zombie horse: 1.4×1.6, health 20, undead — no breed/tame/heal
/// interaction.
pub const ZOMBIE_HORSE_PARAMS: SpeciesParams = SpeciesParams {
    kind: AnimalKind::ZombieHorse,
    spawn_type: 100,
    width: 1.4,
    height: 1.6,
    health: 20.0,
    walk_speed: 0.22,
    panic_speed: 0.35,
    tempt_foods: &[],
    fall_clamp: 0.0,
    baby_scale: 0.5,
    mover: Mover::Land,
    breed_foods: &[],
    prey_kinds: &[],
    aggro_range: 0.0,
    heal_foods: &[],
    tame_item: None,
    tame_chance: 0.0,
    tempt_requires_sneak: false,
    growth_ticks: 24000,
    tex_w: 128,
    tex_h: 128,
};

/// Wolf: 0.6×0.8, health 8, no tempt/breed, meat heals, bone 352
/// tames at p=1/3. Prey list is a candidate
/// (sheep/rabbit/chicken); aggro range 16 blocks (candidate-listed).
pub const WOLF_PARAMS: SpeciesParams = SpeciesParams {
    kind: AnimalKind::Wolf,
    spawn_type: 95,
    width: 0.6,
    height: 0.8,
    health: 8.0,
    walk_speed: 0.24,
    panic_speed: 0.35,
    tempt_foods: &[],
    fall_clamp: 0.0,
    baby_scale: 0.5,
    mover: Mover::Land,
    breed_foods: &[],
    prey_kinds: &[AnimalKind::Sheep, AnimalKind::Rabbit, AnimalKind::Chicken],
    aggro_range: 16.0,
    heal_foods: &[
        (363, 2.0),
        (319, 2.0),
        (365, 1.0),
        (412, 1.0),
        (367, 1.0),
        (364, 4.0),
        (320, 4.0),
        (366, 4.0),
        (424, 4.0),
        (413, 4.0),
    ],
    tame_item: Some(352),
    tame_chance: 1.0 / 3.0,
    tempt_requires_sneak: false,
    growth_ticks: 24000,
    tex_w: 64,
    tex_h: 32,
};

/// Ocelot: 0.6×0.8, health 10, tempt/breed raw fish 349 / raw salmon
/// 460 (sneak-gated tempt; breed tamed-only), raw fish tames at
/// p=1/3 while sneaking. Prey chicken/bat is a
/// candidate; aggro range 16 blocks (candidate-listed).
pub const OCELOT_PARAMS: SpeciesParams = SpeciesParams {
    kind: AnimalKind::Ocelot,
    spawn_type: 98,
    width: 0.6,
    height: 0.8,
    health: 10.0,
    walk_speed: 0.24,
    panic_speed: 0.38,
    tempt_foods: &[349, 460],
    fall_clamp: 0.0,
    baby_scale: 0.5,
    mover: Mover::Land,
    breed_foods: &[349, 460],
    prey_kinds: &[AnimalKind::Chicken, AnimalKind::Bat],
    aggro_range: 16.0,
    heal_foods: &[(349, 1.0), (460, 1.0)],
    tame_item: Some(349),
    tame_chance: 1.0 / 3.0,
    tempt_requires_sneak: true,
    growth_ticks: 24000,
    tex_w: 64,
    tex_h: 32,
};

/// Squid: 0.95×0.95, health 10, swim mover, no interactions
/// Walk/panic speeds mirror the SquidSwim goal
/// speeds (0.06 rise) for factory consumers.
pub const SQUID_PARAMS: SpeciesParams = SpeciesParams {
    kind: AnimalKind::Squid,
    spawn_type: 94,
    width: 0.95,
    height: 0.95,
    health: 10.0,
    walk_speed: 0.06,
    panic_speed: 0.06,
    tempt_foods: &[],
    fall_clamp: 0.0,
    baby_scale: 0.5,
    mover: Mover::Squid,
    breed_foods: &[],
    prey_kinds: &[],
    aggro_range: 0.0,
    heal_foods: &[],
    tame_item: None,
    tame_chance: 0.0,
    tempt_requires_sneak: false,
    growth_ticks: 24000,
    tex_w: 64,
    tex_h: 32,
};

/// Bat: 0.5×0.9, health 6, flight mover, sprite 64×64, no
/// interactions. Walk/panic speeds mirror the
/// BatFlutter horizontal speed (0.18).
pub const BAT_PARAMS: SpeciesParams = SpeciesParams {
    kind: AnimalKind::Bat,
    spawn_type: 65,
    width: 0.5,
    height: 0.9,
    health: 6.0,
    walk_speed: 0.18,
    panic_speed: 0.18,
    tempt_foods: &[],
    fall_clamp: 0.0,
    baby_scale: 0.5,
    mover: Mover::Flight,
    breed_foods: &[],
    prey_kinds: &[],
    aggro_range: 0.0,
    heal_foods: &[],
    tame_item: None,
    tame_chance: 0.0,
    tempt_requires_sneak: false,
    growth_ticks: 24000,
    tex_w: 64,
    tex_h: 64,
};

/// One live animal: the shared [`Entity`] plus wrapper state that must
/// not go on `Entity` (prefer wrapper, never edit `Entity`).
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
    /// Love-mode countdown (breeding wires the behaviour;
    /// only counts it down and copies it into `AiContext`).
    pub love_ticks: u32,
    /// Attacker position stored by the last [`AnimalWorld::hurt`];
    /// cleared when the panic window expires.
    pub attacker_pos: Option<[f64; 3]>,
    /// Ticks left in the hurt-resistance window after a full-window
    /// player hit (vanilla `hurtResistantTime`, max 20; counts down
    /// per tick). See [`crate::combat::hurt_window`].
    pub hurt_resistant_ticks: u32,
    /// Damage of the last full-window player hit (the bar a stronger
    /// in-window hit must beat; only the excess applies then).
    pub last_damage: f32,
    /// Ticks left of knockback-velocity override (see
    /// [`KNOCKBACK_TICKS`]); zeroed when the knockback fades.
    pub knockback_ticks: u32,
    /// Knockback velocity re-asserted over goal velocity while
    /// [`AnimalState::knockback_ticks`] runs, friction-decayed per tick.
    pub knockback_vel: [f64; 3],
    /// Horizontal collision from the last bridge move (jump-assist input).
    pub collided_horizontally: bool,
    /// Vertical collision from the last bridge move.
    pub collided_vertically: bool,
    /// Pose outputs written by goals (additive ctx fields live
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
    // -- additions (all pub, defaulted at spawn) -----
    /// Tamed (wolf/ocelot/horse-family). Tamed animals never despawn
    /// and (wolf/ocelot) teleport to a far owner.
    pub tamed: bool,
    /// Sitting (tamed wolf/ocelot): scheduler skipped, velocity zeroed.
    pub sitting: bool,
    /// Anger countdown after hurt-with-attacker (wolf/ocelot).
    pub angry_ticks: u32,
    /// Rabbit skin 0..7 / horse coat 0..6 / cat morph 0..3 (ocelot 0
    /// until tamed sets a morph); variant 7 rabbit = killer bunny
    /// when also `entity.named`.
    pub variant: u8,
    /// Horse markings: 0 none, 1 white, 2 whitefield, 3 whitedots,
    /// 4 blackdots.
    pub markings: u8,
    pub saddled: bool,
    /// Horse armor tier: 0 none, 1 iron, 2 gold, 3 diamond.
    pub armor: u8,
    /// Wolf collar color, default 14 (red); dye cycles `(c+1) % 16`.
    pub collar_color: u8,
    /// Post-birth breeding cooldown.
    pub breed_cooldown_ticks: u32,
    /// Baby growth countdown; babies are spawned with
    /// `params.growth_ticks`, adults with 0.
    pub growth_left_ticks: u32,
    /// Parent entity id for bred babies (live `parent_pos` lookup).
    pub parent_id: Option<u32>,
    /// Horse-family tame attempt counter (formula input).
    pub tame_attempts: u32,
    /// Wool regrow countdown, set to [`WOOL_REGROW_TICKS`] at shear.
    pub wool_regrow_ticks: u32,
    /// Bat roost state: goal writes via `AiContext.hanging`, the
    /// bridge copies it back and snaps the bat under its ceiling.
    pub hanging: bool,
}

impl AnimalState {
    /// Species kind (shortcut for `params.kind`).
    pub fn kind(&self) -> AnimalKind {
        self.params.kind
    }

    /// Continuous baby scale: `baby_scale` at spawn
    /// (`growth_left == growth_ticks`), rising linearly to 1.0 as
    /// `growth_left_ticks` counts down to 0; adults are exactly 1.0.
    fn scale(&self) -> f32 {
        if !self.is_baby {
            return 1.0;
        }
        let total = self.params.growth_ticks;
        if total == 0 {
            return self.params.baby_scale;
        }
        let grown = 1.0 - (self.growth_left_ticks.min(total) as f32) / (total as f32);
        self.params.baby_scale + (1.0 - self.params.baby_scale) * grown
    }

    /// Growth progress in 0..1 (0 = newborn baby, 1 = adult). Adults
    /// report exactly 1.0.
    pub fn growth_progress(&self) -> f32 {
        if !self.is_baby {
            return 1.0;
        }
        let total = self.params.growth_ticks;
        if total == 0 {
            return 0.0;
        }
        1.0 - (self.growth_left_ticks.min(total) as f32) / (total as f32)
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

/// Events emitted by [`AnimalWorld::tick`] (five, plus the
/// additions). `Hurt` events queued by
/// [`AnimalWorld::hurt`] between ticks are returned by the next
/// tick, ahead of that tick's own events; likewise `interact`
/// queues its `Tamed`/`Bucked`/`Milked`/`Shear` events for the next
/// tick via the same pending path.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AnimalEvent {
    Hurt {
        id: u32,
        amount: f32,
    },
    Died {
        id: u32,
        kind: AnimalKind,
    },
    Ambient {
        id: u32,
    },
    LayEgg {
        id: u32,
        pos: [f64; 3],
    },
    Shear {
        id: u32,
    },
    /// Melee damage landed by `id`; `target_id: None` = the player
    /// (killer bunny — the player is not damaged here).
    Attack {
        id: u32,
        target_id: Option<u32>,
        amount: f32,
    },
    /// A ride attempt on an untamed horse-family animal failed.
    Bucked {
        id: u32,
    },
    Tamed {
        id: u32,
    },
    /// Breeding produced a baby.
    Born {
        id: u32,
        kind: AnimalKind,
    },
    Milked {
        id: u32,
    },
    /// A baby finished growing into an adult.
    GrownUp {
        id: u32,
    },
}

/// Result of [`AnimalWorld::interact`]. `consume`
/// tells the caller (play.rs) to decrement the held stack.
/// `None` vs `NotApplicable` (documented split): `NotApplicable`
/// when the interaction category does not apply to this
/// kind/item at all (including missing/dead animals and squid/bat);
/// `None` when the category applies to the kind but a state
/// precondition blocks the action without consuming.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum InteractOutcome {
    None,
    FedLove { consume: bool },
    Healed { consume: bool },
    Grew { consume: bool },
    TameRoll { success: bool, consume: bool },
    SitToggled { sitting: bool },
    Milked,
    Sheared { consume: bool },
    Saddled { consume: bool },
    Armored { consume: bool },
    Collared { consume: bool },
    Bucked,
    Disturbed,
    NotApplicable,
    // Additions (appended): adult
    // mooshroom + bowl (`Stewed{true}`: the caller consumes the bowl
    // for mushroom stew 282 and the bridge queues `Milked`), and
    // adult mooshroom + shears (`MooshroomSheared{false}`: shears are
    // never consumed, the bridge queues `Shear`, and the animal
    // stays a mooshroom with no persistent state — repeatable).
    Stewed { consume: bool },
    MooshroomSheared { consume: bool },
}

/// One resolved player melee hit against an animal, ready for
/// [`AnimalWorld::apply_player_hit`]. Damage/crit come from
/// [`crate::combat`]; the animal side owns hurt resistance and
/// knockback state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerHit {
    /// Total damage after the crit multiplier and enchant bonus.
    pub damage: f32,
    /// Attacker feet-centre position (knockback direction source).
    pub attacker_pos: [f64; 3],
    /// Attacker yaw in radians (0 = +Z south) for sprint knockback.
    pub attacker_yaw_rad: f32,
    /// Total sprint-knockback level (0 = none; see
    /// [`crate::combat::sprint_knockback_level`]).
    pub sprint_knockback_level: i32,
    /// Whether the crit predicate fired (drives crit particles in
    /// the caller when the hit lands full-window).
    pub crit: bool,
}

/// Outcome of [`AnimalWorld::apply_player_hit`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlayerHitOutcome {
    /// No such live animal (unknown id or already dead-pending).
    Missing,
    /// Blocked by the hurt-resistance window (not stronger than the
    /// last full hit), or a non-positive/non-finite damage: no state
    /// change, no event.
    Blocked,
    /// In-window stronger hit: only `applied` (the excess over
    /// `last_damage`) was subtracted; no knockback.
    Reduced { applied: f32, died: bool },
    /// Full-window hit: `applied` damage, hurt flash, and knockback
    /// velocity (plus the sprint extra when `sprint_knockback`).
    Applied {
        applied: f32,
        knockback: bool,
        sprint_knockback: bool,
        died: bool,
    },
}

/// Axis-aligned walk rectangle in world xz:
/// `min_x..=max_x` × `min_z..=max_z`, inclusive. Feeds the
/// `ahead_out_of_bounds` probe and the tamed-teleport clamp; it never
/// constrains ordinary movement by itself (goals treat the probe
/// like `ahead_blocked`). A rect narrower/deeper than 2.0 blocks on
/// an axis has an empty 1.0-inset interior (degenerate) and is
/// skipped by the teleport clamp.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WalkBounds {
    pub min_x: f64,
    pub max_x: f64,
    pub min_z: f64,
    pub max_z: f64,
}

/// One queued world-block mutation produced by the animal tick:
/// the caller drains these via
/// [`AnimalWorld::take_pending_block_changes`] after each tick and
/// applies them to its world (play.rs: `set_block_and_relight`).
/// `pos` is a block coordinate `(x, y, z)`; `state` is the full
/// replacement block state. Currently produced only by sheep graze
/// completion (grass id 2 meta 0 → dirt id 3 meta 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingBlockChange {
    pub pos: (i32, i32, i32),
    pub state: BlockState,
}

/// One dropped-item record (alias of the shared drop store entity).
/// Laid eggs live in the animal world's [`DropStore`]: spawned with
/// [`DropStore::spawn_egg`] when a chicken lays, ticked (gravity,
/// ground rest, delay/despawn countdown) at the start of
/// [`AnimalWorld::tick_with_input`], and collected through
/// [`AnimalWorld::collect_dropped_items`] /
/// [`AnimalWorld::collect_dropped_items_with`].
pub type DroppedItem = crate::drop_store::DropEntity;

/// Per-tick player input for the bridge. `tick` is the
/// `sneaking: false` shorthand. Appended `walk_bounds`;
/// `tick` passes `None` (bit-identical behaviour).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnimalTickInput {
    pub player_pos: [f64; 3],
    pub held_item: Option<u16>,
    pub sneaking: bool,
    pub walk_bounds: Option<WalkBounds>,
}

/// Snapshot for the renderer: pose inputs only, no scheduler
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
    // -- additions ----
    pub variant: u8,
    pub markings: u8,
    pub tamed: bool,
    pub sitting: bool,
    /// True while `angry_ticks > 0` (render flag).
    pub angry: bool,
    pub saddled: bool,
    pub armor: u8,
    pub collar_color: u8,
    pub hanging: bool,
    pub love_ticks: u32,
    pub vel_y: f64,
    /// 0 = newborn baby, 1 = adult (see `AnimalState::growth_progress`).
    pub growth_progress: f32,
    // -- addition (filled in render_states) --
    /// `clamp(entity.health / params.health, 0, 1)` at snapshot time.
    pub health_frac: f32,
}

/// All live animals plus the single shared RNG stream.
pub struct AnimalWorld {
    animals: Vec<AnimalState>,
    next_id: u32,
    rng: JavaRandom,
    tick_count: u64,
    pending_events: Vec<AnimalEvent>,
    /// Queued block mutations for the caller to apply (sheep graze
    /// grass→dirt). Drained via
    /// [`AnimalWorld::take_pending_block_changes`]; grows by at
    /// most one entry per graze completion per tick while undrained.
    pending_block_changes: Vec<PendingBlockChange>,
    /// Shared world drop store: laid eggs live here alongside any
    /// other item entities the caller routes through the same store.
    drop_store: DropStore,
    /// Section spatial index: section → entity ids (insertion order
    /// within a section is an implementation detail; every query
    /// reduces by `(dist, spawn index)` explicitly). Rebuilt from
    /// current positions at each tick start (external `get_mut`
    /// position edits between ticks therefore take effect), then
    /// maintained incrementally as animals move, teleport, spawn
    /// inside the breeding sweep, or are removed mid-tick. The
    /// `animals` Vec order itself never changes here — it stays the
    /// RNG draw backbone.
    section_index: FastMap<SectionKey, Vec<u32>>,
    /// Entity id → its current index section.
    section_of: FastMap<u32, SectionKey>,
    /// Entity id → index into `animals`, one slot per id ever
    /// issued (ids are monotonic from 1; `u32::MAX` = not live).
    /// Maintained on spawn and on every removal (suffix fixup);
    /// verified against the Vec on lookup, with a linear fallback,
    /// so a stale entry can never change a result.
    id_to_idx: Vec<u32>,
    /// Reused neighbour scratch (positions for `AiContext`), and
    /// reused candidate-index scratch for section queries. Both
    /// keep capacity across animals and ticks.
    nearby_scratch: Vec<[f64; 3]>,
    candidate_scratch: Vec<u32>,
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
            pending_block_changes: Vec::new(),
            drop_store: DropStore::new(),
            section_index: FastMap::default(),
            section_of: FastMap::default(),
            id_to_idx: vec![u32::MAX],
            nearby_scratch: Vec::new(),
            candidate_scratch: Vec::new(),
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
        self.spawn_with_variant(params, pos, baby, 0, 0)
    }

    /// Spawn with explicit rabbit-skin / horse-coat `variant` and horse
    /// `markings` (`spawn` delegates with `(0, 0)`). Same draws
    /// and defaults as [`AnimalWorld::spawn`]: babies start with
    /// `growth_left_ticks = params.growth_ticks`, `collar_color = 14`,
    /// everything else zeroed/false/`None`.
    pub fn spawn_with_variant(
        &mut self,
        params: &'static SpeciesParams,
        pos: [f64; 3],
        baby: bool,
        variant: u8,
        markings: u8,
    ) -> u32 {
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
            hurt_resistant_ticks: 0,
            last_damage: 0.0,
            knockback_ticks: 0,
            knockback_vel: [0.0; 3],
            collided_horizontally: false,
            collided_vertically: false,
            head_yaw_add: 0.0,
            head_pitch: 0.0,
            standing_on_grass: false,
            ahead_blocked: false,
            jump_pending: false,
            pending_shear: false,
            shear_seen: false,
            tamed: false,
            sitting: false,
            angry_ticks: 0,
            variant,
            markings,
            saddled: false,
            armor: 0,
            collar_color: 14,
            breed_cooldown_ticks: 0,
            growth_left_ticks: if baby { params.growth_ticks } else { 0 },
            parent_id: None,
            tame_attempts: 0,
            wool_regrow_ticks: 0,
            hanging: false,
        });
        let idx = (self.animals.len() - 1) as u32;
        while self.id_to_idx.len() <= id as usize {
            self.id_to_idx.push(u32::MAX);
        }
        self.id_to_idx[id as usize] = idx;
        let key = section_key_of(pos);
        self.section_of.insert(id, key);
        self.section_index.entry(key).or_default().push(id);
        id
    }

    /// Verified id → Vec index: map hit confirmed against the Vec,
    /// linear scan otherwise (same result either way).
    fn idx_of_id(&self, id: u32) -> Option<usize> {
        if let Some(&idx) = self.id_to_idx.get(id as usize) {
            if let Some(a) = self.animals.get(idx as usize) {
                if a.entity.id == id {
                    return Some(idx as usize);
                }
            }
        }
        self.animals.iter().position(|a| a.entity.id == id)
    }

    /// Apply `amount` damage to animal `id`. Returns false (no event, no
    /// state change) if there is no such animal or it is already dead
    /// pending removal. On a hit: health drops, hurt flash and the
    /// [`PANIC_WINDOW_TICKS`] panic window arm (positive amounts only),
    /// `attacker` is stored for the panic goal, and a
    /// [`AnimalEvent::Hurt`] is queued for the next [`AnimalWorld::tick`].
    /// Death itself is processed by the next tick (step 7).
    pub fn hurt(&mut self, id: u32, amount: f32, attacker: Option<[f64; 3]>) -> bool {
        let Some(idx) = self.idx_of_id(id) else {
            return false;
        };
        let state = &mut self.animals[idx];
        if state.entity.health <= 0.0 {
            return false;
        }
        state.entity.health -= amount;
        state.hurt_ticks = HURT_FLASH_TICKS;
        if amount > 0.0 {
            state.panic_ticks = PANIC_WINDOW_TICKS;
        }
        // Hurt wolf/ocelot with an attacker turns angry
        // (render flag while `angry_ticks > 0`); tamed retaliation
        // targeting is bridge-side.
        if amount > 0.0
            && attacker.is_some()
            && matches!(state.params.kind, AnimalKind::Wolf | AnimalKind::Ocelot)
        {
            state.angry_ticks = ANGRY_TICKS;
        }
        state.attacker_pos = attacker;
        self.pending_events.push(AnimalEvent::Hurt { id, amount });
        true
    }

    /// Apply one resolved player melee hit (see [`PlayerHit`]) with
    /// the vanilla hurt-resistance window and knockback. Unlike
    /// [`AnimalWorld::hurt`] (the unconditional bridge/void path),
    /// this models `EntityLivingBase.attackEntityFrom` for a player
    /// attacker: inside the resistance window only the excess over
    /// `last_damage` applies and no knockback fires; a full-window
    /// hit halves current motion, pushes away from the attacker, and
    /// adds the sprint extra when `hit.sprint_knockback_level > 0`.
    /// The knockback velocity is stored and re-asserted over goal
    /// velocity for [`KNOCKBACK_TICKS`] ticks by the bridge move.
    /// Death is processed by the next tick, as with `hurt`.
    pub fn apply_player_hit(&mut self, id: u32, hit: &PlayerHit) -> PlayerHitOutcome {
        let Some(idx) = self.idx_of_id(id) else {
            return PlayerHitOutcome::Missing;
        };
        let state = &mut self.animals[idx];
        if state.entity.health <= 0.0 {
            return PlayerHitOutcome::Missing;
        }
        if !hit.damage.is_finite() || hit.damage <= 0.0 {
            return PlayerHitOutcome::Blocked;
        }
        match hurt_window(state.hurt_resistant_ticks, hit.damage, state.last_damage) {
            HurtWindow::Blocked => PlayerHitOutcome::Blocked,
            HurtWindow::ExcessOnly(excess) => {
                state.entity.health -= excess;
                state.last_damage = hit.damage;
                state.panic_ticks = PANIC_WINDOW_TICKS;
                if matches!(state.params.kind, AnimalKind::Wolf | AnimalKind::Ocelot) {
                    state.angry_ticks = ANGRY_TICKS;
                }
                state.attacker_pos = Some(hit.attacker_pos);
                let died = state.entity.health <= 0.0;
                self.pending_events
                    .push(AnimalEvent::Hurt { id, amount: excess });
                PlayerHitOutcome::Reduced {
                    applied: excess,
                    died,
                }
            }
            HurtWindow::Full => {
                state.entity.health -= hit.damage;
                state.hurt_resistant_ticks = crate::combat::MAX_HURT_RESISTANT_TIME;
                state.last_damage = hit.damage;
                state.hurt_ticks = HURT_FLASH_TICKS;
                state.panic_ticks = PANIC_WINDOW_TICKS;
                if matches!(state.params.kind, AnimalKind::Wolf | AnimalKind::Ocelot) {
                    state.angry_ticks = ANGRY_TICKS;
                }
                state.attacker_pos = Some(hit.attacker_pos);
                let mut vel =
                    knockback_velocity(state.entity.vel, hit.attacker_pos, state.entity.pos);
                let sprint_knockback = hit.sprint_knockback_level > 0;
                if sprint_knockback {
                    let extra =
                        sprint_knockback_velocity(hit.attacker_yaw_rad, hit.sprint_knockback_level);
                    vel = [vel[0] + extra[0], vel[1] + extra[1], vel[2] + extra[2]];
                }
                state.entity.vel = vel;
                state.knockback_vel = vel;
                state.knockback_ticks = KNOCKBACK_TICKS;
                let died = state.entity.health <= 0.0;
                self.pending_events.push(AnimalEvent::Hurt {
                    id,
                    amount: hit.damage,
                });
                PlayerHitOutcome::Applied {
                    applied: hit.damage,
                    knockback: true,
                    sprint_knockback,
                    died,
                }
            }
        }
    }

    /// Advance every animal one tick (see module docs for the bridge).
    /// `player_pos` drives tempt targeting and despawn distance;
    /// `player_held_item` is the raw item id in the player's hand, if any.
    /// Shorthand for [`AnimalWorld::tick_with_input`] with
    /// `sneaking: false` (signature kept).
    pub fn tick(
        &mut self,
        world: &dyn BlockWorld,
        player_pos: [f64; 3],
        player_held_item: Option<u16>,
    ) -> Vec<AnimalEvent> {
        self.tick_with_input(
            world,
            AnimalTickInput {
                player_pos,
                held_item: player_held_item,
                sneaking: false,
                walk_bounds: None,
            },
        )
    }

    /// Advance every animal one tick with explicit player sneak state
    /// (ocelot tempt/tame gating). Tick order is the
    /// base bridge plus the additions documented at module top.
    pub fn tick_with_input(
        &mut self,
        world: &dyn BlockWorld,
        input: AnimalTickInput,
    ) -> Vec<AnimalEvent> {
        let player_pos = input.player_pos;
        let player_held_item = input.held_item;
        let sneaking = input.sneaking;
        let walk_bounds = input.walk_bounds;
        self.tick_count += 1;
        let tick_count = self.tick_count;
        // Bound the id index: ids are monotonic, so dead high ids
        // leave a MAX tail. Truncate past the highest live id when
        // the tail dominates (future spawns re-extend on demand).
        if self.id_to_idx.len() > 1024 + self.animals.len() * 4 {
            let max_live = self
                .animals
                .iter()
                .map(|a| a.entity.id as usize)
                .max()
                .unwrap_or(0);
            self.id_to_idx.truncate(max_live + 1);
        }
        let mut events = std::mem::take(&mut self.pending_events);

        // Dropped-item tick (records laid on earlier ticks; this
        // tick's lays start ageing next tick): physics, ground rest,
        // pickup-delay/despawn countdown, despawn removal. No RNG.
        {
            let drop_store = &mut self.drop_store;
            let ground_y = |x: f64, z: f64| -> Option<f64> {
                let bx = x.floor() as i32;
                let bz = z.floor() as i32;
                for y in (0..=255_i32).rev() {
                    let state = world.block_at(bx, y, bz);
                    if !state.is_air() && !matches!(state.id().get(), 8..=11) {
                        return Some(y as f64 + 1.0);
                    }
                }
                None
            };
            drop_store.tick(&ground_y);
        }

        // Disjoint-borrow split: scheduler/entity (in `animals`) and the
        // shared RNG stream evolve together per animal.
        let animals = &mut self.animals;
        let rng = &mut self.rng;
        let pending_block_changes = &mut self.pending_block_changes;
        let drop_store = &mut self.drop_store;
        let section_index = &mut self.section_index;
        let section_of = &mut self.section_of;
        let id_to_idx = &mut self.id_to_idx;
        let nearby_scratch = &mut self.nearby_scratch;
        let candidate_scratch = &mut self.candidate_scratch;
        // Rebuild the spatial index from current positions at tick
        // start (positions may have been edited between ticks), then
        // maintain it incrementally below as animals move or leave.
        section_index.clear();
        section_of.clear();
        for (idx, a) in animals.iter().enumerate() {
            while id_to_idx.len() <= a.entity.id as usize {
                id_to_idx.push(u32::MAX);
            }
            id_to_idx[a.entity.id as usize] = idx as u32;
            let key = section_key_of(a.entity.pos);
            section_of.insert(a.entity.id, key);
            section_index.entry(key).or_default().push(a.entity.id);
        }
        // One section cursor for the whole tick: reset per animal so
        // probes and the bridge move share cached sections within an
        // animal, never across animals.
        let mut cursor = SectionCursor::new(world);
        let mut i = 0usize;
        while i < animals.len() {
            cursor.reset();
            // Dead pending removal (killed by `hurt` between ticks):
            // emit Died, remove, consume no despawn draw.
            if animals[i].entity.health <= 0.0 {
                let dead = remove_animal_at(animals, section_index, section_of, id_to_idx, i);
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
            let sitting = animals[i].sitting;
            let tamed = animals[i].tamed;
            let variant = animals[i].variant;
            let named = animals[i].entity.named;
            let parent_id = animals[i].parent_id;
            let eff_w = animals[i].effective_width();
            let eff_h = animals[i].effective_height();
            let pos_before = animals[i].entity.pos;
            let yaw_deg = animals[i].entity.yaw;

            // -- Step 1: world probes + AiContext -------------------------
            let in_water = overlapped_liquid(&mut cursor, pos_before, eff_w, eff_h);
            let standing_on_grass = block_below_is_grass(&mut cursor, pos_before);
            let ahead_blocked = ahead_is_blocked(&mut cursor, pos_before, yaw_deg);
            // Ceiling scan gated by species probe mask (plus the
            // flight mover, whose hanging snap consumes the bottom):
            // non-bat ctx keeps the 16.0 no-hit default below.
            let ceiling_bottom = if species_probe_mask(params.kind) & PROBE_CEILING != 0
                || params.mover == Mover::Flight
            {
                ceiling_bottom_above(&mut cursor, pos_before, eff_h)
            } else {
                None
            };
            let ceiling_dist = match ceiling_bottom {
                Some(bottom) => ((bottom - (pos_before[1] + f64::from(eff_h))) as f32)
                    .clamp(0.0, CEILING_PROBE_CAP),
                None => CEILING_PROBE_CAP,
            };
            // Probe: bounds set AND the point 2.0 ahead
            // along yaw lies outside the rect (edges inclusive-inside).
            // Computed pre-scheduler from the pre-move position/yaw.
            let ahead_out_of_bounds =
                walk_bounds.is_some_and(|b| ahead_point_out_of_bounds(pos_before, yaw_deg, &b));
            // Neighbour list for the ctx (only consumed when the
            // scheduler runs; sitting animals skip it), in spawn
            // order within [`NEARBY_QUERY_RADIUS`] via the section
            // index. The list is the spawn-ordered subset inside the
            // cap, so `nearest_nearby` indices are positions within
            // that subset and its tie-breaking matches a spawn-order
            // scan over the same subset.
            if !sitting {
                fill_nearby_indexed(
                    animals,
                    section_index,
                    id_to_idx,
                    i,
                    candidate_scratch,
                    nearby_scratch,
                );
            }
            // Bridge-computed neighbour queries: positions-only
            // ctx cannot carry kinds/ids, so these resolve here.
            let mate_pos = nearest_where_indexed(
                animals,
                section_index,
                id_to_idx,
                i,
                MATE_RANGE,
                candidate_scratch,
                |a| !a.is_baby && a.params.kind == params.kind && a.love_ticks > 0,
            );
            let prey_pos = if params.aggro_range > 0.0 {
                nearest_where_indexed(
                    animals,
                    section_index,
                    id_to_idx,
                    i,
                    f64::from(params.aggro_range),
                    candidate_scratch,
                    |a| params.prey_kinds.contains(&a.params.kind),
                )
            } else {
                None
            };
            let parent_pos = parent_id.and_then(|pid| {
                id_to_idx
                    .get(pid as usize)
                    .copied()
                    .filter(|&pidx| pidx != u32::MAX)
                    .and_then(|pidx| animals.get(pidx as usize))
                    .filter(|a| a.entity.id == pid)
                    .map(|a| a.entity.pos)
                    .or_else(|| {
                        animals
                            .iter()
                            .find(|a| a.entity.id == pid)
                            .map(|a| a.entity.pos)
                    })
            });
            animals[i].standing_on_grass = standing_on_grass;
            animals[i].ahead_blocked = ahead_blocked;
            animals[i].prev_pos = pos_before;

            let tempt_hit = player_held_item.is_some_and(|item| {
                params.tempt_foods.contains(&item) && (!params.tempt_requires_sneak || sneaking)
            });
            // -- Step 2: target assignment (first hit wins),
            //    scheduler, damage application ------------------
            // Killer bunny (variant 7 + named rabbit) hunts the player;
            // a hurt tamed wolf/ocelot retaliates at its attacker;
            // otherwise prey within aggro range (never while sitting).
            // Tempt only fills a still-empty target.
            let killer_bunny = params.kind == AnimalKind::Rabbit && variant == 7 && named;
            let mut target_pos: Option<[f64; 3]> = None;
            let mut target_is_player = false;
            if killer_bunny && dist(pos_before, player_pos) <= KILLER_BUNNY_RANGE {
                target_pos = Some(player_pos);
                target_is_player = true;
            } else if tamed
                && matches!(params.kind, AnimalKind::Wolf | AnimalKind::Ocelot)
                && panic_ticks > 0
            {
                if let Some(ap) = attacker_pos {
                    target_pos = Some(ap);
                }
            }
            if target_pos.is_none() && params.aggro_range > 0.0 && !sitting {
                target_pos = prey_pos;
            }
            if target_pos.is_none() && tempt_hit {
                target_pos = Some(player_pos);
                target_is_player = true;
            }

            let (move_goal_ran, graze_completed) = if sitting {
                // Sitting animals skip the scheduler; gravity /
                // collision still apply in step 3 so they settle.
                animals[i].entity.vel[0] = 0.0;
                animals[i].entity.vel[2] = 0.0;
                (false, false)
            } else {
                // Probes computed this tick (state fields, set above)
                // flow into AiContext; pose outputs (head_yaw_add /
                // head_pitch) and `hanging` flow back after.
                let (probe_ahead, probe_grass, pose_yaw, pose_pitch, prev_hanging) = {
                    let s = &animals[i];
                    (
                        s.ahead_blocked,
                        s.standing_on_grass,
                        s.head_yaw_add,
                        s.head_pitch,
                        s.hanging,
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
                ctx.target = target_pos;
                ctx.held_item = player_held_item;
                ctx.nearby_entities = std::mem::take(nearby_scratch);
                ctx.tick_count = tick_count;
                ctx.in_water = in_water;
                ctx.hurt_recently = panic_ticks > 0;
                ctx.attacker_pos = if panic_ticks > 0 { attacker_pos } else { None };
                ctx.parent_pos = parent_pos;
                ctx.is_baby = is_baby;
                ctx.love_ticks = love_ticks;
                ctx.player_pos = Some(player_pos);
                ctx.player_sneaking = sneaking;
                ctx.sitting = sitting;
                ctx.hanging = prev_hanging;
                ctx.mate_pos = mate_pos;
                ctx.prey_pos = prey_pos;
                ctx.ceiling_dist = ceiling_dist;
                // `killer_bunny` (Rabbit && variant == 7 && named,
                // computed above from `AnimalState.variant` +
                // `Entity::named` — the named flag IS modelled, so this
                // is not the variant-7-alone fallback) gates the rabbit
                // scheduler's `KillerBunnyAttack` goal. It carries no
                // RNG draw; non-killer rabbits probe it false.
                ctx.killer_bunny = killer_bunny;
                ctx.ahead_out_of_bounds = ahead_out_of_bounds;
                let ran = scheduler.tick(&mut ctx);
                // Return the neighbour buffer to the scratch pool
                // (capacity retained across animals and ticks).
                let mut returned = std::mem::take(&mut ctx.nearby_entities);
                returned.clear();
                *nearby_scratch = returned;
                let pose_out = (ctx.head_yaw_add, ctx.head_pitch, ctx.hanging);
                let damage = ctx.damage_dealt;
                // Graze side-channel (see `Graze` docs in
                // animal_goals.rs): a completed sheep graze bout this
                // tick queues a grass→dirt change in step 5 below.
                let graze_signal = ctx.arrows_fired > 0;
                drop(ctx);
                state.head_yaw_add = pose_out.0;
                state.head_pitch = pose_out.1;
                state.hanging = pose_out.2;
                let move_ran = ran.is_some_and(|idx| {
                    scheduler
                        .goals
                        .get(idx)
                        .is_some_and(|g| g.mutex() & MUTEX_MOVE != 0)
                });
                // Damage application: the world layer resolves
                // the bare target position to the nearest other animal
                // within 1.0 (never self). Player targets (killer
                // bunny) emit an attack event only — no player damage
                // here.
                if damage > 0.0 && target_is_player {
                    events.push(AnimalEvent::Attack {
                        id,
                        target_id: None,
                        amount: damage,
                    });
                } else if damage > 0.0 {
                    if let Some(tp) = target_pos {
                        if let Some(victim_idx) = nearest_index_within_indexed(
                            animals,
                            section_index,
                            id_to_idx,
                            i,
                            tp,
                            1.0,
                            candidate_scratch,
                        ) {
                            let victim_pos = animals[i].entity.pos;
                            let victim_id = animals[victim_idx].entity.id;
                            apply_bridge_damage(&mut animals[victim_idx], damage, victim_pos);
                            events.push(AnimalEvent::Hurt {
                                id: victim_id,
                                amount: damage,
                            });
                            events.push(AnimalEvent::Attack {
                                id,
                                target_id: Some(victim_id),
                                amount: damage,
                            });
                        }
                    }
                }
                (move_ran, graze_signal)
            };

            // -- Step 3: vertical + PlayerBody bridge move -----------------
            // Movers: Land/Squid take the path (dry
            // gravity / liquid drag; the squid goal owns vel_y in
            // water, no extra branch). Flight skips both — the goal
            // owns all velocity; collision still applies via the
            // PlayerBody mirror.
            let mover = params.mover;
            {
                let state = &mut animals[i];
                // Landed player hits re-assert their knockback over
                // whatever velocity the scheduler just wrote (goals
                // own vel[0]/vel[2] each tick); sitting animals keep
                // their zeroed velocity.
                if state.knockback_ticks > 0 && !sitting {
                    state.entity.vel = state.knockback_vel;
                }
                if mover != Mover::Flight && !in_water {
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
                move_entity_with_cursor(&mut body, &mut cursor);

                state.entity.pos = body.pos;
                state.entity.on_ground = body.on_ground;
                state.entity.yaw = body.yaw_degrees(); // rad -> deg, plain round-trip
                state.entity.pitch = body.pitch.to_degrees();
                state.collided_horizontally = body.collided_horizontally;
                state.collided_vertically = body.collided_vertically;

                if mover != Mover::Flight && in_water {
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
                // Hanging-bat snap: the goal only flags
                // `hanging`; the bridge pins the bat under the ceiling
                // block found by this tick's probe (zero found ⇒ no
                // snap — a hanging flag without a ceiling is inert).
                if mover == Mover::Flight && state.hanging {
                    if let Some(bottom) = ceiling_bottom {
                        state.entity.pos[1] = bottom - f64::from(eff_h);
                        state.entity.vel[1] = 0.0;
                    }
                }

                // Knockback bookkeeping: decay the stored velocity
                // with vanilla ground/air friction for the next tick,
                // and clear the override once spent or faded out.
                if state.knockback_ticks > 0 {
                    state.knockback_ticks -= 1;
                    let drag = if state.entity.on_ground { 0.91 } else { 0.98 };
                    state.knockback_vel = [
                        state.entity.vel[0] * drag,
                        state.entity.vel[1],
                        state.entity.vel[2] * drag,
                    ];
                    let hs = state.entity.vel[0] * state.entity.vel[0]
                        + state.entity.vel[2] * state.entity.vel[2];
                    if state.knockback_ticks == 0
                        || (hs < 1.0e-4 && state.entity.vel[1] == 0.0 && state.entity.on_ground)
                    {
                        state.knockback_ticks = 0;
                        state.knockback_vel = [0.0; 3];
                    }
                }

                // -- Step 4: jump assist armed for next tick -------------
                state.jump_pending = mover != Mover::Flight
                    && !in_water
                    && state.collided_horizontally
                    && state.entity.on_ground
                    && move_goal_ran;

                // -- Step 5 (half): walk phase ---------------------------
                let dx = state.entity.pos[0] - pos_before[0];
                let dz = state.entity.pos[2] - pos_before[2];
                state.walk_phase += (dx * dx + dz * dz).sqrt() * WALK_PHASE_PER_BLOCK;
            }

            // -- Void guard: airborne below
            //    VOID_DESPAWN_Y ⇒ removed silently (no event, and —
            //    like a dead animal — no despawn draw, no egg reset
            //    draw). Covers headless/director spawns falling
            //    through unloaded edges, which would otherwise fall
            //    forever when no play-side sweep runs. Persistence
            //    does not exempt: no ground exists below y=0.
            // The bridge move (and any hanging snap) changed this
            // animal's position; publish it to the index before any
            // later animal queries the neighbourhood.
            refresh_section_membership(section_index, section_of, id, animals[i].entity.pos);
            if animals[i].entity.pos[1] < VOID_DESPAWN_Y && !animals[i].entity.on_ground {
                remove_animal_at(animals, section_index, section_of, id_to_idx, i);
                continue;
            }

            // -- Steps 5–6: timers, egg, shear, death ---------------------
            let mut remove = false;
            {
                let state = &mut animals[i];
                state.age_ticks = state.age_ticks.saturating_add(1);
                state.hurt_ticks = state.hurt_ticks.saturating_sub(1);
                state.hurt_resistant_ticks = state.hurt_resistant_ticks.saturating_sub(1);
                if state.panic_ticks > 0 {
                    state.panic_ticks -= 1;
                    if state.panic_ticks == 0 {
                        state.attacker_pos = None;
                    }
                }
                state.love_ticks = state.love_ticks.saturating_sub(1);
                state.breed_cooldown_ticks = state.breed_cooldown_ticks.saturating_sub(1);

                if state.pending_shear || (state.sheared && !state.shear_seen) {
                    events.push(AnimalEvent::Shear { id });
                    state.pending_shear = false;
                }
                state.shear_seen = state.sheared;

                // Graze→dirt: only sheep convert (the
                // rabbit/horse-family schedulers also carry a Graze
                // goal, but vanilla grass-eating is sheep-only), and
                // only when the block below the post-move feet is
                // grass id 2 meta 0 (the `standing_on_grass` probe is
                // pre-move; re-probe here so the change targets the
                // block actually under the sheep). Deduped against
                // changes already queued this tick.
                if graze_completed && params.kind == AnimalKind::Sheep {
                    let (bpos, below) = block_below_state(&mut cursor, state.entity.pos);
                    if u16::from(below.id().get()) == BLOCK_GRASS_ID && below.meta() == 0 {
                        let change = PendingBlockChange {
                            pos: bpos,
                            state: BlockState::new(BlockId(BLOCK_DIRT_ID as u8), 0),
                        };
                        if !pending_block_changes.contains(&change) {
                            pending_block_changes.push(change);
                        }
                    }
                }

                if params.kind == AnimalKind::Chicken {
                    if state.egg_timer > 0 {
                        state.egg_timer -= 1;
                    }
                    if state.egg_timer == 0 {
                        events.push(AnimalEvent::LayEgg {
                            id,
                            pos: state.entity.pos,
                        });
                        // Route the laid egg through the shared drop
                        // store (deterministic velocity, zero RNG
                        // draws; callers collect via
                        // `collect_dropped_items_with`).
                        drop_store.spawn_egg(state.entity.pos);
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
                remove_animal_at(animals, section_index, section_of, id_to_idx, i);
                continue;
            }

            // -- Step 6.5 (post-move): teleport, growth, wool,
            //    anger — spawn order, after timers, before despawn ----
            {
                let state = &mut animals[i];
                state.angry_ticks = state.angry_ticks.saturating_sub(1);
                if state.sheared && state.wool_regrow_ticks > 0 {
                    state.wool_regrow_ticks -= 1;
                    if state.wool_regrow_ticks == 0 {
                        state.sheared = false;
                    }
                }
                if state.is_baby {
                    if state.growth_left_ticks > 0 {
                        state.growth_left_ticks -= 1;
                    }
                    if state.growth_left_ticks == 0 {
                        state.is_baby = false;
                        events.push(AnimalEvent::GrownUp { id });
                    }
                }
                // Tamed wolf/ocelot owner teleport: strictly past
                // TELEPORT_DIST (32.0) and not sitting. Draw order:
                // x offset first, then z, each one next_double mapped
                // to (-2, 2) as (d * 2 - 1) * 2.
                if state.tamed
                    && !state.sitting
                    && matches!(state.params.kind, AnimalKind::Wolf | AnimalKind::Ocelot)
                    && dist(state.entity.pos, player_pos) > TELEPORT_DIST
                {
                    let off_x = (rng.next_double() * 2.0 - 1.0) * 2.0;
                    let off_z = (rng.next_double() * 2.0 - 1.0) * 2.0;
                    let mut dest = [player_pos[0] + off_x, player_pos[1], player_pos[2] + off_z];
                    // With bounds set, clamp the
                    // destination xz into the rect inset by 1.0.
                    // Degenerate rect (inset empty on either axis)
                    // skips the clamp — the teleport itself still
                    // happens, to the unclamped destination.
                    if let Some(b) = walk_bounds {
                        if inset_non_empty(&b) {
                            dest[0] = dest[0].clamp(b.min_x + 1.0, b.max_x - 1.0);
                            dest[2] = dest[2].clamp(b.min_z + 1.0, b.max_z - 1.0);
                        }
                    }
                    state.entity.pos = dest;
                }
            }

            // Teleport (step 6.5) may have moved this animal across
            // sections; publish before the despawn step and the next
            // animal's queries.
            refresh_section_membership(section_index, section_of, id, animals[i].entity.pos);

            // -- Step 7: despawn (contract in `entities::can_despawn`) --
            // Tamed animals never despawn: folding `tamed`
            // into `persistent` skips the draw entirely — the one
            // documented stream change; all other draw order/counts
            // are verbatim.
            let d = dist(animals[i].entity.pos, player_pos);
            let persistent = animals[i].entity.is_persistent() || animals[i].tamed;
            if can_despawn(d, persistent, rng) {
                remove_animal_at(animals, section_index, section_of, id_to_idx, i);
                continue;
            }
            i += 1;
        }

        // -- Breeding sweep (after the per-animal loop) ---------
        // Pairs i<j in scan order over the animals alive at sweep
        // start; parents are consumed via love=0 + cooldown=6000, so
        // each pair breeds at most once per tick. The stream draws
        // happen in pair-scan order: horse coat/markings draws
        // precede the baby spawn (chicken babies draw their egg
        // timer inside spawn, after any variant draws — kinds with
        // variant draws never draw egg timers, so order is moot).
        let sweep_len = self.animals.len();
        let mut breed_scratch: Vec<u32> = Vec::new();
        let mut i = 0usize;
        while i < sweep_len {
            // Pair partners come from the section index (positions
            // are final for this tick; babies born below append past
            // `sweep_len` and stay out, exactly as the scan bound
            // excluded them). Ascending `j` preserves the (i, j)
            // pair order, and the full predicate is rechecked per
            // pair below, so parent consumption by an earlier pair
            // is observed identically.
            let center = self.animals[i].entity.pos;
            collect_candidates(
                &self.section_index,
                &self.id_to_idx,
                center,
                BREED_RANGE,
                &mut breed_scratch,
            );
            let mut candidates: Vec<usize> = breed_scratch
                .iter()
                .map(|&x| x as usize)
                .filter(|&j| j > i && j < sweep_len)
                .collect();
            candidates.sort_unstable();
            for j in candidates {
                // Copy everything the pair check needs, then spawn
                // through &mut self (borrows released between pairs).
                let pair = {
                    let a = &self.animals[i];
                    let b = &self.animals[j];
                    let kind = a.params.kind;
                    let ok = a.params.kind == b.params.kind
                        && !a.is_baby
                        && !b.is_baby
                        && a.love_ticks > 0
                        && b.love_ticks > 0
                        && a.breed_cooldown_ticks == 0
                        && b.breed_cooldown_ticks == 0
                        && !a.params.breed_foods.is_empty()
                        && !a.sitting
                        && !b.sitting
                        && (kind != AnimalKind::Ocelot || (a.tamed && b.tamed))
                        && dist(a.entity.pos, b.entity.pos) <= BREED_RANGE;
                    if ok {
                        Some((
                            a.params,
                            kind,
                            a.entity.id,
                            [
                                (a.entity.pos[0] + b.entity.pos[0]) * 0.5,
                                (a.entity.pos[1] + b.entity.pos[1]) * 0.5,
                                (a.entity.pos[2] + b.entity.pos[2]) * 0.5,
                            ],
                            a.variant,
                            a.markings,
                        ))
                    } else {
                        None
                    }
                };
                if let Some((params, kind, parent_a_id, mid, a_variant, a_markings)) = pair {
                    let (variant, markings) = match kind {
                        // Horse foals roll coat (0..7) then markings
                        // (0..4) from the shared stream.
                        AnimalKind::Horse => (
                            self.rng.next_int_bound(7) as u8,
                            self.rng.next_int_bound(4) as u8,
                        ),
                        // Rabbit/cat (and donkey) babies inherit the
                        // first parent's variant/markings.
                        AnimalKind::Rabbit | AnimalKind::Ocelot | AnimalKind::Donkey => {
                            (a_variant, a_markings)
                        }
                        _ => (0, 0),
                    };
                    let baby_id = self.spawn_with_variant(params, mid, true, variant, markings);
                    {
                        let baby = self.get_mut(baby_id).expect("baby just spawned");
                        baby.parent_id = Some(parent_a_id);
                        baby.scheduler = crate::animal_goals::species_scheduler(params);
                    }
                    for parent_idx in [i, j] {
                        let parent = &mut self.animals[parent_idx];
                        parent.love_ticks = 0;
                        parent.breed_cooldown_ticks = BREED_COOLDOWN_TICKS;
                    }
                    events.push(AnimalEvent::Born { id: baby_id, kind });
                }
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
                variant: a.variant,
                markings: a.markings,
                tamed: a.tamed,
                sitting: a.sitting,
                angry: a.angry_ticks > 0,
                saddled: a.saddled,
                armor: a.armor,
                collar_color: a.collar_color,
                hanging: a.hanging,
                love_ticks: a.love_ticks,
                vel_y: a.entity.vel[1],
                growth_progress: a.growth_progress(),
                // Clamp(health / params.health, 0, 1); all
                // shipped params have positive health, the guard only
                // keeps a hypothetical zero-health param from
                // producing NaN/inf fractions.
                health_frac: if a.params.health > 0.0 {
                    (a.entity.health / a.params.health).clamp(0.0, 1.0)
                } else {
                    0.0
                },
            })
            .collect()
    }

    /// Live animal ids in spawn order (the spawn
    /// director counts categories through this list).
    pub fn ids(&self) -> Vec<u32> {
        self.animals.iter().map(|a| a.entity.id).collect()
    }

    pub fn len(&self) -> usize {
        self.animals.len()
    }

    pub fn is_empty(&self) -> bool {
        self.animals.is_empty()
    }

    pub fn get(&self, id: u32) -> Option<&AnimalState> {
        self.idx_of_id(id).map(|idx| &self.animals[idx])
    }

    /// Mutable access (scheduler installation, `persistence_required`
    /// for debug spawns, test hooks). Additive beyond the frozen
    /// list; callers need it to mark showcase animals persistent.
    pub fn get_mut(&mut self, id: u32) -> Option<&mut AnimalState> {
        match self.idx_of_id(id) {
            Some(idx) => self.animals.get_mut(idx),
            None => None,
        }
    }

    /// Number of completed [`AnimalWorld::tick`] calls.
    pub fn tick_count(&self) -> u64 {
        self.tick_count
    }

    /// Queued block mutations not yet drained by the caller
    /// Empty between drains in steady state.
    pub fn pending_block_changes(&self) -> &[PendingBlockChange] {
        &self.pending_block_changes
    }

    /// Drain queued block mutations (sheep graze
    /// grass→dirt). The caller applies each change to its world
    /// (play.rs: `set_block_and_relight(pos, state)`); the sim
    /// world is read-only during the tick, so conversions only take
    /// effect on the caller's next tick.
    pub fn take_pending_block_changes(&mut self) -> Vec<PendingBlockChange> {
        std::mem::take(&mut self.pending_block_changes)
    }

    /// Live dropped-item records (laid eggs plus any other drops in
    /// the shared store), in id order. Ticked by every
    /// `tick_with_input`; see [`DroppedItem`].
    pub fn dropped_items(&self) -> &[DroppedItem] {
        self.drop_store.entities()
    }

    /// Spawn `stack` as a dropped-item entity in the shared store at
    /// `pos`, with velocities drawn from the caller's `rng` (three
    /// `next_double()` calls in X, Y, Z order; a merge into an
    /// existing stack consumes zero draws). The entity's merge cap is
    /// `max_stack` clamped to the item's registry stack limit.
    /// Returns the entity id, or 0 for an empty stack.
    pub fn spawn_dropped_stack(
        &mut self,
        pos: [f64; 3],
        stack: &ItemStack,
        max_stack: u8,
        rng: &mut JavaRandom,
    ) -> u32 {
        self.drop_store
            .spawn_seeded_with_cap(pos, stack, max_stack, rng)
    }

    /// Collect every pickup-ready dropped item within pickup range of
    /// `player_pos` (horizontal [`DROPPED_ITEM_PICKUP_RADIUS`],
    /// `|Δy| <= 1.0`, inclusive), removing them from the world and
    /// returning the collected records. Items still in pickup delay
    /// or out of range stay. Caller credits unconditionally here;
    /// use [`AnimalWorld::collect_dropped_items_with`] to refuse
    /// uncreditable items without destroying them. No RNG draws.
    pub fn collect_dropped_items(&mut self, player_pos: [f64; 3]) -> Vec<DroppedItem> {
        self.drop_store.collect(player_pos, &|_| true)
    }

    /// Collect through the shared store with a credit closure: only
    /// the items `credit` accepts are taken; zero credit leaves the
    /// entity in place, partial credit decrements the stack.
    pub fn collect_dropped_items_with(
        &mut self,
        player_pos: [f64; 3],
        credit: impl FnMut(&DroppedItem) -> u32,
    ) -> Vec<DroppedItem> {
        self.drop_store.collect_with(player_pos, credit)
    }

    /// Right-click interaction (precedence, first match
    /// wins; `consume` in the outcome tells the caller to decrement
    /// the held stack). Order: shears/sheep, mooshroom shears/bowl/
    /// bucket, bucket/cow,
    /// saddle (pig, then tamed living horse-family), armor
    /// (living horse-family), dye/tamed-wolf collar, wolf/ocelot
    /// tame items, empty-hand (sit toggle, then horse ride attempt),
    /// heal/breed/grow foods (with the horse food roll after
    /// heal/love are applied). Success/failure events (`Tamed`,
    /// `Bucked`, `Milked`, `Shear`) queue on the pending path and
    /// surface at the next tick, like `hurt`. Dead/missing animals
    /// and squid/bat return `NotApplicable` with no draws and no
    /// state change.
    pub fn interact(&mut self, id: u32, item: Option<u16>, sneaking: bool) -> InteractOutcome {
        let Some(idx) = self.idx_of_id(id) else {
            return InteractOutcome::NotApplicable;
        };
        let state0 = &self.animals[idx];
        let params = state0.params;
        let kind = params.kind;
        let is_baby = state0.is_baby;
        let tamed = state0.tamed;
        let sheared = state0.sheared;
        let saddled = state0.saddled;
        let love_ticks = state0.love_ticks;
        let dead = state0.entity.health <= 0.0;
        if dead || matches!(kind, AnimalKind::Squid | AnimalKind::Bat) {
            return InteractOutcome::NotApplicable;
        }
        let is_horse_family = matches!(
            kind,
            AnimalKind::Horse
                | AnimalKind::Donkey
                | AnimalKind::Mule
                | AnimalKind::SkeletonHorse
                | AnimalKind::ZombieHorse
        );
        let is_undead_horse = matches!(kind, AnimalKind::SkeletonHorse | AnimalKind::ZombieHorse);
        let is_rideable_horse = matches!(
            kind,
            AnimalKind::Horse | AnimalKind::Donkey | AnimalKind::Mule
        );
        let heal_amount = item.and_then(|it| {
            params
                .heal_foods
                .iter()
                .find(|(food, _)| *food == it)
                .map(|(_, hp)| *hp)
        });
        let is_breed_food = item.is_some_and(|it| params.breed_foods.contains(&it));

        // 1. Shears + unsheared sheep (shears are never consumed).
        if item == Some(ITEM_SHEARS) && kind == AnimalKind::Sheep {
            if sheared {
                return InteractOutcome::None;
            }
            let st = &mut self.animals[idx];
            st.sheared = true;
            st.wool_regrow_ticks = WOOL_REGROW_TICKS;
            st.pending_shear = true;
            return InteractOutcome::Sheared { consume: false };
        }
        // 1b. Mooshroom branches (after sheep-shear,
        // before bucket/cow, first-match): shears + adult mooshroom
        // consumes nothing, queues `Shear`, and sets no persistent
        // state — the animal stays a mooshroom and the shear is
        // repeatable (no regrow timer is modelled; documented
        // simplification). Baby shear is a blocked `None`.
        if item == Some(ITEM_SHEARS) && kind == AnimalKind::Mooshroom {
            if is_baby {
                return InteractOutcome::None;
            }
            self.pending_events.push(AnimalEvent::Shear { id });
            return InteractOutcome::MooshroomSheared { consume: false };
        }
        // 1c. Bowl + adult mooshroom: `Stewed{true}` (caller consumes
        // the bowl for mushroom stew 282) and queues `Milked` (event
        // reuse — play/sounds distinguish by kind). Baby is `None`.
        if item == Some(ITEM_BOWL) && kind == AnimalKind::Mooshroom {
            if is_baby {
                return InteractOutcome::None;
            }
            self.pending_events.push(AnimalEvent::Milked { id });
            return InteractOutcome::Stewed { consume: true };
        }
        // 1d. Bucket + mooshroom: the bucket/milk category is cow-only
        // (frozen) — `NotApplicable` for adult and baby alike,
        // never `Milked`. Wheat falls through to the foods path.
        if item == Some(ITEM_BUCKET) && kind == AnimalKind::Mooshroom {
            return InteractOutcome::NotApplicable;
        }
        // 2. Bucket + adult cow.
        if item == Some(ITEM_BUCKET) && kind == AnimalKind::Cow {
            if is_baby {
                return InteractOutcome::None;
            }
            self.pending_events.push(AnimalEvent::Milked { id });
            return InteractOutcome::Milked;
        }
        // 3/4. Saddle: pig (unsaddled), then tamed living horse-family.
        if item == Some(ITEM_SADDLE) && (kind == AnimalKind::Pig || is_horse_family) {
            if is_undead_horse {
                return InteractOutcome::NotApplicable;
            }
            if saddled || (kind != AnimalKind::Pig && !tamed) {
                return InteractOutcome::None;
            }
            self.animals[idx].saddled = true;
            return InteractOutcome::Saddled { consume: true };
        }
        // 5. Horse armor (living horse-family; replaces any worn tier).
        if is_horse_family {
            let tier = match item {
                Some(ITEM_HORSE_ARMOR_IRON) => 1,
                Some(ITEM_HORSE_ARMOR_GOLD) => 2,
                Some(ITEM_HORSE_ARMOR_DIAMOND) => 3,
                _ => 0,
            };
            if tier > 0 {
                if is_undead_horse {
                    return InteractOutcome::NotApplicable;
                }
                self.animals[idx].armor = tier;
                return InteractOutcome::Armored { consume: true };
            }
        }
        // 6. Dye + tamed wolf: deterministic collar cycle (no item
        //    meta modelled yet).
        if item == Some(ITEM_DYE) && kind == AnimalKind::Wolf {
            if !tamed {
                return InteractOutcome::None;
            }
            let st = &mut self.animals[idx];
            st.collar_color = (st.collar_color + 1) % 16;
            return InteractOutcome::Collared { consume: true };
        }
        // 7. Tame items: bone (wolf, any sneak state), raw fish
        //    (ocelot, sneaking required else Disturbed, no draw).
        if !tamed && kind == AnimalKind::Wolf && item == Some(ITEM_BONE) {
            return self.tame_roll(idx, id, params, false);
        }
        if !tamed && kind == AnimalKind::Ocelot && item == Some(ITEM_RAW_FISH) {
            if !sneaking {
                return InteractOutcome::Disturbed;
            }
            return self.tame_roll(idx, id, params, true);
        }
        // Bone on an already-tamed wolf: recognized category, no-op.
        // (Tamed ocelot + fish is a heal/breed food and falls through.)
        if tamed && kind == AnimalKind::Wolf && item == Some(ITEM_BONE) {
            return InteractOutcome::None;
        }
        // 8. Empty hand: sit toggle (tamed wolf/ocelot), else the
        //    Horse ride attempt (adult, untamed, living).
        if item.is_none() {
            if tamed && matches!(kind, AnimalKind::Wolf | AnimalKind::Ocelot) {
                let now_sitting = !self.animals[idx].sitting;
                self.animals[idx].sitting = now_sitting;
                return InteractOutcome::SitToggled {
                    sitting: now_sitting,
                };
            }
            if is_rideable_horse && !tamed {
                if is_baby {
                    return InteractOutcome::None;
                }
                return if self.horse_roll(idx, id, params) {
                    InteractOutcome::TameRoll {
                        success: true,
                        consume: false,
                    }
                } else {
                    InteractOutcome::Bucked
                };
            }
            return InteractOutcome::NotApplicable;
        }
        // 9. Heal / breed-love / baby-growth foods. Heal is applied
        //    whenever the item is a heal food (clamped to max health,
        //    so a full-health heal is a no-op); the returned outcome
        //    is FedLove/Grew when those branches fire, else Healed
        //    when a damaged animal was actually healed, else None
        //    (recognized food, blocked/no-op — no consumption).
        if item.is_some() {
            let health_before = self.animals[idx].entity.health;
            if let Some(hp) = heal_amount {
                let st = &mut self.animals[idx];
                st.entity.health = (st.entity.health + hp).min(params.health);
            }
            let mut outcome: Option<InteractOutcome> = None;
            if !is_baby
                && is_breed_food
                && love_ticks == 0
                && self.animals[idx].breed_cooldown_ticks == 0
                && (kind != AnimalKind::Ocelot || tamed)
            {
                self.animals[idx].love_ticks = BREED_LOVE_TICKS;
                outcome = Some(InteractOutcome::FedLove { consume: true });
            } else if is_baby && is_breed_food {
                let st = &mut self.animals[idx];
                st.growth_left_ticks = st
                    .growth_left_ticks
                    .saturating_sub(params.growth_ticks / 10);
                outcome = Some(InteractOutcome::Grew { consume: true });
            } else if heal_amount.is_some() && health_before < params.health {
                outcome = Some(InteractOutcome::Healed { consume: true });
            }
            // Food interacts on an untamed adult rideable horse
            // roll once, after heal/love application. When a food
            // outcome exists it dominates the return value (the roll's
            // Tamed/Bucked events still fire); otherwise the roll
            // outcome surfaces.
            if is_rideable_horse && !is_baby && !tamed && (is_breed_food || heal_amount.is_some()) {
                let success = self.horse_roll(idx, id, params);
                if outcome.is_none() {
                    outcome = Some(if success {
                        InteractOutcome::TameRoll {
                            success: true,
                            consume: true,
                        }
                    } else {
                        InteractOutcome::Bucked
                    });
                }
            }
            if let Some(outcome) = outcome {
                return outcome;
            }
            if heal_amount.is_some() || is_breed_food {
                return InteractOutcome::None;
            }
        }
        InteractOutcome::NotApplicable
    }

    /// Shared wolf/ocelot tame roll: one `next_float` draw,
    /// consumed either way; on success the animal becomes tamed +
    /// sitting, a tamed ocelot draws its cat morph
    /// (`next_int_bound(3)`) after the roll draw, the tamed
    /// scheduler is installed, and `Tamed` queues for the next tick.
    fn tame_roll(
        &mut self,
        idx: usize,
        id: u32,
        params: &'static SpeciesParams,
        draw_cat_variant: bool,
    ) -> InteractOutcome {
        let success = self.rng.next_float() < params.tame_chance;
        if success {
            let cat_variant = if draw_cat_variant {
                Some(self.rng.next_int_bound(3) as u8)
            } else {
                None
            };
            let scheduler = crate::animal_goals::tamed_scheduler(params);
            {
                let st = &mut self.animals[idx];
                st.tamed = true;
                st.sitting = true;
                st.scheduler = scheduler;
                if let Some(v) = cat_variant {
                    st.variant = v;
                }
            }
            self.pending_events.push(AnimalEvent::Tamed { id });
        }
        InteractOutcome::TameRoll {
            success,
            consume: true,
        }
    }

    /// One horse attempt roll: `p = min(0.85, base +
    /// 0.05 * tame_attempts)` with `base = params.tame_chance`;
    /// attempts increment per try and reset on success. Queues
    /// `Tamed`/`Bucked` for the next tick. Returns success.
    fn horse_roll(&mut self, idx: usize, id: u32, params: &'static SpeciesParams) -> bool {
        let attempts = self.animals[idx].tame_attempts;
        let p = (params.tame_chance + 0.05 * attempts as f32).min(0.85);
        let success = self.rng.next_float() < p;
        if success {
            self.animals[idx].tame_attempts = 0;
            self.animals[idx].tamed = true;
            self.pending_events.push(AnimalEvent::Tamed { id });
        } else {
            self.animals[idx].tame_attempts = attempts + 1;
            self.pending_events.push(AnimalEvent::Bucked { id });
        }
        success
    }
}

/// Test/debug hook (the canonical copy lives in the species
/// file; this is the same one-liner so the tests in `animals.rs`
/// do not reach into privates from outside the module — in-file
/// tests use it too).
pub fn debug_set_egg_timer(state: &mut AnimalState, t: u32) {
    state.egg_timer = t;
}

/// Test/debug hook: set a baby's remaining growth ticks.
pub fn debug_set_growth_left(state: &mut AnimalState, t: u32) {
    state.growth_left_ticks = t;
}

/// Test/debug hook: set variant + markings directly.
pub fn debug_set_variant(state: &mut AnimalState, v: u8, m: u8) {
    state.variant = v;
    state.markings = m;
}

/// Move `id` between section lists if its position now lies in a
/// different section than `section_of` records.
fn refresh_section_membership(
    section_index: &mut FastMap<SectionKey, Vec<u32>>,
    section_of: &mut FastMap<u32, SectionKey>,
    id: u32,
    pos: [f64; 3],
) {
    let key = section_key_of(pos);
    if section_of.get(&id) == Some(&key) {
        return;
    }
    if let Some(old) = section_of.insert(id, key) {
        if let Some(ids) = section_index.get_mut(&old) {
            ids.retain(|&x| x != id);
            if ids.is_empty() {
                section_index.remove(&old);
            }
        }
    }
    section_index.entry(key).or_default().push(id);
}

/// Remove the animal at `idx` from the Vec and from every index
/// structure, fixing up id→index entries for the shifted suffix.
/// Vec order of the survivors is unchanged.
fn remove_animal_at(
    animals: &mut Vec<AnimalState>,
    section_index: &mut FastMap<SectionKey, Vec<u32>>,
    section_of: &mut FastMap<u32, SectionKey>,
    id_to_idx: &mut [u32],
    idx: usize,
) -> AnimalState {
    let removed = animals.remove(idx);
    let id = removed.entity.id;
    if let Some(old) = section_of.remove(&id) {
        if let Some(ids) = section_index.get_mut(&old) {
            ids.retain(|&x| x != id);
            if ids.is_empty() {
                section_index.remove(&old);
            }
        }
    }
    if (id as usize) < id_to_idx.len() {
        id_to_idx[id as usize] = u32::MAX;
    }
    for (j, a) in animals.iter().enumerate().skip(idx) {
        if (a.entity.id as usize) < id_to_idx.len() {
            id_to_idx[a.entity.id as usize] = j as u32;
        }
    }
    removed
}

/// Collect indices of animals whose section overlaps the cube
/// `center ± radius` into `scratch` (cleared first, capacity kept).
/// Section iteration order is arbitrary; callers reduce/filter and
/// tie-break explicitly, so results match a full scan.
fn collect_candidates(
    section_index: &FastMap<SectionKey, Vec<u32>>,
    id_to_idx: &[u32],
    center: [f64; 3],
    radius: f64,
    scratch: &mut Vec<u32>,
) {
    scratch.clear();
    if radius.is_nan() || radius < 0.0 {
        return;
    }
    let range = |c: f64| ((c - radius).floor() as i32) >> 4..=((c + radius).floor() as i32) >> 4;
    for sx in range(center[0]) {
        for sy in range(center[1]) {
            for sz in range(center[2]) {
                if let Some(ids) = section_index.get(&(sx, sy, sz)) {
                    for &id in ids {
                        let slot = id as usize;
                        if slot < id_to_idx.len() {
                            let idx = id_to_idx[slot];
                            if idx != u32::MAX {
                                scratch.push(idx);
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Nearest other animal (index != `self_idx`) matching `pred` within
/// `range` (inclusive, 3D distance from animal `self_idx`); returns
/// its position. Ties resolve to the earlier spawn index — the same
/// winner the spawn-order scan produced.
fn nearest_where_indexed(
    animals: &[AnimalState],
    section_index: &FastMap<SectionKey, Vec<u32>>,
    id_to_idx: &[u32],
    self_idx: usize,
    range: f64,
    scratch: &mut Vec<u32>,
    pred: impl Fn(&AnimalState) -> bool,
) -> Option<[f64; 3]> {
    let from = animals[self_idx].entity.pos;
    collect_candidates(section_index, id_to_idx, from, range, scratch);
    let mut best: Option<(usize, f64, [f64; 3])> = None;
    for &jraw in scratch.iter() {
        let j = jraw as usize;
        if j == self_idx {
            continue;
        }
        let a = &animals[j];
        if !pred(a) {
            continue;
        }
        let d = dist(from, a.entity.pos);
        let better = match best {
            None => true,
            Some((bj, bd, _)) => d < bd || (d == bd && j < bj),
        };
        if d <= range && better {
            best = Some((j, d, a.entity.pos));
        }
    }
    best.map(|(_, _, p)| p)
}

/// Index of the nearest other animal within `range` of `target`
/// (the damage-resolution query). Never returns `self_idx`; ties
/// resolve to the earlier spawn index.
fn nearest_index_within_indexed(
    animals: &[AnimalState],
    section_index: &FastMap<SectionKey, Vec<u32>>,
    id_to_idx: &[u32],
    self_idx: usize,
    target: [f64; 3],
    range: f64,
    scratch: &mut Vec<u32>,
) -> Option<usize> {
    collect_candidates(section_index, id_to_idx, target, range, scratch);
    let mut best: Option<(usize, f64)> = None;
    for &jraw in scratch.iter() {
        let j = jraw as usize;
        if j == self_idx {
            continue;
        }
        let d = dist(animals[j].entity.pos, target);
        let better = match best {
            None => true,
            Some((bj, bd)) => d < bd || (d == bd && j < bj),
        };
        if d <= range && better {
            best = Some((j, d));
        }
    }
    best.map(|(j, _)| j)
}

/// Fill `out` with positions of other animals within
/// [`NEARBY_QUERY_RADIUS`] of animal `self_idx` (3D inclusive), in
/// spawn order. `scratch` holds candidate indices transiently.
fn fill_nearby_indexed(
    animals: &[AnimalState],
    section_index: &FastMap<SectionKey, Vec<u32>>,
    id_to_idx: &[u32],
    self_idx: usize,
    scratch: &mut Vec<u32>,
    out: &mut Vec<[f64; 3]>,
) {
    let from = animals[self_idx].entity.pos;
    collect_candidates(section_index, id_to_idx, from, NEARBY_QUERY_RADIUS, scratch);
    scratch.retain(|&jraw| {
        let j = jraw as usize;
        j != self_idx && dist(from, animals[j].entity.pos) <= NEARBY_QUERY_RADIUS
    });
    scratch.sort_unstable();
    out.clear();
    out.extend(scratch.iter().map(|&j| animals[j as usize].entity.pos));
}

/// Apply one bridge melee hit to a victim (the in-tick twin of
/// [`AnimalWorld::hurt`]): health, hurt flash, panic window,
/// attacker store, and wolf/ocelot anger. Callers guarantee the
/// victim is alive and not the attacker.
fn apply_bridge_damage(victim: &mut AnimalState, amount: f32, attacker_pos: [f64; 3]) {
    victim.entity.health -= amount;
    victim.hurt_ticks = HURT_FLASH_TICKS;
    if amount > 0.0 {
        victim.panic_ticks = PANIC_WINDOW_TICKS;
        if matches!(victim.params.kind, AnimalKind::Wolf | AnimalKind::Ocelot) {
            victim.angry_ticks = ANGRY_TICKS;
        }
    }
    victim.attacker_pos = Some(attacker_pos);
}

/// Bottom face (y) of the first solid block above the head top in
/// the feet-centre column, scanning up to [`CEILING_PROBE_CAP`]
/// blocks; `None` when no solid is found within the cap. Solid =
/// a non-empty collision box (liquids are not ceilings). The scan
/// starts at the first block row whose bottom is at/above the head
/// top; a solid intersects the head row only if the animal is
/// already embedded, which collision prevents.
fn ceiling_bottom_above(cursor: &mut SectionCursor<'_>, pos: [f64; 3], eff_h: f32) -> Option<f64> {
    let head_top = pos[1] + f64::from(eff_h);
    let bx = pos[0].floor() as i32;
    let bz = pos[2].floor() as i32;
    let mut by = (head_top - 1e-9).ceil() as i32;
    loop {
        let bottom = f64::from(by);
        if bottom - head_top > f64::from(CEILING_PROBE_CAP) {
            return None;
        }
        if has_collision(cursor.block_at(bx, by, bz)) {
            return Some(bottom);
        }
        by += 1;
    }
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
/// reports `is_liquid` — the step-1 probe.
fn overlapped_liquid(
    cursor: &mut SectionCursor<'_>,
    pos: [f64; 3],
    width: f32,
    height: f32,
) -> bool {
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
                if cursor.is_liquid(bx, by, bz) {
                    return true;
                }
            }
        }
    }
    false
}

/// Block coordinate and state directly below the feet centre. The
/// `-0.01` follows `player::support_slipperiness`: feet exactly on a
/// boundary resolve to the supporting block below.
fn block_below_state(
    cursor: &mut SectionCursor<'_>,
    pos: [f64; 3],
) -> ((i32, i32, i32), BlockState) {
    let bx = pos[0].floor() as i32;
    let by = (pos[1] - 0.01).floor() as i32;
    let bz = pos[2].floor() as i32;
    ((bx, by, bz), cursor.block_at(bx, by, bz))
}

/// Block directly below the feet centre is grass (id 2).
fn block_below_is_grass(cursor: &mut SectionCursor<'_>, pos: [f64; 3]) -> bool {
    block_below_state(cursor, pos).1.id().get() == 2
}

/// Bounds probe: true when the point 2.0 blocks ahead
/// of the feet centre along yaw (0° = +z, forward = `(-sin, cos)`,
/// same convention as [`ahead_is_blocked`]) lies outside `bounds`.
/// The rect edges are inclusive-inside: a probe point exactly on
/// `min`/`max` counts as inside.
fn ahead_point_out_of_bounds(pos: [f64; 3], yaw_deg: f32, bounds: &WalkBounds) -> bool {
    let yaw = f64::from(yaw_deg).to_radians();
    let px = pos[0] - yaw.sin() * 2.0;
    let pz = pos[2] + yaw.cos() * 2.0;
    px < bounds.min_x || px > bounds.max_x || pz < bounds.min_z || pz > bounds.max_z
}

/// True when the 1.0-inset interior of `bounds` is non-empty on both
/// axes (`min + 1.0 <= max - 1.0`), so a teleport destination can be
/// clamped into it (degenerate-rect skip).
fn inset_non_empty(bounds: &WalkBounds) -> bool {
    bounds.min_x + 1.0 <= bounds.max_x - 1.0 && bounds.min_z + 1.0 <= bounds.max_z - 1.0
}

/// Solid-or-liquid block at feet level, [`AHEAD_PROBE_DIST`] ahead of the
/// feet centre along yaw (0° = +z, forward = `(-sin, cos)`).
fn ahead_is_blocked(cursor: &mut SectionCursor<'_>, pos: [f64; 3], yaw_deg: f32) -> bool {
    let yaw = f64::from(yaw_deg).to_radians();
    let px = pos[0] - yaw.sin() * AHEAD_PROBE_DIST;
    let pz = pos[2] + yaw.cos() * AHEAD_PROBE_DIST;
    let bx = px.floor() as i32;
    let by = pos[1].floor() as i32;
    let bz = pz.floor() as i32;
    if cursor.is_liquid(bx, by, bz) {
        return true;
    }
    has_collision(cursor.block_at(bx, by, bz))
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
        // Mooshroom is cow-valued, spawn type 96
        // (its MOB_TABLE size row is checked by the loop above).
        assert_eq!(MOOSHROOM_PARAMS.spawn_type, 96);
        assert_eq!(MOOSHROOM_PARAMS.health, 10.0);
        assert_eq!(MOOSHROOM_PARAMS.walk_speed, 0.21);
        assert_eq!(MOOSHROOM_PARAMS.panic_speed, 0.34);
        assert_eq!(MOOSHROOM_PARAMS.mover, Mover::Land);
        assert_eq!(MOOSHROOM_PARAMS.fall_clamp, 0.0);
        assert_eq!(CHICKEN_PARAMS.health, 4.0);
        assert_eq!(PIG_PARAMS.tempt_foods, &[391, 392]);
        assert_eq!(SHEEP_PARAMS.tempt_foods, &[296]);
        assert_eq!(COW_PARAMS.tempt_foods, &[296]);
        assert_eq!(CHICKEN_PARAMS.tempt_foods, &[295, 361, 362]);
        assert_eq!(CHICKEN_PARAMS.fall_clamp, 0.12);
        assert_eq!(PIG_PARAMS.fall_clamp, 0.0);
        assert_eq!(SHEEP_PARAMS.fall_clamp, 0.0);
        assert_eq!(COW_PARAMS.fall_clamp, 0.0);
        // Tables (our pinned candidates).
        assert_eq!(PIG_PARAMS.mover, Mover::Land);
        assert_eq!(PIG_PARAMS.breed_foods, &[391, 392]);
        assert_eq!(SHEEP_PARAMS.breed_foods, &[296]);
        assert_eq!(COW_PARAMS.breed_foods, &[296]);
        assert_eq!(MOOSHROOM_PARAMS.tempt_foods, &[296]);
        assert_eq!(MOOSHROOM_PARAMS.breed_foods, &[296]);
        assert_eq!(CHICKEN_PARAMS.breed_foods, &[295, 361, 362]);
        for p in [
            PIG_PARAMS,
            SHEEP_PARAMS,
            COW_PARAMS,
            MOOSHROOM_PARAMS,
            CHICKEN_PARAMS,
        ] {
            assert_eq!(p.growth_ticks, 24000);
            assert_eq!((p.tex_w, p.tex_h), (64, 32));
            assert!(p.prey_kinds.is_empty() && p.aggro_range == 0.0);
            assert!(p.heal_foods.is_empty() && p.tame_item.is_none());
            assert!(!p.tempt_requires_sneak);
        }
        assert_eq!(RABBIT_PARAMS.spawn_type, 101);
        assert_eq!(RABBIT_PARAMS.health, 3.0);
        assert_eq!(RABBIT_PARAMS.tempt_foods, &[391, 396, 37]);
        assert_eq!(RABBIT_PARAMS.breed_foods, &[391, 396]);
        assert_eq!(HORSE_PARAMS.health, 20.0);
        assert_eq!(HORSE_PARAMS.tempt_foods, &[396]);
        assert_eq!(HORSE_PARAMS.breed_foods, &[296, 353, 260, 322, 396]);
        assert!(HORSE_PARAMS.heal_foods.contains(&(322, 10.0)));
        assert_eq!((HORSE_PARAMS.tex_w, HORSE_PARAMS.tex_h), (128, 128));
        assert_eq!(DONKEY_PARAMS.breed_foods, &[322, 396]);
        assert!(MULE_PARAMS.breed_foods.is_empty(), "mule is sterile");
        assert_eq!(SKELETON_HORSE_PARAMS.health, 15.0);
        assert_eq!(ZOMBIE_HORSE_PARAMS.health, 20.0);
        assert!(SKELETON_HORSE_PARAMS.tame_item.is_none());
        assert_eq!(WOLF_PARAMS.health, 8.0);
        assert_eq!(WOLF_PARAMS.tame_item, Some(352));
        assert!((WOLF_PARAMS.tame_chance - 1.0 / 3.0).abs() < 1e-6);
        assert!(WOLF_PARAMS.prey_kinds.contains(&AnimalKind::Sheep));
        assert_eq!(WOLF_PARAMS.aggro_range, 16.0);
        assert!(WOLF_PARAMS.heal_foods.contains(&(364, 4.0)));
        assert!(WOLF_PARAMS.breed_foods.is_empty());
        assert_eq!(OCELOT_PARAMS.health, 10.0);
        let ocelot_params = AnimalKind::Ocelot.params();
        assert!(ocelot_params.tempt_requires_sneak);
        assert_eq!(OCELOT_PARAMS.tame_item, Some(349));
        assert_eq!(OCELOT_PARAMS.breed_foods, &[349, 460]);
        assert!(OCELOT_PARAMS.prey_kinds.contains(&AnimalKind::Chicken));
        assert_eq!(SQUID_PARAMS.mover, Mover::Squid);
        assert_eq!(SQUID_PARAMS.health, 10.0);
        assert_eq!(BAT_PARAMS.mover, Mover::Flight);
        assert_eq!(BAT_PARAMS.health, 6.0);
        assert_eq!((BAT_PARAMS.tex_w, BAT_PARAMS.tex_h), (64, 64));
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
            if kind.params().mover == Mover::Flight {
                // Flight mover + empty scheduler: no gravity, the bat
                // simply holds position with zero velocity; this
                // forces this branch (ground-settle is Land/Squid).
                assert_eq!(a.entity.pos, [0.5, 64.0, 0.5], "{kind:?} holds pos");
                assert_eq!(a.entity.vel, [0.0; 3], "{kind:?} holds vel");
            } else {
                assert_eq!(a.entity.pos, [0.5, 64.0, 0.5], "{kind:?} rest pos");
                assert!(a.entity.on_ground, "{kind:?} must settle on_ground");
                assert_eq!(a.entity.vel, [0.0; 3]);
            }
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
    fn player_hit_knockback_and_sprint_vectors() {
        use crate::animals::PlayerHit;
        let world = FlatWorld;
        // Plain hit from the east (+X): pushed west (-X), popped up.
        let mut w = AnimalWorld::new(31);
        let id = w.spawn(&PIG_PARAMS, [0.5, 64.0, 0.5], false);
        tick_n(&mut w, &world, 3);
        let out = w.apply_player_hit(
            id,
            &PlayerHit {
                damage: 1.0,
                attacker_pos: [2.5, 64.0, 0.5],
                attacker_yaw_rad: 0.0,
                sprint_knockback_level: 0,
                crit: false,
            },
        );
        assert_eq!(
            out,
            crate::animals::PlayerHitOutcome::Applied {
                applied: 1.0,
                knockback: true,
                sprint_knockback: false,
                died: false,
            }
        );
        let a = w.get(id).unwrap();
        assert!(
            (a.entity.vel[0] + 0.4).abs() < 1e-9,
            "vel {:?}",
            a.entity.vel
        );
        assert!(
            (a.entity.vel[1] - 0.4).abs() < 1e-9,
            "vel {:?}",
            a.entity.vel
        );
        assert!(a.entity.vel[2].abs() < 1e-9, "vel {:?}", a.entity.vel);
        assert_eq!(a.knockback_vel, a.entity.vel);
        assert_eq!(a.knockback_ticks, KNOCKBACK_TICKS);
        assert_eq!(a.entity.health, 9.0);
        assert_eq!(a.hurt_ticks, HURT_FLASH_TICKS);
        assert_eq!(a.hurt_resistant_ticks, 20);

        // Sprint hit from the south, yaw 0 (+Z): base KB pushes north
        // (-0.4 z), sprint extra adds +0.5 z and +0.1 y (uncapped).
        let mut w = AnimalWorld::new(32);
        let id = w.spawn(&PIG_PARAMS, [0.5, 64.0, 0.5], false);
        tick_n(&mut w, &world, 3);
        let out = w.apply_player_hit(
            id,
            &PlayerHit {
                damage: 1.0,
                attacker_pos: [0.5, 64.0, 2.5],
                attacker_yaw_rad: 0.0,
                sprint_knockback_level: 1,
                crit: false,
            },
        );
        assert!(matches!(
            out,
            crate::animals::PlayerHitOutcome::Applied {
                sprint_knockback: true,
                ..
            }
        ));
        let a = w.get(id).unwrap();
        assert!(a.entity.vel[0].abs() < 1e-9, "vel {:?}", a.entity.vel);
        assert!(
            (a.entity.vel[1] - 0.5).abs() < 1e-9,
            "vel {:?}",
            a.entity.vel
        );
        assert!(
            (a.entity.vel[2] - 0.1).abs() < 1e-9,
            "vel {:?}",
            a.entity.vel
        );

        // Unknown id and degenerate damage.
        let hit = PlayerHit {
            damage: 1.0,
            attacker_pos: [0.5, 64.0, 2.5],
            attacker_yaw_rad: 0.0,
            sprint_knockback_level: 0,
            crit: false,
        };
        assert_eq!(
            w.apply_player_hit(9999, &hit),
            crate::animals::PlayerHitOutcome::Missing
        );
        let mut bad = hit;
        bad.damage = 0.0;
        assert_eq!(
            w.apply_player_hit(id, &bad),
            crate::animals::PlayerHitOutcome::Blocked
        );
    }

    #[test]
    fn player_hit_hurt_resistance_and_knockback_persistence() {
        use crate::animals::{PlayerHit, PlayerHitOutcome};
        let world = FlatWorld;
        let mut w = AnimalWorld::new(33);
        let id = w.spawn(&PIG_PARAMS, [0.5, 64.0, 0.5], false);
        tick_n(&mut w, &world, 3);
        let hit = |damage: f32| PlayerHit {
            damage,
            attacker_pos: [2.5, 64.0, 0.5],
            attacker_yaw_rad: 0.0,
            sprint_knockback_level: 0,
            crit: false,
        };
        assert!(matches!(
            w.apply_player_hit(id, &hit(4.0)),
            PlayerHitOutcome::Applied { applied: 4.0, .. }
        ));
        let kb_before = w.get(id).unwrap().knockback_vel;
        // Same-strength inside the window: fully blocked.
        assert_eq!(w.apply_player_hit(id, &hit(4.0)), PlayerHitOutcome::Blocked);
        assert_eq!(w.get(id).unwrap().entity.health, 6.0);
        // Stronger inside the window: excess only, no new knockback.
        assert_eq!(
            w.apply_player_hit(id, &hit(6.0)),
            PlayerHitOutcome::Reduced {
                applied: 2.0,
                died: false
            }
        );
        let a = w.get(id).unwrap();
        assert_eq!(a.entity.health, 4.0);
        assert_eq!(
            a.knockback_vel, kb_before,
            "excess hit keeps first knockback"
        );
        assert_eq!(a.last_damage, 6.0);
        // One tick: resistance counts down, knockback moves the pig
        // west (away from the eastern attacker) and slightly up.
        let ev = w.tick(&world, PLAYER_NEAR, None);
        assert!(ev.contains(&AnimalEvent::Hurt { id, amount: 4.0 }));
        assert!(ev.contains(&AnimalEvent::Hurt { id, amount: 2.0 }));
        let a = w.get(id).unwrap();
        assert_eq!(a.hurt_resistant_ticks, 19);
        assert_eq!(a.knockback_ticks, KNOCKBACK_TICKS - 1);
        assert!(
            a.entity.pos[0] < 0.5,
            "knocked west: pos {:?}",
            a.entity.pos
        );
        assert!(a.entity.pos[1] >= 64.0, "popped up: pos {:?}", a.entity.pos);
        // Nine more ticks: resistance reaches the half-window mark (10),
        // where the next hit is full again.
        tick_n(&mut w, &world, 9);
        assert_eq!(w.get(id).unwrap().hurt_resistant_ticks, 10);
        assert!(matches!(
            w.apply_player_hit(id, &hit(1.0)),
            PlayerHitOutcome::Applied { applied: 1.0, .. }
        ));
        assert_eq!(w.get(id).unwrap().entity.health, 3.0);
    }

    #[test]
    fn player_hits_kill_pig_deterministically() {
        use crate::animals::{PlayerHit, PlayerHitOutcome};
        let world = FlatWorld;
        let mut w = AnimalWorld::new(34);
        let id = w.spawn(&PIG_PARAMS, [0.5, 64.0, 0.5], false);
        tick_n(&mut w, &world, 2);
        let hit = |damage: f32, crit: bool| PlayerHit {
            damage,
            attacker_pos: [2.5, 64.0, 0.5],
            attacker_yaw_rad: 0.0,
            sprint_knockback_level: 0,
            crit,
        };
        // Pig HP 10: ten hand hits (1.0 each), one full window apart.
        // The attacker stands east of the pig's *current* position
        // (knockback walks it west) and ticks pass the pig's own
        // position as the player, so the despawn range never engages.
        for i in 1..=10u32 {
            let pig_pos = w.get(id).unwrap().entity.pos;
            let mut h = hit(1.0, false);
            h.attacker_pos = [pig_pos[0] + 2.0, pig_pos[1], pig_pos[2]];
            let out = w.apply_player_hit(id, &h);
            let died = i == 10;
            assert_eq!(
                out,
                PlayerHitOutcome::Applied {
                    applied: 1.0,
                    knockback: true,
                    sprint_knockback: false,
                    died,
                },
                "hit {i}"
            );
            assert_eq!(w.get(id).unwrap().entity.health, 10.0 - i as f32, "hit {i}");
            if !died {
                for _ in 0..10 {
                    let p = w.get(id).unwrap().entity.pos;
                    w.tick(&world, p, None);
                }
            }
        }
        // Death resolves on the next tick with a Died event.
        let ev = w.tick(&world, PLAYER_NEAR, None);
        assert!(ev.contains(&AnimalEvent::Died {
            id,
            kind: AnimalKind::Pig
        }));
        assert_eq!(w.len(), 0);
        assert_eq!(
            w.apply_player_hit(id, &hit(1.0, false)),
            PlayerHitOutcome::Missing
        );

        // Iron-sword crit (9.0) + hand (1.0) also takes exactly two
        // full-window hits.
        let mut w = AnimalWorld::new(35);
        let id = w.spawn(&PIG_PARAMS, [0.5, 64.0, 0.5], false);
        tick_n(&mut w, &world, 2);
        assert!(matches!(
            w.apply_player_hit(id, &hit(9.0, true)),
            PlayerHitOutcome::Applied { died: false, .. }
        ));
        assert_eq!(w.get(id).unwrap().entity.health, 1.0);
        tick_n(&mut w, &world, 10);
        assert!(matches!(
            w.apply_player_hit(id, &hit(1.0, false)),
            PlayerHitOutcome::Applied { died: true, .. }
        ));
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

    /// Flat world with a per-cell id override map (graze
    /// tests apply drained [`PendingBlockChange`]s here, mimicking
    /// play.rs `set_block_and_relight`).
    type BlockOverrideMap = Rc<RefCell<HashMap<(i32, i32, i32), u8>>>;

    struct GrazeWorld {
        top_id: u8,
        overrides: BlockOverrideMap,
    }

    impl BlockWorld for GrazeWorld {
        fn block_at(&self, x: i32, y: i32, z: i32) -> BlockState {
            if let Some(id) = self.overrides.borrow().get(&(x, y, z)) {
                return BlockState::new(BlockId(*id), 0);
            }
            if y < 63 {
                BlockState::new(BlockId(1), 0)
            } else if y == 63 {
                BlockState::new(BlockId(self.top_id), 0)
            } else {
                BlockState::AIR
            }
        }
    }

    #[test]
    fn sheep_graze_converts_grass_to_dirt_via_pending_changes() {
        let overrides = Rc::new(RefCell::new(HashMap::new()));
        let world = GrazeWorld {
            top_id: 2, // grass
            overrides: overrides.clone(),
        };
        let mut w = AnimalWorld::new(17);
        let id = w.spawn(&SHEEP_PARAMS, [0.5, 64.0, 0.5], false);
        {
            let s = w.get_mut(id).unwrap();
            s.scheduler = crate::animal_goals::species_scheduler(&SHEEP_PARAMS);
            s.entity.persistence_required = true; // fixture: no despawn interference
        }
        // Player 20 blocks east: outside WatchClosest range (6) so
        // the scheduler can reach Graze during WanderLand rests.
        let player = [20.5, 64.0, 0.5];
        let mut converted: Vec<PendingBlockChange> = Vec::new();
        for _ in 0..3000 {
            w.tick(&world, player, None);
            for ch in w.take_pending_block_changes() {
                assert_eq!(u16::from(ch.state.id().get()), BLOCK_DIRT_ID);
                assert_eq!(ch.state.meta(), 0);
                overrides.borrow_mut().insert(ch.pos, ch.state.id().get());
                converted.push(ch);
            }
            if !converted.is_empty() {
                break;
            }
        }
        assert!(
            !converted.is_empty(),
            "sheep must graze-convert grass within 3000 ticks"
        );
        let (x, y, z) = converted[0].pos;
        assert_eq!(y, 63, "converted block is the grass top cell");
        assert_eq!(
            world.block_at(x, y, z).id().get(),
            BLOCK_DIRT_ID as u8,
            "applied drained change shows dirt in the world"
        );
        assert!(
            w.pending_block_changes().is_empty(),
            "take drains the queue"
        );
        assert!(w.get(id).is_some(), "sheep still alive");
    }

    #[test]
    fn sheep_graze_no_change_on_stone() {
        let world = GrazeWorld {
            top_id: 1, // stone: standing_on_grass never true
            overrides: Rc::new(RefCell::new(HashMap::new())),
        };
        let mut w = AnimalWorld::new(17);
        let id = w.spawn(&SHEEP_PARAMS, [0.5, 64.0, 0.5], false);
        {
            let s = w.get_mut(id).unwrap();
            s.scheduler = crate::animal_goals::species_scheduler(&SHEEP_PARAMS);
            s.entity.persistence_required = true;
        }
        for _ in 0..300 {
            w.tick(&world, PLAYER_NEAR, None);
            assert!(
                w.take_pending_block_changes().is_empty(),
                "no graze conversion on stone"
            );
        }
        assert!(w.get(id).is_some());
    }

    #[test]
    fn chicken_egg_dropped_item_lifecycle() {
        let world = FlatWorld;
        let mut w = AnimalWorld::new(9);
        let id = w.spawn(&CHICKEN_PARAMS, [0.5, 64.0, 0.5], false);
        debug_set_egg_timer(w.get_mut(id).unwrap(), 1);
        let ev = w.tick(&world, PLAYER_NEAR, None);
        assert!(
            ev.iter()
                .any(|e| matches!(e, AnimalEvent::LayEgg { id: i, .. } if *i == id)),
            "lay event: {ev:?}"
        );
        assert_eq!(w.dropped_items().len(), 1, "egg record appears");
        let egg = w.dropped_items()[0];
        assert_eq!(egg.item, ITEM_EGG);
        assert_eq!(egg.count, 1);
        assert_eq!(egg.pickup_delay_ticks, EGG_PICKUP_DELAY_TICKS);
        assert_eq!(egg.despawn_ticks_left, DROPPED_ITEM_DESPAWN_TICKS);
        assert_eq!(egg.pos, w.get(id).unwrap().entity.pos);

        // Too far away (and delay not elapsed): nothing collected.
        assert!(w.collect_dropped_items([500.0, 64.0, 500.0]).is_empty());
        assert_eq!(w.dropped_items().len(), 1);

        // Age past the pickup delay; far collect still misses.
        tick_n(&mut w, &world, EGG_PICKUP_DELAY_TICKS as usize);
        assert_eq!(w.dropped_items()[0].pickup_delay_ticks, 0);
        assert!(
            w.collect_dropped_items([500.0, 64.0, 500.0]).is_empty(),
            "out-of-radius collect misses"
        );
        assert_eq!(w.dropped_items().len(), 1);

        // Proximity collect at the egg position returns the record.
        let picked = w.collect_dropped_items(egg.pos);
        assert_eq!(picked.len(), 1);
        assert_eq!(picked[0].item, ITEM_EGG);
        assert_eq!(picked[0].id, egg.id);
        assert!(w.dropped_items().is_empty(), "collected record removed");

        // Expiry: a fresh record with the despawn fuse forced short
        // disappears when the countdown reaches zero.
        debug_set_egg_timer(w.get_mut(id).unwrap(), 1);
        w.tick(&world, PLAYER_NEAR, None);
        assert_eq!(w.dropped_items().len(), 1);
        w.drop_store.entities_mut()[0].despawn_ticks_left = 2;
        tick_n(&mut w, &world, 2);
        assert!(w.dropped_items().is_empty(), "expired record removed");
    }

    #[test]
    fn animal_over_void_despawns_within_n_ticks() {
        // All-air world: the pig falls through y<0 and must be
        // removed by the sim void guard (no play sweep headless),
        // even though persistent (no ground exists below y=0).
        let world = MapWorld::new();
        let mut w = AnimalWorld::new(23);
        let id = w.spawn(&PIG_PARAMS, [0.5, 10.0, 0.5], false);
        w.get_mut(id).unwrap().entity.persistence_required = true;
        tick_n(&mut w, &world, 3);
        let a = w.get(id).expect("still falling after 3 ticks");
        assert!(a.entity.pos[1] < 10.0, "falling: {:?}", a.entity.pos);
        assert!(a.entity.pos[1] >= 0.0, "not yet below void line");
        let mut ticks = 3usize;
        while w.get(id).is_some() && ticks < 100 {
            w.tick(&world, [0.5, 10.0, 0.5], None);
            ticks += 1;
        }
        assert!(
            w.get(id).is_none(),
            "void pig must despawn within 100 ticks (took >{ticks})"
        );
        assert_eq!(w.len(), 0, "no residue in the world");

        // Control: a pig on real ground at y=64 is unaffected.
        let mut w2 = AnimalWorld::new(23);
        let id2 = w2.spawn(&PIG_PARAMS, [0.5, 64.0, 0.5], false);
        tick_n(&mut w2, &FlatWorld, 50);
        let a2 = w2.get(id2).expect("grounded pig lives");
        assert_eq!(a2.entity.pos[1], 64.0);
        assert!(a2.entity.on_ground);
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
        // External hook flips only `sheared` (stub shape).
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

    // ------------------------------------------------------------------
    // Tests (headless scenarios, in-file)
    // ------------------------------------------------------------------

    fn seed_first_float_below(t: f32) -> i64 {
        (0..100_000)
            .find(|&s| JavaRandom::new(s).next_float() < t)
            .expect("seed search")
    }

    fn seed_first_float_at_least(t: f32) -> i64 {
        (0..100_000)
            .find(|&s| JavaRandom::new(s).next_float() >= t)
            .expect("seed search")
    }

    /// Phase goal for the squid pool test (stands in for the `SquidSwim` goal's
    /// rise/sink cycle; owns vel_y in water).
    struct SquidCycle;
    impl Goal for SquidCycle {
        fn mutex(&self) -> u8 {
            MUTEX_MOVE
        }
        fn can_use(&mut self, _ctx: &AiContext) -> bool {
            true
        }
        fn tick(&mut self, ctx: &mut AiContext) {
            let phase = (ctx.tick_count / 15) % 2;
            ctx.entity.vel = [0.0, if phase == 0 { 0.08 } else { -0.06 }, 0.0];
        }
    }

    #[test]
    fn squid_swim_afloat_underwater_and_dry_settle() {
        // Pool: stone bed top y=64, water y=64..80.
        let mut map = MapWorld::new();
        map.floor(64, -4, 4, -4, 4);
        for x in -4..=4 {
            for z in -4..=4 {
                for y in 64..80 {
                    map.put(x, y, z, 9);
                }
            }
        }
        let mut w = AnimalWorld::new(6);
        let id = w.spawn(&SQUID_PARAMS, [0.5, 72.0, 0.5], false);
        w.get_mut(id)
            .unwrap()
            .scheduler
            .add_goal(Box::new(SquidCycle));
        let mut min_y = f64::MAX;
        let mut max_y = f64::MIN;
        for _ in 0..150 {
            w.tick(&map, PLAYER_NEAR, None);
            let y = w.get(id).expect("squid alive").entity.pos[1];
            min_y = min_y.min(y);
            max_y = max_y.max(y);
            assert!(
                y > 65.0 && y < 77.0,
                "squid must stay afloat underwater (no surface pinning, no bed), y={y}"
            );
        }
        assert!(
            max_y - min_y > 1.0,
            "rise/sink amplitude {} too small",
            max_y - min_y
        );
        // Dry squid: ordinary gravity settle (suffocation deferred).
        let world = FlatWorld;
        let mut w = AnimalWorld::new(6);
        let id = w.spawn(&SQUID_PARAMS, [0.5, 64.0, 0.5], false);
        tick_n(&mut w, &world, 5);
        let a = w.get(id).unwrap();
        assert_eq!(a.entity.pos[1], 64.0);
        assert!(a.entity.on_ground);
    }

    /// Bat test goal: hang under a close ceiling, else flutter up.
    struct BatHangOrFly;
    impl Goal for BatHangOrFly {
        fn mutex(&self) -> u8 {
            MUTEX_MOVE
        }
        fn can_use(&mut self, _ctx: &AiContext) -> bool {
            true
        }
        fn tick(&mut self, ctx: &mut AiContext) {
            if ctx.ceiling_dist < 2.0 {
                ctx.hanging = true;
                ctx.entity.vel = [0.0, 0.0, 0.0];
            } else {
                ctx.hanging = false;
                ctx.entity.vel = [0.0, 0.05, 0.0];
            }
        }
    }

    #[test]
    fn bat_flight_no_gravity_and_hang_snap() {
        // Open sky (FlatWorld ceiling none): flight mover never falls.
        let world = FlatWorld;
        let mut w = AnimalWorld::new(3);
        let id = w.spawn(&BAT_PARAMS, [0.5, 80.0, 0.5], false);
        tick_n(&mut w, &world, 10);
        let a = w.get(id).unwrap();
        assert_eq!(a.entity.pos, [0.5, 80.0, 0.5], "empty-scheduler bat holds");
        assert_eq!(a.entity.vel, [0.0; 3]);

        // Goal-driven flight rises without gravity fighting it.
        let mut w = AnimalWorld::new(3);
        let id = w.spawn(&BAT_PARAMS, [0.5, 66.0, 0.5], false);
        w.get_mut(id)
            .unwrap()
            .scheduler
            .add_goal(Box::new(BatHangOrFly));
        tick_n(&mut w, &world, 60);
        let a = w.get(id).unwrap();
        assert!(
            a.entity.pos[1] > 68.0,
            "bat must gain altitude under goal vel, y={}",
            a.entity.pos[1]
        );
        assert!(!a.hanging);

        // Cave fixture: floor top 64, solid ceiling y>=70. Once the
        // probe reports ceiling_dist < 2 the bridge snaps the bat to
        // ceiling_bottom - height = 70 - 0.9 and it hangs invariant.
        let mut cave = MapWorld::new();
        cave.floor(64, -3, 3, -3, 3);
        for x in -3..=3 {
            for z in -3..=3 {
                for y in 70..72 {
                    cave.put(x, y, z, 1);
                }
            }
        }
        let mut w = AnimalWorld::new(3);
        let id = w.spawn(&BAT_PARAMS, [0.5, 68.5, 0.5], false);
        w.get_mut(id)
            .unwrap()
            .scheduler
            .add_goal(Box::new(BatHangOrFly));
        w.tick(&cave, PLAYER_NEAR, None);
        let a = w.get(id).unwrap();
        assert!(a.hanging, "bat flags hanging near ceiling");
        assert!(
            (a.entity.pos[1] - 69.1).abs() < 1e-6,
            "hang snap under ceiling: {}",
            a.entity.pos[1]
        );
        assert_eq!(a.entity.vel, [0.0; 3]);
        let hang_y = a.entity.pos[1];
        tick_n(&mut w, &cave, 20);
        let a = w.get(id).unwrap();
        assert_eq!(a.entity.pos[1], hang_y, "hang y invariant");
        let rs = w.render_states(a.entity.pos, 1.0);
        assert!(rs.iter().any(|r| r.hanging && r.kind == AnimalKind::Bat));
    }

    #[test]
    fn breeding_love_to_baby_growth_and_cooldown() {
        let world = FlatWorld;
        let mut w = AnimalWorld::new(17);
        let a_id = w.spawn(&PIG_PARAMS, [0.5, 64.0, 0.5], false);
        let b_id = w.spawn(&PIG_PARAMS, [1.5, 64.0, 0.5], false);
        // Feed love (carrot 391) to both parents.
        for pid in [a_id, b_id] {
            assert_eq!(
                w.interact(pid, Some(391), false),
                InteractOutcome::FedLove { consume: true }
            );
            assert_eq!(w.get(pid).unwrap().love_ticks, BREED_LOVE_TICKS);
        }
        let ev = w.tick(&world, PLAYER_NEAR, None);
        let born: Vec<u32> = ev
            .iter()
            .filter_map(|e| match e {
                AnimalEvent::Born { id, kind } if *kind == AnimalKind::Pig => Some(*id),
                _ => None,
            })
            .collect();
        assert_eq!(born.len(), 1, "exactly one baby: {ev:?}");
        let baby_id = born[0];
        assert_eq!(w.len(), 3);
        let baby = w.get(baby_id).unwrap();
        assert!(baby.is_baby);
        assert_eq!(baby.entity.pos, [1.0, 64.0, 0.5], "midpoint spawn");
        assert_eq!(baby.parent_id, Some(a_id), "first parent recorded");
        assert_eq!(baby.growth_left_ticks, 24000);
        assert_eq!(baby.growth_progress(), 0.0);
        assert!((baby.effective_height() - 0.45).abs() < 1e-6);
        for pid in [a_id, b_id] {
            let p = w.get(pid).unwrap();
            assert_eq!(p.love_ticks, 0, "parent love consumed");
            assert_eq!(p.breed_cooldown_ticks, BREED_COOLDOWN_TICKS);
        }
        // Model the render/growth scale mid-way, then finish growing.
        debug_set_growth_left(w.get_mut(baby_id).unwrap(), 12000);
        let baby = w.get(baby_id).unwrap();
        assert_eq!(baby.growth_progress(), 0.5);
        assert!(
            (baby.effective_height() - 0.9 * 0.75).abs() < 1e-6,
            "continuous scale at halfway: {}",
            baby.effective_height()
        );
        // Cooldown blocks re-feeding love.
        assert_eq!(w.interact(a_id, Some(391), false), InteractOutcome::None);
        debug_set_growth_left(w.get_mut(baby_id).unwrap(), 1);
        let ev = w.tick(&world, PLAYER_NEAR, None);
        assert!(ev.contains(&AnimalEvent::GrownUp { id: baby_id }), "{ev:?}");
        let baby = w.get(baby_id).unwrap();
        assert!(!baby.is_baby);
        assert_eq!(baby.growth_progress(), 1.0);
    }

    #[test]
    fn breeding_ocelot_requires_both_tamed() {
        let world = FlatWorld;
        let mut w = AnimalWorld::new(19);
        let a_id = w.spawn(&OCELOT_PARAMS, [0.5, 64.0, 0.5], false);
        let b_id = w.spawn(&OCELOT_PARAMS, [1.5, 64.0, 0.5], false);
        debug_set_variant(w.get_mut(a_id).unwrap(), 2, 0);
        for pid in [a_id, b_id] {
            w.get_mut(pid).unwrap().love_ticks = 600;
        }
        let ev = w.tick(&world, PLAYER_NEAR, None);
        assert!(
            !ev.iter().any(|e| matches!(e, AnimalEvent::Born { .. })),
            "untamed ocelots must not breed: {ev:?}"
        );
        for pid in [a_id, b_id] {
            w.get_mut(pid).unwrap().tamed = true;
        }
        let ev = w.tick(&world, PLAYER_NEAR, None);
        let baby_id = ev.iter().find_map(|e| match e {
            AnimalEvent::Born { id, kind } if *kind == AnimalKind::Ocelot => Some(*id),
            _ => None,
        });
        let baby_id = baby_id.expect("tamed pair breeds");
        assert_eq!(
            w.get(baby_id).unwrap().variant,
            2,
            "baby inherits first parent's cat variant"
        );
    }

    #[test]
    fn interact_precedence_table() {
        let world = FlatWorld;
        // Sheep + shears -> Sheared (no consume), Shear event next
        // tick, regrow timer armed; second shear is a no-op None.
        let mut w = AnimalWorld::new(23);
        let sheep = w.spawn(&SHEEP_PARAMS, [0.5, 64.0, 0.5], false);
        assert_eq!(
            w.interact(sheep, Some(359), false),
            InteractOutcome::Sheared { consume: false }
        );
        {
            let s = w.get(sheep).unwrap();
            assert!(s.sheared);
            assert_eq!(s.wool_regrow_ticks, WOOL_REGROW_TICKS);
        }
        let ev = w.tick(&world, PLAYER_NEAR, None);
        assert!(ev.contains(&AnimalEvent::Shear { id: sheep }), "{ev:?}");
        assert_eq!(w.interact(sheep, Some(359), false), InteractOutcome::None);

        // Cow: shears do nothing (NotApplicable), bucket milks (adult
        // only); baby cow + bucket is a blocked None.
        let mut w = AnimalWorld::new(23);
        let cow = w.spawn(&COW_PARAMS, [0.5, 64.0, 0.5], false);
        assert_eq!(
            w.interact(cow, Some(359), false),
            InteractOutcome::NotApplicable
        );
        assert!(!w.get(cow).unwrap().sheared);
        assert_eq!(w.interact(cow, Some(325), false), InteractOutcome::Milked);
        let ev = w.tick(&world, PLAYER_NEAR, None);
        assert!(ev.contains(&AnimalEvent::Milked { id: cow }), "{ev:?}");
        let calf = w.spawn(&COW_PARAMS, [2.5, 64.0, 0.5], true);
        assert_eq!(w.interact(calf, Some(325), false), InteractOutcome::None);

        // Pig saddle (unsaddled only); horse saddle needs tamed,
        // skeleton horse saddle/armor is NotApplicable (undead).
        let mut w = AnimalWorld::new(23);
        let pig = w.spawn(&PIG_PARAMS, [0.5, 64.0, 0.5], false);
        assert_eq!(
            w.interact(pig, Some(329), false),
            InteractOutcome::Saddled { consume: true }
        );
        assert!(w.get(pig).unwrap().saddled);
        assert_eq!(w.interact(pig, Some(329), false), InteractOutcome::None);
        let horse = w.spawn(&HORSE_PARAMS, [3.5, 64.0, 0.5], false);
        assert_eq!(w.interact(horse, Some(329), false), InteractOutcome::None);
        // Armor needs no tamed gate (literal) and replaces tier.
        assert_eq!(
            w.interact(horse, Some(418), false),
            InteractOutcome::Armored { consume: true }
        );
        assert_eq!(w.get(horse).unwrap().armor, 1);
        assert_eq!(
            w.interact(horse, Some(419), false),
            InteractOutcome::Armored { consume: true }
        );
        assert_eq!(w.get(horse).unwrap().armor, 3);
        let skel = w.spawn(&SKELETON_HORSE_PARAMS, [6.5, 64.0, 0.5], false);
        assert_eq!(
            w.interact(skel, Some(329), false),
            InteractOutcome::NotApplicable
        );
        assert_eq!(
            w.interact(skel, Some(418), false),
            InteractOutcome::NotApplicable
        );

        // Dye: untamed wolf blocked; tamed wolf cycles collar color.
        let mut w = AnimalWorld::new(23);
        let wolf = w.spawn(&WOLF_PARAMS, [0.5, 64.0, 0.5], false);
        assert_eq!(w.get(wolf).unwrap().collar_color, 14);
        assert_eq!(w.interact(wolf, Some(351), false), InteractOutcome::None);
        w.get_mut(wolf).unwrap().tamed = true;
        assert_eq!(
            w.interact(wolf, Some(351), false),
            InteractOutcome::Collared { consume: true }
        );
        assert_eq!(w.get(wolf).unwrap().collar_color, 15);

        // Heal: damaged wolf + steak heals 4; full-health is None.
        w.get_mut(wolf).unwrap().entity.health = 2.0;
        assert_eq!(
            w.interact(wolf, Some(364), false),
            InteractOutcome::Healed { consume: true }
        );
        assert_eq!(w.get(wolf).unwrap().entity.health, 6.0);
        w.get_mut(wolf).unwrap().entity.health = 8.0;
        assert_eq!(w.interact(wolf, Some(364), false), InteractOutcome::None);

        // Baby grow + adult love-blocked food.
        let mut w = AnimalWorld::new(23);
        let piglet = w.spawn(&PIG_PARAMS, [0.5, 64.0, 0.5], true);
        assert_eq!(
            w.interact(piglet, Some(391), false),
            InteractOutcome::Grew { consume: true }
        );
        assert_eq!(w.get(piglet).unwrap().growth_left_ticks, 24000 - 2400);
        let pig = w.spawn(&PIG_PARAMS, [2.5, 64.0, 0.5], false);
        w.get_mut(pig).unwrap().love_ticks = 100;
        assert_eq!(w.interact(pig, Some(391), false), InteractOutcome::None);

        // Squid/bat are NotApplicable for everything; missing/dead too.
        let mut w = AnimalWorld::new(23);
        let squid = w.spawn(&SQUID_PARAMS, [0.5, 64.0, 0.5], false);
        let bat = w.spawn(&BAT_PARAMS, [2.5, 64.0, 0.5], false);
        for id in [squid, bat] {
            assert_eq!(
                w.interact(id, Some(325), false),
                InteractOutcome::NotApplicable
            );
            assert_eq!(w.interact(id, None, false), InteractOutcome::NotApplicable);
        }
        assert_eq!(
            w.interact(9999, Some(391), false),
            InteractOutcome::NotApplicable
        );
        let pig = w.spawn(&PIG_PARAMS, [4.5, 64.0, 0.5], false);
        assert!(w.hurt(pig, 999.0, None));
        assert_eq!(
            w.interact(pig, Some(391), false),
            InteractOutcome::NotApplicable
        );
    }

    #[test]
    fn tame_rolls_seeded_wolf_ocelot_horse() {
        let world = FlatWorld;
        // Wolf bone: success seed, failure seed, and the full
        // seeded attempt count (<=30) match a replicated stream.
        let fail_seed = seed_first_float_at_least(1.0 / 3.0);
        let mut w = AnimalWorld::new(fail_seed);
        let wolf = w.spawn(&WOLF_PARAMS, [0.5, 64.0, 0.5], false);
        assert_eq!(
            w.interact(wolf, Some(352), false),
            InteractOutcome::TameRoll {
                success: false,
                consume: true
            }
        );
        assert!(!w.get(wolf).unwrap().tamed);
        let ok_seed = seed_first_float_below(1.0 / 3.0);
        let mut w = AnimalWorld::new(ok_seed);
        let wolf = w.spawn(&WOLF_PARAMS, [0.5, 64.0, 0.5], false);
        assert_eq!(
            w.interact(wolf, Some(352), false),
            InteractOutcome::TameRoll {
                success: true,
                consume: true
            }
        );
        {
            let a = w.get(wolf).unwrap();
            assert!(a.tamed && a.sitting);
        }
        let ev = w.tick(&world, PLAYER_NEAR, None);
        assert!(ev.contains(&AnimalEvent::Tamed { id: wolf }), "{ev:?}");
        // Empty hand on the tamed wolf toggles sitting.
        assert_eq!(
            w.interact(wolf, None, false),
            InteractOutcome::SitToggled { sitting: false }
        );
        assert_eq!(
            w.interact(wolf, None, false),
            InteractOutcome::SitToggled { sitting: true }
        );

        // Seeded attempt count: pick a seed needing 2..=30 bones and
        // verify the world consumes exactly that many rolls.
        let attempts_for = |seed: i64| -> usize {
            let mut r = JavaRandom::new(seed);
            let mut n = 0usize;
            loop {
                n += 1;
                if r.next_float() < 1.0 / 3.0 {
                    return n;
                }
            }
        };
        let seed = (0..100_000)
            .find(|&s| (2..=30).contains(&attempts_for(s)))
            .expect("seed search");
        let expected = attempts_for(seed);
        let mut w = AnimalWorld::new(seed);
        let wolf = w.spawn(&WOLF_PARAMS, [0.5, 64.0, 0.5], false);
        let mut tries = 0usize;
        loop {
            tries += 1;
            let out = w.interact(wolf, Some(352), false);
            assert!(matches!(
                out,
                InteractOutcome::TameRoll { consume: true, .. }
            ));
            if w.get(wolf).unwrap().tamed {
                break;
            }
            assert!(tries <= 30, "must tame within 30 attempts");
        }
        assert_eq!(tries, expected);

        // Ocelot: fish without sneaking is Disturbed and draws
        // nothing (the very next sneaking roll still sees the seed's
        // first float); sneaking success draws the cat morph after.
        let mut w = AnimalWorld::new(ok_seed);
        let oc = w.spawn(&OCELOT_PARAMS, [0.5, 64.0, 0.5], false);
        assert_eq!(w.interact(oc, Some(349), false), InteractOutcome::Disturbed);
        assert!(!w.get(oc).unwrap().tamed);
        assert_eq!(
            w.interact(oc, Some(349), true),
            InteractOutcome::TameRoll {
                success: true,
                consume: true
            }
        );
        {
            let mut expect_rng = JavaRandom::new(ok_seed);
            let _ = expect_rng.next_float();
            let expected_variant = expect_rng.next_int_bound(3) as u8;
            let a = w.get(oc).unwrap();
            assert!(a.tamed && a.sitting);
            assert_eq!(a.variant, expected_variant);
        }

        // Horse empty-hand attempt: failing seed bucks (attempts=1,
        // Bucked event queued); succeeding seed tames (attempts reset).
        let horse_fail = seed_first_float_at_least(0.25);
        let mut w = AnimalWorld::new(horse_fail);
        let horse = w.spawn(&HORSE_PARAMS, [0.5, 64.0, 0.5], false);
        assert_eq!(w.interact(horse, None, false), InteractOutcome::Bucked);
        assert_eq!(w.get(horse).unwrap().tame_attempts, 1);
        let ev = w.tick(&world, PLAYER_NEAR, None);
        assert!(ev.contains(&AnimalEvent::Bucked { id: horse }), "{ev:?}");
        let horse_ok = seed_first_float_below(0.25);
        let mut w = AnimalWorld::new(horse_ok);
        let horse = w.spawn(&HORSE_PARAMS, [0.5, 64.0, 0.5], false);
        assert_eq!(
            w.interact(horse, None, false),
            InteractOutcome::TameRoll {
                success: true,
                consume: false
            }
        );
        {
            let a = w.get(horse).unwrap();
            assert!(a.tamed);
            assert_eq!(a.tame_attempts, 0);
        }

        // Horse food roll: golden carrot feeds love AND rolls;
        // the food outcome dominates, roll events still fire.
        let mut w = AnimalWorld::new(horse_fail);
        let horse = w.spawn(&HORSE_PARAMS, [0.5, 64.0, 0.5], false);
        assert_eq!(
            w.interact(horse, Some(396), false),
            InteractOutcome::FedLove { consume: true }
        );
        {
            let a = w.get(horse).unwrap();
            assert_eq!(a.love_ticks, BREED_LOVE_TICKS);
            assert!(!a.tamed);
            assert_eq!(a.tame_attempts, 1);
        }
        let ev = w.tick(&world, PLAYER_NEAR, None);
        assert!(ev.contains(&AnimalEvent::Bucked { id: horse }), "{ev:?}");
        let mut w = AnimalWorld::new(horse_ok);
        let horse = w.spawn(&HORSE_PARAMS, [0.5, 64.0, 0.5], false);
        assert_eq!(
            w.interact(horse, Some(396), false),
            InteractOutcome::FedLove { consume: true }
        );
        assert!(w.get(horse).unwrap().tamed);
    }

    #[test]
    fn teleport_threshold_boundary_and_tamed_no_despawn() {
        let world = FlatWorld;
        // Exactly 32.0 blocks: no teleport (strictly-greater rule).
        let mut w = AnimalWorld::new(31);
        let wolf = w.spawn(&WOLF_PARAMS, [0.5, 64.0, 0.5], false);
        w.get_mut(wolf).unwrap().tamed = true;
        w.tick(&world, [32.5, 64.0, 0.5], None);
        assert_eq!(w.get(wolf).unwrap().entity.pos[0], 0.5);
        // 40 blocks: teleports beside the player in one tick; the
        // offsets are the stream's first two next_double draws
        // (x then z, mapped (d*2-1)*2) — spawns/scheduler draw none.
        let mut w = AnimalWorld::new(31);
        let wolf = w.spawn(&WOLF_PARAMS, [0.5, 64.0, 0.5], false);
        w.get_mut(wolf).unwrap().tamed = true;
        let player = [40.5, 64.0, 0.5];
        w.tick(&world, player, None);
        let mut expect_rng = JavaRandom::new(31);
        let off_x = (expect_rng.next_double() * 2.0 - 1.0) * 2.0;
        let off_z = (expect_rng.next_double() * 2.0 - 1.0) * 2.0;
        assert_eq!(
            w.get(wolf).unwrap().entity.pos,
            [player[0] + off_x, 64.0, player[2] + off_z]
        );
        // Sitting tamed wolf never teleports, however far.
        let mut w = AnimalWorld::new(31);
        let wolf = w.spawn(&WOLF_PARAMS, [0.5, 64.0, 0.5], false);
        {
            let a = w.get_mut(wolf).unwrap();
            a.tamed = true;
            a.sitting = true;
        }
        for _ in 0..5 {
            w.tick(&world, [90.5, 64.0, 0.5], None);
        }
        assert_eq!(w.get(wolf).unwrap().entity.pos[0], 0.5);
        // Tamed never despawns, even beyond the instant band;
        // an untamed control at the same spot vanishes at once.
        w.tick(&world, [500.5, 64.0, 0.5], None);
        assert!(w.get(wolf).is_some(), "tamed (sitting) must not despawn");
        let mut w = AnimalWorld::new(31);
        let wild = w.spawn(&WOLF_PARAMS, [0.5, 64.0, 0.5], false);
        w.tick(&world, [500.5, 64.0, 0.5], None);
        assert!(w.get(wild).is_none(), "untamed control despawns");
    }

    #[test]
    fn wolf_prey_damage_and_killer_bunny_player_attack() {
        use crate::entities::AttackOnCollide;
        let world = FlatWorld;
        // Wolf aggros the sheep (prey_pos bridge query), lands a
        // melee hit; the bridge resolves damage to the sheep.
        let mut w = AnimalWorld::new(37);
        let wolf = w.spawn(&WOLF_PARAMS, [0.5, 64.0, 0.5], false);
        let sheep = w.spawn(&SHEEP_PARAMS, [2.5, 64.0, 0.5], false);
        w.get_mut(wolf)
            .unwrap()
            .scheduler
            .add_goal(Box::new(AttackOnCollide::new(0.2, 3.0)));
        let ev = w.tick(&world, PLAYER_NEAR, None);
        assert!(
            ev.contains(&AnimalEvent::Attack {
                id: wolf,
                target_id: Some(sheep),
                amount: 3.0
            }),
            "{ev:?}"
        );
        assert_eq!(w.get(sheep).unwrap().entity.health, 5.0);

        // Killer bunny (rabbit variant 7 + named) targets the player:
        // Attack{target_id: None}, no animal self-damage.
        let mut w = AnimalWorld::new(37);
        let bunny = w.spawn_with_variant(&RABBIT_PARAMS, [0.5, 64.0, 0.5], false, 7, 0);
        w.get_mut(bunny).unwrap().entity.named = true;
        w.get_mut(bunny)
            .unwrap()
            .scheduler
            .add_goal(Box::new(AttackOnCollide::new(0.3, 2.0)));
        let mut found = false;
        for _ in 0..60 {
            let ev = w.tick(&world, [3.5, 64.0, 0.5], None);
            if ev.contains(&AnimalEvent::Attack {
                id: bunny,
                target_id: None,
                amount: 2.0,
            }) {
                found = true;
                break;
            }
        }
        assert!(found, "killer bunny must attack the player");
        assert_eq!(w.get(bunny).unwrap().entity.health, 3.0);
        // Control: variant 6 (not caerbannog) never targets the player.
        let mut w = AnimalWorld::new(37);
        let calm = w.spawn_with_variant(&RABBIT_PARAMS, [0.5, 64.0, 0.5], false, 6, 0);
        w.get_mut(calm).unwrap().entity.named = true;
        w.get_mut(calm)
            .unwrap()
            .scheduler
            .add_goal(Box::new(AttackOnCollide::new(0.3, 2.0)));
        for _ in 0..10 {
            let ev = w.tick(&world, [3.5, 64.0, 0.5], None);
            assert!(
                !ev.iter().any(|e| matches!(e, AnimalEvent::Attack { .. })),
                "non-killer rabbit must not attack: {ev:?}"
            );
        }
    }

    /// Recorder for bridge-filled ctx fields (parent/mate/prey/sneak).
    type BridgeSeen =
        Rc<RefCell<Vec<(Option<[f64; 3]>, Option<[f64; 3]>, Option<[f64; 3]>, bool)>>>;
    struct BridgeRecorder {
        seen: BridgeSeen,
    }
    impl Goal for BridgeRecorder {
        fn mutex(&self) -> u8 {
            MUTEX_MOVE
        }
        fn can_use(&mut self, _ctx: &AiContext) -> bool {
            true
        }
        fn tick(&mut self, ctx: &mut AiContext) {
            self.seen.borrow_mut().push((
                ctx.parent_pos,
                ctx.mate_pos,
                ctx.player_pos,
                ctx.player_sneaking,
            ));
        }
    }

    #[test]
    fn bridge_ctx_parent_mate_and_ocelot_sneak_tempt() {
        let world = FlatWorld;
        // Bred baby sees its live parent_pos (FollowParent goes live).
        let mut w = AnimalWorld::new(41);
        let a_id = w.spawn(&PIG_PARAMS, [0.5, 64.0, 0.5], false);
        let b_id = w.spawn(&PIG_PARAMS, [1.5, 64.0, 0.5], false);
        for pid in [a_id, b_id] {
            w.get_mut(pid).unwrap().love_ticks = 600;
        }
        let ev = w.tick(&world, PLAYER_NEAR, None);
        let baby_id = ev
            .iter()
            .find_map(|e| match e {
                AnimalEvent::Born { id, .. } => Some(*id),
                _ => None,
            })
            .expect("baby born");
        let seen = Rc::new(RefCell::new(Vec::new()));
        w.get_mut(baby_id).unwrap().scheduler = crate::entities::AiScheduler::new();
        w.get_mut(baby_id)
            .unwrap()
            .scheduler
            .add_goal(Box::new(BridgeRecorder {
                seen: Rc::clone(&seen),
            }));
        // Second parent still in love? No (consumed). Move parent A
        // is static; baby must observe parent A's position.
        w.tick(&world, PLAYER_NEAR, None);
        let rows = seen.borrow();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0, Some([0.5, 64.0, 0.5]), "live parent_pos");
        assert_eq!(rows[0].2, Some(PLAYER_NEAR));
        assert!(!rows[0].3);
        drop(rows);

        // Ocelot tempt requires sneaking (tick_with_input sneak gate).
        let seen2 = Rc::new(RefCell::new(Vec::new()));
        let mut w = AnimalWorld::new(43);
        let oc = w.spawn(&OCELOT_PARAMS, [0.5, 64.0, 0.5], false);
        w.get_mut(oc)
            .unwrap()
            .scheduler
            .add_goal(Box::new(CtxRecorder {
                seen: Rc::clone(&seen2),
            }));
        w.tick_with_input(
            &world,
            AnimalTickInput {
                player_pos: PLAYER_NEAR,
                held_item: Some(349),
                sneaking: false,
                walk_bounds: None,
            },
        );
        w.tick_with_input(
            &world,
            AnimalTickInput {
                player_pos: PLAYER_NEAR,
                held_item: Some(349),
                sneaking: true,
                walk_bounds: None,
            },
        );
        assert_eq!(
            *seen2.borrow(),
            vec![(false, Some(349)), (true, Some(349))],
            "sneak-gated tempt target"
        );
    }

    #[test]
    fn angry_render_flag_and_render_state_new_fields() {
        let world = FlatWorld;
        let mut w = AnimalWorld::new(47);
        let wolf = w.spawn(&WOLF_PARAMS, [0.5, 64.0, 0.5], false);
        assert!(w.hurt(wolf, 1.0, Some([2.5, 64.0, 0.5])));
        assert_eq!(w.get(wolf).unwrap().angry_ticks, ANGRY_TICKS);
        {
            let a = w.get_mut(wolf).unwrap();
            a.tamed = true;
            a.saddled = true;
            a.armor = 2;
            a.collar_color = 5;
            debug_set_variant(a, 3, 1);
        }
        w.tick(&world, PLAYER_NEAR, None);
        let rs = w.render_states([0.5, 64.0, 0.5], 5.0);
        let r = rs.iter().find(|r| r.kind == AnimalKind::Wolf).unwrap();
        assert!(r.angry && r.tamed && r.saddled);
        assert_eq!(r.armor, 2);
        assert_eq!(r.collar_color, 5);
        assert_eq!((r.variant, r.markings), (3, 1));
        assert_eq!(r.vel_y, w.get(wolf).unwrap().entity.vel[1]);
        assert_eq!(r.growth_progress, 1.0, "adult progress");
        assert_eq!(r.love_ticks, 0);
        assert!(!r.hanging && !r.sitting);
        // Anger counts down to zero over ANGRY_TICKS ticks.
        tick_n(&mut w, &world, (ANGRY_TICKS - 1) as usize);
        assert_eq!(w.get(wolf).unwrap().angry_ticks, 0);
        let rs = w.render_states([0.5, 64.0, 0.5], 5.0);
        assert!(
            !rs.iter()
                .find(|r| r.kind == AnimalKind::Wolf)
                .unwrap()
                .angry
        );
    }

    #[test]
    fn sitting_animal_skips_scheduler_and_stays_put() {
        let world = FlatWorld;
        let mut w = AnimalWorld::new(53);
        let wolf = w.spawn(&WOLF_PARAMS, [0.5, 64.0, 0.5], false);
        w.get_mut(wolf)
            .unwrap()
            .scheduler
            .add_goal(Box::new(WalkEast));
        let before = w.get(wolf).unwrap().entity.pos;
        w.get_mut(wolf).unwrap().sitting = true;
        tick_n(&mut w, &world, 10);
        let a = w.get(wolf).unwrap();
        assert_eq!(a.entity.pos, before, "sitting wolf must not move");
        assert_eq!(a.entity.vel[0], 0.0);
        assert_eq!(a.entity.vel[2], 0.0);
    }

    // ------------------------------------------------------------------
    // Tests (mooshroom, walk bounds)
    // ------------------------------------------------------------------

    /// Recorder for the bridge-filled `ahead_out_of_bounds` probe.
    type BoundsSeen = Rc<RefCell<Vec<bool>>>;
    struct BoundsRecorder {
        seen: BoundsSeen,
    }
    impl Goal for BoundsRecorder {
        fn mutex(&self) -> u8 {
            MUTEX_MOVE
        }
        fn can_use(&mut self, _ctx: &AiContext) -> bool {
            true
        }
        fn tick(&mut self, ctx: &mut AiContext) {
            self.seen.borrow_mut().push(ctx.ahead_out_of_bounds);
        }
    }

    fn tick_with_bounds(
        w: &mut AnimalWorld,
        world: &dyn BlockWorld,
        bounds: Option<WalkBounds>,
    ) -> Vec<AnimalEvent> {
        w.tick_with_input(
            world,
            AnimalTickInput {
                player_pos: PLAYER_NEAR,
                held_item: None,
                sneaking: false,
                walk_bounds: bounds,
            },
        )
    }

    #[test]
    fn mooshroom_spawn_variant_zero_and_ids() {
        let mut w = AnimalWorld::new(61);
        let a = w.spawn(&MOOSHROOM_PARAMS, [0.5, 64.0, 0.5], false);
        let b = w.spawn_with_variant(&MOOSHROOM_PARAMS, [2.5, 64.0, 0.5], true, 0, 0);
        let c = w.spawn(&PIG_PARAMS, [4.5, 64.0, 0.5], false);
        assert_eq!(w.ids(), vec![a, b, c], "ids() is spawn order");
        for id in [a, b] {
            let m = w.get(id).unwrap();
            assert_eq!(m.params.kind, AnimalKind::Mooshroom);
            assert_eq!(m.variant, 0, "mooshroom variant always 0");
            assert_eq!(m.markings, 0);
            assert_eq!(m.entity.kind, EntityKind::Mob(96));
            assert_eq!(m.entity.health, 10.0);
        }
        assert!(w.get(b).unwrap().is_baby);
        assert_eq!(
            (
                w.get(b).unwrap().effective_width(),
                w.get(b).unwrap().effective_height()
            ),
            (0.45, 0.65),
            "baby mooshroom AABB is half of 0.9x1.3"
        );
        assert_eq!(AnimalKind::all().len(), 15);
        assert_eq!(AnimalKind::all()[7], AnimalKind::Mooshroom);
    }

    #[test]
    fn mooshroom_settles_wanders_and_tempts_to_wheat() {
        let world = FlatWorld;
        // Settle + wander (entities::Wander stands in for the goal
        // row; the mooshroom scheduler row itself is defined here).
        let mut w = AnimalWorld::new(67);
        let id = w.spawn(&MOOSHROOM_PARAMS, [0.5, 64.0, 0.5], false);
        tick_n(&mut w, &world, 5);
        {
            let a = w.get(id).unwrap();
            assert_eq!(a.entity.pos, [0.5, 64.0, 0.5], "settled rest pos");
            assert!(a.entity.on_ground);
            assert_eq!(a.entity.vel, [0.0; 3]);
        }
        w.get_mut(id)
            .unwrap()
            .scheduler
            .add_goal(Box::new(Wander::new(0.21)));
        tick_n(&mut w, &world, 80);
        let a = w.get(id).unwrap();
        assert!(
            a.walk_phase > 0.0,
            "wander advanced walk_phase {}",
            a.walk_phase
        );
        let moved = (a.entity.pos[0] - 0.5).abs() + (a.entity.pos[2] - 0.5).abs();
        assert!(
            moved > 0.5,
            "wander displaced the mooshroom: {:?}",
            a.entity.pos
        );
        assert_eq!(a.entity.pos[1], 64.0, "stays on the flat floor");

        // Tempt wiring: wheat 296 targets the player, carrot does not.
        let seen = Rc::new(RefCell::new(Vec::new()));
        let mut w = AnimalWorld::new(67);
        let id = w.spawn(&MOOSHROOM_PARAMS, [0.5, 64.0, 0.5], false);
        w.get_mut(id)
            .unwrap()
            .scheduler
            .add_goal(Box::new(CtxRecorder {
                seen: Rc::clone(&seen),
            }));
        w.tick(&world, [5.5, 64.0, 0.5], Some(296));
        w.tick(&world, [5.5, 64.0, 0.5], Some(391));
        w.tick(&world, [5.5, 64.0, 0.5], None);
        assert_eq!(
            *seen.borrow(),
            vec![(true, Some(296)), (false, Some(391)), (false, None)],
            "mooshroom tempt target only for wheat"
        );
    }

    #[test]
    fn mooshroom_bowl_stew_bucket_not_applicable() {
        let world = FlatWorld;
        assert_eq!(ITEM_BOWL, 320);
        assert_eq!(ITEM_MUSHROOM_STEW, 282);
        assert_eq!(ITEM_RED_MUSHROOM, 40);
        let mut w = AnimalWorld::new(71);
        let id = w.spawn(&MOOSHROOM_PARAMS, [0.5, 64.0, 0.5], false);
        // Bowl -> Stewed{consume:true} (caller swaps bowl for stew
        // 282) + Milked queued for the next tick (reuse).
        assert_eq!(
            w.interact(id, Some(ITEM_BOWL), false),
            InteractOutcome::Stewed { consume: true }
        );
        let ev = w.tick(&world, PLAYER_NEAR, None);
        assert!(ev.contains(&AnimalEvent::Milked { id }), "{ev:?}");
        // Bucket is cow-only: NotApplicable, and no Milked queues.
        assert_eq!(
            w.interact(id, Some(ITEM_BUCKET), false),
            InteractOutcome::NotApplicable
        );
        let ev = w.tick(&world, PLAYER_NEAR, None);
        assert!(
            !ev.iter().any(|e| matches!(e, AnimalEvent::Milked { .. })),
            "bucket must not milk a mooshroom: {ev:?}"
        );
        // Baby: bowl is a blocked None; bucket stays NotApplicable.
        let baby = w.spawn(&MOOSHROOM_PARAMS, [2.5, 64.0, 0.5], true);
        assert_eq!(
            w.interact(baby, Some(ITEM_BOWL), false),
            InteractOutcome::None
        );
        assert_eq!(
            w.interact(baby, Some(ITEM_BUCKET), false),
            InteractOutcome::NotApplicable
        );
        // Dead mooshroom: every category is NotApplicable.
        assert!(w.hurt(id, 999.0, None));
        assert_eq!(
            w.interact(id, Some(ITEM_BOWL), false),
            InteractOutcome::NotApplicable
        );
    }

    #[test]
    fn mooshroom_shear_repeatable_stays_mooshroom() {
        let world = FlatWorld;
        let mut w = AnimalWorld::new(73);
        let id = w.spawn(&MOOSHROOM_PARAMS, [0.5, 64.0, 0.5], false);
        // Shear x3: each consumes nothing, queues Shear, sets no
        // persistent state, and the animal remains a mooshroom.
        for i in 0..3 {
            assert_eq!(
                w.interact(id, Some(ITEM_SHEARS), false),
                InteractOutcome::MooshroomSheared { consume: false },
                "shear #{i}"
            );
            let ev = w.tick(&world, PLAYER_NEAR, None);
            assert!(
                ev.contains(&AnimalEvent::Shear { id }),
                "shear #{i}: {ev:?}"
            );
            let a = w.get(id).unwrap();
            assert_eq!(
                a.params.kind,
                AnimalKind::Mooshroom,
                "shear #{i} keeps kind"
            );
            assert!(!a.sheared, "shear #{i} sets no sheared state");
            assert_eq!(a.wool_regrow_ticks, 0, "no regrow timer");
            assert_eq!(a.entity.health, 10.0);
        }
        // Baby shear is a blocked None and queues nothing.
        let baby = w.spawn(&MOOSHROOM_PARAMS, [2.5, 64.0, 0.5], true);
        assert_eq!(
            w.interact(baby, Some(ITEM_SHEARS), false),
            InteractOutcome::None
        );
        let hear = w.tick(&world, PLAYER_NEAR, None);
        assert!(
            !hear
                .iter()
                .any(|e| matches!(e, AnimalEvent::Shear { id: bid } if *bid == baby)),
            "baby shear must queue no event: {hear:?}"
        );
    }

    #[test]
    fn mooshroom_breeds_with_wheat_same_cooldown() {
        let world = FlatWorld;
        let mut w = AnimalWorld::new(79);
        let a_id = w.spawn(&MOOSHROOM_PARAMS, [0.5, 64.0, 0.5], false);
        let b_id = w.spawn(&MOOSHROOM_PARAMS, [1.5, 64.0, 0.5], false);
        for pid in [a_id, b_id] {
            assert_eq!(
                w.interact(pid, Some(296), false),
                InteractOutcome::FedLove { consume: true }
            );
            assert_eq!(w.get(pid).unwrap().love_ticks, BREED_LOVE_TICKS);
        }
        let ev = w.tick(&world, PLAYER_NEAR, None);
        let baby_id = ev
            .iter()
            .find_map(|e| match e {
                AnimalEvent::Born { id, kind } if *kind == AnimalKind::Mooshroom => Some(*id),
                _ => None,
            })
            .expect("mooshroom baby born");
        assert_eq!(w.len(), 3);
        {
            let baby = w.get(baby_id).unwrap();
            assert!(baby.is_baby);
            assert_eq!(baby.variant, 0);
            assert_eq!(baby.parent_id, Some(a_id));
            assert_eq!(baby.entity.pos, [1.0, 64.0, 0.5], "midpoint spawn");
        }
        for pid in [a_id, b_id] {
            let p = w.get(pid).unwrap();
            assert_eq!(p.love_ticks, 0, "parent love consumed");
            assert_eq!(p.breed_cooldown_ticks, BREED_COOLDOWN_TICKS);
        }
        // Cooldown blocks re-feeding love; wheat grows the baby.
        assert_eq!(w.interact(a_id, Some(296), false), InteractOutcome::None);
        assert_eq!(
            w.interact(baby_id, Some(296), false),
            InteractOutcome::Grew { consume: true }
        );
        assert_eq!(w.get(baby_id).unwrap().growth_left_ticks, 24000 - 2400);
    }

    #[test]
    fn ahead_out_of_bounds_probe_edges_and_none_control() {
        let world = FlatWorld;
        let bounds = WalkBounds {
            min_x: -10.0,
            max_x: 2.0,
            min_z: -10.0,
            max_z: 10.0,
        };
        let seen = Rc::new(RefCell::new(Vec::new()));
        let mut w = AnimalWorld::new(83);
        let id = w.spawn(&MOOSHROOM_PARAMS, [0.5, 64.0, 0.5], false);
        w.get_mut(id)
            .unwrap()
            .scheduler
            .add_goal(Box::new(BoundsRecorder {
                seen: Rc::clone(&seen),
            }));
        // Facing east (+x, yaw -90): probe point x=2.5 > max_x 2.0.
        w.get_mut(id).unwrap().entity.yaw = -90.0;
        tick_with_bounds(&mut w, &world, Some(bounds));
        // Same edge, generous rect: probe point inside.
        tick_with_bounds(
            &mut w,
            &world,
            Some(WalkBounds {
                max_x: 10.0,
                ..bounds
            }),
        );
        // No bounds: tick() bit-identical control — always false.
        tick_with_bounds(&mut w, &world, None);
        w.tick(&world, PLAYER_NEAR, None);
        // Facing west (yaw 90): probe point x=-1.5 inside the rect.
        w.get_mut(id).unwrap().entity.yaw = 90.0;
        tick_with_bounds(&mut w, &world, Some(bounds));
        // Facing south (+z, yaw 0) near the north edge max_z: move
        // the animal to z=9.5 first so the probe lands at z=11.5.
        w.get_mut(id).unwrap().entity.pos = [0.5, 64.0, 9.5];
        w.get_mut(id).unwrap().entity.yaw = 0.0;
        tick_with_bounds(
            &mut w,
            &world,
            Some(WalkBounds {
                max_z: 10.0,
                ..bounds
            }),
        );
        assert_eq!(
            *seen.borrow(),
            vec![true, false, false, false, false, true],
            "ahead_out_of_bounds only at the loaded edge facing out"
        );
        // Default false in the plain constructor too.
        let mut e = Entity::mob(1, 96, [0.0, 0.0, 0.0]);
        assert!(!AiContext::new(&mut e).ahead_out_of_bounds);
    }

    #[test]
    fn tamed_teleport_clamped_to_bounds_inset_and_degenerate_skip() {
        let world = FlatWorld;
        let player = [40.5, 64.0, 0.5];
        // Seed 31: the first two next_double draws are the teleport
        // offsets (wolf spawn + empty scheduler draw nothing).
        let mut expect_rng = JavaRandom::new(31);
        let off_x = (expect_rng.next_double() * 2.0 - 1.0) * 2.0;
        let off_z = (expect_rng.next_double() * 2.0 - 1.0) * 2.0;
        let unclamped = [player[0] + off_x, 64.0, player[2] + off_z];

        // Rect east of the player: inset x in [41, 43], z in [-3, 3].
        let bounds = WalkBounds {
            min_x: 40.0,
            max_x: 44.0,
            min_z: -4.0,
            max_z: 4.0,
        };
        let mut w = AnimalWorld::new(31);
        let wolf = w.spawn(&WOLF_PARAMS, [0.5, 64.0, 0.5], false);
        w.get_mut(wolf).unwrap().tamed = true;
        w.tick_with_input(
            &world,
            AnimalTickInput {
                player_pos: player,
                held_item: None,
                sneaking: false,
                walk_bounds: Some(bounds),
            },
        );
        let pos = w.get(wolf).unwrap().entity.pos;
        assert_eq!(
            pos,
            [
                unclamped[0].clamp(bounds.min_x + 1.0, bounds.max_x - 1.0),
                64.0,
                unclamped[2].clamp(bounds.min_z + 1.0, bounds.max_z - 1.0),
            ],
            "teleport destination clamped into the 1.0 inset"
        );
        assert!((41.0..=43.0).contains(&pos[0]) && (-3.0..=3.0).contains(&pos[2]));

        // Degenerate rect (width 1.0 < 2.0): clamp skipped, teleport
        // still lands on the unclamped destination.
        let degenerate = WalkBounds {
            max_x: 41.0,
            ..bounds
        };
        let mut w = AnimalWorld::new(31);
        let wolf = w.spawn(&WOLF_PARAMS, [0.5, 64.0, 0.5], false);
        w.get_mut(wolf).unwrap().tamed = true;
        w.tick_with_input(
            &world,
            AnimalTickInput {
                player_pos: player,
                held_item: None,
                sneaking: false,
                walk_bounds: Some(degenerate),
            },
        );
        assert_eq!(
            w.get(wolf).unwrap().entity.pos,
            unclamped,
            "degenerate rect skips only the clamp"
        );
    }

    #[test]
    fn health_frac_render_values_clamped() {
        let mut w = AnimalWorld::new(89);
        let pig = w.spawn(&PIG_PARAMS, [0.5, 64.0, 0.5], false);
        let wolf = w.spawn(&WOLF_PARAMS, [1.5, 64.0, 0.5], false);
        let moosh = w.spawn(&MOOSHROOM_PARAMS, [2.5, 64.0, 0.5], false);
        w.get_mut(pig).unwrap().entity.health = 5.0; // 5/10
        w.get_mut(wolf).unwrap().entity.health = 2.0; // 2/8
                                                      // Mooshroom stays full; then probe the clamp ends.
        let rs = w.render_states([0.5, 64.0, 0.5], 10.0);
        let frac = |kind: AnimalKind| {
            rs.iter()
                .find(|r| r.kind == kind)
                .expect("rendered")
                .health_frac
        };
        assert_eq!(frac(AnimalKind::Pig), 0.5);
        assert_eq!(frac(AnimalKind::Wolf), 0.25);
        assert_eq!(frac(AnimalKind::Mooshroom), 1.0);
        w.get_mut(moosh).unwrap().entity.health = 25.0; // overheal clamps
        w.get_mut(pig).unwrap().entity.health = -4.0; // dead-pending clamps
        let rs = w.render_states([0.5, 64.0, 0.5], 10.0);
        assert_eq!(
            rs.iter()
                .find(|r| r.kind == AnimalKind::Mooshroom)
                .unwrap()
                .health_frac,
            1.0
        );
        assert_eq!(
            rs.iter()
                .find(|r| r.kind == AnimalKind::Pig)
                .unwrap()
                .health_frac,
            0.0
        );
    }

    #[test]
    #[ignore = "timing harness; run with --ignored --nocapture"]
    fn bench_500_animals_tick_timing() {
        let world = FlatWorld;
        let mut w = AnimalWorld::new(4242);
        let kinds = [
            AnimalKind::Pig,
            AnimalKind::Sheep,
            AnimalKind::Cow,
            AnimalKind::Chicken,
            AnimalKind::Wolf,
        ];
        for n in 0..500u32 {
            let gx = (n % 25) as f64 * 4.0;
            let gz = (n / 25) as f64 * 4.0;
            let kind = kinds[(n as usize) % kinds.len()];
            let id = w.spawn(kind.params(), [gx + 0.5, 64.0, gz + 0.5], false);
            let state = w.get_mut(id).unwrap();
            state.scheduler = crate::animal_goals::species_scheduler(kind.params());
            state.entity.persistence_required = true;
        }
        let player = [50.5, 64.0, 40.5];
        let start = std::time::Instant::now();
        let mut event_count = 0usize;
        for _ in 0..200 {
            event_count += w.tick(&world, player, Some(296)).len();
        }
        let elapsed = start.elapsed();
        let mut checksum: u64 = 0xcbf2_9ce4_8422_2325;
        for a in w.animals.iter() {
            for v in a.entity.pos {
                checksum ^= v.to_bits();
                checksum = checksum.wrapping_mul(0x0000_0100_0000_01b3);
            }
            checksum ^= u64::from(a.entity.health.to_bits());
            checksum = checksum.wrapping_mul(0x0000_0100_0000_01b3);
        }
        eprintln!(
            "BENCH500 ticks=200 animals={} events={} elapsed_ms={} checksum={checksum:#018x}",
            w.len(),
            event_count,
            elapsed.as_millis()
        );
    }
    #[test]
    fn section_index_queries_match_brute_force_with_ties() {
        let mut w = AnimalWorld::new(99);
        // Symmetric pairs create exact distance ties; the grid and
        // negative coordinates exercise section-boundary floors.
        let spots: Vec<[f64; 3]> = vec![
            [0.5, 64.0, 0.5],
            [3.5, 64.0, 0.5],  // +3 x from 0 (tie pair)
            [-2.5, 64.0, 0.5], // -3 x from 0 (tie pair)
            [0.5, 67.0, 0.5],  // +3 y from 0 (tie triple)
            [0.5, 64.0, 3.5],  // +3 z from 0 (tie quad)
            [-17.5, 60.0, -33.25],
            [16.0, 64.0, 16.0], // exactly on section corners
            [15.9, 63.9, 15.9],
            [100.5, 64.0, -100.5],
            [-0.5, 64.0, -0.5],
        ];
        let kinds = [
            AnimalKind::Pig,
            AnimalKind::Sheep,
            AnimalKind::Cow,
            AnimalKind::Wolf,
            AnimalKind::Chicken,
        ];
        let mut ids = Vec::new();
        for (n, pos) in spots.iter().enumerate() {
            for rep in 0..4 {
                let kind = kinds[(n + rep) % kinds.len()];
                let id = w.spawn(kind.params(), *pos, false);
                w.get_mut(id).unwrap().love_ticks = 100;
                ids.push(id);
            }
        }
        assert_eq!(w.len(), 40);

        // Build index maps exactly as the tick-start rebuild does.
        let mut section_index: FastMap<SectionKey, Vec<u32>> = FastMap::default();
        let mut section_of: FastMap<u32, SectionKey> = FastMap::default();
        let mut id_to_idx: Vec<u32> = vec![u32::MAX];
        for (idx, a) in w.animals.iter().enumerate() {
            while id_to_idx.len() <= a.entity.id as usize {
                id_to_idx.push(u32::MAX);
            }
            id_to_idx[a.entity.id as usize] = idx as u32;
            let key = section_key_of(a.entity.pos);
            section_of.insert(a.entity.id, key);
            section_index.entry(key).or_default().push(a.entity.id);
        }

        let brute_nearest = |animals: &[AnimalState],
                             self_idx: usize,
                             range: f64,
                             pred: &dyn Fn(&AnimalState) -> bool|
         -> Option<[f64; 3]> {
            let from = animals[self_idx].entity.pos;
            let mut best: Option<([f64; 3], f64)> = None;
            for (j, a) in animals.iter().enumerate() {
                if j == self_idx || !pred(a) {
                    continue;
                }
                let d = dist(from, a.entity.pos);
                if d <= range && best.map_or(true, |(_, bd)| d < bd) {
                    best = Some((a.entity.pos, d));
                }
            }
            best.map(|(p, _)| p)
        };

        let mut scratch: Vec<u32> = Vec::new();
        let mut nearby: Vec<[f64; 3]> = Vec::new();
        for self_idx in 0..w.animals.len() {
            for range in [1.0, 2.0, 3.0, 8.0, 16.0, 40.0] {
                let got = nearest_where_indexed(
                    &w.animals,
                    &section_index,
                    &id_to_idx,
                    self_idx,
                    range,
                    &mut scratch,
                    |a| !a.is_baby && a.params.kind == AnimalKind::Pig && a.love_ticks > 0,
                );
                let want = brute_nearest(&w.animals, self_idx, range, &|a| {
                    !a.is_baby && a.params.kind == AnimalKind::Pig && a.love_ticks > 0
                });
                assert_eq!(got, want, "mate query self={self_idx} range={range}");

                let got = nearest_where_indexed(
                    &w.animals,
                    &section_index,
                    &id_to_idx,
                    self_idx,
                    range,
                    &mut scratch,
                    |a| a.params.kind == AnimalKind::Sheep,
                );
                let want = brute_nearest(&w.animals, self_idx, range, &|a| {
                    a.params.kind == AnimalKind::Sheep
                });
                assert_eq!(got, want, "kind query self={self_idx} range={range}");
            }
            // Nearby list equals the brute-force filtered spawn-order list.
            fill_nearby_indexed(
                &w.animals,
                &section_index,
                &id_to_idx,
                self_idx,
                &mut scratch,
                &mut nearby,
            );
            let from = w.animals[self_idx].entity.pos;
            let want: Vec<[f64; 3]> = w
                .animals
                .iter()
                .enumerate()
                .filter(|(j, a)| *j != self_idx && dist(from, a.entity.pos) <= NEARBY_QUERY_RADIUS)
                .map(|(_, a)| a.entity.pos)
                .collect();
            assert_eq!(nearby, want, "nearby list self={self_idx}");

            // Damage-style query against a few targets.
            for target in [[0.5, 64.0, 0.5], [3.5, 64.0, 0.5], [-17.5, 60.0, -33.25]] {
                let got = nearest_index_within_indexed(
                    &w.animals,
                    &section_index,
                    &id_to_idx,
                    self_idx,
                    target,
                    3.0,
                    &mut scratch,
                );
                let mut best: Option<(usize, f64)> = None;
                for (j, a) in w.animals.iter().enumerate() {
                    if j == self_idx {
                        continue;
                    }
                    let d = dist(a.entity.pos, target);
                    if d <= 3.0 && best.map_or(true, |(_, bd)| d < bd) {
                        best = Some((j, d));
                    }
                }
                assert_eq!(got, best.map(|(j, _)| j), "damage query self={self_idx}");
            }
        }
        let _ = &section_of;
        let _ = ids;
    }
}
