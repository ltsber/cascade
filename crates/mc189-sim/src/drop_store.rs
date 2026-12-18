//! World item entities (drops): pure, deterministic store.
//!
//! A [`DropStore`] owns every dropped-item entity in the world:
//! break drops, laid eggs and anything else that should sit on the
//! ground until a player picks it up. The store has no world or
//! render dependency: ground height comes in through the `ground_y`
//! closure on [`DropStore::tick`], and pickup crediting comes in
//! through the closure on [`DropStore::collect_with`].
//!
//! # Spawn velocities and RNG draw order
//!
//! Two spawn entry points exist:
//!
//! - [`DropStore::spawn`] / [`DropStore::spawn_with_cap`] use a
//!   deterministic counter cycle (zero RNG draws):
//!   `DIRECTIONS[id % 4] * 0.08` horizontally and `vel_y = 0.25`,
//!   where `id` is the new entity's id (ids start at 1).
//! - [`DropStore::spawn_seeded`] / [`DropStore::spawn_seeded_with_cap`]
//!   draw velocities from the caller's [`JavaRandom`]. The merge
//!   check runs FIRST: a stack that merges into an existing entity
//!   consumes zero RNG draws. For a new entity, three
//!   `next_double()` calls are drawn in X, Y, Z order:
//!   `vx = d * 0.2 - 0.1`, `vy = d * 0.2 + 0.1`,
//!   `vz = d * 0.2 - 0.1`.
//!
//! # Pickup rules
//!
//! An entity can be collected once `pickup_delay_ticks == 0` (10
//! ticks after spawn) and the player is close enough: horizontal
//! `dx² + dz² <= 1.0` and `|Δy| <= 1.0` (inclusive). Collection never
//! destroys an item it cannot credit: the crediting closure returns
//! how many individual items it took; zero leaves the entity
//! untouched, a partial credit decrements the stack and keeps the
//! remainder, and only a full credit removes the entity.
//!
//! [`JavaRandom`]: mc189_java_math::JavaRandom

use crate::inventory::ItemStack;
use mc189_core::ItemId;
use mc189_java_math::JavaRandom;
use mc189_registry::VanillaRegistry;

/// Ticks a freshly spawned entity waits before pickup is allowed.
pub const DROP_PICKUP_DELAY: u32 = 10;
/// Ticks a dropped entity lives before it despawns (5 minutes at 20 Hz).
pub const DROP_DESPAWN_TICKS: u32 = 6000;
/// Downward acceleration applied per tick.
pub const DROP_GRAVITY: f64 = 0.08;
/// Velocity multiplier applied to all three components per tick.
pub const DROP_DRAG: f64 = 0.98;
/// Resting centre height above the ground block's top surface.
pub const DROP_REST_LIFT: f64 = 0.125;
/// Merge-on-spawn centre distance (blocks) for matching stacks.
pub const DROP_MERGE_RADIUS: f64 = 0.5;
/// Default maximum stack size for merge-on-spawn.
pub const DROP_MERGE_MAX: u8 = 64;
/// Horizontal pickup radius (blocks) around the player.
pub const DROP_PICKUP_RADIUS: f64 = 1.0;
/// Maximum vertical pickup distance (blocks) from the player position.
pub const DROP_PICKUP_VERTICAL: f64 = 1.0;

/// Egg item id (`item.egg` in 1.8.9) and its stack cap.
const ITEM_EGG: u16 = 344;
const EGG_MAX_STACK: u8 = 16;

/// Horizontal spawn direction cycle for deterministic (zero-RNG) spawns.
const DIRECTIONS: [[f64; 2]; 4] = [[1.0, 0.0], [0.0, 1.0], [-1.0, 0.0], [0.0, -1.0]];

/// One dropped-item entity in the world.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DropEntity {
    pub id: u32,
    /// Centre position (blocks).
    pub pos: [f64; 3],
    /// Velocity (blocks per tick).
    pub vel: [f64; 3],
    /// Raw 1.8.9 item id.
    pub item: u16,
    /// Item subtype meta.
    pub damage: u16,
    /// Stack count (1..=max stack).
    pub count: u8,
    /// Merge cap recorded at spawn: the lesser of the call's
    /// explicit cap and the item's registry stack limit. Merges
    /// into this entity never grow past it.
    pub max_stack: u8,
    /// Ticks until pickup is allowed (counts down to 0).
    pub pickup_delay_ticks: u32,
    /// Ticks until the entity despawns (counts down to 0 -> removed).
    pub despawn_ticks_left: u32,
}

/// Pure world item-entity store.
#[derive(Debug, Clone)]
pub struct DropStore {
    entities: Vec<DropEntity>,
    next_id: u32,
}

impl Default for DropStore {
    fn default() -> Self {
        Self::new()
    }
}

impl DropStore {
    /// Empty store; entity ids start at 1.
    pub fn new() -> Self {
        Self {
            entities: Vec::new(),
            next_id: 1,
        }
    }

    /// Spawn `stack` at `pos` with the default stack cap (64) and
    /// deterministic zero-RNG velocities. Merges into the first
    /// matching entity within [`DROP_MERGE_RADIUS`] when the combined
    /// count fits; returns the absorbing entity's id, or the new
    /// entity's id. An empty stack spawns nothing and returns 0.
    pub fn spawn(&mut self, pos: [f64; 3], stack: &ItemStack) -> u32 {
        self.spawn_with_cap(pos, stack, DROP_MERGE_MAX)
    }

    /// [`DropStore::spawn`] with an explicit merge stack cap (e.g. 16
    /// for eggs), clamped to the item's registry stack limit.
    /// Deterministic velocities, zero RNG draws.
    pub fn spawn_with_cap(&mut self, pos: [f64; 3], stack: &ItemStack, max_stack: u8) -> u32 {
        self.spawn_inner(pos, stack, max_stack, None)
    }

    /// Spawn with velocities drawn from `rng` (three `next_double()`
    /// calls in X, Y, Z order). Merge-on-spawn runs first and consumes
    /// zero draws; an empty stack consumes zero draws and returns 0.
    pub fn spawn_seeded(&mut self, pos: [f64; 3], stack: &ItemStack, rng: &mut JavaRandom) -> u32 {
        self.spawn_seeded_with_cap(pos, stack, DROP_MERGE_MAX, rng)
    }

    /// [`DropStore::spawn_seeded`] with an explicit merge stack cap,
    /// clamped to the item's registry stack limit.
    pub fn spawn_seeded_with_cap(
        &mut self,
        pos: [f64; 3],
        stack: &ItemStack,
        max_stack: u8,
        rng: &mut JavaRandom,
    ) -> u32 {
        self.spawn_inner(pos, stack, max_stack, Some(rng))
    }

    /// Spawn a single laid egg with the registry stack cap (16) and
    /// deterministic velocities (zero RNG draws).
    pub fn spawn_egg(&mut self, pos: [f64; 3]) -> u32 {
        let stack = ItemStack::new(ITEM_EGG, 1, 0);
        self.spawn_with_cap(pos, &stack, EGG_MAX_STACK)
    }

    fn spawn_inner(
        &mut self,
        pos: [f64; 3],
        stack: &ItemStack,
        max_stack: u8,
        rng: Option<&mut JavaRandom>,
    ) -> u32 {
        if stack.is_empty() || stack.count == 0 {
            return 0;
        }
        // Merge-on-spawn: first matching entity in range whose
        // combined count fits that entity's own stack cap absorbs
        // the stack (never the new call's cap: an existing 16-cap
        // egg stack must not grow to 64 through a generic spawn).
        // Runs before any velocity draw so merged stacks consume
        // zero RNG.
        let merge_limit = DROP_MERGE_RADIUS * DROP_MERGE_RADIUS;
        for entity in &mut self.entities {
            if entity.item == stack.id && entity.damage == stack.damage {
                let dx = entity.pos[0] - pos[0];
                let dy = entity.pos[1] - pos[1];
                let dz = entity.pos[2] - pos[2];
                if dx * dx + dy * dy + dz * dz <= merge_limit
                    && u16::from(entity.count) + u16::from(stack.count)
                        <= u16::from(entity.max_stack)
                {
                    entity.count += stack.count;
                    return entity.id;
                }
            }
        }
        let registry_cap = VanillaRegistry::max_stack(ItemId::new(stack.id));
        let cap = max_stack.min(registry_cap);
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        let vel = match rng {
            Some(rng) => {
                let dx = rng.next_double();
                let dy = rng.next_double();
                let dz = rng.next_double();
                [dx * 0.2 - 0.1, dy * 0.2 + 0.1, dz * 0.2 - 0.1]
            }
            None => {
                let dir = DIRECTIONS[(id % 4) as usize];
                [dir[0] * 0.08, 0.25, dir[1] * 0.08]
            }
        };
        self.entities.push(DropEntity {
            id,
            pos,
            vel,
            item: stack.id,
            damage: stack.damage,
            count: stack.count,
            max_stack: cap,
            pickup_delay_ticks: DROP_PICKUP_DELAY,
            despawn_ticks_left: DROP_DESPAWN_TICKS,
        });
        id
    }

    /// Advance every entity one tick: gravity, drag, move, ground
    /// rest, pickup-delay/despawn countdown and despawn removal.
    ///
    /// `ground_y(x, z)` returns the top surface Y of the column at
    /// `(x, z)`, or `None` when no ground exists there (entity keeps
    /// falling). An entity resting on ground has zero velocity.
    pub fn tick(&mut self, ground_y: &dyn Fn(f64, f64) -> Option<f64>) {
        for entity in &mut self.entities {
            entity.vel[1] -= DROP_GRAVITY;
            entity.vel[0] *= DROP_DRAG;
            entity.vel[1] *= DROP_DRAG;
            entity.vel[2] *= DROP_DRAG;
            entity.pos[0] += entity.vel[0];
            entity.pos[1] += entity.vel[1];
            entity.pos[2] += entity.vel[2];
            if let Some(gy) = ground_y(entity.pos[0], entity.pos[2]) {
                if entity.pos[1] <= gy + DROP_REST_LIFT && entity.vel[1] <= 0.0 {
                    entity.pos[1] = gy + DROP_REST_LIFT;
                    entity.vel = [0.0, 0.0, 0.0];
                }
            }
            entity.pickup_delay_ticks = entity.pickup_delay_ticks.saturating_sub(1);
            entity.despawn_ticks_left = entity.despawn_ticks_left.saturating_sub(1);
        }
        self.entities.retain(|e| e.despawn_ticks_left > 0);
    }

    /// Collect pickup-ready entities whose item passes `creditable`
    /// (full stack credited). Non-creditable, delayed or out-of-range
    /// entities are never removed.
    pub fn collect(
        &mut self,
        player_pos: [f64; 3],
        creditable: &dyn Fn(u16) -> bool,
    ) -> Vec<DropEntity> {
        self.collect_with(player_pos, |entity| {
            if creditable(entity.item) {
                u32::from(entity.count)
            } else {
                0
            }
        })
    }

    /// Collect pickup-ready entities in range, asking `credit` how
    /// many individual items it took (clamped to the stack count).
    ///
    /// - `credit` returns 0: entity stays untouched.
    /// - Partial credit: the stored count is decremented and the
    ///   remainder stays in place.
    /// - Full credit: the entity is removed.
    ///
    /// Returns one record per credited pickup in id order; for a
    /// partial credit the returned record's `count` is the credited
    /// amount.
    pub fn collect_with(
        &mut self,
        player_pos: [f64; 3],
        mut credit: impl FnMut(&DropEntity) -> u32,
    ) -> Vec<DropEntity> {
        let mut picked = Vec::new();
        let mut i = 0usize;
        while i < self.entities.len() {
            let entity = self.entities[i];
            if entity.pickup_delay_ticks == 0 && in_pickup_range(entity.pos, player_pos) {
                let credited = credit(&entity).min(u32::from(entity.count));
                if credited > 0 {
                    let mut taken = entity;
                    taken.count = credited as u8;
                    picked.push(taken);
                    if credited == u32::from(entity.count) {
                        self.entities.remove(i);
                        continue;
                    }
                    self.entities[i].count -= credited as u8;
                }
            }
            i += 1;
        }
        picked
    }

    /// Live entities in id order.
    pub fn entities(&self) -> &[DropEntity] {
        &self.entities
    }

    /// Mutable access for tests/seeding.
    pub fn entities_mut(&mut self) -> &mut [DropEntity] {
        &mut self.entities
    }

    pub fn len(&self) -> usize {
        self.entities.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entities.is_empty()
    }
}

fn in_pickup_range(pos: [f64; 3], player_pos: [f64; 3]) -> bool {
    let dx = pos[0] - player_pos[0];
    let dz = pos[2] - player_pos[2];
    dx * dx + dz * dz <= DROP_PICKUP_RADIUS * DROP_PICKUP_RADIUS
        && (pos[1] - player_pos[1]).abs() <= DROP_PICKUP_VERTICAL
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat_ground(_x: f64, _z: f64) -> Option<f64> {
        Some(64.0)
    }

    fn no_ground(_x: f64, _z: f64) -> Option<f64> {
        None
    }

    #[test]
    fn spawn_merges_within_radius_and_cap() {
        let mut store = DropStore::new();
        let pos = [1.0, 65.0, 1.0];
        let id1 = store.spawn(pos, &ItemStack::new(3, 10, 0));
        assert_eq!(id1, 1);
        assert_eq!(store.len(), 1);
        let e = store.entities()[0];
        assert_eq!(e.item, 3);
        assert_eq!(e.count, 10);
        assert_eq!(e.pickup_delay_ticks, DROP_PICKUP_DELAY);
        assert_eq!(e.despawn_ticks_left, DROP_DESPAWN_TICKS);

        // Same item within 0.5 blocks merges into the same entity.
        let id2 = store.spawn([1.2, 65.1, 1.0], &ItemStack::new(3, 5, 0));
        assert_eq!(id2, id1);
        assert_eq!(store.len(), 1);
        assert_eq!(store.entities()[0].count, 15);

        // Different damage does not merge.
        let id3 = store.spawn(pos, &ItemStack::new(3, 1, 1));
        assert_ne!(id3, id1);
        assert_eq!(store.len(), 2);

        // Different item does not merge.
        let id4 = store.spawn(pos, &ItemStack::new(4, 1, 0));
        assert_ne!(id4, id1);
        assert_eq!(store.len(), 3);

        // Out of range does not merge.
        let id5 = store.spawn([1.6, 65.0, 1.0], &ItemStack::new(3, 1, 0));
        assert_ne!(id5, id1);
        assert_eq!(store.len(), 4);

        // Cap: 15 + 50 > 64 creates a new entity.
        let id6 = store.spawn(pos, &ItemStack::new(3, 50, 0));
        assert_ne!(id6, id1);
        assert_eq!(store.len(), 5);
        // 15 + 49 == 64 merges into the first matching entity.
        let id7 = store.spawn(pos, &ItemStack::new(3, 49, 0));
        assert_eq!(id7, id1);
        assert_eq!(store.entities()[0].count, 64);

        // Empty stack spawns nothing and consumes no id.
        let before = store.entities().len();
        assert_eq!(store.spawn(pos, &ItemStack::new(3, 0, 0)), 0);
        assert_eq!(store.spawn(pos, &ItemStack::new(0, 1, 0)), 0);
        assert_eq!(store.entities().len(), before);
    }

    #[test]
    fn spawn_with_cap_honours_registry_limit() {
        let mut store = DropStore::new();
        let pos = [0.0, 64.0, 0.0];
        let id = store.spawn_with_cap(pos, &ItemStack::new(344, 10, 0), 16);
        assert_eq!(id, 1);
        // 10 + 6 fits the 16 cap.
        assert_eq!(
            store.spawn_with_cap(pos, &ItemStack::new(344, 6, 0), 16),
            id
        );
        assert_eq!(store.entities()[0].count, 16);
        // 16 + 1 does not fit; new entity.
        assert_ne!(
            store.spawn_with_cap(pos, &ItemStack::new(344, 1, 0), 16),
            id
        );
        assert_eq!(store.len(), 2);
    }

    #[test]
    fn merge_cap_uses_existing_entity_registry_limit() {
        let mut store = DropStore::new();
        let pos = [0.0, 64.0, 0.0];
        // Egg entity explicitly spawned with the 16 cap.
        let egg = store.spawn_with_cap(pos, &ItemStack::new(344, 10, 0), 16);
        assert_eq!(store.entities()[0].max_stack, 16);
        // A generic (default 64) spawn of the same item merges only up
        // to the existing entity's cap: 10 + 6 == 16 still fits...
        assert_eq!(store.spawn(pos, &ItemStack::new(344, 6, 0)), egg);
        assert_eq!(store.entities()[0].count, 16);
        // ...while 16 + 1 does not fit, despite the call's 64 cap.
        let next = store.spawn(pos, &ItemStack::new(344, 1, 0));
        assert_ne!(next, egg);
        assert_eq!(store.entities().len(), 2);
        assert_eq!(store.entities()[1].count, 1);
        assert_eq!(store.entities()[1].max_stack, 16);

        // An entity first created through the generic spawn also takes
        // the item's registry cap (egg = 16), never the call's 64.
        let mut fresh = DropStore::new();
        let first = fresh.spawn(pos, &ItemStack::new(344, 10, 0));
        assert_eq!(fresh.entities()[0].max_stack, 16);
        assert_ne!(fresh.spawn(pos, &ItemStack::new(344, 7, 0)), first);
        assert_eq!(fresh.entities()[0].count, 10);

        // A stricter explicit cap than the registry limit is kept.
        let mut strict = DropStore::new();
        strict.spawn_with_cap(pos, &ItemStack::new(3, 5, 0), 8);
        assert_eq!(strict.entities()[0].max_stack, 8);
        assert_ne!(strict.spawn(pos, &ItemStack::new(3, 4, 0)), 1);
        assert_eq!(strict.entities()[0].count, 5);
        // 5 + 3 fits the recorded 8 cap even through a default spawn.
        assert_eq!(strict.spawn(pos, &ItemStack::new(3, 3, 0)), 1);
        assert_eq!(strict.entities()[0].count, 8);
    }

    #[test]
    fn deterministic_spawn_velocities_cycle_and_no_rng() {
        let mut store = DropStore::new();
        let stack = ItemStack::new(1, 1, 0);
        // Distinct positions (outside merge radius) so each spawn is
        // its own entity with the next cyclic velocity.
        let ids: Vec<u32> = (0..4)
            .map(|i| store.spawn([i as f64 * 2.0, 64.0, 0.0], &stack))
            .collect();
        assert_eq!(ids, vec![1, 2, 3, 4]);
        // Direction cycles by entity id (id % 4): ids 1..=4 map to
        // directions 1, 2, 3, 0.
        let expected = [
            [0.0, 0.25, 0.08],
            [-0.08, 0.25, 0.0],
            [0.0, 0.25, -0.08],
            [0.08, 0.25, 0.0],
        ];
        for (entity, want) in store.entities().iter().zip(expected) {
            assert_eq!(entity.vel, want);
        }

        // Twin stores fed the same spawns evolve identically.
        let mut a = DropStore::new();
        let mut b = DropStore::new();
        for i in 0..8 {
            let p = [i as f64, 70.0, 0.0];
            a.spawn(p, &ItemStack::new(3, 1, 0));
            b.spawn(p, &ItemStack::new(3, 1, 0));
        }
        for _ in 0..30 {
            a.tick(&flat_ground);
            b.tick(&flat_ground);
        }
        assert_eq!(a.entities(), b.entities());
    }

    #[test]
    fn seeded_spawn_draw_order_and_merge_consumes_zero_rng() {
        let mut store = DropStore::new();
        let mut rng = JavaRandom::new(12345);
        let mut expect_rng = JavaRandom::new(12345);
        let pos = [0.0, 70.0, 0.0];
        let id = store.spawn_seeded(pos, &ItemStack::new(3, 2, 0), &mut rng);
        let ex = expect_rng.next_double();
        let ey = expect_rng.next_double();
        let ez = expect_rng.next_double();
        assert_eq!(
            store.entities()[0].vel,
            [ex * 0.2 - 0.1, ey * 0.2 + 0.1, ez * 0.2 - 0.1]
        );
        assert_eq!(id, 1);

        // Merge consumes zero RNG draws: the next new entity's velocity
        // uses the next three draws, not four through six.
        let merged = store.spawn_seeded(pos, &ItemStack::new(3, 3, 0), &mut rng);
        assert_eq!(merged, id);
        assert_eq!(store.entities()[0].count, 5);
        store.spawn_seeded([10.0, 70.0, 0.0], &ItemStack::new(4, 1, 0), &mut rng);
        let ax = expect_rng.next_double();
        let ay = expect_rng.next_double();
        let az = expect_rng.next_double();
        assert_eq!(
            store.entities()[1].vel,
            [ax * 0.2 - 0.1, ay * 0.2 + 0.1, az * 0.2 - 0.1]
        );

        // Empty stack draws nothing.
        let mut rng2 = JavaRandom::new(99);
        let mut rng2_expect = JavaRandom::new(99);
        assert_eq!(
            store.spawn_seeded(pos, &ItemStack::new(3, 0, 0), &mut rng2),
            0
        );
        store.spawn_seeded([50.0, 70.0, 0.0], &ItemStack::new(5, 1, 0), &mut rng2);
        let dx = rng2_expect.next_double();
        let dy = rng2_expect.next_double();
        let dz = rng2_expect.next_double();
        let last = store.entities().last().unwrap();
        assert_eq!(last.vel, [dx * 0.2 - 0.1, dy * 0.2 + 0.1, dz * 0.2 - 0.1]);
    }

    #[test]
    fn tick_falls_and_rests_on_ground() {
        let mut store = DropStore::new();
        // Spawn above ground at 64.
        store.spawn([0.5, 67.0, 0.5], &ItemStack::new(3, 1, 0));
        let mut rested_at = None;
        for tick in 1..=200 {
            store.tick(&flat_ground);
            let e = store.entities()[0];
            if e.vel == [0.0, 0.0, 0.0] {
                rested_at = Some((tick, e.pos));
                break;
            }
        }
        let (tick, pos) = rested_at.expect("entity must come to rest");
        assert!(tick > 1, "took at least a tick to fall");
        assert!((pos[1] - (64.0 + DROP_REST_LIFT)).abs() < 1e-9);
        // Further ticks keep it resting at the same height.
        store.tick(&flat_ground);
        let e = store.entities()[0];
        assert_eq!(e.pos[1], pos[1]);
        assert_eq!(e.vel, [0.0, 0.0, 0.0]);
    }

    #[test]
    fn tick_no_ground_keeps_falling() {
        let mut store = DropStore::new();
        store.spawn([0.0, 70.0, 0.0], &ItemStack::new(3, 1, 0));
        // Spawn pops upward first (vel y=+0.25); gravity wins within
        // a few ticks, so assert the net fall after 20 ticks.
        for _ in 0..20 {
            store.tick(&no_ground);
        }
        let e = store.entities()[0];
        assert!(
            e.pos[1] < 70.0,
            "keeps falling without ground: y={}",
            e.pos[1]
        );
        assert!(e.vel[1] < 0.0);
    }

    #[test]
    fn pickup_delay_radius_and_vertical_boundaries() {
        let mut store = DropStore::new();
        // Ground far below so physics does not move it during delay.
        store.spawn([0.0, 10.0, 0.0], &ItemStack::new(3, 1, 0));
        let player = [0.0, 10.0, 0.0];
        // During the first 10 ticks pickup is refused.
        for _ in 0..DROP_PICKUP_DELAY {
            assert!(store.collect(player, &|_| true).is_empty());
            store.tick(&no_ground);
        }
        // Physics moved it; reset for boundary checks.
        let id = store.entities()[0].id;
        let e = &mut store.entities_mut()[0];
        e.pos = [0.0, 10.0, 0.0];
        e.vel = [0.0, 0.0, 0.0];
        e.pickup_delay_ticks = 0;
        e.despawn_ticks_left = DROP_DESPAWN_TICKS;
        assert_eq!(store.entities()[0].id, id);

        // Horizontal dist² == 1.0 collects (inclusive).
        store.entities_mut()[0].pos = [1.0, 10.0, 0.0];
        // Non-creditable leaves it in place.
        assert!(store.collect(player, &|_| false).is_empty());
        assert_eq!(store.len(), 1);
        let picked = store.collect(player, &|_| true);
        assert_eq!(picked.len(), 1);
        assert!(store.is_empty());

        // dist² = 1.0001 does not collect.
        store.spawn([0.0, 10.0, 0.0], &ItemStack::new(3, 1, 0));
        store.entities_mut()[0].pickup_delay_ticks = 0;
        store.entities_mut()[0].pos = [1.00005, 10.0, 0.0];
        assert!(store.collect(player, &|_| true).is_empty());
        assert_eq!(store.len(), 1);

        // Vertical boundary: |Δy| == 1.0 collects, > 1.0 does not.
        store.entities_mut()[0].pos = [0.0, 11.0, 0.0];
        assert_eq!(store.collect(player, &|_| true).len(), 1);
        store.spawn([0.0, 10.0, 0.0], &ItemStack::new(3, 1, 0));
        store.entities_mut()[0].pickup_delay_ticks = 0;
        store.entities_mut()[0].pos = [0.0, 11.0001, 0.0];
        assert!(store.collect(player, &|_| true).is_empty());

        // Delayed entity is never removed even when in range.
        store.entities_mut()[0].pos = [0.0, 10.0, 0.0];
        store.entities_mut()[0].pickup_delay_ticks = 1;
        assert!(store.collect(player, &|_| true).is_empty());
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn collect_with_handles_zero_and_partial_credit() {
        let mut store = DropStore::new();
        store.spawn([0.0, 10.0, 0.0], &ItemStack::new(3, 5, 0));
        store.entities_mut()[0].pickup_delay_ticks = 0;
        let player = [0.0, 10.0, 0.0];

        // Zero credit leaves the entity untouched.
        let picked = store.collect_with(player, |_| 0);
        assert!(picked.is_empty());
        assert_eq!(store.len(), 1);
        assert_eq!(store.entities()[0].count, 5);

        // Partial credit: 2 of 5 taken, remainder stays.
        let picked = store.collect_with(player, |_| 2);
        assert_eq!(picked.len(), 1);
        assert_eq!(picked[0].count, 2);
        assert_eq!(store.entities()[0].count, 3);
        assert_eq!(store.entities()[0].id, picked[0].id);

        // Over-credit is clamped to the remaining count.
        let picked = store.collect_with(player, |_| 99);
        assert_eq!(picked.len(), 1);
        assert_eq!(picked[0].count, 3);
        assert!(store.is_empty());
    }

    #[test]
    fn despawn_after_lifetime_and_id_order() {
        let mut store = DropStore::new();
        store.spawn([0.0, 64.0, 0.0], &ItemStack::new(3, 1, 0));
        store.spawn([2.0, 64.0, 0.0], &ItemStack::new(4, 1, 0));
        store.spawn([4.0, 64.0, 0.0], &ItemStack::new(5, 1, 0));
        // Seed short fuses rather than running 6000 physics ticks.
        store.entities_mut()[0].despawn_ticks_left = 2;
        store.entities_mut()[1].despawn_ticks_left = 100;
        store.entities_mut()[2].despawn_ticks_left = 100;

        store.tick(&no_ground);
        assert_eq!(store.entities()[0].despawn_ticks_left, 1);
        assert_eq!(store.len(), 3);
        store.tick(&no_ground);
        assert_eq!(store.len(), 2);
        assert_eq!(store.entities()[0].id, 2);
        assert_eq!(store.entities()[1].id, 3);

        // Full lifetime countdown on a store with no physics assertions.
        let mut lifetime = DropStore::new();
        lifetime.spawn([0.0, 64.0, 0.0], &ItemStack::new(3, 1, 0));
        for tick in 1..DROP_DESPAWN_TICKS {
            lifetime.tick(&no_ground);
            assert_eq!(lifetime.len(), 1, "alive at tick {tick}");
            assert_eq!(
                lifetime.entities()[0].despawn_ticks_left,
                DROP_DESPAWN_TICKS - tick
            );
        }
        lifetime.tick(&no_ground);
        assert!(lifetime.is_empty(), "despawns at tick 6000");

        // Pickup order follows id order (Vec order).
        let mut order = DropStore::new();
        order.spawn([0.0, 10.0, 0.0], &ItemStack::new(3, 1, 0));
        order.spawn([0.1, 10.0, 0.0], &ItemStack::new(4, 1, 0));
        order.spawn([0.2, 10.0, 0.0], &ItemStack::new(5, 1, 0));
        for e in order.entities_mut() {
            e.pickup_delay_ticks = 0;
        }
        let picked = order.collect([0.0, 10.0, 0.0], &|_| true);
        assert_eq!(
            picked.iter().map(|e| e.id).collect::<Vec<_>>(),
            vec![1, 2, 3]
        );
    }
}
