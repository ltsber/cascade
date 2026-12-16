//! Pure fluid-flow simulation, vanilla 1.8.9
//! metas: flowing water 8 / still water 9, flowing lava 10 / still
//! lava 11; meta 0..=7 is the spread level, meta >= 8 (`FALLING_META`)
//! is falling. This module only computes writes from a snapshot:
//! reads go through the caller-supplied `access` closure and the
//! caller applies the returned [`FluidWrite`]s, so every decision in
//! one call sees the same pre-tick world (one step per period, no
//! chaining within a tick). No RNG, integer-only, deterministic.
//!
//! Caller contract (integrator): supply every fluid cell
//! position in `cells` (e.g. a rescanned fluid cache) and an `access`
//! that answers for any neighbour position, including just outside
//! the scanned region. Region edges are the adapter's decision: a
//! neighbour outside loaded chunks reads as whatever the adapter
//! returns (air => a write may be emitted there and the caller
//! drops/applies it grouped by chunk; solid => flow stops). Writes
//! only ever target `y in 0..=255`.
//!
//! Per-cell rules (neighbour order `+x,-x,+z,-z`):
//! - Gating: water cells act only when `tick % 5 == 0`, lava only
//!   when `tick % 30 == 0` (tick 0 is a period boundary for both).
//!   Level inputs: a still/source cell and a falling cell both have
//!   spread-level 0; a flowing cell's spread-level is its meta.
//! - Interact (exclusive for the cell): flowing into an other-family
//!   fluid converts the *target* — lava into water => obsidian
//!   (49,0), water into lava => stone (1,0); the vanilla
//!   still/flowing distinctions (and cobblestone) are deferred.
//!   Down-interact is checked before sideways-interact.
//!   At a lava tick both families act on the same snapshot, so a
//!   lava/water pair in contact converts both cells this tick.
//! - Down: air below => below becomes flowing meta 8 (falling).
//! - Falling-ize: a flowing, non-falling cell with air below and no
//!   same-family fluid above becomes falling meta 8 itself (its
//!   down-write still happens the same tick).
//! - Settle: a falling cell whose below is blocked (solid, or — via
//!   the interact path — never same-family fluid) becomes flowing
//!   meta = min(feeders) <= 7, default 0. Feeders: same-family
//!   above contributes its level (falling above => 0); same-family
//!   horizontal neighbours contribute spread-level + 1 (<= 7 only).
//! - Decay: a flowing non-falling cell with blocked below takes
//!   meta = min(feeders), or air when it has no feeder; a dying
//!   (air) cell does not spread sideways this tick. Still/source
//!   cells never decay and keep pouring sideways/down forever.
//!   Unsupported cells therefore retract over several periods:
//!   levels rise tick by tick toward the min-feeder equilibrium
//!   until no feeder <= 7 remains, then the cell becomes air.
//! - Sideways: a surviving cell with blocked below writes its
//!   spread-level + 1 (<= 7) into air neighbours, using the
//!   snapshot spread-level even if it settled/decayed this tick.
//!   "Blocked below" excludes air and same-family fluid below, so a
//!   falling column settles only onto its bottom cell and upper
//!   cells stay falling above the settled flowing cell.
//!
//! Candidate writes are merged in a `BTreeMap` by position with
//! priority INTERACT(0) < DOWN(1) < SETTLE/DECAY/FALLING-IZE(2) <
//! SIDEWAYS(3): a lower priority number wins a contested target,
//! ties keep the write from the earliest cell in processing order
//! (cells sorted `x` asc, `z` asc, `y` desc, deduplicated). Output
//! is sorted by `(x, y, z)` and deduplicated. Air writes
//! (`BlockState::AIR`) in the output mean removal.

use std::collections::BTreeMap;

use mc189_core::{BlockId, BlockState};

/// Water cells act every 5 ticks (`tick % 5 == 0`).
pub const WATER_TICK_PERIOD: u64 = 5;
/// Lava cells act every 30 ticks (`tick % 30 == 0`).
pub const LAVA_TICK_PERIOD: u64 = 30;
/// Metadata written for a falling fluid cell (flowing id + 8).
pub const FALLING_META: u8 = 8;

/// Highest spread level a sideways/settle/decay write may carry.
const MAX_LEVEL: u8 = 7;

const PRIO_INTERACT: u8 = 0;
const PRIO_DOWN: u8 = 1;
const PRIO_SELF: u8 = 2;
const PRIO_SIDE: u8 = 3;

/// Horizontal neighbour offsets in this order: (+x,-x,+z,-z).
const SIDE_DIRS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

/// One snapshot write produced by [`tick_fluids`]; `AIR` = removal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FluidWrite {
    pub pos: (i32, i32, i32),
    pub state: BlockState,
}

/// Fluid family for a block id: water `8|9 -> Some(8)`, lava
/// `10|11 -> Some(10)` (the flowing id), anything else `None`.
pub fn fluid_family(id: u8) -> Option<u8> {
    match id {
        8 | 9 => Some(8),
        10 | 11 => Some(10),
        _ => None,
    }
}

/// Whether the state is any fluid cell (ids 8..=11).
pub fn is_fluid_state(state: BlockState) -> bool {
    fluid_family(state.id().get()).is_some()
}

fn bs(id: u8, meta: u8) -> BlockState {
    BlockState::new(BlockId(id), meta)
}

fn still_id(family: u8) -> u8 {
    family + 1
}

fn is_source(state: BlockState, family: u8) -> bool {
    state.id().get() == still_id(family)
}

fn is_flowing(state: BlockState, family: u8) -> bool {
    state.id().get() == family
}

fn is_falling(state: BlockState, family: u8) -> bool {
    is_flowing(state, family) && state.meta() >= FALLING_META
}

/// Spread-level of a fluid cell: source and falling cells are 0,
/// flowing cells carry their meta level. Caller guarantees fluid.
fn spread_level(state: BlockState, family: u8) -> u8 {
    if is_source(state, family) || is_falling(state, family) {
        0
    } else {
        state.meta() & 7
    }
}

/// Minimum feeder level for the cell at `pos`: same-family
/// above contributes its level (falling => 0), horizontal same-family
/// neighbours contribute spread-level + 1 when that is <= 7.
fn expected_level(
    access: &dyn Fn(i32, i32, i32) -> BlockState,
    pos: (i32, i32, i32),
    family: u8,
) -> Option<u8> {
    let (x, y, z) = pos;
    let mut best: Option<u8> = None;
    let mut offer = |v: u8| {
        best = Some(match best {
            Some(b) => b.min(v),
            None => v,
        });
    };
    if y < 255 {
        let above = access(x, y + 1, z);
        if fluid_family(above.id().get()) == Some(family) {
            offer(spread_level(above, family));
        }
    }
    for (dx, dz) in SIDE_DIRS {
        let n = access(x + dx, y, z + dz);
        if fluid_family(n.id().get()) == Some(family) {
            let cand = spread_level(n, family) + 1;
            if cand <= MAX_LEVEL {
                offer(cand);
            }
        }
    }
    best
}

fn offer(
    map: &mut BTreeMap<(i32, i32, i32), (u8, BlockState)>,
    pos: (i32, i32, i32),
    prio: u8,
    state: BlockState,
) {
    match map.entry(pos) {
        std::collections::btree_map::Entry::Occupied(mut e) => {
            if prio < e.get().0 {
                e.insert((prio, state));
            }
        }
        std::collections::btree_map::Entry::Vacant(e) => {
            e.insert((prio, state));
        }
    }
}

/// Advance every listed fluid cell one snapshot step for `tick`.
/// See the module docs for the exact rules, gating and priorities.
pub fn tick_fluids(
    access: &dyn Fn(i32, i32, i32) -> BlockState,
    cells: &[(i32, i32, i32)],
    tick: u64,
) -> Vec<FluidWrite> {
    // Idle-period fast exit: water acts only on `tick % 5 == 0` and
    // lava only on `tick % 30 == 0` (a multiple of 30 is a multiple
    // of 5), so on every other tick each cell would be gated out
    // individually. Return before copying/sorting the cell list or
    // touching the world; the result is identical.
    if tick % WATER_TICK_PERIOD != 0 {
        return Vec::new();
    }
    let mut sorted: Vec<(i32, i32, i32)> = cells.to_vec();
    sorted.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.2.cmp(&b.2))
            .then_with(|| b.1.cmp(&a.1))
    });
    sorted.dedup();

    let mut map: BTreeMap<(i32, i32, i32), (u8, BlockState)> = BTreeMap::new();

    for pos in sorted {
        let (x, y, z) = pos;
        if !(0..=255).contains(&y) {
            continue;
        }
        let state = access(x, y, z);
        let Some(family) = fluid_family(state.id().get()) else {
            continue;
        };
        if family == 8 && tick % WATER_TICK_PERIOD != 0 {
            continue;
        }
        if family == 10 && tick % LAVA_TICK_PERIOD != 0 {
            continue;
        }

        let below: Option<BlockState> = if y > 0 {
            Some(access(x, y - 1, z))
        } else {
            None
        };
        let below_air = matches!(below, Some(s) if s.is_air());
        let below_family = below.and_then(|s| fluid_family(s.id().get()));
        let below_same = below_family == Some(family);
        let below_other = below_family.is_some() && !below_same;
        // Blocked = solid below (y == 0 counts blocked: no world
        // below). Same-family fluid below is not blocked (falling
        // columns / pool surfaces rest on it); other-family below
        // is handled exclusively by the interact rule below.
        let below_blocked = !below_air && !below_same;

        // INTERACT: down target first, then sideways neighbours.
        let mut interact: Option<((i32, i32, i32), u8)> = None;
        if below_other {
            interact = Some(((x, y - 1, z), if family == 10 { 49 } else { 1 }));
        } else {
            for (dx, dz) in SIDE_DIRS {
                let n = access(x + dx, y, z + dz);
                let nf = fluid_family(n.id().get());
                if nf.is_some() && nf != Some(family) {
                    interact = Some(((x + dx, y, z + dz), if family == 10 { 49 } else { 1 }));
                    break;
                }
            }
        }
        if let Some((tpos, product_id)) = interact {
            offer(&mut map, tpos, PRIO_INTERACT, bs(product_id, 0));
            continue;
        }

        // DOWN: beats sideways (sideways requires blocked below).
        if below_air {
            offer(&mut map, (x, y - 1, z), PRIO_DOWN, bs(family, FALLING_META));
        }

        // Self transitions: falling-ize / settle / decay.
        let mut dying = false;
        if is_falling(state, family) {
            if below_blocked {
                let lvl = expected_level(access, pos, family)
                    .unwrap_or(0)
                    .min(MAX_LEVEL);
                offer(&mut map, pos, PRIO_SELF, bs(family, lvl));
            }
        } else if is_flowing(state, family) {
            if below_air {
                let above_same =
                    y < 255 && fluid_family(access(x, y + 1, z).id().get()) == Some(family);
                if !above_same {
                    offer(&mut map, pos, PRIO_SELF, bs(family, FALLING_META));
                }
            } else if below_blocked {
                match expected_level(access, pos, family) {
                    None => {
                        offer(&mut map, pos, PRIO_SELF, BlockState::AIR);
                        dying = true;
                    }
                    Some(lvl) if lvl != state.meta() => {
                        offer(&mut map, pos, PRIO_SELF, bs(family, lvl));
                    }
                    Some(_) => {}
                }
            }
        }
        // Still/source cells never self-transition.

        // SIDEWAYS: surviving cells with blocked below.
        if below_blocked && !dying {
            let lvl = spread_level(state, family) + 1;
            if lvl <= MAX_LEVEL {
                for (dx, dz) in SIDE_DIRS {
                    let n = access(x + dx, y, z + dz);
                    if n.is_air() {
                        offer(&mut map, (x + dx, y, z + dz), PRIO_SIDE, bs(family, lvl));
                    }
                }
            }
        }
    }

    map.into_iter()
        .map(|(pos, (_, state))| FluidWrite { pos, state })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeSet, HashMap};

    type World = HashMap<(i32, i32, i32), BlockState>;
    type Pos = (i32, i32, i32);

    fn floor(world: &mut World, y: i32, x0: i32, x1: i32, z0: i32, z1: i32) {
        for x in x0..=x1 {
            for z in z0..=z1 {
                world.insert((x, y, z), bs(1, 0));
            }
        }
    }

    fn fluid_cells(world: &World) -> Vec<Pos> {
        world
            .keys()
            .copied()
            .filter(|p| is_fluid_state(world[p]))
            .collect()
    }

    fn apply(world: &mut World, writes: &[FluidWrite]) {
        for w in writes {
            if w.state.is_air() {
                world.remove(&w.pos);
            } else {
                world.insert(w.pos, w.state);
            }
        }
    }

    fn step(world: &mut World, tick: u64) -> Vec<FluidWrite> {
        let cells = fluid_cells(world);
        let writes = tick_fluids(
            &|x: i32, y: i32, z: i32| world.get(&(x, y, z)).copied().unwrap_or(BlockState::AIR),
            &cells,
            tick,
        );
        apply(world, &writes);
        writes
    }

    fn direct(world: &World, cells: &[Pos], tick: u64) -> Vec<FluidWrite> {
        tick_fluids(
            &|x: i32, y: i32, z: i32| world.get(&(x, y, z)).copied().unwrap_or(BlockState::AIR),
            cells,
            tick,
        )
    }

    fn w(pos: Pos, id: u8, meta: u8) -> FluidWrite {
        FluidWrite {
            pos,
            state: bs(id, meta),
        }
    }

    fn wset(writes: &[FluidWrite]) -> BTreeSet<FluidWrite> {
        writes.iter().copied().collect()
    }

    fn at(world: &World, pos: Pos) -> BlockState {
        world.get(&pos).copied().unwrap_or(BlockState::AIR)
    }

    #[test]
    fn api_constants_and_family_mapping() {
        assert_eq!(WATER_TICK_PERIOD, 5);
        assert_eq!(LAVA_TICK_PERIOD, 30);
        assert_eq!(FALLING_META, 8);
        assert_eq!(fluid_family(8), Some(8));
        assert_eq!(fluid_family(9), Some(8));
        assert_eq!(fluid_family(10), Some(10));
        assert_eq!(fluid_family(11), Some(10));
        assert_eq!(fluid_family(0), None);
        assert_eq!(fluid_family(1), None);
        assert_eq!(fluid_family(49), None);
        for id in 8..=11 {
            assert!(is_fluid_state(bs(id, 0)));
            assert!(is_fluid_state(bs(id, 8)));
        }
        assert!(!is_fluid_state(BlockState::AIR));
        assert!(!is_fluid_state(bs(1, 0)));
        assert!(!is_fluid_state(bs(49, 0)));
    }

    #[test]
    fn flat_spread_levels_match_manhattan_distance_and_stop_at_7() {
        let mut world = World::new();
        floor(&mut world, 9, -10, 10, -10, 10);
        world.insert((0, 10, 0), bs(9, 0)); // still-water source
        let mut tick = WATER_TICK_PERIOD;
        for _ in 0..20 {
            step(&mut world, tick);
            tick += WATER_TICK_PERIOD;
        }
        // Source is perpetual and unchanged.
        assert_eq!(at(&world, (0, 10, 0)), bs(9, 0));
        // Level == Manhattan distance from the source, capped at 7.
        assert_eq!(at(&world, (1, 10, 0)), bs(8, 1));
        assert_eq!(at(&world, (3, 10, 0)), bs(8, 3));
        assert_eq!(at(&world, (2, 10, 2)), bs(8, 4));
        assert_eq!(at(&world, (7, 10, 0)), bs(8, 7));
        assert_eq!(at(&world, (0, 10, 7)), bs(8, 7));
        // Distance 8 never fills: level 7 does not spread sideways.
        assert_eq!(at(&world, (8, 10, 0)), BlockState::AIR);
        assert_eq!(at(&world, (4, 10, 4)), BlockState::AIR);
        // No falling cells on the flat floor.
        for (p, s) in &world {
            if is_fluid_state(*s) && p.1 == 10 {
                assert!((*s).meta() < FALLING_META, "falling cell at {p:?}");
            }
        }
    }

    #[test]
    fn waterfall_down_then_bottom_settles_and_spreads() {
        let mut world = World::new();
        floor(&mut world, 9, -4, 4, -4, 4);
        world.insert((0, 13, 0), bs(9, 0)); // source over open air

        // Tick 5: source pours one falling cell down.
        let writes = step(&mut world, 5);
        assert_eq!(wset(&writes), BTreeSet::from([w((0, 12, 0), 8, 8)]));

        // Tick 10: the falling cell extends the column one cell.
        let writes = step(&mut world, 10);
        assert_eq!(wset(&writes), BTreeSet::from([w((0, 11, 0), 8, 8)]));

        // Tick 15: column reaches the cell above the stone floor.
        let writes = step(&mut world, 15);
        assert_eq!(wset(&writes), BTreeSet::from([w((0, 10, 0), 8, 8)]));

        // Tick 20: only the bottom falling cell settles (feeder =
        // falling above => 0) and spreads level 1 sideways; upper
        // falling cells rest on same-family fluid and stay falling.
        let writes = step(&mut world, 20);
        assert_eq!(
            wset(&writes),
            BTreeSet::from([
                w((0, 10, 0), 8, 0),
                w((1, 10, 0), 8, 1),
                w((-1, 10, 0), 8, 1),
                w((0, 10, 1), 8, 1),
                w((0, 10, -1), 8, 1),
            ])
        );

        // The pool spreads at y=10 while the column stays falling.
        step(&mut world, 25);
        step(&mut world, 30);
        assert_eq!(at(&world, (0, 11, 0)), bs(8, 8));
        assert_eq!(at(&world, (0, 12, 0)), bs(8, 8));
        assert_eq!(at(&world, (2, 10, 0)), bs(8, 2));
        assert_eq!(at(&world, (0, 10, 0)), bs(8, 0));
    }

    #[test]
    fn falling_settle_without_feeders_defaults_to_level_0() {
        let mut world = World::new();
        world.insert((0, 9, 0), bs(1, 0));
        world.insert((0, 10, 0), bs(8, 8)); // isolated falling cell
        let writes = direct(&world, &[(0, 10, 0)], 5);
        assert_eq!(
            wset(&writes),
            BTreeSet::from([
                w((0, 10, 0), 8, 0),
                w((1, 10, 0), 8, 1),
                w((-1, 10, 0), 8, 1),
                w((0, 10, 1), 8, 1),
                w((0, 10, -1), 8, 1),
            ])
        );
    }

    #[test]
    fn falling_ize_at_edge_and_suppressed_by_same_family_above() {
        // Flowing cell, air below, air above: falls itself AND
        // pours the cell below in the same snapshot tick.
        let mut world = World::new();
        world.insert((5, 10, 5), bs(8, 2));
        let writes = direct(&world, &[(5, 10, 5)], 5);
        assert_eq!(
            wset(&writes),
            BTreeSet::from([w((5, 10, 5), 8, 8), w((5, 9, 5), 8, 8)])
        );

        // Same-family fluid above suppresses falling-ize; the
        // down-pour into the air below still happens.
        world.insert((5, 11, 5), bs(9, 0));
        let writes = direct(&world, &[(5, 10, 5)], 5);
        assert_eq!(wset(&writes), BTreeSet::from([w((5, 9, 5), 8, 8)]));
    }

    #[test]
    fn decay_on_source_removal_retracts_over_periods() {
        let mut world = World::new();
        floor(&mut world, 9, -1, 4, 0, 0);
        world.insert((0, 10, 0), bs(9, 0));
        world.insert((1, 10, 0), bs(8, 1));
        world.insert((2, 10, 0), bs(8, 2));
        world.insert((3, 10, 0), bs(8, 3));
        // Stone walls pin the line so sideways writes cannot leak.
        for x in 1..=4 {
            world.insert((x, 10, 1), bs(1, 0));
            world.insert((x, 10, -1), bs(1, 0));
        }
        world.insert((4, 10, 0), bs(1, 0));
        world.insert((-1, 10, 0), bs(1, 0));
        world.insert((0, 10, 1), bs(1, 0));
        world.insert((0, 10, -1), bs(1, 0));

        world.remove(&(0, 10, 0)); // source removed
        world.insert((0, 10, 0), bs(1, 0)); // stone plug at the old source cell
                                            // First snapshot: cell x=1 re-levels to its only feeder
                                            // (x=2 at meta 2 => expected 3); downstream cells hold.
        let cells = fluid_cells(&world);
        let writes = direct(&world, &cells, 5);
        assert_eq!(wset(&writes), BTreeSet::from([w((1, 10, 0), 8, 3)]));
        apply(&mut world, &writes);

        // Levels inflate toward the feeder equilibrium and then
        // die feeder-less, one period at a time (snapshot decay).
        let mut tick = 10;
        for _ in 0..12 {
            step(&mut world, tick);
            tick += WATER_TICK_PERIOD;
        }
        for x in 1..=3 {
            assert_eq!(at(&world, (x, 10, 0)), BlockState::AIR, "x={x}");
        }
    }

    #[test]
    fn period_gating_water_5_lava_30_tick0_boundary() {
        let mut world = World::new();
        floor(&mut world, 9, -2, 2, -2, 2);
        world.insert((0, 10, 0), bs(9, 0));
        let src = [(0, 10, 0)];
        assert!(direct(&world, &src, 1).is_empty());
        assert!(direct(&world, &src, 4).is_empty());
        assert_eq!(direct(&world, &src, 5).len(), 4);
        assert!(!direct(&world, &src, 0).is_empty());

        let mut lava = World::new();
        floor(&mut lava, 9, -2, 2, -2, 2);
        lava.insert((0, 10, 0), bs(11, 0));
        assert!(direct(&lava, &src, 5).is_empty(), "lava off at water tick");
        assert!(direct(&lava, &src, 29).is_empty());
        let writes = direct(&lava, &src, 30);
        assert_eq!(
            wset(&writes),
            BTreeSet::from([
                w((1, 10, 0), 10, 1),
                w((-1, 10, 0), 10, 1),
                w((0, 10, 1), 10, 1),
                w((0, 10, -1), 10, 1),
            ])
        );
        assert!(!direct(&lava, &src, 0).is_empty(), "0 % 30 == 0");
    }

    #[test]
    fn interaction_water_into_lava_makes_stone_sideways() {
        // Tick 5: only water acts, so the stone write is isolated.
        let mut world = World::new();
        floor(&mut world, 9, -1, 2, -1, 1);
        world.insert((0, 10, 0), bs(8, 1));
        world.insert((1, 10, 0), bs(10, 2));
        let writes = direct(&world, &fluid_cells(&world), 5);
        assert_eq!(wset(&writes), BTreeSet::from([w((1, 10, 0), 1, 0)]));
    }

    #[test]
    fn interaction_lava_into_water_tick30_mutual_snapshot() {
        // Tick 30 acts for both families on the same snapshot: the
        // lava cell converts its water target to obsidian and the
        // water cell converts its lava target to stone.
        let mut world = World::new();
        floor(&mut world, 9, -1, 2, -1, 1);
        world.insert((0, 10, 0), bs(11, 0));
        world.insert((1, 10, 0), bs(8, 1));
        let writes = direct(&world, &fluid_cells(&world), 30);
        assert_eq!(
            wset(&writes),
            BTreeSet::from([w((0, 10, 0), 1, 0), w((1, 10, 0), 49, 0)])
        );
    }

    #[test]
    fn interaction_down_lava_into_water_makes_obsidian_below() {
        let mut world = World::new();
        floor(&mut world, 9, -1, 1, -1, 1);
        world.insert((0, 10, 0), bs(9, 0)); // water source, walled in
        for p in [(1, 10, 0), (-1, 10, 0), (0, 10, 1), (0, 10, -1)] {
            world.insert(p, bs(1, 0));
        }
        world.insert((0, 11, 0), bs(10, 0)); // flowing lava on top
        let writes = direct(&world, &fluid_cells(&world), 30);
        assert_eq!(wset(&writes), BTreeSet::from([w((0, 10, 0), 49, 0)]));
    }

    #[test]
    fn one_step_snapshot_no_chain() {
        // One call spreads exactly one ring: the new level-1 cells
        // cannot spread further until the next period.
        let mut world = World::new();
        floor(&mut world, 9, -3, 3, -3, 3);
        world.insert((0, 10, 0), bs(9, 0));
        let writes = direct(&world, &[(0, 10, 0)], 5);
        assert_eq!(
            wset(&writes),
            BTreeSet::from([
                w((1, 10, 0), 8, 1),
                w((-1, 10, 0), 8, 1),
                w((0, 10, 1), 8, 1),
                w((0, 10, -1), 8, 1),
            ])
        );
    }

    #[test]
    fn determinism_twin_run_and_shuffled_cells() {
        let build = || {
            let mut world = World::new();
            floor(&mut world, 9, -6, 6, -6, 6);
            world.insert((0, 10, 0), bs(9, 0));
            world.insert((3, 13, 3), bs(11, 0));
            world
        };
        let mut a = build();
        let mut b = build();
        let mut tick = 5;
        for _ in 0..12 {
            step(&mut a, tick);
            step(&mut b, tick);
            tick += 5;
        }
        assert_eq!(a, b);

        // Input order of `cells` must not matter (sorted dedup).
        let cells = fluid_cells(&a);
        let mut shuffled = cells.clone();
        shuffled.reverse();
        let w1 = direct(&a, &cells, 30);
        let w2 = direct(&a, &shuffled, 30);
        assert_eq!(w1, w2);
    }

    #[test]
    fn y0_guard_no_writes_below_world() {
        let mut world = World::new();
        world.insert((0, 0, 0), bs(9, 0)); // source at world bottom
        world.insert((5, 0, 5), bs(8, 1)); // unsupported flowing
        let writes = direct(&world, &fluid_cells(&world), 5);
        assert!(writes.iter().all(|w| (0..=255).contains(&w.pos.1)));
        assert_eq!(
            wset(&writes),
            BTreeSet::from([
                w((5, 0, 5), 0, 0), // decayed to air (AIR write)
                w((1, 0, 0), 8, 1),
                w((-1, 0, 0), 8, 1),
                w((0, 0, 1), 8, 1),
                w((0, 0, -1), 8, 1),
            ])
        );
        // The AIR-removal write carries BlockState::AIR exactly.
        let removal = writes.iter().find(|w| w.pos == (5, 0, 5)).unwrap();
        assert_eq!(removal.state, BlockState::AIR);
    }

    #[test]
    fn priority_down_beats_sideways_for_contested_target() {
        let mut world = World::new();
        floor(&mut world, 9, -2, 3, -2, 2);
        world.insert((0, 10, 0), bs(9, 0)); // source feeds cell B
        world.insert((1, 10, 0), bs(8, 1)); // B: sideways target P
        world.insert((1, 11, 1), bs(8, 2)); // A: above P, pours down
        let writes = direct(&world, &fluid_cells(&world), 5);
        // P=(1,10,1) is contested: B sideways would write level 2,
        // A's down-pour writes falling meta 8. DOWN wins.
        let at_p: Vec<&FluidWrite> = writes.iter().filter(|w| w.pos == (1, 10, 1)).collect();
        assert_eq!(at_p.len(), 1);
        assert_eq!(at_p[0].state, bs(8, 8));
    }

    #[test]
    fn priority_interact_beats_decay_of_target() {
        // Water above lava: water down-interacts the lava cell
        // into stone. The lava cell itself (unsupported) would
        // decay to air this tick, but INTERACT outranks the
        // target's own DECAY write for the contested position.
        // (Vertical arrangement: lava never interacts upward.)
        let mut world = World::new();
        floor(&mut world, 9, -1, 1, -1, 1);
        world.insert((0, 11, 0), bs(8, 1)); // water actor
        world.insert((0, 10, 0), bs(10, 3)); // unsupported lava
        let writes = direct(&world, &fluid_cells(&world), 30);
        assert_eq!(wset(&writes), BTreeSet::from([w((0, 10, 0), 1, 0)]));
    }

    #[test]
    fn region_edge_is_adapter_decided() {
        // The pure fn has no chunk knowledge: whatever `access`
        // answers beyond the region edge decides flow there.
        let mut world = World::new();
        floor(&mut world, 9, 12, 15, -2, 2);
        world.insert((15, 10, 0), bs(9, 0));

        let solid_beyond = |x: i32, y: i32, z: i32| {
            if x >= 16 {
                bs(1, 0)
            } else {
                world.get(&(x, y, z)).copied().unwrap_or(BlockState::AIR)
            }
        };
        let writes = tick_fluids(&solid_beyond, &[(15, 10, 0)], 5);
        assert!(!writes.iter().any(|w| w.pos == (16, 10, 0)));
        assert!(writes.iter().any(|w| w.pos == (14, 10, 0)));

        let air_beyond =
            |x: i32, y: i32, z: i32| world.get(&(x, y, z)).copied().unwrap_or(BlockState::AIR);
        let writes = tick_fluids(&air_beyond, &[(15, 10, 0)], 5);
        assert!(writes.contains(&w((16, 10, 0), 8, 1)));
    }

    #[test]
    fn dedup_and_skip_nonfluid_cells() {
        let mut world = World::new();
        floor(&mut world, 9, -2, 2, -2, 2);
        world.insert((0, 10, 0), bs(9, 0));
        let cells = vec![
            (0, 9, 0),  // stone: skipped
            (0, 10, 0), // source
            (0, 10, 0), // duplicate: processed once
            (5, 10, 5), // air: skipped
        ];
        let writes = direct(&world, &cells, 5);
        assert_eq!(writes.len(), 4);
        assert!(writes.iter().all(|w| w.state == bs(8, 1)));
    }
}
