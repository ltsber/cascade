//! Structure placement candidates and the `data/*.dat` persistence model
//! (Agent 40, RESEARCH.md).
//!
//! Persistence: a structure start is stored under the root compound as
//! `"" -> "data" -> "Features"`, i.e. `{data:{Features:{"[chunk_x,chunk_z]":
//! <start>}}}` (real 1.8.9 files, RT10). A start carries `id`, `ChunkX`,
//! `ChunkZ`, `BB` (6-int array), optionally `Valid` (absent on e.g.
//! Monument/Mineshaft starts in real files, so [`StructureStart::valid`]
//! is an `Option` and is only written when `Some`), `Children` (a
//! list of child compounds), and optionally `Processed` (a list of
//! `{X,Z}` chunk compounds; only written when non-empty — a real
//! Monument stores 16 entries while Village/Mineshaft starts omit the
//! key). Unknown top-level start keys are preserved verbatim in
//! [`StructureStart::extra_top`] and replayed after the known keys. A
//! child carries `id`, `BB`, `GD`, `O`, plus any extra keys
//! (e.g. village `Terrace`/`C`/`T`/`Chest`/`CA`-`CD`/`Length`/`Desert`),
//! which are preserved verbatim in [`StructureChild::extra`] and replayed,
//! never re-rolled.
//!
//! Placement: village / scattered / monument use a candidate 32-chunk grid
//! with a `nextInt(24)` offset per axis, gated by the biome at the
//! candidate chunk. **All salts below are `0` placeholders (P0
//! UNVERIFIED).** Agent 40's salt fitting was negative: the remembered
//! generic cell-seed formula does not reproduce the two empirical starts
//! (village `(17, -19)` for seed `-3369461037977538742`; monument
//! `(-15, 9)` for seed `3364116392406593341`). Do not hardcode a fit from
//! those two points alone; see the `#[ignore]`d golden tests.
//!
//! Mineshafts are not grid candidates (per-chunk roll, see
//! [`mineshaft_chance`]) and strongholds are not either (3 world-seed
//! positions, see [`stronghold_positions`]). [`structure_at_cell`]
//! therefore returns `None` for those kinds.

use mc189_core::BiomeId;
use mc189_java_math::JavaRandom;
use mc189_nbt::Tag;

// ---------------------------------------------------------------------------
// Placement constants. Every salt/multiplier is a candidate placeholder
// until a golden fit proves it (WORLDGEN.md P0 #10).
// ---------------------------------------------------------------------------

/// Grid spacing in chunks for village/scattered/monument candidates.
pub const GRID_SPACING_CHUNKS: i32 = 32;
/// Candidate offset bound: `nextInt(24)` per axis, so the candidate chunk
/// sits at cell origin + `0..=23` on each axis.
pub const CANDIDATE_OFFSET_BOUND: i32 = 24;

/// Remembered generic cell-seed multiplier for X. **UNVERIFIED** and, in
/// combination with the zero salts below, already falsified against the
/// two empirical starts named in the module docs. Kept named so a salt
/// fit can vary it in one place.
pub const CELL_MULTIPLIER_X: i64 = 341_873_128_712;
/// Remembered generic cell-seed multiplier for Z. **UNVERIFIED**, same
/// status as [`CELL_MULTIPLIER_X`].
pub const CELL_MULTIPLIER_Z: i64 = 132_897_987_541;

/// Per-kind salt added into the cell seed. Placeholder `0` (P0
/// UNVERIFIED): the real per-type salts/multipliers are unknown.
pub const SALT_VILLAGE: i64 = 0;
/// Placeholder `0` (P0 UNVERIFIED). There is one scattered generator in
/// 1.8.9 (no per-type salts): the sub-kind is chosen by candidate biome.
pub const SALT_SCATTERED: i64 = 0;
/// Placeholder `0` (P0 UNVERIFIED).
pub const SALT_MONUMENT: i64 = 0;
/// Placeholder `0` (P0 UNVERIFIED), added to the world seed before draws.
pub const SALT_STRONGHOLD: i64 = 0;

/// Raw biome ids used by the placement gates (mutants, stored as
/// `id - 256` in signed bytes, deliberately do not match).
pub const BIOME_PLAINS: BiomeId = BiomeId(1);
pub const BIOME_DESERT: BiomeId = BiomeId(2);
pub const BIOME_DESERT_HILLS: BiomeId = BiomeId(17);
pub const BIOME_SWAMP: BiomeId = BiomeId(6);
pub const BIOME_JUNGLE: BiomeId = BiomeId(21);
pub const BIOME_JUNGLE_HILLS: BiomeId = BiomeId(22);
pub const BIOME_JUNGLE_EDGE: BiomeId = BiomeId(23);
pub const BIOME_SAVANNA: BiomeId = BiomeId(35);
pub const BIOME_DEEP_OCEAN: BiomeId = BiomeId(24);

/// Mineshaft gate bound: `nextInt(80) < max(|chunk_x|, |chunk_z|)`.
pub const MINESHAFT_INT_BOUND: i32 = 80;
/// Mineshaft probability after the gate passes: `nextDouble() < 0.004`
/// (Agent 40 [M]). WORLDGEN.md records a conflicting `0.001` candidate;
/// treat `0.004` as UNVERIFIED until golden-fitted.
pub const MINESHAFT_DOUBLE_CHANCE: f64 = 0.004;

/// Stronghold count in the pre-1.9 system (3 total, not 128 rings).
pub const STRONGHOLD_COUNT: usize = 3;
/// Candidate minimum stronghold distance from origin, in blocks.
/// **UNVERIFIED** formula parameters below.
pub const STRONGHOLD_MIN_DISTANCE_BLOCKS: i32 = 1408;
/// Candidate distance draw bound: `1408 + nextInt(1281)` gives
/// `1408..=2688` blocks. **UNVERIFIED**.
pub const STRONGHOLD_DISTANCE_RANGE_BLOCKS: i32 = 1281;

// ---------------------------------------------------------------------------
// Kinds
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StructureKind {
    Village,
    Scattered,
    Monument,
    Mineshaft,
    Stronghold,
}

/// Sub-kind of the single scattered generator, chosen by candidate biome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScatteredKind {
    DesertTemple,
    JungleTemple,
    WitchHut,
}

/// Village gate: exactly Plains (1), Desert (2) or Savanna (35) by raw
/// biome id. Hills/plateau/taiga/snow and mutated variants are excluded.
pub fn is_village_biome(biome: BiomeId) -> bool {
    matches!(biome, BIOME_PLAINS | BIOME_DESERT | BIOME_SAVANNA)
}

/// Scattered sub-kind for a candidate biome, if any:
/// Desert/Desert Hills -> temple, Jungle family (21/22/23) -> jungle
/// temple, Swamp -> witch hut. Mutated variants are excluded (exact ids).
pub fn scattered_kind_for_biome(biome: BiomeId) -> Option<ScatteredKind> {
    match biome {
        BIOME_DESERT | BIOME_DESERT_HILLS => Some(ScatteredKind::DesertTemple),
        BIOME_JUNGLE | BIOME_JUNGLE_HILLS | BIOME_JUNGLE_EDGE => Some(ScatteredKind::JungleTemple),
        BIOME_SWAMP => Some(ScatteredKind::WitchHut),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Persistence data model (`data/*.dat`)
// ---------------------------------------------------------------------------

/// One structure piece. `extra` holds every non-reserved child key
/// (`id`/`BB`/`GD`/`O` are the reserved ones) verbatim, in file order.
#[derive(Debug, Clone, PartialEq)]
pub struct StructureChild {
    pub id: String,
    /// `[min_x, min_y, min_z, max_x, max_y, max_z]`, block coordinates.
    pub bounding_box: [i32; 6],
    pub generation_depth: i32,
    pub orientation: i32,
    pub extra: Vec<(String, Tag)>,
}

impl StructureChild {
    /// First extra value for `key`, if present.
    pub fn extra_get(&self, key: &str) -> Option<&Tag> {
        self.extra.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    /// Compound with reserved keys first (`id`, `BB`, `GD`, `O`), then the
    /// extra entries. Extra entries using a reserved name are skipped so
    /// the written keys stay unique.
    pub fn to_nbt(&self) -> Tag {
        let mut entries: Vec<(String, Tag)> = vec![
            ("id".into(), Tag::Str(self.id.clone())),
            ("BB".into(), Tag::IntArray(self.bounding_box.to_vec())),
            ("GD".into(), Tag::Int(self.generation_depth)),
            ("O".into(), Tag::Int(self.orientation)),
        ];
        for (k, v) in &self.extra {
            if !is_reserved_child_key(k) {
                entries.push((k.clone(), v.clone()));
            }
        }
        Tag::Compound(entries)
    }

    /// Lenient about absent scalars (Java compound getter defaults:
    /// `""`/`0`); strict about types when present and about `BB` shape.
    /// Returns `None` on a non-compound tag, a wrong-typed field, or a
    /// `BB` that is not exactly 6 integers.
    pub fn from_nbt(tag: &Tag) -> Option<Self> {
        let entries = tag.as_compound()?;
        let id = read_string_field(entries, "id")?;
        let bounding_box = read_bb_field(entries)?;
        let generation_depth = read_i32_field(entries, "GD")?;
        let orientation = read_i32_field(entries, "O")?;
        let extra = entries
            .iter()
            .filter(|(k, _)| !is_reserved_child_key(k))
            .cloned()
            .collect();
        Some(Self {
            id,
            bounding_box,
            generation_depth,
            orientation,
            extra,
        })
    }
}

/// A generated structure start. Unknown top-level start keys on disk are
/// preserved verbatim in [`StructureStart::extra_top`] (file order) and
/// replayed after the known keys by [`StructureStart::to_nbt`], so a
/// load -> save round-trip is lossless for evidenced keys too. Unknown
/// *child* keys are preserved via [`StructureChild::extra`].
#[derive(Debug, Clone, PartialEq)]
pub struct StructureStart {
    pub id: String,
    pub chunk_x: i32,
    pub chunk_z: i32,
    /// `[min_x, min_y, min_z, max_x, max_y, max_z]`, block coordinates.
    pub bounding_box: [i32; 6],
    pub children: Vec<StructureChild>,
    /// `Valid` presence as stored on disk: real Village starts carry
    /// `Valid: Byte(1)`, while Monument/Mineshaft starts omit the key
    /// entirely (RT10). `None` (absent) is preserved as-is and never
    /// written back; `Some(v)` is written as `Byte(1)`/`Byte(0)`.
    pub valid: Option<bool>,
    /// Chunks the generator has already processed for this start.
    pub processed: Vec<(i32, i32)>,
    /// Every non-reserved top-level start key, verbatim, in file order.
    pub extra_top: Vec<(String, Tag)>,
}

impl StructureStart {
    /// Start compound: `id`, `ChunkX`, `ChunkZ`, `BB`, `Valid` (only when
    /// `Some`), `Children` (a `List` of child compounds, elem_type 10 —
    /// the real on-disk shape, not a `"0"`/`"1"`-keyed compound),
    /// `Processed` (only when non-empty: a `List`, elem_type 10, of
    /// `Compound{X:Int, Z:Int}` in sorted `(x, z)` order; real Monument
    /// starts store 16 such entries while Village/Mineshaft starts omit
    /// the key, so the key is emitted only when non-empty), then any
    /// [`extra_top`](StructureStart::extra_top) entries (reserved names
    /// skipped so written keys stay unique).
    pub fn to_nbt(&self) -> Tag {
        let children = Tag::List {
            elem_type: 10,
            items: self.children.iter().map(StructureChild::to_nbt).collect(),
        };
        let mut entries: Vec<(String, Tag)> = vec![
            ("id".into(), Tag::Str(self.id.clone())),
            ("ChunkX".into(), Tag::Int(self.chunk_x)),
            ("ChunkZ".into(), Tag::Int(self.chunk_z)),
            ("BB".into(), Tag::IntArray(self.bounding_box.to_vec())),
        ];
        if let Some(valid) = self.valid {
            entries.push(("Valid".into(), Tag::Byte(if valid { 1 } else { 0 })));
        }
        entries.push(("Children".into(), children));
        if !self.processed.is_empty() {
            let mut sorted = self.processed.clone();
            sorted.sort_unstable();
            let processed = Tag::List {
                elem_type: 10,
                items: sorted
                    .iter()
                    .map(|&(x, z)| {
                        Tag::Compound(vec![("X".into(), Tag::Int(x)), ("Z".into(), Tag::Int(z))])
                    })
                    .collect(),
            };
            entries.push(("Processed".into(), processed));
        }
        for (k, v) in &self.extra_top {
            if !is_reserved_start_key(k) {
                entries.push((k.clone(), v.clone()));
            }
        }
        Tag::Compound(entries)
    }

    /// Inverse of [`StructureStart::to_nbt`]. Absent scalars take Java
    /// getter defaults (`""`/`0`, empty `Children`/`Processed`); absent
    /// `Valid` yields `valid: None` (presence preserved, not defaulted
    /// to `false`). A malformed `BB`, a wrong-typed field, or a malformed
    /// child yields `None`. `Children` accepts both the real list shape
    /// and the legacy `"0"`/`"1"`-keyed compound. `Processed` additionally
    /// accepts a flat `[x,z,...]` `IntArray`, a list of `[x,z]` pairs, and
    /// the legacy `"[x,z]" -> Byte(1)` compound (see `to_nbt` note).
    pub fn from_nbt(tag: &Tag) -> Option<Self> {
        let entries = tag.as_compound()?;
        let id = read_string_field(entries, "id")?;
        let chunk_x = read_i32_field(entries, "ChunkX")?;
        let chunk_z = read_i32_field(entries, "ChunkZ")?;
        let bounding_box = read_bb_field(entries)?;
        let valid = read_bool_field(entries, "Valid")?;
        let children = read_children_field(entries)?;
        let processed = read_processed_field(entries)?;
        let extra_top = entries
            .iter()
            .filter(|(k, _)| !is_reserved_start_key(k))
            .cloned()
            .collect();
        Some(Self {
            id,
            chunk_x,
            chunk_z,
            bounding_box,
            children,
            valid,
            processed,
            extra_top,
        })
    }
}

/// `Features` key for a start chunk: `"[x,z]"` (no spaces).
pub fn feature_key(chunk_x: i32, chunk_z: i32) -> String {
    format!("[{chunk_x},{chunk_z}]")
}

/// Parse a `"[x,z]"` feature key.
pub fn parse_feature_key(key: &str) -> Option<(i32, i32)> {
    let inner = key.strip_prefix('[')?.strip_suffix(']')?;
    let (x, z) = inner.split_once(',')?;
    Some((x.trim().parse().ok()?, z.trim().parse().ok()?))
}

/// Root compound `{data: {Features: {"[x,z]": <start>, ...}}}`, in slice
/// order — the real 1.8.9 `data/*.dat` shape (root `""` -> `data` ->
/// `Features`; the `Tag` model carries no root name).
pub fn to_features_nbt(starts: &[StructureStart]) -> Tag {
    let features = Tag::Compound(
        starts
            .iter()
            .map(|s| (feature_key(s.chunk_x, s.chunk_z), s.to_nbt()))
            .collect(),
    );
    let data = Tag::Compound(vec![("Features".into(), features)]);
    Tag::Compound(vec![("data".into(), data)])
}

/// Inverse of [`to_features_nbt`]: accepts the real root shape
/// `"" -> data -> Features`, and (leniently) a bare `{Features: {...}}`
/// wrapper or the `Features` compound itself. Entries keep file order;
/// keys are not required to match the start's `ChunkX`/`ChunkZ`.
pub fn from_features_nbt(tag: &Tag) -> Option<Vec<StructureStart>> {
    let features = if let Some(data) = tag.get("data") {
        data.get("Features")?
    } else if let Some(f) = tag.get("Features") {
        f
    } else {
        tag
    };
    let entries = features.as_compound()?;
    let mut starts = Vec::with_capacity(entries.len());
    for (_, value) in entries {
        starts.push(StructureStart::from_nbt(value)?);
    }
    Some(starts)
}

fn is_reserved_child_key(key: &str) -> bool {
    matches!(key, "id" | "BB" | "GD" | "O")
}

fn is_reserved_start_key(key: &str) -> bool {
    matches!(
        key,
        "id" | "ChunkX" | "ChunkZ" | "BB" | "Valid" | "Children" | "Processed"
    )
}

fn read_string_field(entries: &[(String, Tag)], key: &str) -> Option<String> {
    match entries.iter().find(|(k, _)| k == key).map(|(_, v)| v) {
        None => Some(String::new()),
        Some(Tag::Str(s)) => Some(s.clone()),
        Some(_) => None,
    }
}

fn read_i32_field(entries: &[(String, Tag)], key: &str) -> Option<i32> {
    match entries.iter().find(|(k, _)| k == key).map(|(_, v)| v) {
        None => Some(0),
        Some(t) => t.as_i32(),
    }
}

/// Outer `None` = malformed (present but non-numeric); inner `None` =
/// key absent, so `Valid` presence is preserved rather than defaulted.
fn read_bool_field(entries: &[(String, Tag)], key: &str) -> Option<Option<bool>> {
    match entries.iter().find(|(k, _)| k == key).map(|(_, v)| v) {
        None => Some(None),
        Some(t) => t.as_i32().map(|v| Some(v != 0)),
    }
}

fn read_bb_field(entries: &[(String, Tag)]) -> Option<[i32; 6]> {
    let tag = entries.iter().find(|(k, _)| k == "BB").map(|(_, v)| v)?;
    let values: Vec<i32> = match tag {
        Tag::IntArray(v) => v.clone(),
        Tag::List { items, .. } => items.iter().map(|t| t.as_i32()).collect::<Option<_>>()?,
        _ => return None,
    };
    let arr: [i32; 6] = values.try_into().ok()?;
    Some(arr)
}

fn read_children_field(entries: &[(String, Tag)]) -> Option<Vec<StructureChild>> {
    let tag = match entries.iter().find(|(k, _)| k == "Children") {
        None => return Some(Vec::new()),
        Some((_, v)) => v,
    };
    let values: Vec<&Tag> = match tag {
        Tag::List { items, .. } => items.iter().collect(),
        Tag::Compound(children) => {
            if children.iter().all(|(k, _)| k.parse::<usize>().is_ok()) {
                let mut indexed: Vec<(usize, &Tag)> = children
                    .iter()
                    .map(|(k, v)| (k.parse::<usize>().unwrap(), v))
                    .collect();
                indexed.sort_by_key(|&(i, _)| i);
                indexed.into_iter().map(|(_, v)| v).collect()
            } else {
                children.iter().map(|(_, v)| v).collect()
            }
        }
        _ => return None,
    };
    values.iter().map(|t| StructureChild::from_nbt(t)).collect()
}

fn read_processed_field(entries: &[(String, Tag)]) -> Option<Vec<(i32, i32)>> {
    let tag = match entries.iter().find(|(k, _)| k == "Processed") {
        None => return Some(Vec::new()),
        Some((_, v)) => v,
    };
    match tag {
        Tag::Compound(map) => map
            .iter()
            .map(|(k, _)| parse_feature_key(k))
            .collect::<Option<_>>(),
        Tag::IntArray(flat) => {
            if flat.len() % 2 != 0 {
                return None;
            }
            Some(flat.windows(2).step_by(2).map(|p| (p[0], p[1])).collect())
        }
        Tag::List { items, .. } => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(read_chunk_pair(item)?);
            }
            Some(out)
        }
        _ => None,
    }
}

fn read_chunk_pair(tag: &Tag) -> Option<(i32, i32)> {
    match tag {
        Tag::IntArray(v) if v.len() == 2 => Some((v[0], v[1])),
        Tag::List { items, .. } if items.len() == 2 => {
            Some((items[0].as_i32()?, items[1].as_i32()?))
        }
        Tag::Compound(entries) => {
            let x = entries
                .iter()
                .find(|(k, _)| k == "ChunkX" || k == "X")
                .and_then(|(_, v)| v.as_i32())?;
            let z = entries
                .iter()
                .find(|(k, _)| k == "ChunkZ" || k == "Z")
                .and_then(|(_, v)| v.as_i32())?;
            Some((x, z))
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Grid placement (village / scattered / monument)
// ---------------------------------------------------------------------------

fn salt_for(kind: StructureKind) -> Option<i64> {
    match kind {
        StructureKind::Village => Some(SALT_VILLAGE),
        StructureKind::Scattered => Some(SALT_SCATTERED),
        StructureKind::Monument => Some(SALT_MONUMENT),
        StructureKind::Mineshaft | StructureKind::Stronghold => None,
    }
}

/// Raw candidate chunk for a grid cell, before any biome gate:
/// `seed = cell_x*MULT_X + cell_z*MULT_Z + world_seed + salt` (wrapping,
/// Java `long`), then `nextInt(24)` for X and again for Z from a fresh
/// `Random(seed)`. Draw order (X before Z) is part of the candidate
/// formula and of the outstanding P0 fit. Returns `None` for the
/// non-grid kinds.
pub fn cell_candidate_chunk(
    seed: i64,
    kind: StructureKind,
    cell_x: i32,
    cell_z: i32,
) -> Option<(i32, i32)> {
    let salt = salt_for(kind)?;
    let mixed = (cell_x as i64)
        .wrapping_mul(CELL_MULTIPLIER_X)
        .wrapping_add((cell_z as i64).wrapping_mul(CELL_MULTIPLIER_Z))
        .wrapping_add(seed)
        .wrapping_add(salt);
    let mut rand = JavaRandom::new(mixed);
    let offset_x = rand.next_int_bound(CANDIDATE_OFFSET_BOUND);
    let offset_z = rand.next_int_bound(CANDIDATE_OFFSET_BOUND);
    Some((
        cell_x
            .wrapping_mul(GRID_SPACING_CHUNKS)
            .wrapping_add(offset_x),
        cell_z
            .wrapping_mul(GRID_SPACING_CHUNKS)
            .wrapping_add(offset_z),
    ))
}

/// Candidate chunk for `kind` in grid cell `(cell_x, cell_z)` (cell =
/// `chunk >> 5` coordinates), accepted only if the biome at the candidate
/// passes the kind's gate. `biome_at` takes chunk coordinates.
///
/// - Village: biome exactly Plains/Desert/Savanna.
/// - Scattered: biome in a scattered family (see
///   [`scattered_kind_for_biome`]); one roll for all sub-kinds.
/// - Monument: candidate-centre biome Deep Ocean (24). Ocean
///   preconditions beyond the centre check are simplified away (P0).
/// - Mineshaft/Stronghold: always `None`; see [`mineshaft_chance`] and
///   [`stronghold_positions`].
pub fn structure_at_cell(
    seed: i64,
    kind: StructureKind,
    cell_x: i32,
    cell_z: i32,
    biome_at: &dyn Fn(i32, i32) -> BiomeId,
) -> Option<(i32, i32)> {
    let candidate = cell_candidate_chunk(seed, kind, cell_x, cell_z)?;
    let biome = biome_at(candidate.0, candidate.1);
    let accepted = match kind {
        StructureKind::Village => is_village_biome(biome),
        StructureKind::Scattered => scattered_kind_for_biome(biome).is_some(),
        StructureKind::Monument => biome == BIOME_DEEP_OCEAN,
        StructureKind::Mineshaft | StructureKind::Stronghold => false,
    };
    if accepted {
        Some(candidate)
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Mineshaft (per-chunk, not a grid candidate)
// ---------------------------------------------------------------------------

/// Mineshaft roll for one chunk, consuming from the caller's population
/// RNG stream in this order:
///
/// 1. `nextInt(80)` — always consumed, even at the origin. The chunk
///    passes the gate iff the draw is `< max(|chunk_x|, |chunk_z|)`
///    (so at the origin, gate `0`, it always fails).
/// 2. `nextDouble()` — consumed **only if the gate passes**
///    (short-circuit, as in `rand.nextInt(80) < max && rand.nextDouble()
///    < 0.004`); the chunk is a mineshaft iff that draw is
///    `< 0.004`.
///
/// (`nextInt(80)` itself follows Java's rejection loop; that is inside
/// `JavaRandom` and bit-identical.) Absolute values use `i64` so
/// `i32::MIN` cannot overflow.
pub fn mineshaft_chance(chunk_x: i32, chunk_z: i32, rand: &mut JavaRandom) -> bool {
    let gate = (chunk_x as i64).abs().max((chunk_z as i64).abs());
    if (rand.next_int_bound(MINESHAFT_INT_BOUND) as i64) >= gate {
        return false;
    }
    rand.next_double() < MINESHAFT_DOUBLE_CHANCE
}

// ---------------------------------------------------------------------------
// Stronghold (3 world-seed positions, not a grid candidate)
// ---------------------------------------------------------------------------

/// The 3 stronghold chunk positions for a world seed. **UNVERIFIED**
/// candidate formula (distance/angle draws, P0): fresh
/// `Random(seed + SALT_STRONGHOLD)`; first draw is an angle offset
/// `nextDouble() * 2pi`, then per stronghold (index `0..3`) a distance
/// draw `1408 + nextInt(1281)` blocks at angle
/// `offset + index * 2pi / 3`. Block positions truncate toward zero
/// (Java cast) and convert to chunks by `>> 4`. Alternative draw
/// interleavings are part of the outstanding fit; host `f64` trig is
/// used (no Java-exact sin table exists in `mc189-java-math` yet).
pub fn stronghold_positions(seed: i64) -> [(i32, i32); STRONGHOLD_COUNT] {
    let mut rand = JavaRandom::new(seed.wrapping_add(SALT_STRONGHOLD));
    let angle_offset = rand.next_double() * std::f64::consts::TAU;
    let mut positions = [(0, 0); STRONGHOLD_COUNT];
    for (i, pos) in positions.iter_mut().enumerate() {
        let distance =
            STRONGHOLD_MIN_DISTANCE_BLOCKS + rand.next_int_bound(STRONGHOLD_DISTANCE_RANGE_BLOCKS);
        let angle = angle_offset + (i as f64) * (std::f64::consts::TAU / 3.0);
        let block_x = (angle.cos() * distance as f64) as i32;
        let block_z = (angle.sin() * distance as f64) as i32;
        *pos = (block_x >> 4, block_z >> 4);
    }
    positions
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_child() -> StructureChild {
        StructureChild {
            id: "ViStart".into(),
            bounding_box: [272, 60, -304, 277, 74, -299],
            generation_depth: 0,
            orientation: 1,
            extra: vec![
                ("Terrace".into(), Tag::Byte(1)),
                ("Chest".into(), Tag::Byte(0)),
            ],
        }
    }

    fn sample_start() -> StructureStart {
        StructureStart {
            id: "Village".into(),
            chunk_x: 17,
            chunk_z: -19,
            bounding_box: [272, 60, -320, 346, 81, -277],
            children: vec![
                sample_child(),
                StructureChild {
                    id: "ViDRoadPiece".into(),
                    bounding_box: [256, 63, -304, 271, 65, -289],
                    generation_depth: 2,
                    orientation: 3,
                    extra: vec![("Length".into(), Tag::Int(10))],
                },
            ],
            valid: Some(true),
            // Sorted: the writer emits Processed in sorted coord order.
            processed: vec![(-1, 0), (16, -19), (17, -19)],
            extra_top: Vec::new(),
        }
    }

    #[test]
    fn cell_candidate_always_within_cell_offsets() {
        // Accepted-biome closures per grid kind, so structure_at_cell
        // returns the raw candidate every time.
        let cases: [(StructureKind, BiomeId); 3] = [
            (StructureKind::Village, BIOME_PLAINS),
            (StructureKind::Scattered, BIOME_DESERT),
            (StructureKind::Monument, BIOME_DEEP_OCEAN),
        ];
        let cells = [
            (0, 0),
            (1, -1),
            (-1, 1),
            (-1, -1),
            (-5, 7),
            (3, 3),
            (100, -100),
        ];
        for seed in [0i64, 1, -3369461037977538742, 3364116392406593341] {
            for (kind, biome) in cases {
                for (cell_x, cell_z) in cells {
                    let got = structure_at_cell(seed, kind, cell_x, cell_z, &|_, _| biome)
                        .expect("gate biome must accept");
                    let offset_x = got.0 as i64 - cell_x as i64 * GRID_SPACING_CHUNKS as i64;
                    let offset_z = got.1 as i64 - cell_z as i64 * GRID_SPACING_CHUNKS as i64;
                    assert!(
                        (0..CANDIDATE_OFFSET_BOUND as i64).contains(&offset_x),
                        "offset_x {offset_x} for cell ({cell_x}, {cell_z})"
                    );
                    assert!(
                        (0..CANDIDATE_OFFSET_BOUND as i64).contains(&offset_z),
                        "offset_z {offset_z} for cell ({cell_x}, {cell_z})"
                    );
                    // The public raw-candidate helper agrees.
                    assert_eq!(cell_candidate_chunk(seed, kind, cell_x, cell_z), Some(got));
                }
            }
        }
    }

    #[test]
    fn placement_is_deterministic() {
        for kind in [StructureKind::Village, StructureKind::Monument] {
            let a = structure_at_cell(42, kind, -2, 3, &|_, _| BIOME_PLAINS);
            let b = structure_at_cell(42, kind, -2, 3, &|_, _| BIOME_PLAINS);
            assert_eq!(a, b);
        }
        // Not constant across seeds (guards a stub that ignores the seed).
        let mut seen = std::collections::HashSet::new();
        for seed in 0..16i64 {
            if let Some(c) =
                structure_at_cell(seed, StructureKind::Village, 0, 0, &|_, _| BIOME_DESERT)
            {
                seen.insert(c);
            }
        }
        assert!(seen.len() > 1, "candidates must vary with seed: {seen:?}");
        assert_eq!(stronghold_positions(7), stronghold_positions(7));
        let mut r1 = JavaRandom::new(9);
        let mut r2 = JavaRandom::new(9);
        for chunk in [(0, 0), (5, -3), (100, 100), (-40, 2)] {
            assert_eq!(
                mineshaft_chance(chunk.0, chunk.1, &mut r1),
                mineshaft_chance(chunk.0, chunk.1, &mut r2)
            );
        }
    }

    #[test]
    fn village_biome_gate_exact_ids_only() {
        for allowed in [BIOME_PLAINS, BIOME_DESERT, BIOME_SAVANNA] {
            assert!(is_village_biome(allowed));
            for cell in [(0, 0), (-1, 2), (4, -3)] {
                assert!(
                    structure_at_cell(123, StructureKind::Village, cell.0, cell.1, &|_, _| {
                        allowed
                    })
                    .is_some(),
                    "biome {allowed:?} must accept a village"
                );
            }
        }
        // Ocean, Extreme Hills, Forest, Savanna Plateau (36), and the
        // mutated Plains/Desert/Savanna-adjacent ids stored as negative
        // bytes (129 -> -127, 130 -> -126) must all reject.
        for rejected in [
            BiomeId(0),
            BiomeId(3),
            BiomeId(4),
            BiomeId(36),
            BiomeId::from_raw_u8(129),
            BiomeId::from_raw_u8(130),
        ] {
            assert!(!is_village_biome(rejected));
            assert!(
                structure_at_cell(123, StructureKind::Village, 0, 0, &|_, _| rejected).is_none(),
                "biome {rejected:?} must reject a village"
            );
        }
    }

    #[test]
    fn scattered_and_monument_gates() {
        assert_eq!(
            scattered_kind_for_biome(BIOME_DESERT),
            Some(ScatteredKind::DesertTemple)
        );
        assert_eq!(
            scattered_kind_for_biome(BIOME_DESERT_HILLS),
            Some(ScatteredKind::DesertTemple)
        );
        for jungle in [BIOME_JUNGLE, BIOME_JUNGLE_HILLS, BIOME_JUNGLE_EDGE] {
            assert_eq!(
                scattered_kind_for_biome(jungle),
                Some(ScatteredKind::JungleTemple)
            );
        }
        assert_eq!(
            scattered_kind_for_biome(BIOME_SWAMP),
            Some(ScatteredKind::WitchHut)
        );
        assert_eq!(scattered_kind_for_biome(BIOME_PLAINS), None);
        for biome in [BIOME_DESERT, BIOME_JUNGLE_EDGE, BIOME_SWAMP] {
            assert!(structure_at_cell(5, StructureKind::Scattered, 1, 1, &|_, _| biome).is_some());
        }
        assert!(
            structure_at_cell(5, StructureKind::Scattered, 1, 1, &|_, _| BIOME_PLAINS).is_none()
        );

        // Monument (simplified): deep-ocean centre only.
        assert!(
            structure_at_cell(5, StructureKind::Monument, 0, 0, &|_, _| BIOME_DEEP_OCEAN).is_some()
        );
        assert!(structure_at_cell(5, StructureKind::Monument, 0, 0, &|_, _| BiomeId(0)).is_none());

        // Non-grid kinds never produce a cell candidate.
        for kind in [StructureKind::Mineshaft, StructureKind::Stronghold] {
            assert_eq!(cell_candidate_chunk(1, kind, 0, 0), None);
            assert!(structure_at_cell(1, kind, 0, 0, &|_, _| BIOME_PLAINS).is_none());
        }
    }

    #[test]
    fn mineshaft_origin_gate_never_passes_and_consumes_no_double() {
        for seed in 0..64i64 {
            let mut rand = JavaRandom::new(seed);
            assert!(!mineshaft_chance(0, 0, &mut rand), "origin gate is 0");
            assert!(!mineshaft_chance(0, 0, &mut rand));
        }
        // Stream alignment: the origin call must consume exactly one
        // nextInt(80) and no nextDouble ( && short-circuit).
        let mut a = JavaRandom::new(12345);
        assert!(!mineshaft_chance(0, 0, &mut a));
        let mut b = JavaRandom::new(12345);
        let _ = b.next_int_bound(MINESHAFT_INT_BOUND);
        assert_eq!(a.next_int(), b.next_int(), "double must not be consumed");
    }

    #[test]
    fn mineshaft_passing_gate_consumes_double() {
        // Gate 100_000 > any nextInt(80), so the double is always drawn.
        let mut a = JavaRandom::new(99);
        let _ = mineshaft_chance(100_000, 0, &mut a);
        let mut b = JavaRandom::new(99);
        let _ = b.next_int_bound(MINESHAFT_INT_BOUND);
        let _ = b.next_double();
        assert_eq!(a.next_int(), b.next_int(), "double must be consumed");
    }

    #[test]
    fn stronghold_positions_three_distinct_in_range() {
        let positions = stronghold_positions(42);
        assert_eq!(positions.len(), STRONGHOLD_COUNT);
        let set: std::collections::HashSet<_> = positions.iter().collect();
        assert_eq!(set.len(), STRONGHOLD_COUNT, "positions must be distinct");
        for &(x, z) in &positions {
            // Blocks 1408..=2688 -> chunks ~88..=168, with slack for the
            // truncating cast and the >>4 conversion.
            let dist = ((x as f64).powi(2) + (z as f64).powi(2)).sqrt();
            assert!(
                (80.0..=175.0).contains(&dist),
                "chunk distance {dist} for ({x}, {z})"
            );
        }
    }

    #[test]
    fn nbt_roundtrip_features_schema() {
        let start = sample_start();
        let other = StructureStart {
            id: "Monument".into(),
            chunk_x: -15,
            chunk_z: 9,
            bounding_box: [-240, 50, 144, -183, 72, 201],
            children: vec![StructureChild {
                id: "OMB".into(),
                bounding_box: [-240, 50, 144, -183, 72, 201],
                generation_depth: 0,
                orientation: 0,
                extra: Vec::new(),
            }],
            // Real Monument starts omit Valid and store 16 Processed chunks.
            valid: None,
            // Sorted (x outer, z inner): the writer emits sorted order.
            processed: (0..4)
                .flat_map(|dx| (0..4).map(move |dz| (-15 + dx, 9 + dz)))
                .collect(),
            extra_top: Vec::new(),
        };

        // Child roundtrip preserves extra keys verbatim.
        let child = sample_child();
        assert_eq!(
            StructureChild::from_nbt(&child.to_nbt()),
            Some(child.clone())
        );
        assert_eq!(child.extra_get("Terrace"), Some(&Tag::Byte(1)));

        // Start roundtrip.
        assert_eq!(
            StructureStart::from_nbt(&start.to_nbt()),
            Some(start.clone())
        );

        // Features schema, field by field: root -> data -> Features.
        let starts = vec![start.clone(), other.clone()];
        let root = to_features_nbt(&starts);
        assert_eq!(root.get("Features"), None, "no bare top-level Features");
        let features = root
            .get("data")
            .expect("data key")
            .get("Features")
            .expect("Features key");
        let entry = features.get("[17,-19]").expect("feature key");
        assert_eq!(entry.get("id"), Some(&Tag::Str("Village".into())));
        assert_eq!(entry.get("ChunkX"), Some(&Tag::Int(17)));
        assert_eq!(entry.get("ChunkZ"), Some(&Tag::Int(-19)));
        assert_eq!(
            entry.get("BB"),
            Some(&Tag::IntArray(start.bounding_box.to_vec()))
        );
        assert_eq!(entry.get("Valid"), Some(&Tag::Byte(1)));
        // Children is a compound list (elem_type 10), not a "0"/"1" map.
        match entry.get("Children").expect("Children list") {
            Tag::List {
                elem_type: 10,
                items,
            } => assert_eq!(items.len(), 2),
            other_tag => panic!("Children must be List{{elem_type:10,..}}, got {other_tag:?}"),
        }
        // Processed is a sorted {X,Z} compound list (elem_type 10).
        match entry.get("Processed").expect("Processed list") {
            Tag::List {
                elem_type: 10,
                items,
            } => assert_eq!(
                items,
                &vec![
                    Tag::Compound(vec![("X".into(), Tag::Int(-1)), ("Z".into(), Tag::Int(0))]),
                    Tag::Compound(vec![
                        ("X".into(), Tag::Int(16)),
                        ("Z".into(), Tag::Int(-19))
                    ]),
                    Tag::Compound(vec![
                        ("X".into(), Tag::Int(17)),
                        ("Z".into(), Tag::Int(-19))
                    ]),
                ]
            ),
            other_tag => panic!("Processed must be List{{elem_type:10,..}}, got {other_tag:?}"),
        }
        // Monument entry: no Valid injection, 16-item Processed list.
        let monument = features.get("[-15,9]").expect("monument key");
        assert_eq!(monument.get("Valid"), None);
        match monument.get("Processed").expect("monument Processed") {
            Tag::List {
                elem_type: 10,
                items,
            } => assert_eq!(items.len(), 16),
            other_tag => panic!("monument Processed must be a list, got {other_tag:?}"),
        }

        // Whole-root roundtrip, the bare {Features} wrapper, and the
        // Features compound alone (all lenient reader shapes).
        assert_eq!(from_features_nbt(&root), Some(starts.clone()));
        let bare = Tag::Compound(vec![("Features".into(), features.clone())]);
        assert_eq!(from_features_nbt(&bare), Some(starts.clone()));
        assert_eq!(from_features_nbt(features), Some(starts));

        // Feature key helpers.
        assert_eq!(feature_key(17, -19), "[17,-19]");
        assert_eq!(parse_feature_key("[17,-19]"), Some((17, -19)));
        assert_eq!(parse_feature_key("17,-19"), None);

        // Malformed BB is rejected.
        let mut bad = start.to_nbt();
        if let Tag::Compound(entries) = &mut bad {
            for e in entries.iter_mut() {
                if e.0 == "BB" {
                    e.1 = Tag::IntArray(vec![1, 2]);
                }
            }
        }
        assert_eq!(StructureStart::from_nbt(&bad), None);
    }

    #[test]
    fn from_nbt_accepts_flat_processed_int_array() {
        // Reader leniency for the alternate Processed encoding.
        let mut tag = sample_start().to_nbt();
        if let Tag::Compound(entries) = &mut tag {
            for e in entries.iter_mut() {
                if e.0 == "Processed" {
                    e.1 = Tag::IntArray(vec![17, -19, 16, -19]);
                }
            }
        }
        let back = StructureStart::from_nbt(&tag).expect("flat processed");
        assert_eq!(back.processed, vec![(17, -19), (16, -19)]);
    }

    #[test]
    fn real_shaped_file_roundtrip_data_features() {
        // Synthetic real-shaped 1.8.9 file (RT10): root "" -> data ->
        // Features; Village carries Valid Byte(1) and no Processed;
        // Monument carries no Valid and a 16-entry Processed list of
        // {X,Z} compounds; Mineshaft carries neither.
        let village_child = Tag::Compound(vec![
            ("id".into(), Tag::Str("ViStart".into())),
            (
                "BB".into(),
                Tag::IntArray(vec![272, 60, -304, 277, 74, -299]),
            ),
            ("GD".into(), Tag::Int(0)),
            ("O".into(), Tag::Int(1)),
            ("Terrace".into(), Tag::Byte(1)),
            ("CA".into(), Tag::Int(3)),
        ]);
        let village = Tag::Compound(vec![
            ("id".into(), Tag::Str("Village".into())),
            ("ChunkX".into(), Tag::Int(17)),
            ("ChunkZ".into(), Tag::Int(-19)),
            (
                "BB".into(),
                Tag::IntArray(vec![272, 60, -320, 346, 81, -277]),
            ),
            ("Valid".into(), Tag::Byte(1)),
            (
                "Children".into(),
                Tag::List {
                    elem_type: 10,
                    items: vec![village_child],
                },
            ),
            // Unknown top-level keys: preserved, in order, replayed last.
            ("CustomTop".into(), Tag::Str("keep-me".into())),
            ("AnotherTop".into(), Tag::Int(7)),
        ]);
        let monument_processed: Vec<Tag> = (0..4)
            .flat_map(|dx| {
                (0..4).map(move |dz| {
                    Tag::Compound(vec![
                        ("X".into(), Tag::Int(-15 + dx)),
                        ("Z".into(), Tag::Int(9 + dz)),
                    ])
                })
            })
            .collect();
        let monument = Tag::Compound(vec![
            ("id".into(), Tag::Str("Monument".into())),
            ("ChunkX".into(), Tag::Int(-15)),
            ("ChunkZ".into(), Tag::Int(9)),
            (
                "BB".into(),
                Tag::IntArray(vec![-240, 50, 144, -183, 72, 201]),
            ),
            (
                "Children".into(),
                Tag::List {
                    elem_type: 10,
                    items: vec![Tag::Compound(vec![
                        ("id".into(), Tag::Str("OMB".into())),
                        (
                            "BB".into(),
                            Tag::IntArray(vec![-240, 50, 144, -183, 72, 201]),
                        ),
                        ("GD".into(), Tag::Int(0)),
                        ("O".into(), Tag::Int(0)),
                    ])],
                },
            ),
            (
                "Processed".into(),
                Tag::List {
                    elem_type: 10,
                    items: monument_processed,
                },
            ),
        ]);
        let mineshaft = Tag::Compound(vec![
            ("id".into(), Tag::Str("Mineshaft".into())),
            ("ChunkX".into(), Tag::Int(5)),
            ("ChunkZ".into(), Tag::Int(-3)),
            ("BB".into(), Tag::IntArray(vec![80, 20, -48, 95, 60, -33])),
            (
                "Children".into(),
                Tag::List {
                    elem_type: 10,
                    items: vec![Tag::Compound(vec![
                        ("id".into(), Tag::Str("MS".into())),
                        ("BB".into(), Tag::IntArray(vec![80, 20, -48, 95, 60, -33])),
                        ("GD".into(), Tag::Int(0)),
                        ("O".into(), Tag::Int(2)),
                    ])],
                },
            ),
        ]);
        let root = Tag::Compound(vec![(
            "data".into(),
            Tag::Compound(vec![(
                "Features".into(),
                Tag::Compound(vec![
                    ("[17,-19]".into(), village),
                    ("[-15,9]".into(), monument),
                    ("[5,-3]".into(), mineshaft),
                ]),
            )]),
        )]);

        let starts = from_features_nbt(&root).expect("real-shaped root must parse");
        assert_eq!(starts.len(), 3);
        let (village, monument, mineshaft) = (&starts[0], &starts[1], &starts[2]);
        assert_eq!(village.valid, Some(true));
        assert!(village.processed.is_empty());
        assert_eq!(
            village.children[0].extra_get("Terrace"),
            Some(&Tag::Byte(1))
        );
        assert_eq!(village.children[0].extra_get("CA"), Some(&Tag::Int(3)));
        assert_eq!(
            village.extra_top,
            vec![
                ("CustomTop".into(), Tag::Str("keep-me".into())),
                ("AnotherTop".into(), Tag::Int(7)),
            ]
        );
        assert_eq!(monument.valid, None, "absent Valid stays absent (None)");
        assert_eq!(monument.processed.len(), 16);
        let mut sorted = monument.processed.clone();
        sorted.sort_unstable();
        assert_eq!(monument.processed, sorted, "synthetic input is sorted");
        assert_eq!(mineshaft.valid, None);
        assert!(mineshaft.processed.is_empty());

        // Write back in the real shape and parse again: full equality of
        // every relevant field (incl. extras / extra_top / presence).
        let written = to_features_nbt(&starts);
        assert_eq!(written.get("Features"), None);
        let features = written
            .get("data")
            .expect("data key")
            .get("Features")
            .expect("Features key");
        assert_eq!(from_features_nbt(&written), Some(starts.clone()));
        let bare = Tag::Compound(vec![("Features".into(), features.clone())]);
        assert_eq!(from_features_nbt(&bare), Some(starts.clone()));

        // Village written entry: Valid kept, no Processed key when empty,
        // Children a list carrying child extras, unknown top keys last.
        let v = features.get("[17,-19]").expect("village entry");
        assert_eq!(v.get("Valid"), Some(&Tag::Byte(1)));
        assert_eq!(v.get("Processed"), None, "empty Processed is omitted");
        match v.get("Children") {
            Some(Tag::List {
                elem_type: 10,
                items,
            }) => {
                assert_eq!(items.len(), 1);
                assert_eq!(items[0].get("CA"), Some(&Tag::Int(3)));
                assert_eq!(items[0].get("Terrace"), Some(&Tag::Byte(1)));
            }
            other => panic!("village Children must be List{{10,..}}, got {other:?}"),
        }
        let v_keys: Vec<&str> = v
            .as_compound()
            .expect("village compound")
            .iter()
            .map(|(k, _)| k.as_str())
            .collect();
        assert_eq!(&v_keys[v_keys.len() - 2..], ["CustomTop", "AnotherTop"]);

        // Monument written entry: no Valid injected, 16 {X,Z} items sorted.
        let m = features.get("[-15,9]").expect("monument entry");
        assert_eq!(m.get("Valid"), None, "Valid must not be injected");
        match m.get("Processed") {
            Some(Tag::List {
                elem_type: 10,
                items,
            }) => {
                assert_eq!(items.len(), 16);
                assert_eq!(
                    items[0],
                    Tag::Compound(vec![("X".into(), Tag::Int(-15)), ("Z".into(), Tag::Int(9))])
                );
                assert_eq!(
                    items[15],
                    Tag::Compound(vec![
                        ("X".into(), Tag::Int(-12)),
                        ("Z".into(), Tag::Int(12))
                    ])
                );
            }
            other => panic!("monument Processed must be List{{10,..}}, got {other:?}"),
        }

        // Mineshaft written entry: neither Valid nor Processed injected.
        let s = features.get("[5,-3]").expect("mineshaft entry");
        assert_eq!(s.get("Valid"), None);
        assert_eq!(s.get("Processed"), None);
        match s.get("Children") {
            Some(Tag::List {
                elem_type: 10,
                items,
            }) => assert_eq!(items.len(), 1),
            other => panic!("mineshaft Children must be List{{10,..}}, got {other:?}"),
        }
    }

    /// Empirical golden (Agent 40): seed `-3369461037977538742` stored a
    /// Village start at chunk `(17, -19)` (cell `(0, -1)`). Expected to
    /// FAIL with the placeholder salt until the P0 salt fit lands; the
    /// non-ignored tests pin only in-cell range and determinism.
    #[test]
    #[ignore = "P0 pending salt fit: placeholder salts do not reproduce empirical starts"]
    fn golden_village_empirical_start() {
        assert_eq!(
            structure_at_cell(
                -3369461037977538742,
                StructureKind::Village,
                0,
                -1,
                &|_, _| { BIOME_PLAINS }
            ),
            Some((17, -19))
        );
    }

    /// Empirical golden (Agent 40): seed `3364116392406593341` stored a
    /// Monument start at chunk `(-15, 9)` (cell `(-1, 0)`). Expected to
    /// FAIL with the placeholder salt until the P0 salt fit lands.
    #[test]
    #[ignore = "P0 pending salt fit: placeholder salts do not reproduce empirical starts"]
    fn golden_monument_empirical_start() {
        assert_eq!(
            structure_at_cell(
                3364116392406593341,
                StructureKind::Monument,
                -1,
                0,
                &|_, _| BIOME_DEEP_OCEAN
            ),
            Some((-15, 9))
        );
    }
}
