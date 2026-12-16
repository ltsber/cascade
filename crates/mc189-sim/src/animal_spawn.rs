//! Natural animal spawn director.
//!
//! The director is a pure sim-side state machine over an
//! [`AnimalWorld`] plus a caller-supplied [`SpawnWorld`] probe (block
//! id / biome / light / chunk-loaded). It deliberately lives in
//! `mc189-sim` with a raw-`u8` biome table: sim has no worldgen
//! dependency, and the 61-biome spawn families below are the
//! frozen local rules (biome *membership* restrictions are
//! HIGH confidence; weights/groups are LOW-MED and the tests
//! pin this table).
//!
//! ## Frozen algorithm (per tick; categories Creature → Water → Ambient)
//!
//! 1. Eligible chunks := the caller's `loaded_chunks` (
//!    precondition: sorted-unique; this function sorts/dedups a copy
//!    so the precondition is enforced rather than assumed) filtered
//!    by [`SpawnWorld::spawn_chunk_loaded`] and by 2D centre distance
//!    `(cx·16+8, cz·16+8)` to the player in `[24, 128]` (inclusive —
//!    the 2D rule).
//! 2. `caps = spawn_caps(eligible.len())` ([`crate::entities::spawn_caps`]):
//!    creature/water/ambient caps scale by eligible chunks over 289.
//!    Deviation (flagged, small radii only): each category
//!    cap is floored at 1 when at least one chunk is eligible — the
//!    raw floor yields 0 at tiny eligible counts (measured: RD2,
//!    21 eligible ⇒ creature cap 0 ⇒ 0 spawns in 6000 ticks), so no
//!    spawn could ever occur there. Caps already ≥1 are unchanged;
//!    draw order and the one-attempt-per-category rate are not.
//!    Live counts come from `AnimalWorld::ids()` + [`spawn_category`];
//!    a category at/over cap is skipped with **zero draws**. The cap
//!    is checked once per category attempt, so a group may take its
//!    category over the cap; the next tick's gate then blocks (step 2 order).
//! 3. At most one attempt per category per tick, in category order:
//!    chunk `next_int_bound(n)`, then x `next_int_bound(16)`, then z
//!    `next_int_bound(16)` (block offsets inside the chunk). An empty
//!    biome list stops the attempt after those three draws.
//! 4. Weighted pick: `next_int_bound(Σw)`, table-order walk
//!    (first entry whose cumulative weight exceeds the draw).
//! 5. Group size: `min` when `min == max` (no draw), else
//!    `min + next_int_bound(max − min + 1)`.
//! 6. Member 0 spawns at the attempt `(x, z)` (bat: after a
//!    `next_int_bound(64)` y draw) iff that position validates;
//!    an invalid leader aborts the whole category attempt (no further
//!    draws this category this tick). Members `1..group` each get at
//!    most 3 tries with fresh `(x, z)` (bat: fresh y draw after x/z
//!    per try); the first valid try spawns that member, and a member
//!    whose tries all fail simply does not spawn (the group may be
//!    short, never over the drawn size).
//! 7. Spawn is `spawn_with_variant` (adult) + `species_scheduler`
//!    installed + `persistence_required = false` (natural despawn
//!    applies). Variant draws happen **only on a validated spawn**,
//!    in member order, after validation: Horse coat
//!    `next_int_bound(7)` then markings `next_int_bound(5)`; Rabbit
//!    `next_int_bound(7)` (0..=6 — never the killer variant 7); every
//!    other kind draws nothing and gets `(0, 0)`.
//!
//! ## Validity
//!
//! - Land (pig/sheep/cow/mooshroom/chicken/rabbit/horse/donkey/
//!   wolf/ocelot): chunk loaded; top-down ground = first
//!   non-air, non-decoration cell (plant decoration — tall
//!   grass/fern, flowers, small mushrooms, dead bush, crops,
//!   reeds, lily pads, double plants — is transparent to the
//!   scan and may occupy the feet/head cells, matching the
//!   surface definition under which such blocks never raise
//!   the stored heightmap); a snow layer (78) is transparent
//!   for the ground-id check (the cell below it is the
//!   effective ground — creatures stand on snow-covered grass
//!   in vanilla); every other block (stone, leaves, logs,
//!   water, ...) stops the scan. Effective ground ∈ `{2}` by
//!   default, `{2, 12}` for rabbit/horse/donkey (grass/sand),
//!   `{110, 2}` for mooshroom (mycelium/grass); feet (ground+1)
//!   and head (ground+2) cells are air-or-decoration;
//!   `spawn_light(feet) ≥ 9` and
//!   `spawn_position_valid(true, dist3D)` with the spawn position at
//!   the feet-cell centre `(x+0.5, feet_y, z+0.5)`.
//! - Squid: highest water cell (8/9) `y ∈ [46, 62]`; the cell above
//!   is air-or-water; chunk loaded; 3D ring check; **no light rule**.
//! - Bat: `y = next_int_bound(64)` per try; feet+head air;
//!   `spawn_light(feet) ≤ 3`; chunk loaded; 3D ring check; **no
//!   ceiling rule**.
//!
//! ## Stream independence
//!
//! All director draws come from the director's own [`JavaRandom`]
//! (seeded in [`SpawnDirector::new`]); attempt/validation/variant
//! draws never touch `AnimalWorld`'s stream. The one documented
//! exception is inside `AnimalWorld::spawn_with_variant`
//! itself: spawning a *chicken* draws one `next_int_bound(6000)` egg
//! timer from the world stream, exactly as a caller-side `spawn()`
//! does. The tests prove both halves (interleaved attempts leave an
//! `AnimalWorld` trajectory bit-identical; director desert spawns —
//! a rabbit with its director-stream variant draw, pinned seed —
//! consume no world-stream draws, shown via a following chicken egg
//! timer).
//!
//! The caller gates natural spawning (default OFF behind
//! `CASCADE_NATURAL_SPAWN=1` in play.rs); when not called, the
//! director draws nothing and changes nothing.

use crate::animal_goals::species_scheduler;
use crate::animals::{AnimalKind, AnimalWorld};
use crate::entities::{spawn_caps, spawn_position_valid};
use mc189_java_math::JavaRandom;

/// World probes the director needs. Block ids are raw
/// 1.8.9 ids (air = 0); `spawn_light` is the combined (max of sky and
/// block) light at the cell, `0..=15`. Implementations must be
/// total (unloaded/out-of-range cells return air/0-style answers
/// rather than panicking — the director also checks
/// [`SpawnWorld::spawn_chunk_loaded`] before trusting a position).
pub trait SpawnWorld {
    fn spawn_block_id(&self, x: i32, y: i32, z: i32) -> u16;
    fn spawn_biome_raw(&self, x: i32, z: i32) -> u8;
    fn spawn_light(&self, x: i32, y: i32, z: i32) -> u8;
    fn spawn_chunk_loaded(&self, cx: i32, cz: i32) -> bool;
}

/// Spawn-cap category (mirrors the `spawn_caps` tuple slots;
/// monster has no director attempt — no hostiles yet).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpawnCategory {
    Creature,
    WaterCreature,
    Ambient,
}

/// One weighted row of a biome spawn list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpawnEntry {
    pub kind: AnimalKind,
    pub weight: u32,
    pub min_group: u8,
    pub max_group: u8,
}

/// Cap category for a kind, or `None` for kinds that never spawn
/// naturally (mule/skeleton-horse/zombie-horse — the killer bunny
/// is a rabbit variant+named state, not a kind, and is excluded by
/// the variant draw range instead).
pub fn spawn_category(kind: AnimalKind) -> Option<SpawnCategory> {
    match kind {
        AnimalKind::Pig
        | AnimalKind::Sheep
        | AnimalKind::Cow
        | AnimalKind::Mooshroom
        | AnimalKind::Chicken
        | AnimalKind::Wolf
        | AnimalKind::Ocelot
        | AnimalKind::Horse
        | AnimalKind::Donkey
        | AnimalKind::Rabbit => Some(SpawnCategory::Creature),
        AnimalKind::Squid => Some(SpawnCategory::WaterCreature),
        AnimalKind::Bat => Some(SpawnCategory::Ambient),
        AnimalKind::Mule | AnimalKind::SkeletonHorse | AnimalKind::ZombieHorse => None,
    }
}

// ---------------------------------------------------------------------------
// Biome table (frozen ours; tests pin THIS table)
// ---------------------------------------------------------------------------

const fn entry(kind: AnimalKind, weight: u32, min_group: u8, max_group: u8) -> SpawnEntry {
    SpawnEntry {
        kind,
        weight,
        min_group,
        max_group,
    }
}

/// Empty list (beach/river/ocean/dead creatures, all water rows
/// outside ocean/river, and every row of an unlisted biome id).
const EMPTY: &[SpawnEntry] = &[];

/// Plains/savanna creature row (order is the table order).
const PLAINS_CREATURE: &[SpawnEntry] = &[
    entry(AnimalKind::Sheep, 12, 4, 4),
    entry(AnimalKind::Pig, 10, 4, 4),
    entry(AnimalKind::Chicken, 10, 4, 4),
    entry(AnimalKind::Cow, 8, 4, 4),
    entry(AnimalKind::Horse, 5, 2, 6),
    entry(AnimalKind::Donkey, 1, 1, 3),
];
/// Desert creature row.
const DESERT_CREATURE: &[SpawnEntry] = &[
    entry(AnimalKind::Rabbit, 10, 1, 3),
    entry(AnimalKind::Horse, 5, 2, 6),
    entry(AnimalKind::Donkey, 2, 1, 3),
];
/// Forest-set creature row (pig/sheep/chicken/cow as plains;
/// swamp reuses this exact list).
const FOREST_CREATURE: &[SpawnEntry] = &[
    entry(AnimalKind::Sheep, 12, 4, 4),
    entry(AnimalKind::Pig, 10, 4, 4),
    entry(AnimalKind::Chicken, 10, 4, 4),
    entry(AnimalKind::Cow, 8, 4, 4),
];
/// Birch = forest set + rabbit, rabbit appended last.
const BIRCH_CREATURE: &[SpawnEntry] = &[
    entry(AnimalKind::Sheep, 12, 4, 4),
    entry(AnimalKind::Pig, 10, 4, 4),
    entry(AnimalKind::Chicken, 10, 4, 4),
    entry(AnimalKind::Cow, 8, 4, 4),
    entry(AnimalKind::Rabbit, 10, 1, 3),
];
/// Taiga creature row (sheep/pig/chicken groups as plains).
const TAIGA_CREATURE: &[SpawnEntry] = &[
    entry(AnimalKind::Sheep, 12, 4, 4),
    entry(AnimalKind::Pig, 10, 4, 4),
    entry(AnimalKind::Chicken, 10, 4, 4),
    entry(AnimalKind::Wolf, 5, 1, 4),
];
/// Cold-taiga creature row (listing order).
const COLD_TAIGA_CREATURE: &[SpawnEntry] = &[
    entry(AnimalKind::Wolf, 5, 1, 4),
    entry(AnimalKind::Sheep, 12, 4, 4),
    entry(AnimalKind::Rabbit, 10, 1, 3),
];
/// Snow (ice plains / ice mountains / cold beach) creature row.
const SNOW_CREATURE: &[SpawnEntry] = &[
    entry(AnimalKind::Rabbit, 10, 1, 3),
    entry(AnimalKind::Sheep, 12, 4, 4),
];
/// Jungle creature row.
const JUNGLE_CREATURE: &[SpawnEntry] = &[entry(AnimalKind::Chicken, 10, 4, 4)];
/// Jungle-edge creature row (the only ocelot home, HIGH).
const JUNGLE_EDGE_CREATURE: &[SpawnEntry] = &[
    entry(AnimalKind::Chicken, 10, 4, 4),
    entry(AnimalKind::Ocelot, 2, 1, 2),
];
/// Extreme-hills creature row (groups as plains).
const EXT_HILLS_CREATURE: &[SpawnEntry] = &[
    entry(AnimalKind::Sheep, 12, 4, 4),
    entry(AnimalKind::Chicken, 10, 4, 4),
    entry(AnimalKind::Cow, 8, 4, 4),
];
/// Mesa creature row.
const MESA_CREATURE: &[SpawnEntry] = &[entry(AnimalKind::Rabbit, 10, 1, 3)];
/// Mushroom-island creature row (the only mooshroom home, HIGH).
const MUSHROOM_CREATURE: &[SpawnEntry] = &[entry(AnimalKind::Mooshroom, 8, 4, 8)];
/// Roofed-forest creature row.
const ROOFED_CREATURE: &[SpawnEntry] = &[
    entry(AnimalKind::Pig, 10, 4, 4),
    entry(AnimalKind::Wolf, 5, 1, 4),
];
/// Water row for ocean + river (the squid home, HIGH).
const WATER_CREATURE: &[SpawnEntry] = &[entry(AnimalKind::Squid, 10, 1, 3)];
/// Ambient row for every one of the 61 family biomes
/// (LOW including mushroom/ocean).
const AMBIENT: &[SpawnEntry] = &[entry(AnimalKind::Bat, 10, 1, 8)];

/// The 61 biome ids covered by families (plains 2, savanna 4,
/// desert 3, forest 3, birch 4, taiga 7, cold taiga 3, snow 3,
/// jungle 3, jungle edge 2, swamp 2, extreme hills 5, beach 3,
/// river 2, ocean 3, mesa 6, mushroom 2, roofed 2, dead 2).
const ALL_BIOME_IDS: [u8; 61] = [
    1, 129, // plains
    35, 36, 163, 164, // savanna
    2, 17, 130, // desert
    4, 18, 132, // forest
    27, 28, 155, 156, // birch forest
    5, 19, 32, 33, 133, 160, 161, // taiga
    30, 31, 158, // cold taiga
    12, 13, 140, // snow
    21, 22, 149, // jungle
    23, 151, // jungle edge
    6, 134, // swamp
    3, 20, 34, 131, 162, // extreme hills
    16, 25, 26, // beach
    7, 11, // river
    0, 10, 24, // ocean
    37, 38, 39, 165, 166, 167, // mesa
    14, 15, // mushroom island
    29, 157, // roofed forest
    8, 9, // dead (hell)
];

/// Frozen spawn list for a raw biome id and category.
/// Unlisted biome ids (outside the 61-id family set) return an
/// empty list for every category, ambient included.
pub fn biome_spawn_list(biome_raw: u8, cat: SpawnCategory) -> &'static [SpawnEntry] {
    match cat {
        SpawnCategory::Creature => match biome_raw {
            1 | 129 | 35 | 36 | 163 | 164 => PLAINS_CREATURE,
            2 | 17 | 130 => DESERT_CREATURE,
            4 | 18 | 132 | 6 | 134 => FOREST_CREATURE,
            27 | 28 | 155 | 156 => BIRCH_CREATURE,
            5 | 19 | 32 | 33 | 133 | 160 | 161 => TAIGA_CREATURE,
            30 | 31 | 158 => COLD_TAIGA_CREATURE,
            12 | 13 | 140 => SNOW_CREATURE,
            21 | 22 | 149 => JUNGLE_CREATURE,
            23 | 151 => JUNGLE_EDGE_CREATURE,
            3 | 20 | 34 | 131 | 162 => EXT_HILLS_CREATURE,
            37 | 38 | 39 | 165 | 166 | 167 => MESA_CREATURE,
            14 | 15 => MUSHROOM_CREATURE,
            29 | 157 => ROOFED_CREATURE,
            // beach {16,25,26}, river {7,11}, ocean {0,10,24} and
            // dead {8,9} have no creature row (∅), as does
            // every unlisted id.
            _ => EMPTY,
        },
        SpawnCategory::WaterCreature => match biome_raw {
            0 | 10 | 24 | 7 | 11 => WATER_CREATURE,
            _ => EMPTY,
        },
        SpawnCategory::Ambient => {
            if ALL_BIOME_IDS.contains(&biome_raw) {
                AMBIENT
            } else {
                EMPTY
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Validity helpers
// ---------------------------------------------------------------------------

/// Raw block ids used by the validity gates.
const BLOCK_AIR: u16 = 0;
const BLOCK_GRASS: u16 = 2;
const BLOCK_WATER: u16 = 8;
const BLOCK_FLOWING_WATER: u16 = 9;
const BLOCK_SAND: u16 = 12;
const BLOCK_SNOW_LAYER: u16 = 78;
const BLOCK_MYCELIUM: u16 = 110;

/// Non-blocking plant decoration ids (1.8.9): tall grass/fern
/// (31), dead bush (32), yellow/red flowers (37, 38), small
/// mushrooms (39, 40), wheat crops (59), sugar cane/reeds (83),
/// lily pad (111), carrots/potatoes (141, 142), double plants
/// (175). These have no movement-blocking collision and never
/// raise the surface heightmap, so the land scan passes through
/// them and a spawn may overlap them in the feet/head cells.
fn is_plant_decoration(id: u16) -> bool {
    matches!(
        id,
        31 | 32 | 37 | 38 | 39 | 40 | 59 | 83 | 111 | 141 | 142 | 175
    )
}

/// Whether a feet/head cell may hold this block id at spawn:
/// air, or plant decoration (see [`is_plant_decoration`]).
fn spawn_cell_open(id: u16) -> bool {
    id == BLOCK_AIR || is_plant_decoration(id)
}
/// Inclusive world-height scan bounds for top-down searches (1.8.9
/// build height 256: cells 0..=255).
const SCAN_TOP_Y: i32 = 255;
const SCAN_BOTTOM_Y: i32 = 0;

/// Whether `ground_id` (the *effective* ground — snow layer already
/// resolved to the cell below) is an allowed standing block for
/// `kind` (allowed sets).
fn ground_allows(kind: AnimalKind, ground_id: u16) -> bool {
    match kind {
        AnimalKind::Rabbit | AnimalKind::Horse | AnimalKind::Donkey => {
            ground_id == BLOCK_GRASS || ground_id == BLOCK_SAND
        }
        AnimalKind::Mooshroom => ground_id == BLOCK_MYCELIUM || ground_id == BLOCK_GRASS,
        _ => ground_id == BLOCK_GRASS,
    }
}

/// Top-down land placement: returns the feet y (ground+1) iff the
/// first non-air, non-decoration cell from the top is an allowed
/// ground for `kind` (snow layer 78 ⇒ cell below) and the
/// feet+head cells are air or plant decoration. Light and ring
/// checks are the caller's (lists them jointly; keeping this
/// helper to pure block geometry lets tests pin the ground table
/// independently of light fixtures).
fn land_feet_y(w: &dyn SpawnWorld, kind: AnimalKind, x: i32, z: i32) -> Option<i32> {
    let mut y = SCAN_TOP_Y;
    while y >= SCAN_BOTTOM_Y {
        let id = w.spawn_block_id(x, y, z);
        if id != BLOCK_AIR && !is_plant_decoration(id) {
            // Snow layer: the cell below is the effective ground;
            // the animal stands on top of the snow layer itself, so
            // feet_y is the topmost non-air cell + 1 either way.
            let ground_id = if id == BLOCK_SNOW_LAYER {
                if y <= SCAN_BOTTOM_Y {
                    return None;
                }
                w.spawn_block_id(x, y - 1, z)
            } else {
                id
            };
            if !ground_allows(kind, ground_id) {
                return None;
            }
            let feet_y = y + 1;
            if !spawn_cell_open(w.spawn_block_id(x, feet_y, z)) {
                return None;
            }
            if !spawn_cell_open(w.spawn_block_id(x, feet_y + 1, z)) {
                return None;
            }
            return Some(feet_y);
        }
        y -= 1;
    }
    None
}

/// Squid placement: feet y of the highest water cell iff it
/// lies in `[46, 62]` and the cell above it is air-or-water.
fn squid_feet_y(w: &dyn SpawnWorld, x: i32, z: i32) -> Option<i32> {
    let mut y = SCAN_TOP_Y;
    while y >= SCAN_BOTTOM_Y {
        let id = w.spawn_block_id(x, y, z);
        if id == BLOCK_WATER || id == BLOCK_FLOWING_WATER {
            if !(46..=62).contains(&y) {
                return None;
            }
            let above = w.spawn_block_id(x, y + 1, z);
            if above != BLOCK_AIR && above != BLOCK_WATER && above != BLOCK_FLOWING_WATER {
                return None;
            }
            return Some(y);
        }
        y -= 1;
    }
    None
}

/// 3D distance from the player to a spawn position centred on block
/// `(x, y, z)` (feet at y). Used with
/// [`spawn_position_valid`] for the per-position ring gate.
fn spawn_dist_3d(player_pos: [f64; 3], x: i32, y: i32, z: i32) -> f64 {
    let dx = f64::from(x) + 0.5 - player_pos[0];
    let dy = f64::from(y) - player_pos[1];
    let dz = f64::from(z) + 0.5 - player_pos[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// Validate one candidate position and return the spawn
/// position `[bx+0.5, feet_y, bz+0.5]` on success. `bat_y` is the
/// already-drawn y for bats (`Some` iff `kind == Bat`); land/squid
/// kinds ignore it (their y comes from the top-down scan).
#[allow(clippy::too_many_arguments)] // probe-context bundle (kind/world/player/chunk/block/bat-y)
fn validate_position(
    kind: AnimalKind,
    w: &dyn SpawnWorld,
    player_pos: [f64; 3],
    cx: i32,
    cz: i32,
    bx: i32,
    bz: i32,
    bat_y: Option<i32>,
) -> Option<[f64; 3]> {
    if !w.spawn_chunk_loaded(cx, cz) {
        return None;
    }
    let feet_y = match kind {
        AnimalKind::Bat => {
            let y = bat_y?;
            if w.spawn_block_id(bx, y, bz) != BLOCK_AIR
                || w.spawn_block_id(bx, y + 1, bz) != BLOCK_AIR
            {
                return None;
            }
            if w.spawn_light(bx, y, bz) > 3 {
                return None;
            }
            y
        }
        AnimalKind::Squid => squid_feet_y(w, bx, bz)?,
        _ => {
            let feet = land_feet_y(w, kind, bx, bz)?;
            if w.spawn_light(bx, feet, bz) < 9 {
                return None;
            }
            feet
        }
    };
    if !spawn_position_valid(true, spawn_dist_3d(player_pos, bx, feet_y, bz)) {
        return None;
    }
    Some([f64::from(bx) + 0.5, f64::from(feet_y), f64::from(bz) + 0.5])
}

/// Eligible chunks (step 1): sort+dedup the caller's list
/// (enforcing the sorted-unique precondition), keep chunks the
/// world reports loaded whose 2D centre distance to the player is
/// in `[24, 128]`.
fn eligible_chunks(
    loaded_chunks: &[(i32, i32)],
    w: &dyn SpawnWorld,
    player_pos: [f64; 3],
) -> Vec<(i32, i32)> {
    let mut sorted: Vec<(i32, i32)> = loaded_chunks.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    sorted
        .into_iter()
        .filter(|&(cx, cz)| {
            if !w.spawn_chunk_loaded(cx, cz) {
                return false;
            }
            let dx = (i64::from(cx) * 16 + 8) as f64 - player_pos[0];
            let dz = (i64::from(cz) * 16 + 8) as f64 - player_pos[2];
            (24.0..=128.0).contains(&(dx * dx + dz * dz).sqrt())
        })
        .collect()
}

/// Effective cap (see module docs step 2): the frozen
/// [`spawn_caps`] floor, raised to 1 when any chunk is eligible so
/// spawns are not impossible at small render distances. Zero stays
/// zero only when nothing is eligible (no draws then, as before).
fn effective_cap(floor_cap: usize, eligible_len: usize) -> usize {
    if eligible_len > 0 {
        floor_cap.max(1)
    } else {
        0
    }
}

/// Live count of one category via `ids()` + [`spawn_category`]
/// (step 2).
fn category_count(a: &AnimalWorld, cat: SpawnCategory) -> usize {
    a.ids()
        .iter()
        .filter(|&&id| {
            a.get(id)
                .is_some_and(|state| spawn_category(state.kind()) == Some(cat))
        })
        .count()
}

/// Post-validation variant draws (step 7): Horse coat
/// `next_int_bound(7)` then markings `next_int_bound(5)`; Rabbit
/// `next_int_bound(7)` (0..=6, never killer); else `(0, 0)` with no
/// draws.
fn roll_variant(kind: AnimalKind, rng: &mut JavaRandom) -> (u8, u8) {
    match kind {
        AnimalKind::Horse => (rng.next_int_bound(7) as u8, rng.next_int_bound(5) as u8),
        AnimalKind::Rabbit => (rng.next_int_bound(7) as u8, 0),
        _ => (0, 0),
    }
}

/// Table-order weighted walk: first entry whose cumulative weight
/// strictly exceeds `pick` (`pick < Σw` by construction).
fn weighted_pick(list: &[SpawnEntry], pick: u32) -> Option<SpawnEntry> {
    let mut cumulative = 0u32;
    for entry in list {
        cumulative += entry.weight;
        if pick < cumulative {
            return Some(*entry);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Director
// ---------------------------------------------------------------------------

/// Natural-spawn director with its own [`JavaRandom`] stream.
/// See the module docs for the frozen per-tick algorithm.
pub struct SpawnDirector {
    rng: JavaRandom,
}

impl SpawnDirector {
    /// Director with a private stream seeded at `seed` (callers
    /// derive it from the world seed, e.g. `seed ^ 0x53504157`).
    pub fn new(seed: i64) -> Self {
        Self {
            rng: JavaRandom::new(seed),
        }
    }

    /// One spawn tick: categories Creature → WaterCreature →
    /// Ambient, at most one attempt each, capped by
    /// [`spawn_caps`] at the eligible-chunk count. Returns the ids
    /// spawned this tick, in spawn order.
    pub fn tick(
        &mut self,
        a: &mut AnimalWorld,
        w: &dyn SpawnWorld,
        player_pos: [f64; 3],
        loaded_chunks: &[(i32, i32)],
    ) -> Vec<u32> {
        let eligible = eligible_chunks(loaded_chunks, w, player_pos);
        // spawn_caps: (monster, creature, water_creature, ambient);
        // the monster slot has no attempt (step 1).
        let (_monster, creature_cap, water_cap, ambient_cap) = spawn_caps(eligible.len());
        let creature_cap = effective_cap(creature_cap, eligible.len());
        let water_cap = effective_cap(water_cap, eligible.len());
        let ambient_cap = effective_cap(ambient_cap, eligible.len());
        let mut spawned: Vec<u32> = Vec::new();
        for (cat, cap) in [
            (SpawnCategory::Creature, creature_cap),
            (SpawnCategory::WaterCreature, water_cap),
            (SpawnCategory::Ambient, ambient_cap),
        ] {
            if category_count(a, cat) >= cap {
                continue; // at/over cap: zero draws (step 2)
            }
            // eligible is non-empty here: cap 0 when eligible is
            // empty (count >= 0 always), so we never reach a draw.
            let n = eligible.len() as i32;
            let (cx, cz) = eligible[self.rng.next_int_bound(n) as usize];
            let bx = cx.wrapping_mul(16) + self.rng.next_int_bound(16);
            let bz = cz.wrapping_mul(16) + self.rng.next_int_bound(16);
            let list = biome_spawn_list(w.spawn_biome_raw(bx, bz), cat);
            if list.is_empty() {
                continue;
            }
            let total: u32 = list.iter().map(|e| e.weight).sum();
            if total == 0 {
                continue; // unreachable for the frozen tables
            }
            let pick = self.rng.next_int_bound(total as i32) as u32;
            let Some(entry) = weighted_pick(list, pick) else {
                continue; // unreachable: pick < total
            };
            let group = if entry.min_group == entry.max_group {
                entry.min_group
            } else {
                entry.min_group
                    + self
                        .rng
                        .next_int_bound(i32::from(entry.max_group - entry.min_group) + 1)
                        as u8
            };
            // Member 0 at the attempt position (bat y drawn now,
            // after the group draw — steps 4–6 order).
            let bat_y = if entry.kind == AnimalKind::Bat {
                Some(self.rng.next_int_bound(64))
            } else {
                None
            };
            let Some(pos0) = validate_position(entry.kind, w, player_pos, cx, cz, bx, bz, bat_y)
            else {
                continue; // invalid leader aborts the attempt
            };
            spawned.push(self.spawn_member(a, entry.kind, pos0));
            // Members 1..group: ≤3 fresh tries each, first valid wins.
            for _ in 1..group {
                for _try in 0..3 {
                    let bx2 = cx.wrapping_mul(16) + self.rng.next_int_bound(16);
                    let bz2 = cz.wrapping_mul(16) + self.rng.next_int_bound(16);
                    let bat_y2 = if entry.kind == AnimalKind::Bat {
                        Some(self.rng.next_int_bound(64))
                    } else {
                        None
                    };
                    if let Some(pos) =
                        validate_position(entry.kind, w, player_pos, cx, cz, bx2, bz2, bat_y2)
                    {
                        spawned.push(self.spawn_member(a, entry.kind, pos));
                        break;
                    }
                }
            }
        }
        spawned
    }

    /// Validate-then-spawn one member (step 7): variant draws
    /// (director stream) happen here, after validation by the
    /// caller; the spawn itself goes through
    /// `spawn_with_variant` with the wild scheduler installed and
    /// natural (non-persistent) despawn.
    fn spawn_member(&mut self, a: &mut AnimalWorld, kind: AnimalKind, pos: [f64; 3]) -> u32 {
        let (variant, markings) = roll_variant(kind, &mut self.rng);
        let params = kind.params();
        let id = a.spawn_with_variant(params, pos, false, variant, markings);
        if let Some(state) = a.get_mut(id) {
            state.scheduler = species_scheduler(params);
            state.entity.persistence_required = false;
        }
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animals::PIG_PARAMS;
    use crate::entities::spawn_caps;
    use crate::player::BlockWorld;
    use mc189_core::{BlockId, BlockState};
    use std::collections::BTreeSet;

    /// Sparse fake world for director fixtures: uniform biome/light,
    /// a terrain shape, and an explicit unloaded-chunk set (empty =
    /// every chunk loaded). Implements both [`SpawnWorld`] (the
    /// director probes) and [`BlockWorld`] (the `AnimalWorld` tick
    /// in the stream-independence test).
    #[derive(Debug, Clone)]
    enum Terrain {
        /// Stone below y=63, `id` at y=63, air above.
        Flat(u16),
        /// Grass at y=62, snow layer (78) at y=63, air above.
        SnowOver(u16),
        /// Ground `id` at y=63, decoration at y=64 (the feet cell).
        Decorated { ground: u16, decor: u16 },
        /// Ground `g` at y=63, decoration at y=64, stone at y=65
        /// (the head cell).
        DecoratedHead { ground: u16, decor: u16 },
        /// Ground `ground` at y=63, air at y=64..=65, block `above`
        /// at y=66 (canopy/log over the column).
        Canopy { ground: u16, above: u16 },
        /// All air (bat cave with no ceiling — there is no ceiling rule).
        Air,
        /// Stone bed up to `bed`, water `bed+1..=top`, air above.
        Water { bed: i32, top: i32 },
    }

    struct FakeWorld {
        biome: u8,
        light: u8,
        terrain: Terrain,
        unloaded: BTreeSet<(i32, i32)>,
    }

    impl FakeWorld {
        fn new(biome: u8, light: u8, terrain: Terrain) -> Self {
            Self {
                biome,
                light,
                terrain,
                unloaded: BTreeSet::new(),
            }
        }

        fn block_id(&self, _x: i32, y: i32, _z: i32) -> u16 {
            match self.terrain {
                Terrain::Flat(id) => {
                    if y < 63 {
                        1
                    } else if y == 63 {
                        id
                    } else {
                        0
                    }
                }
                Terrain::SnowOver(below) => {
                    if y < 62 {
                        1
                    } else if y == 62 {
                        below
                    } else if y == 63 {
                        BLOCK_SNOW_LAYER
                    } else {
                        0
                    }
                }
                Terrain::Decorated { ground, decor } => {
                    if y < 63 {
                        1
                    } else if y == 63 {
                        ground
                    } else if y == 64 {
                        decor
                    } else {
                        0
                    }
                }
                Terrain::DecoratedHead { ground, decor } => {
                    if y < 63 {
                        1
                    } else if y == 63 {
                        ground
                    } else if y == 64 {
                        decor
                    } else if y == 65 {
                        1
                    } else {
                        0
                    }
                }
                Terrain::Canopy { ground, above } => {
                    if y < 63 {
                        1
                    } else if y == 63 {
                        ground
                    } else if y == 66 {
                        above
                    } else {
                        0
                    }
                }
                Terrain::Air => {
                    if y < 0 {
                        1
                    } else {
                        0
                    }
                }
                Terrain::Water { bed, top } => {
                    if y <= bed {
                        1
                    } else if y <= top {
                        BLOCK_FLOWING_WATER
                    } else {
                        0
                    }
                }
            }
        }
    }

    impl SpawnWorld for FakeWorld {
        fn spawn_block_id(&self, x: i32, y: i32, z: i32) -> u16 {
            self.block_id(x, y, z)
        }
        fn spawn_biome_raw(&self, _x: i32, _z: i32) -> u8 {
            self.biome
        }
        fn spawn_light(&self, _x: i32, _y: i32, _z: i32) -> u8 {
            self.light
        }
        fn spawn_chunk_loaded(&self, cx: i32, cz: i32) -> bool {
            !self.unloaded.contains(&(cx, cz))
        }
    }

    impl BlockWorld for FakeWorld {
        fn block_at(&self, x: i32, y: i32, z: i32) -> BlockState {
            BlockState::new(BlockId(self.block_id(x, y, z) as u8), 0)
        }
    }

    const PLAYER: [f64; 3] = [0.5, 64.0, 0.5];

    /// Deterministic ring chunks around PLAYER: scan a fixed grid,
    /// keep centres in [24, 128], sorted, first `n`.
    fn ring_chunks(n: usize) -> Vec<(i32, i32)> {
        let mut chunks: Vec<(i32, i32)> = Vec::new();
        for cx in -10..=10 {
            for cz in -10..=10 {
                let dx = (cx * 16 + 8) as f64 - PLAYER[0];
                let dz = (cz * 16 + 8) as f64 - PLAYER[2];
                if (24.0..=128.0).contains(&(dx * dx + dz * dz).sqrt()) {
                    chunks.push((cx, cz));
                }
            }
        }
        chunks.sort_unstable();
        chunks.truncate(n);
        chunks
    }

    fn kinds_of(a: &AnimalWorld, ids: &[u32]) -> Vec<AnimalKind> {
        ids.iter()
            .map(|&id| a.get(id).expect("spawned id lives").kind())
            .collect()
    }

    #[test]
    fn biome_family_coverage_61_ids_and_never_natural() {
        // 61 unique family ids, no panics anywhere.
        let mut ids = ALL_BIOME_IDS.to_vec();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 61);
        // Frozen family→creature rows pin the transcription.
        let plains: &[(AnimalKind, u32, u8, u8)] = &[
            (AnimalKind::Sheep, 12, 4, 4),
            (AnimalKind::Pig, 10, 4, 4),
            (AnimalKind::Chicken, 10, 4, 4),
            (AnimalKind::Cow, 8, 4, 4),
            (AnimalKind::Horse, 5, 2, 6),
            (AnimalKind::Donkey, 1, 1, 3),
        ];
        for biome in [1u8, 129, 35, 36, 163, 164] {
            let list = biome_spawn_list(biome, SpawnCategory::Creature);
            assert_eq!(list.len(), plains.len(), "plains/savanna biome {biome}");
            for (got, want) in list.iter().zip(plains) {
                assert_eq!(got.kind, want.0, "biome {biome}");
                assert_eq!(
                    (got.weight, got.min_group, got.max_group),
                    (want.1, want.2, want.3)
                );
            }
        }
        let desert = biome_spawn_list(2, SpawnCategory::Creature);
        assert_eq!(
            desert
                .iter()
                .map(|e| (e.kind, e.weight, e.min_group, e.max_group))
                .collect::<Vec<_>>(),
            vec![
                (AnimalKind::Rabbit, 10, 1, 3),
                (AnimalKind::Horse, 5, 2, 6),
                (AnimalKind::Donkey, 2, 1, 3),
            ]
        );
        // Every id: ambient bat row; creature/water per family;
        // never-natural kinds appear nowhere; weights positive,
        // groups sane.
        for &biome in &ALL_BIOME_IDS {
            let ambient = biome_spawn_list(biome, SpawnCategory::Ambient);
            assert_eq!(ambient, AMBIENT, "ambient must hold for biome {biome}");
            for cat in [
                SpawnCategory::Creature,
                SpawnCategory::WaterCreature,
                SpawnCategory::Ambient,
            ] {
                for e in biome_spawn_list(biome, cat) {
                    assert!(e.weight > 0, "biome {biome} cat {cat:?}");
                    assert!(e.min_group >= 1 && e.min_group <= e.max_group);
                    assert_eq!(
                        spawn_category(e.kind),
                        Some(cat),
                        "entry kind category must match its list (biome {biome})"
                    );
                }
            }
        }
        // HIGH membership rows.
        for &biome in &ALL_BIOME_IDS {
            let creature = biome_spawn_list(biome, SpawnCategory::Creature);
            let has_mooshroom = creature.iter().any(|e| e.kind == AnimalKind::Mooshroom);
            assert_eq!(
                has_mooshroom,
                matches!(biome, 14 | 15),
                "mooshroom only in mushroom biome, got {biome}"
            );
            let has_ocelot = creature.iter().any(|e| e.kind == AnimalKind::Ocelot);
            assert_eq!(
                has_ocelot,
                matches!(biome, 23 | 151),
                "ocelot only jungle edge, got {biome}"
            );
            let water = biome_spawn_list(biome, SpawnCategory::WaterCreature);
            assert_eq!(
                water,
                if matches!(biome, 0 | 10 | 24 | 7 | 11) {
                    WATER_CREATURE
                } else {
                    EMPTY
                },
                "squid only ocean/river, got {biome}"
            );
        }
        // Empty creature families.
        for biome in [16u8, 25, 26, 7, 11, 0, 10, 24, 8, 9] {
            assert!(
                biome_spawn_list(biome, SpawnCategory::Creature).is_empty(),
                "biome {biome} creature ∅"
            );
        }
        // Unlisted ids: everything empty, no panic (incl. extremes).
        for biome in [40u8, 99, 127, 200, 255] {
            if ALL_BIOME_IDS.contains(&biome) {
                continue;
            }
            for cat in [
                SpawnCategory::Creature,
                SpawnCategory::WaterCreature,
                SpawnCategory::Ambient,
            ] {
                assert!(
                    biome_spawn_list(biome, cat).is_empty(),
                    "unlisted {biome} {cat:?}"
                );
            }
        }
        // Category map (incl. never-natural).
        assert_eq!(
            spawn_category(AnimalKind::Squid),
            Some(SpawnCategory::WaterCreature)
        );
        assert_eq!(
            spawn_category(AnimalKind::Bat),
            Some(SpawnCategory::Ambient)
        );
        assert_eq!(
            spawn_category(AnimalKind::Mooshroom),
            Some(SpawnCategory::Creature)
        );
        for kind in [
            AnimalKind::Mule,
            AnimalKind::SkeletonHorse,
            AnimalKind::ZombieHorse,
        ] {
            assert_eq!(spawn_category(kind), None, "{kind:?} never natural");
        }
    }

    #[test]
    fn weighted_pick_table_order_walk() {
        let list = PLAINS_CREATURE;
        let total: u32 = list.iter().map(|e| e.weight).sum();
        assert_eq!(total, 12 + 10 + 10 + 8 + 5 + 1);
        // Boundary picks pin the cumulative table-order walk.
        assert_eq!(weighted_pick(list, 0).unwrap().kind, AnimalKind::Sheep);
        assert_eq!(weighted_pick(list, 11).unwrap().kind, AnimalKind::Sheep);
        assert_eq!(weighted_pick(list, 12).unwrap().kind, AnimalKind::Pig);
        assert_eq!(weighted_pick(list, 21).unwrap().kind, AnimalKind::Pig);
        assert_eq!(weighted_pick(list, 22).unwrap().kind, AnimalKind::Chicken);
        assert_eq!(weighted_pick(list, 45).unwrap().kind, AnimalKind::Donkey);
        assert_eq!(
            weighted_pick(list, total - 1).unwrap().kind,
            AnimalKind::Donkey
        );
        assert_eq!(weighted_pick(list, total), None);
    }

    #[test]
    fn variant_draws_horse_rabbit_others() {
        // Horse: coat next_int_bound(7) then markings next_int_bound(5),
        // replicated against an independent stream.
        let mut want = JavaRandom::new(4242);
        let (coat, marks) = (want.next_int_bound(7) as u8, want.next_int_bound(5) as u8);
        let mut rng = JavaRandom::new(4242);
        assert_eq!(roll_variant(AnimalKind::Horse, &mut rng), (coat, marks));
        assert_eq!(rng.raw_seed(), want.raw_seed());
        // Rabbit: one next_int_bound(7), never killer (7).
        let mut want = JavaRandom::new(99);
        let v = want.next_int_bound(7) as u8;
        let mut rng = JavaRandom::new(99);
        assert_eq!(roll_variant(AnimalKind::Rabbit, &mut rng), (v, 0));
        assert!(v <= 6);
        assert_eq!(rng.raw_seed(), want.raw_seed());
        // Others (incl. donkey): zero draws, (0, 0).
        for kind in [
            AnimalKind::Pig,
            AnimalKind::Donkey,
            AnimalKind::Mooshroom,
            AnimalKind::Bat,
            AnimalKind::Squid,
        ] {
            let mut rng = JavaRandom::new(7);
            let before = rng.raw_seed();
            assert_eq!(roll_variant(kind, &mut rng), (0, 0), "{kind:?}");
            assert_eq!(rng.raw_seed(), before, "{kind:?} must draw nothing");
        }
    }

    #[test]
    fn land_ground_and_light_gates_table() {
        // Pure block-geometry gate (land_feet_y) over kinds × grounds.
        let cases: &[(Terrain, AnimalKind, bool)] = &[
            // default grass-only kinds
            (Terrain::Flat(2), AnimalKind::Pig, true),
            (Terrain::Flat(2), AnimalKind::Sheep, true),
            (Terrain::Flat(2), AnimalKind::Cow, true),
            (Terrain::Flat(2), AnimalKind::Chicken, true),
            (Terrain::Flat(2), AnimalKind::Wolf, true),
            (Terrain::Flat(2), AnimalKind::Ocelot, true),
            (Terrain::Flat(12), AnimalKind::Pig, false),
            (Terrain::Flat(12), AnimalKind::Cow, false),
            (Terrain::Flat(1), AnimalKind::Pig, false),
            (Terrain::Flat(110), AnimalKind::Pig, false),
            // rabbit/horse/donkey also sand
            (Terrain::Flat(12), AnimalKind::Rabbit, true),
            (Terrain::Flat(12), AnimalKind::Horse, true),
            (Terrain::Flat(12), AnimalKind::Donkey, true),
            (Terrain::Flat(110), AnimalKind::Rabbit, false),
            // mooshroom mycelium or grass only
            (Terrain::Flat(110), AnimalKind::Mooshroom, true),
            (Terrain::Flat(2), AnimalKind::Mooshroom, true),
            (Terrain::Flat(12), AnimalKind::Mooshroom, false),
            (Terrain::Flat(1), AnimalKind::Mooshroom, false),
            // snow layer over grass qualifies (cell below); over stone no
            (Terrain::SnowOver(2), AnimalKind::Pig, true),
            (Terrain::SnowOver(2), AnimalKind::Mooshroom, true),
            (Terrain::SnowOver(1), AnimalKind::Pig, false),
            (Terrain::SnowOver(12), AnimalKind::Rabbit, true),
            (Terrain::Air, AnimalKind::Pig, false),
        ];
        for (terrain, kind, ok) in cases {
            let w = FakeWorld::new(1, 15, terrain.clone());
            let got = land_feet_y(&w, *kind, 40, 8);
            assert_eq!(got.is_some(), *ok, "{kind:?} on {terrain:?} => {got:?}");
            if *ok {
                // Feet sit on top of ground y=63 (or snow y=63 → feet 64).
                assert_eq!(got, Some(64), "{kind:?} feet");
            }
        }
        // Light gate (full validator): grass at light 8 never spawns a
        // land animal; light 9 does (plains, seeded attempts).
        for (light, expect_spawn) in [(8u8, false), (9u8, true), (15u8, true)] {
            let w = FakeWorld::new(1, light, Terrain::Flat(2));
            let pos = validate_position(AnimalKind::Pig, &w, PLAYER, 2, 0, 40, 8, None);
            assert_eq!(pos.is_some(), expect_spawn, "light {light}");
            if expect_spawn {
                assert_eq!(pos, Some([40.5, 64.0, 8.5]));
            }
        }
        // Head-blocked: feet cell occupied ⇒ invalid (flat with a
        // block at feet via SnowOver-like custom terrain is covered
        // by the Air/Flat gates; here chunk-unloaded rejects first).
        let mut w = FakeWorld::new(1, 15, Terrain::Flat(2));
        w.unloaded.insert((2, 0));
        assert_eq!(
            validate_position(AnimalKind::Pig, &w, PLAYER, 2, 0, 40, 8, None),
            None,
            "unloaded chunk must reject"
        );
    }

    #[test]
    fn squid_band_and_bat_dark_rules() {
        // Squid: highest water y ∈ [46,62] only; above air-or-water.
        for (top, ok) in [(45, false), (46, true), (60, true), (62, true), (63, false)] {
            let w = FakeWorld::new(0, 15, Terrain::Water { bed: 30, top });
            let pos = validate_position(AnimalKind::Squid, &w, PLAYER, 2, 0, 40, 8, None);
            assert_eq!(pos.is_some(), ok, "squid top {top}");
            if ok {
                assert_eq!(pos, Some([40.5, top as f64, 8.5]));
            }
        }
        // Squid has no light rule: light 0 still validates.
        let w = FakeWorld::new(0, 0, Terrain::Water { bed: 30, top: 60 });
        assert!(validate_position(AnimalKind::Squid, &w, PLAYER, 2, 0, 40, 8, None).is_some());
        // Bat: light ≤ 3, feet+head air, any y in the drawn 0..63 band
        // (validator takes the drawn y; band itself is the draw bound).
        for (light, ok) in [(0u8, true), (3, true), (4, false), (15, false)] {
            let w = FakeWorld::new(1, light, Terrain::Air);
            let pos = validate_position(AnimalKind::Bat, &w, PLAYER, 2, 0, 40, 8, Some(32));
            assert_eq!(pos.is_some(), ok, "bat light {light}");
            if ok {
                assert_eq!(pos, Some([40.5, 32.0, 8.5]));
            }
        }
        // Bat in solid rock (flat terrain feet cell is stone) fails
        // even in darkness — the air check, not a ceiling rule.
        let w = FakeWorld::new(1, 0, Terrain::Flat(2));
        assert_eq!(
            validate_position(AnimalKind::Bat, &w, PLAYER, 2, 0, 40, 8, Some(63)),
            None
        );
        assert_eq!(
            validate_position(AnimalKind::Bat, &w, PLAYER, 2, 0, 40, 8, Some(10)),
            None
        );
    }

    #[test]
    fn ring_bounds_centre_and_position() {
        // Centre filter: chunk (0,0) centre (8,8) is ~11 from PLAYER
        // (inside 24 ⇒ ineligible); chunk (2,0) centre (40,8) is
        // ~40 (eligible); chunk (9,0) centre (152,8) is ~152
        // (beyond 128 ⇒ ineligible).
        let w = FakeWorld::new(1, 15, Terrain::Flat(2));
        let eligible = eligible_chunks(&[(0, 0), (2, 0), (9, 0), (2, 0)], &w, PLAYER);
        assert_eq!(eligible, vec![(2, 0)], "sorted-unique + centre ring");
        // Exact-boundary centres: player at (8,·,8); chunk (8,0)
        // centre (136,8) is exactly 128 ⇒ eligible (inclusive);
        // chunk (6,0) centre (104,8) is 96 ⇒ also eligible here;
        // use (0,0) centre (8,8) distance 0 ⇒ ineligible.
        let p2 = [8.0, 64.0, 8.0];
        let eligible = eligible_chunks(&[(8, 0), (0, 0), (9, 0)], &w, p2);
        assert_eq!(eligible, vec![(8, 0)], "128 inclusive, 136+ excluded");
        // Tick level: only-inside chunks never spawn; only-beyond
        // never spawn (many ticks, generous caps in the beyond case
        // means eligibility — not the cap — is what blocks).
        // Note: the inside fixture is just [(0,0)] —
        // (1,0)'s centre is 24.7 from PLAYER, i.e. eligible, and
        // only the old raw-zero cap kept it spawn-free.
        for chunks in [vec![(0, 0)], vec![(9, 0), (10, 0), (-9, 0)]] {
            let w = FakeWorld::new(1, 15, Terrain::Flat(2));
            let mut a = AnimalWorld::new(5);
            let mut d = SpawnDirector::new(5);
            for _ in 0..10 {
                assert!(
                    d.tick(&mut a, &w, PLAYER, &chunks).is_empty(),
                    "chunks {chunks:?}"
                );
            }
            assert_eq!(a.len(), 0);
        }
        // 3D position gate: a land candidate in an eligible chunk but
        // with feet far in y from the player (dist3D > 128 despite
        // the 2D centre being in-ring) is rejected by the validator.
        // Air terrain has no ground; use Flat and move the player
        // 200 above the surface — the 2D centre is still in ring.
        let w = FakeWorld::new(1, 15, Terrain::Flat(2));
        let high_player = [40.5, 300.0, 8.5];
        assert_eq!(
            validate_position(AnimalKind::Pig, &w, high_player, 2, 0, 40, 8, None),
            None,
            "dist3D > 128 must reject"
        );
        assert!(validate_position(AnimalKind::Pig, &w, PLAYER, 2, 0, 40, 8, None).is_some());
    }

    #[test]
    fn director_determinism_seeded_sequence() {
        // Two directors, same seed/fixture: identical 12-tick spawn
        // pattern (ids, kinds, positions, variants). A different
        // seed diverges (verified pair pinned by execution below
        // via the twin-run equality + non-empty first tick).
        let run = |seed: i64| -> Vec<(u32, AnimalKind, [f64; 3], u8, u8)> {
            let w = FakeWorld::new(1, 15, Terrain::Flat(2));
            let chunks = ring_chunks(57);
            let mut a = AnimalWorld::new(seed);
            let mut d = SpawnDirector::new(seed);
            let mut out = Vec::new();
            for _ in 0..12 {
                for id in d.tick(&mut a, &w, PLAYER, &chunks) {
                    let s = a.get(id).expect("spawned");
                    out.push((id, s.kind(), s.entity.pos, s.variant, s.markings));
                }
            }
            out
        };
        let first = run(42);
        assert_eq!(first, run(42), "same seed + fixture => same sequence");
        assert!(!first.is_empty(), "seed 42 plains fixture must spawn");
        // Every spawned animal is persistent=false, adult, has a
        // scheduler installed (goals non-empty), and — for rabbits —
        // variant ≤ 6 (never killer).
        let w = FakeWorld::new(1, 15, Terrain::Flat(2));
        let chunks = ring_chunks(57);
        let mut a = AnimalWorld::new(42);
        let mut d = SpawnDirector::new(42);
        let mut any_scheduler = false;
        for _ in 0..12 {
            for id in d.tick(&mut a, &w, PLAYER, &chunks) {
                let s = a.get(id).expect("spawned");
                assert!(!s.is_baby);
                assert!(!s.entity.persistence_required, "natural spawns despawn");
                assert!(!s.scheduler.goals.is_empty(), "wild scheduler installed");
                any_scheduler = true;
                if s.kind() == AnimalKind::Rabbit {
                    assert!(s.variant <= 6, "never killer bunny variant 7");
                }
                if s.kind() == AnimalKind::Horse {
                    assert!(s.variant <= 6 && s.markings <= 4);
                }
            }
        }
        assert!(any_scheduler);
    }

    #[test]
    fn director_seeded_first_tick_pinned() {
        // PINNED (execution-derived, seed 42, plains/grass/light15,
        // 57 eligible ring chunks, player [0.5,64,0.5]): the first
        // tick's creature attempt draw order — chunk, x, z, weighted
        // pick, group, [member0 validation], variant-on-spawn, then
        // members 1..group at ≤3 fresh tries — frozen here so any
        // draw-order drift fails loudly. (Water cap is 0 at 57
        // chunks; ambient bats fail the light gate after their
        // draws, so tick 1 returns creature spawns only.)
        let w = FakeWorld::new(1, 15, Terrain::Flat(2));
        let chunks = ring_chunks(57);
        let mut a = AnimalWorld::new(42);
        let mut d = SpawnDirector::new(42);
        let ids = d.tick(&mut a, &w, PLAYER, &chunks);
        let got: Vec<(AnimalKind, [f64; 3], u8, u8)> = ids
            .iter()
            .map(|&id| {
                let s = a.get(id).expect("spawned");
                (s.kind(), s.entity.pos, s.variant, s.markings)
            })
            .collect();
        // Execution-pinned expectation (probe run 2026-12-15):
        // weighted pick lands on Sheep (group pinned 4 = min=max,
        // no group draw), member 0 then members 1..3 each valid on
        // their first fresh try, sheep variant draws are zero.
        assert_eq!(ids, vec![1, 2, 3, 4]);
        assert_eq!(
            got,
            vec![
                (AnimalKind::Sheep, [-95.5, 64.0, 74.5], 0, 0),
                (AnimalKind::Sheep, [-91.5, 64.0, 79.5], 0, 0),
                (AnimalKind::Sheep, [-91.5, 64.0, 75.5], 0, 0),
                (AnimalKind::Sheep, [-85.5, 64.0, 65.5], 0, 0),
            ]
        );
        assert_eq!(
            kinds_of(&a, &ids),
            vec![AnimalKind::Sheep; 4],
            "tick-1 kinds pinned"
        );
    }

    #[test]
    fn cap_enforcement_zero_and_filled() {
        // Raw floor caps at 19 eligible chunks are all zero
        // (floor(10·19/289)=0, floor(5·19/289)=0, floor(15·19/289)=0)
        // — `spawn_caps` itself is unchanged. Deviation:
        // the director's effective caps floor at 1 when any chunk is
        // eligible, so this fixture now spawns; the zero case that
        // still draws nothing is *no eligible chunks* (below).
        let chunks = ring_chunks(19);
        assert_eq!(spawn_caps(chunks.len()), (4, 0, 0, 0));
        assert_eq!(
            eligible_chunks(&chunks, &FakeWorld::new(1, 15, Terrain::Flat(2)), PLAYER).len(),
            19
        );
        let w = FakeWorld::new(1, 15, Terrain::Flat(2));
        let mut a = AnimalWorld::new(3);
        let mut d = SpawnDirector::new(3);
        let mut spawned_any = false;
        for _ in 0..10 {
            if !d.tick(&mut a, &w, PLAYER, &chunks).is_empty() {
                spawned_any = true;
                break;
            }
        }
        assert!(spawned_any, "min-cap-1 must spawn at 19 eligible chunks");

        // No eligible chunks ⇒ effective caps 0 ⇒ spawn nothing and
        // consume no director draws (the earlier zero-draw contract,
        // now keyed on eligibility rather than the raw floor).
        // Chunk (0,0) centre (8,8) is ~10.6 from PLAYER (< 24 ⇒
        // ineligible; note (1,0) at 24.7 WOULD be eligible).
        let inner = vec![(0, 0)];
        assert!(eligible_chunks(&inner, &w, PLAYER).is_empty());
        let mut a = AnimalWorld::new(3);
        let mut d = SpawnDirector::new(3);
        let seed_before = d.rng.raw_seed();
        for _ in 0..5 {
            assert!(d.tick(&mut a, &w, PLAYER, &inner).is_empty());
        }
        assert_eq!(a.len(), 0);
        assert_eq!(
            d.rng.raw_seed(),
            seed_before,
            "no-eligible ticks draw nothing"
        );

        // Filled creature cap: 29 eligible ⇒ creature cap 1
        // (floor(10·29/289)=1). One pre-existing pig fills it: no
        // creature spawn on a fixture that would otherwise spawn.
        let chunks = ring_chunks(29);
        assert_eq!(spawn_caps(chunks.len()).1, 1);
        let w = FakeWorld::new(2, 15, Terrain::Flat(12)); // desert/sand (rabbits would spawn)
        let mut a = AnimalWorld::new(11);
        let pig = a.spawn(&PIG_PARAMS, [40.5, 64.0, 8.5], false);
        let mut d = SpawnDirector::new(11);
        for _ in 0..10 {
            let ids = d.tick(&mut a, &w, PLAYER, &chunks);
            assert!(
                ids.iter()
                    .all(|&id| a.get(id).unwrap().kind() != AnimalKind::Rabbit),
                "filled creature cap must block rabbits: {ids:?}"
            );
        }
        assert_eq!(
            category_count(&a, SpawnCategory::Creature),
            1,
            "only the filler pig"
        );
        assert!(a.get(pig).is_some());
        // Below cap the same fixture spawns (control): empty world.
        let mut a2 = AnimalWorld::new(11);
        let mut d2 = SpawnDirector::new(11);
        let mut spawned_any = false;
        for _ in 0..10 {
            if !d2.tick(&mut a2, &w, PLAYER, &chunks).is_empty() {
                spawned_any = true;
                break;
            }
        }
        assert!(spawned_any, "below-cap control must spawn on desert/sand");
    }

    #[test]
    fn validity_gates_tick_level() {
        // Light: plains/grass at light 8 ⇒ no creature spawns ever
        // (bat also fails: light 8 > 3; water cap 0 at 29 chunks?
        // floor(5·29/289)=0 — so the world stays empty).
        let chunks = ring_chunks(29);
        let w = FakeWorld::new(1, 8, Terrain::Flat(2));
        let mut a = AnimalWorld::new(21);
        let mut d = SpawnDirector::new(21);
        for _ in 0..20 {
            assert!(
                d.tick(&mut a, &w, PLAYER, &chunks).is_empty(),
                "light 8 gate"
            );
        }
        assert_eq!(a.len(), 0);

        // Ground/biome: forest-set kinds on sand (12) never spawn
        // (forest has no sand-tolerant kind); on grass they do.
        let w_sand = FakeWorld::new(4, 15, Terrain::Flat(12));
        let mut a = AnimalWorld::new(22);
        let mut d = SpawnDirector::new(22);
        for _ in 0..20 {
            assert!(
                d.tick(&mut a, &w_sand, PLAYER, &chunks).is_empty(),
                "forest on sand"
            );
        }
        let w_grass = FakeWorld::new(4, 15, Terrain::Flat(2));
        let mut a = AnimalWorld::new(22);
        let mut d = SpawnDirector::new(22);
        let mut any = false;
        for _ in 0..20 {
            if !d.tick(&mut a, &w_grass, PLAYER, &chunks).is_empty() {
                any = true;
                break;
            }
        }
        assert!(any, "forest on grass must spawn");

        // Desert-sand allowance: desert biome on sand spawns
        // rabbit/horse/donkey (all sand-tolerant).
        let w_desert = FakeWorld::new(2, 15, Terrain::Flat(12));
        let mut a = AnimalWorld::new(23);
        let mut d = SpawnDirector::new(23);
        let mut kinds = Vec::new();
        for _ in 0..20 {
            for id in d.tick(&mut a, &w_desert, PLAYER, &chunks) {
                kinds.push(a.get(id).unwrap().kind());
            }
            if !kinds.is_empty() {
                break;
            }
        }
        assert!(!kinds.is_empty(), "desert sand must spawn");
        assert!(kinds.iter().all(|k| matches!(
            k,
            AnimalKind::Rabbit | AnimalKind::Horse | AnimalKind::Donkey
        )));

        // Mushroom-only: mushroom biome on mycelium spawns mooshrooms;
        // plains on mycelium spawns nothing (no plains kind takes 110).
        let w_mush = FakeWorld::new(14, 15, Terrain::Flat(110));
        let mut a = AnimalWorld::new(24);
        let mut d = SpawnDirector::new(24);
        let mut mooshrooms = 0;
        for _ in 0..20 {
            for id in d.tick(&mut a, &w_mush, PLAYER, &chunks) {
                if a.get(id).unwrap().kind() == AnimalKind::Mooshroom {
                    mooshrooms += 1;
                }
            }
            if mooshrooms > 0 {
                break;
            }
        }
        assert!(mooshrooms > 0, "mushroom biome must spawn mooshroom");
        let w_plains_mycelium = FakeWorld::new(1, 15, Terrain::Flat(110));
        let mut a = AnimalWorld::new(24);
        let mut d = SpawnDirector::new(24);
        for _ in 0..20 {
            assert!(
                d.tick(&mut a, &w_plains_mycelium, PLAYER, &chunks)
                    .is_empty(),
                "plains kinds reject mycelium ground"
            );
        }
    }

    #[test]
    fn decoration_transparent_scan_and_blocking_tops() {
        // Plant decoration is transparent to the land scan and may
        // occupy the feet cell; every non-decoration block stops
        // the scan (leaves/log/water/stone/cactus/pumpkin tops and
        // canopy over grass all reject for a grass kind).
        for decor in [31u16, 32, 37, 38, 39, 40, 59, 83, 111, 141, 142, 175] {
            assert!(is_plant_decoration(decor), "decor {decor}");
            let w = FakeWorld::new(1, 15, Terrain::Decorated { ground: 2, decor });
            assert_eq!(
                land_feet_y(&w, AnimalKind::Pig, 40, 8),
                Some(64),
                "pig on grass under decor {decor}"
            );
        }
        // Blocking ids are never decoration (cactus 81 included:
        // it stops the scan like any solid top).
        for id in [1u16, 2, 8, 9, 12, 17, 18, 78, 81, 86, 110, 161, 162] {
            assert!(!is_plant_decoration(id), "blocking {id}");
            assert!(!spawn_cell_open(id), "closed cell {id}");
        }
        assert!(spawn_cell_open(0), "air is open");
        assert!(spawn_cell_open(31), "decoration cell is open");
        let cases: &[(Terrain, AnimalKind, bool)] = &[
            // Decoration over a non-allowed ground still rejects.
            (
                Terrain::Decorated {
                    ground: 1,
                    decor: 31,
                },
                AnimalKind::Pig,
                false,
            ),
            (
                Terrain::Decorated {
                    ground: 12,
                    decor: 31,
                },
                AnimalKind::Pig,
                false,
            ),
            (
                Terrain::Decorated {
                    ground: 12,
                    decor: 37,
                },
                AnimalKind::Rabbit,
                true,
            ),
            (
                Terrain::Decorated {
                    ground: 110,
                    decor: 31,
                },
                AnimalKind::Mooshroom,
                true,
            ),
            // Stone in the head cell rejects even under decoration.
            (
                Terrain::DecoratedHead {
                    ground: 2,
                    decor: 31,
                },
                AnimalKind::Pig,
                false,
            ),
            // Blocking tops reject for a grass kind.
            (Terrain::Flat(18), AnimalKind::Pig, false), // oak leaves top
            (Terrain::Flat(161), AnimalKind::Pig, false), // acacia leaves top
            (Terrain::Flat(8), AnimalKind::Pig, false),  // still water top
            (Terrain::Flat(9), AnimalKind::Cow, false),  // flowing water top
            (Terrain::Flat(86), AnimalKind::Sheep, false), // pumpkin top
            (Terrain::Flat(81), AnimalKind::Rabbit, false), // cactus top
            // Canopy/log over grass stops the scan before the grass.
            (
                Terrain::Canopy {
                    ground: 2,
                    above: 18,
                },
                AnimalKind::Pig,
                false,
            ),
            (
                Terrain::Canopy {
                    ground: 2,
                    above: 161,
                },
                AnimalKind::Sheep,
                false,
            ),
            (
                Terrain::Canopy {
                    ground: 2,
                    above: 17,
                },
                AnimalKind::Pig,
                false,
            ),
        ];
        for (terrain, kind, ok) in cases {
            let w = FakeWorld::new(1, 15, terrain.clone());
            let got = land_feet_y(&w, *kind, 40, 8);
            assert_eq!(got.is_some(), *ok, "{kind:?} on {terrain:?} => {got:?}");
            if *ok {
                assert_eq!(got, Some(64), "{kind:?} feet on {terrain:?}");
            }
        }
    }

    #[test]
    fn decoration_tick_level_deterministic_and_rejections() {
        // Deterministic: plains/grass with tall grass in every
        // feet cell, seed 42, 57 eligible ring chunks — the draw
        // order is the bare-grass one, so tick 1 is the pinned
        // sheep group at the pinned positions, feet y=64 on
        // grass y=63 (decorated cell).
        let w = FakeWorld::new(
            1,
            15,
            Terrain::Decorated {
                ground: 2,
                decor: 31,
            },
        );
        let chunks = ring_chunks(57);
        let mut a = AnimalWorld::new(42);
        let mut d = SpawnDirector::new(42);
        let ids = d.tick(&mut a, &w, PLAYER, &chunks);
        assert_eq!(ids, vec![1, 2, 3, 4]);
        assert_eq!(
            kinds_of(&a, &ids),
            vec![AnimalKind::Sheep; 4],
            "decorated grass tick-1 kinds pinned"
        );
        for &id in &ids {
            let s = a.get(id).expect("spawned");
            let bx = s.entity.pos[0].floor() as i32;
            let bz = s.entity.pos[2].floor() as i32;
            assert_eq!(s.entity.pos[1], 64.0, "feet y on decorated grass");
            assert_eq!(
                w.spawn_block_id(bx, 63, bz),
                2,
                "ground below feet is grass"
            );
            assert_eq!(
                w.spawn_block_id(bx, 64, bz),
                31,
                "feet cell holds the decoration"
            );
        }
        // Rejections at tick level (20 ticks each, plains biome):
        // decoration over stone, leaves tops, leaves canopy over
        // grass — nothing spawns (bat fails light 15; water list
        // is empty in plains).
        for terrain in [
            Terrain::Decorated {
                ground: 1,
                decor: 31,
            },
            Terrain::Flat(18),
            Terrain::Canopy {
                ground: 2,
                above: 18,
            },
        ] {
            let w = FakeWorld::new(1, 15, terrain.clone());
            let mut a = AnimalWorld::new(22);
            let mut d = SpawnDirector::new(22);
            for _ in 0..20 {
                assert!(
                    d.tick(&mut a, &w, PLAYER, &chunks).is_empty(),
                    "no spawn on {terrain:?}"
                );
            }
            assert_eq!(a.len(), 0, "no spawn on {terrain:?}");
        }
    }

    #[test]
    fn squid_and_bat_tick_level() {
        // Squid band: ocean with water top 60 spawns squid; top 63
        // (above the band) never does. 58 eligible chunks: water
        // cap = floor(5·58/289) = 1.
        let chunks = ring_chunks(58);
        assert_eq!(spawn_caps(chunks.len()).2, 1);
        let w = FakeWorld::new(0, 15, Terrain::Water { bed: 30, top: 60 });
        let mut a = AnimalWorld::new(31);
        let mut d = SpawnDirector::new(31);
        let mut squid_pos = None;
        for _ in 0..20 {
            for id in d.tick(&mut a, &w, PLAYER, &chunks) {
                let s = a.get(id).unwrap();
                if s.kind() == AnimalKind::Squid {
                    squid_pos = Some(s.entity.pos);
                }
            }
            if squid_pos.is_some() {
                break;
            }
        }
        let pos = squid_pos.expect("squid must spawn in band");
        assert!((46.0..=62.0).contains(&pos[1]), "squid y in band: {pos:?}");
        // Out of band: top 63 ⇒ no squid over many ticks (creature
        // ocean list is empty; bat fails light 15).
        let w = FakeWorld::new(0, 15, Terrain::Water { bed: 30, top: 63 });
        let mut a = AnimalWorld::new(31);
        let mut d = SpawnDirector::new(31);
        for _ in 0..20 {
            let ids = d.tick(&mut a, &w, PLAYER, &chunks);
            assert!(ids.is_empty(), "squid top 63 must not spawn: {ids:?}");
        }
        // Bat dark rule at tick level: air cave, light 3 spawns
        // bats (20 eligible chunks ⇒ ambient cap 1); light 4 never.
        let chunks20 = ring_chunks(20);
        assert_eq!(spawn_caps(chunks20.len()).3, 1);
        let w = FakeWorld::new(1, 3, Terrain::Air);
        let mut a = AnimalWorld::new(32);
        let mut d = SpawnDirector::new(32);
        let mut bat_y = None;
        for _ in 0..30 {
            for id in d.tick(&mut a, &w, PLAYER, &chunks20) {
                let s = a.get(id).unwrap();
                if s.kind() == AnimalKind::Bat {
                    bat_y = Some(s.entity.pos[1]);
                }
            }
            if bat_y.is_some() {
                break;
            }
        }
        let y = bat_y.expect("bat must spawn in darkness");
        assert!((0.0..=63.0).contains(&y), "bat y in drawn band: {y}");
        let w = FakeWorld::new(1, 4, Terrain::Air);
        let mut a = AnimalWorld::new(32);
        let mut d = SpawnDirector::new(32);
        for _ in 0..30 {
            assert!(
                d.tick(&mut a, &w, PLAYER, &chunks20).is_empty(),
                "bat light 4 gate"
            );
        }
    }

    #[test]
    fn small_radius_density_rd2_rd3_rd6() {
        // Density fixture: square loaded sets
        // of radius 2/3/6 chunks around the player, plains grass at
        // light 15, 6000 seeded director ticks, animals not ticked
        // (caps saturate). Measured pre-fix (2026-12-15): RD2
        // eligible=21 raw caps (5,0,0,1) ⇒ 0 spawns; RD3 eligible=45
        // ⇒ 4 spawns from tick 0; RD6 eligible=160 ⇒ 8 from tick 0.
        // Post-fix the effective caps floor at 1 per category, so
        // RD2 must spawn like RD3; draw order/attempt rate frozen.
        assert_eq!(effective_cap(0, 21), 1, "small-eligible floor");
        assert_eq!(effective_cap(0, 0), 0, "no eligible chunks ⇒ no cap");
        assert_eq!(effective_cap(5, 160), 5, "caps ≥1 unchanged");
        // First-spawn ticks seed-pinned (42): RD3/RD6 spawn on tick
        // 0; at RD2 the tick-0 leader lands inside the <24 position
        // ring and is rejected, tick 1 spawns.
        for (radius, want_eligible, want_total, want_first) in
            [(2i32, 21usize, 4usize, 1u64), (3, 45, 4, 0), (6, 160, 8, 0)]
        {
            let mut chunks = Vec::new();
            for cx in -radius..=radius {
                for cz in -radius..=radius {
                    chunks.push((cx, cz));
                }
            }
            let w = FakeWorld::new(1, 15, Terrain::Flat(2));
            let eligible = eligible_chunks(&chunks, &w, PLAYER);
            assert_eq!(eligible.len(), want_eligible, "RD{radius} eligible");
            let mut a = AnimalWorld::new(42);
            let mut d = SpawnDirector::new(42);
            let mut total = 0usize;
            let mut first: Option<u64> = None;
            for t in 0..6000u64 {
                let ids = d.tick(&mut a, &w, PLAYER, &chunks);
                if !ids.is_empty() && first.is_none() {
                    first = Some(t);
                }
                total += ids.len();
            }
            assert_eq!(
                first,
                Some(want_first),
                "RD{radius}: first spawn tick (ideal grass fixture, seed 42)"
            );
            assert_eq!(total, want_total, "RD{radius} spawns in 6000 ticks");
            assert_eq!(a.len(), total, "RD{radius}: fixture never ticks animals");
        }
    }

    #[test]
    fn director_draws_do_not_consume_animalworld_stream() {
        // (1) Trajectory: a persistent pig+scheduler in world B,
        // ticked 30× with a no-spawn director running before each
        // tick (beach biome: creature list empty; light 15 blocks
        // bats; 29 chunks ⇒ water cap 0), must trace a
        // bit-identical trajectory to world A without a director.
        // The director still consumes its own stream every tick
        // (chunk/x/z draws per category attempt), so equality
        // proves those draws never touch AnimalWorld's stream.
        let chunks = ring_chunks(29);
        let flat = FakeWorld::new(16, 15, Terrain::Flat(2)); // beach
        let run = |with_director: bool| -> Vec<([f64; 3], [f64; 3], f64)> {
            let mut a = AnimalWorld::new(777);
            let pig = a.spawn(&PIG_PARAMS, [40.5, 64.0, 8.5], false);
            {
                let s = a.get_mut(pig).unwrap();
                s.scheduler = species_scheduler(&PIG_PARAMS);
                s.entity.persistence_required = true;
            }
            let mut d = SpawnDirector::new(999);
            let mut trace = Vec::new();
            for _ in 0..30 {
                if with_director {
                    let ids = d.tick(&mut a, &flat, PLAYER, &chunks);
                    assert!(ids.is_empty(), "beach fixture must not spawn");
                }
                a.tick(&flat, PLAYER, None);
                let s = a.get(pig).expect("pig lives");
                trace.push((s.entity.pos, s.entity.vel, s.walk_phase));
            }
            trace
        };
        assert_eq!(
            run(false),
            run(true),
            "director attempts must not perturb AnimalWorld"
        );

        // (2) Spawn path: director spawns on an UNTICKED world
        // (desert kinds rabbit/horse/donkey — variant draws all on
        // the DIRECTOR stream; spawn_with_variant draws zero world
        // stream for these kinds) must leave the world stream
        // untouched — proven by the next chicken's egg timer (one
        // world-stream draw inside spawn()) being identical with
        // and without the director spawns. Neither world is ticked
        // between spawns (ticking would legitimately draw for the
        // animals' own goals). 58 chunks ⇒ creature cap 2.
        let desert = FakeWorld::new(2, 15, Terrain::Flat(2));
        let chunks58 = ring_chunks(58);
        let egg_a = {
            let mut a = AnimalWorld::new(555);
            let chicken = a.spawn(AnimalKind::Chicken.params(), [42.5, 64.0, 8.5], false);
            a.get(chicken).unwrap().egg_timer
        };
        let (egg_b, spawned_b) = {
            let mut a = AnimalWorld::new(555);
            let mut d = SpawnDirector::new(556);
            let mut spawned: Vec<(AnimalKind, u8, u8)> = Vec::new();
            for _ in 0..20 {
                for id in d.tick(&mut a, &desert, PLAYER, &chunks58) {
                    let s = a.get(id).unwrap();
                    spawned.push((s.kind(), s.variant, s.markings));
                    if s.kind() == AnimalKind::Rabbit {
                        assert!(s.variant <= 6, "rabbit variant never killer");
                    }
                }
                if !spawned.is_empty() {
                    break;
                }
            }
            let chicken = a.spawn(AnimalKind::Chicken.params(), [42.5, 64.0, 8.5], false);
            (a.get(chicken).unwrap().egg_timer, spawned)
        };
        assert!(!spawned_b.is_empty(), "director must have spawned");
        assert_eq!(
            egg_a, egg_b,
            "director spawns drew no AnimalWorld stream: {spawned_b:?}"
        );
    }
}
