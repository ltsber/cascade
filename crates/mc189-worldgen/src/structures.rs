//! Structure placement candidates and the `data/*.dat` persistence model.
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
//! Placement: village / scattered / monument use a 32-chunk grid gated
//! by the biome at the candidate chunk. Village and scattered draw one
//! `nextInt(24)` offset per axis; monument draws two `nextInt(27)` values
//! per axis and averages each pair (see [`cell_candidate_chunk`]). The
//! salts are the documented 1.8.9 values (see the constants below), and
//! both empirical starts are reproduced by the golden tests: village
//! `(17, -19)` for seed `-3369461037977538742`, monument `(-15, 9)` for
//! seed `3364116392406593341`.
//!
//! Mineshafts are not grid candidates (per-chunk roll, see
//! [`mineshaft_chance`]) and strongholds are not either (3 world-seed
//! ring positions plus a biome search, see [`stronghold_positions`] and
//! [`stronghold_positions_with_search`]). [`structure_at_cell`] therefore
//! returns `None` for those kinds.
//!
//! Generation: [`generate_structure_start`] builds village, scattered
//! (desert temple, jungle temple, witch hut), and mineshaft block lists
//! plus a [`StructureStart`] for a start chunk. Monument and stronghold
//! generation are deferred (placement only). Generation is a simplified
//! component model, not a block-exact copy of the original piece
//! blueprints; see the generation section below.

use mc189_core::{BiomeId, BlockId, BlockState};
use mc189_java_math::JavaRandom;
use mc189_nbt::Tag;

// ---------------------------------------------------------------------------
// Placement constants.
// ---------------------------------------------------------------------------

/// Grid spacing in chunks for village/scattered/monument candidates.
pub const GRID_SPACING_CHUNKS: i32 = 32;
/// Village/scattered candidate offset bound (spacing 32 - separation 8):
/// `nextInt(24)` per axis, so the candidate chunk sits at cell origin +
/// `0..=23` on each axis.
pub const CANDIDATE_OFFSET_BOUND: i32 = 24;
/// Monument candidate offset bound (spacing 32 - separation 5):
/// `nextInt(27)` per draw; each axis offset is the average of two draws,
/// so the candidate sits at cell origin + `0..=26` on each axis.
pub const MONUMENT_OFFSET_BOUND: i32 = 27;

/// Cell-seed multiplier for X in
/// `seed = cellX*MULT_X + cellZ*MULT_Z + worldSeed + salt`.
pub const CELL_MULTIPLIER_X: i64 = 341_873_128_712;
/// Cell-seed multiplier for Z, same formula as [`CELL_MULTIPLIER_X`].
pub const CELL_MULTIPLIER_Z: i64 = 132_897_987_541;

/// Village cell-seed salt. Reproduces the empirical village start
/// `(17, -19)` for seed `-3369461037977538742` in cell `(0, -1)` (golden
/// test below).
pub const SALT_VILLAGE: i64 = 10_387_312;
/// Scattered cell-seed salt. There is one scattered generator in 1.8.9
/// (no per-type salts): the sub-kind is chosen by candidate biome. The
/// value 14357617 is the documented scattered-feature salt in public
/// 1.8.x structure-placement references (MED confidence; no empirical
/// scattered start is pinned in this repo yet).
pub const SALT_SCATTERED: i64 = 14_357_617;
/// Monument cell-seed salt. With the averaged `nextInt(27)` pair form it
/// reproduces the empirical monument start `(-15, 9)` for seed
/// `3364116392406593341` in cell `(-1, 0)` (golden test below).
pub const SALT_MONUMENT: i64 = 10_387_313;
/// Stronghold seed offset: none. The ring draws come from a fresh
/// `Random(worldSeed)` (see [`stronghold_positions`]); public 1.8.9
/// references agree there is no added salt for the pre-1.9 ring (MED).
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
pub const BIOME_TAIGA: BiomeId = BiomeId(5);
pub const BIOME_COLD_TAIGA: BiomeId = BiomeId(30);
pub const BIOME_SNOWY_TUNDRA: BiomeId = BiomeId(12);

/// Mineshaft gate bound: `nextInt(80) < max(|chunk_x|, |chunk_z|)`.
pub const MINESHAFT_INT_BOUND: i32 = 80;
/// Mineshaft probability after the gate passes: `nextDouble() < 0.004`
/// ([M]; public 1.8.9 references support 0.004 over the conflicting
/// `0.001` candidate). Treat `0.004` as UNVERIFIED until golden-fitted.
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

/// Village gate: exactly Plains (1), Desert (2), Taiga (5) or Savanna
/// (35) by raw biome id; Taiga selects the spruce-palette form
/// ([`VillageVariant::Taiga`]). Hills/plateau/cold-taiga/snow and
/// mutated variants are excluded (Cold Taiga 30, Snowy Tundra/Ice
/// Plains 12 included in the exclusions). Confidence: the four-biome
/// list matches the 1.8.9 `MapGenVillage` biome list form (MED-HIGH);
/// no empirical taiga-village start is pinned in this repo yet, so a
/// taiga golden remains TODO.
pub fn is_village_biome(biome: BiomeId) -> bool {
    matches!(
        biome,
        BIOME_PLAINS | BIOME_DESERT | BIOME_SAVANNA | BIOME_TAIGA
    )
}

/// Biome-specific village form in 1.8.9, chosen by candidate biome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VillageVariant {
    Plains,
    Desert,
    Savanna,
    Taiga,
}

/// Village form for a biome, if the biome can host a village. This is
/// the same gate as [`is_village_biome`], returning the form the
/// generation palette is built from.
pub fn village_variant_for_biome(biome: BiomeId) -> Option<VillageVariant> {
    match biome {
        BIOME_PLAINS => Some(VillageVariant::Plains),
        BIOME_DESERT => Some(VillageVariant::Desert),
        BIOME_SAVANNA => Some(VillageVariant::Savanna),
        BIOME_TAIGA => Some(VillageVariant::Taiga),
        _ => None,
    }
}

/// Scattered sub-kind for a candidate biome, if any:
/// Desert/Desert Hills -> desert temple, Jungle/Jungle Hills -> jungle
/// temple, Swamp -> witch hut. Jungle Edge (23) is excluded in 1.8.9
/// (later versions include it), as are mutated variants (exact ids).
/// TODO: a jungle-edge golden would confirm the exclusion.
pub fn scattered_kind_for_biome(biome: BiomeId) -> Option<ScatteredKind> {
    match biome {
        BIOME_DESERT | BIOME_DESERT_HILLS => Some(ScatteredKind::DesertTemple),
        BIOME_JUNGLE | BIOME_JUNGLE_HILLS => Some(ScatteredKind::JungleTemple),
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

/// Grid cell containing a chunk: arithmetic `>> 5` per axis (floor
/// division by [`GRID_SPACING_CHUNKS`], so negative chunks map to the
/// cell west/north of them, including exact multiples).
pub fn grid_cell_for_chunk(chunk_x: i32, chunk_z: i32) -> (i32, i32) {
    (
        chunk_x.div_euclid(GRID_SPACING_CHUNKS),
        chunk_z.div_euclid(GRID_SPACING_CHUNKS),
    )
}

/// Raw candidate chunk for a grid cell, before any biome gate:
/// `seed = cell_x*MULT_X + cell_z*MULT_Z + world_seed + salt` (wrapping,
/// Java `long`) fed to a fresh `Random(seed)`. Village and scattered
/// draw `nextInt(24)` for X then Z (2 draws). Monument draws two
/// `nextInt(27)` values per axis and averages each pair,
/// `(a + b) / 2` with truncating division (4 draws, X pair first).
/// Returns `None` for the non-grid kinds.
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
    let (offset_x, offset_z) = if kind == StructureKind::Monument {
        (
            (rand.next_int_bound(MONUMENT_OFFSET_BOUND)
                + rand.next_int_bound(MONUMENT_OFFSET_BOUND))
                / 2,
            (rand.next_int_bound(MONUMENT_OFFSET_BOUND)
                + rand.next_int_bound(MONUMENT_OFFSET_BOUND))
                / 2,
        )
    } else {
        (
            rand.next_int_bound(CANDIDATE_OFFSET_BOUND),
            rand.next_int_bound(CANDIDATE_OFFSET_BOUND),
        )
    };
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
/// - Village: biome exactly Plains/Desert/Taiga/Savanna.
/// - Scattered: biome in a scattered family (see
///   [`scattered_kind_for_biome`]); one roll for all sub-kinds.
/// - Monument: candidate-centre biome Deep Ocean (24). Ocean
///   preconditions beyond the centre check are simplified away.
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

/// Grid kinds whose accepted candidate is exactly this chunk. Computes
/// the chunk's grid cell ([`grid_cell_for_chunk`]) and compares against
/// [`structure_at_cell`]. Mineshaft and Stronghold never appear here:
/// mineshafts roll on the caller's stream ([`mineshaft_chance`]) and
/// strongholds use the ring positions ([`stronghold_positions`]).
pub fn structure_at_chunk(
    seed: i64,
    chunk_x: i32,
    chunk_z: i32,
    biome_at: &dyn Fn(i32, i32) -> BiomeId,
) -> Vec<StructureKind> {
    let (cell_x, cell_z) = grid_cell_for_chunk(chunk_x, chunk_z);
    let mut kinds = Vec::new();
    for kind in [
        StructureKind::Village,
        StructureKind::Scattered,
        StructureKind::Monument,
    ] {
        if structure_at_cell(seed, kind, cell_x, cell_z, biome_at) == Some((chunk_x, chunk_z)) {
            kinds.push(kind);
        }
    }
    kinds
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
/// candidate formula (distance/angle draws): fresh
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

/// Maximum Chebyshev-ring search radius, in chunks, for
/// [`stronghold_positions_with_search`].
pub const STRONGHOLD_SEARCH_MAX_RADIUS_CHUNKS: i32 = 128;

/// Ring positions from [`stronghold_positions`] moved outward to the
/// first chunk [`allowed`] accepts. Search order is deterministic:
/// increasing Chebyshev radius `0..=STRONGHOLD_SEARCH_MAX_RADIUS_CHUNKS`,
/// scanning `dx` outer (-radius..=radius) and `dz` inner within each
/// ring. If no chunk in range is allowed, the ring position is kept.
/// The original searches with its biome manager for an allowed biome
/// near the ring point; the exact search shape is TODO (not yet
/// fitted), and this ring scan is the candidate form (it consumes no
/// random draws).
/// `allowed` takes chunk coordinates (e.g. land biomes, excluding
/// ocean/deep ocean).
pub fn stronghold_positions_with_search(
    seed: i64,
    allowed: &dyn Fn(i32, i32) -> bool,
) -> [(i32, i32); STRONGHOLD_COUNT] {
    let ring = stronghold_positions(seed);
    let mut out = ring;
    for pos in out.iter_mut() {
        'search: for radius in 0..=STRONGHOLD_SEARCH_MAX_RADIUS_CHUNKS {
            for dx in -radius..=radius {
                for dz in -radius..=radius {
                    if dx.abs().max(dz.abs()) != radius {
                        continue;
                    }
                    let (cx, cz) = (pos.0 + dx, pos.1 + dz);
                    if allowed(cx, cz) {
                        *pos = (cx, cz);
                        break 'search;
                    }
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Generation (block lists + starts). Simplified component model.
//
// Scope, honestly: these builders emit the component basics named per
// structure (well/roads/lamps/houses/farm; temple shells with chests and
// traps; mineshaft room and corridors) at the documented footprints. They
// are NOT block-exact copies of the original piece blueprints and their
// random draws are not the original populate-stream draws: generation
// uses its own `JavaRandom` seeded from (world seed, start chunk, kind
// salt) via [`gen_seed`], so a start builds identically regardless of
// chunk generation order. Fitting draw order/blueprints against goldens
// is TODO per builder. Block-state orientation metas that are not
// verified (stairs, pistons, levers, torches on lamp posts) use the
// documented candidate meta and are flagged at each use; slabs are used
// for roofs where stair orientation would otherwise be invented.
//
// Integrator contract:
// 1. Find starts with [`structure_at_chunk`] (grid kinds),
//    [`mineshaft_chance`] on the populate stream (mineshafts), or
//    [`stronghold_positions_with_search`] (strongholds, placement only).
// 2. Build blocks with [`generate_structure_start`] (or the per-kind
//    builders). `surface_y(x, z)` must return the Y of the topmost solid
//    block in the column (a heightmap storing top+1 needs the -1).
// 3. Apply `GeneratedStructure::blocks` through a world writer (blocks
//    routinely cross chunk borders) and roll each `chests` entry with
//    the matching `crate::loot` table on the populate stream.
// Monument and stronghold generation return `None` from the dispatcher:
// placement only, generation deferred.
// ---------------------------------------------------------------------------

/// 1.8.9 numeric block ids used by the generation builders.
pub const BLOCK_AIR: u8 = 0;
pub const BLOCK_STONE: u8 = 1;
pub const BLOCK_PLANKS: u8 = 5;
pub const BLOCK_COBBLESTONE: u8 = 4;
pub const BLOCK_GLASS: u8 = 20;
pub const BLOCK_DISPENSER: u8 = 23;
pub const BLOCK_SANDSTONE: u8 = 24;
pub const BLOCK_RAIL: u8 = 66;
pub const BLOCK_LEVER: u8 = 69;
pub const BLOCK_STONE_PRESSURE_PLATE: u8 = 70;
pub const BLOCK_FENCE: u8 = 85;
pub const BLOCK_STONE_SLAB: u8 = 44;
pub const BLOCK_WOOD_SLAB: u8 = 126;
pub const BLOCK_SPRUCE_STAIRS: u8 = 134;
pub const BLOCK_TNT: u8 = 46;
pub const BLOCK_CHEST: u8 = 54;
pub const BLOCK_FURNACE: u8 = 61;
pub const BLOCK_CRAFTING_TABLE: u8 = 58;
pub const BLOCK_WHEAT_CROPS: u8 = 59;
pub const BLOCK_FARMLAND: u8 = 60;
pub const BLOCK_TORCH: u8 = 50;
pub const BLOCK_LOG: u8 = 17;
pub const BLOCK_LOG2: u8 = 162;
pub const BLOCK_WOOL: u8 = 35;
pub const BLOCK_MOSSY_COBBLESTONE: u8 = 48;
pub const BLOCK_VINE: u8 = 106;
pub const BLOCK_CAULDRON: u8 = 118;
pub const BLOCK_FLOWER_POT: u8 = 140;
pub const BLOCK_TRIPWIRE_HOOK: u8 = 131;
pub const BLOCK_REDSTONE_DUST: u8 = 55;
pub const BLOCK_STAINED_CLAY: u8 = 159;
pub const BLOCK_GRASS_PATH: u8 = 208;
pub const BLOCK_STICKY_PISTON: u8 = 29;
pub const BLOCK_WATER: u8 = 9;
pub const BLOCK_DIRT: u8 = 3;
pub const BLOCK_STONE_STAIRS: u8 = 67;

/// One placed block in world coordinates (meta is the 1.8.9 state meta).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StructureBlock {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub state: BlockState,
}

/// Which `crate::loot` chest table a placed chest rolls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChestLootKind {
    /// Desert/jungle temple chest (`crate::loot::TEMPLE`).
    Temple,
}

/// A chest block whose contents the integrator rolls on the populate
/// stream when applying a [`GeneratedStructure`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChestPlacement {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub loot: ChestLootKind,
}

/// A built structure: its persistence start, every block to write (in
/// build order; later blocks overwrite earlier at the same cell), and
/// the chest placements contained in those blocks.
#[derive(Debug, Clone, PartialEq)]
pub struct GeneratedStructure {
    pub start: StructureStart,
    pub blocks: Vec<StructureBlock>,
    pub chests: Vec<ChestPlacement>,
}

const fn bs(id: u8, meta: u8) -> BlockState {
    BlockState::new(BlockId::new(id), meta)
}

const AIR: BlockState = bs(BLOCK_AIR, 0);

/// Candidate generation-seed mixing (same multipliers as placement):
/// `chunkX*MULT_X + chunkZ*MULT_Z + worldSeed + salt`, wrapping.
fn gen_seed(seed: i64, salt: i64, chunk_x: i32, chunk_z: i32) -> i64 {
    (chunk_x as i64)
        .wrapping_mul(CELL_MULTIPLIER_X)
        .wrapping_add((chunk_z as i64).wrapping_mul(CELL_MULTIPLIER_Z))
        .wrapping_add(seed)
        .wrapping_add(salt)
}

fn ground_at(surface_y: &dyn Fn(i32, i32) -> i32, x: i32, z: i32) -> i32 {
    surface_y(x, z).clamp(2, 250)
}

struct ComponentFrame {
    id: String,
    orientation: i32,
    extra: Vec<(String, Tag)>,
    min: [i32; 3],
    max: [i32; 3],
    any: bool,
}

struct Builder {
    blocks: Vec<StructureBlock>,
    chests: Vec<ChestPlacement>,
    children: Vec<StructureChild>,
    cur: Option<ComponentFrame>,
}

impl Builder {
    fn new() -> Self {
        Self {
            blocks: Vec::new(),
            chests: Vec::new(),
            children: Vec::new(),
            cur: None,
        }
    }

    fn put(&mut self, x: i32, y: i32, z: i32, state: BlockState) {
        if !(0..256).contains(&y) {
            return;
        }
        if let Some(frame) = &mut self.cur {
            if frame.any {
                frame.min[0] = frame.min[0].min(x);
                frame.min[1] = frame.min[1].min(y);
                frame.min[2] = frame.min[2].min(z);
                frame.max[0] = frame.max[0].max(x);
                frame.max[1] = frame.max[1].max(y);
                frame.max[2] = frame.max[2].max(z);
            } else {
                frame.min = [x, y, z];
                frame.max = [x, y, z];
                frame.any = true;
            }
        }
        self.blocks.push(StructureBlock { x, y, z, state });
    }

    #[allow(clippy::too_many_arguments)]
    fn fill(&mut self, x0: i32, x1: i32, y0: i32, y1: i32, z0: i32, z1: i32, state: BlockState) {
        for x in x0..=x1 {
            for y in y0..=y1 {
                for z in z0..=z1 {
                    self.put(x, y, z, state);
                }
            }
        }
    }

    fn begin(&mut self, id: &str, orientation: i32, extra: Vec<(String, Tag)>) {
        debug_assert!(self.cur.is_none(), "components do not nest");
        self.cur = Some(ComponentFrame {
            id: id.to_string(),
            orientation,
            extra,
            min: [0; 3],
            max: [0; 3],
            any: false,
        });
    }

    fn end(&mut self) {
        let frame = self.cur.take().expect("end without begin");
        if !frame.any {
            return;
        }
        self.children.push(StructureChild {
            id: frame.id,
            bounding_box: [
                frame.min[0],
                frame.min[1],
                frame.min[2],
                frame.max[0],
                frame.max[1],
                frame.max[2],
            ],
            generation_depth: 0,
            orientation: frame.orientation,
            extra: frame.extra,
        });
    }

    fn finish(
        self,
        id: &str,
        chunk_x: i32,
        chunk_z: i32,
        valid: Option<bool>,
    ) -> GeneratedStructure {
        let mut min = [i32::MAX; 3];
        let mut max = [i32::MIN; 3];
        for child in &self.children {
            for i in 0..3 {
                min[i] = min[i].min(child.bounding_box[i]);
                max[i] = max[i].max(child.bounding_box[3 + i]);
            }
        }
        if min[0] == i32::MAX {
            min = [chunk_x * 16, 0, chunk_z * 16];
            max = [chunk_x * 16 + 15, 255, chunk_z * 16 + 15];
        }
        GeneratedStructure {
            start: StructureStart {
                id: id.to_string(),
                chunk_x,
                chunk_z,
                bounding_box: [min[0], min[1], min[2], max[0], max[1], max[2]],
                children: self.children,
                valid,
                processed: Vec::new(),
                extra_top: Vec::new(),
            },
            blocks: self.blocks,
            chests: self.chests,
        }
    }
}

/// Fill a footprint column from its surface up to `top_y` (exclusive of
/// blocks already at/above it). Used so floors sit flat on slopes.
fn fill_column(
    b: &mut Builder,
    x: i32,
    z: i32,
    top_y: i32,
    surface_y: &dyn Fn(i32, i32) -> i32,
    state: BlockState,
) {
    let s = ground_at(surface_y, x, z);
    for y in (s + 1)..top_y {
        b.put(x, y, z, state);
    }
}

// ---------------------------------------------------------------------------
// Villages (plains / desert / savanna / taiga palettes on one layout
// model; see the TODO on piece-level form differences in
// [`generate_village`]).
// ---------------------------------------------------------------------------

struct VillagePalette {
    path: BlockState,
    wall: BlockState,
    trim: BlockState,
    log: BlockState,
    floor: BlockState,
    roof_slab: BlockState,
    fence: BlockState,
}

fn village_palette(variant: VillageVariant) -> VillagePalette {
    match variant {
        VillageVariant::Plains => VillagePalette {
            path: bs(BLOCK_GRASS_PATH, 0),
            wall: bs(BLOCK_PLANKS, 0),
            trim: bs(BLOCK_COBBLESTONE, 0),
            log: bs(BLOCK_LOG, 0),
            floor: bs(BLOCK_PLANKS, 0),
            roof_slab: bs(BLOCK_WOOD_SLAB, 0),
            fence: bs(BLOCK_FENCE, 0),
        },
        VillageVariant::Desert => VillagePalette {
            path: bs(BLOCK_SANDSTONE, 0),
            wall: bs(BLOCK_SANDSTONE, 0),
            trim: bs(BLOCK_SANDSTONE, 1),
            log: bs(BLOCK_LOG, 0),
            floor: bs(BLOCK_SANDSTONE, 2),
            roof_slab: bs(BLOCK_STONE_SLAB, 1),
            fence: bs(BLOCK_FENCE, 0),
        },
        VillageVariant::Savanna => VillagePalette {
            path: bs(BLOCK_GRASS_PATH, 0),
            wall: bs(BLOCK_PLANKS, 4),
            trim: bs(BLOCK_COBBLESTONE, 0),
            log: bs(BLOCK_LOG2, 0),
            floor: bs(BLOCK_PLANKS, 4),
            roof_slab: bs(BLOCK_WOOD_SLAB, 4),
            fence: bs(BLOCK_FENCE, 0),
        },
        // Taiga form: spruce planks/log (metas 1). Layout is shared with
        // the plains form; taiga-specific piece differences are TODO in
        // [`generate_village`].
        VillageVariant::Taiga => VillagePalette {
            path: bs(BLOCK_GRASS_PATH, 0),
            wall: bs(BLOCK_PLANKS, 1),
            trim: bs(BLOCK_COBBLESTONE, 0),
            log: bs(BLOCK_LOG, 1),
            floor: bs(BLOCK_PLANKS, 1),
            roof_slab: bs(BLOCK_WOOD_SLAB, 1),
            fence: bs(BLOCK_FENCE, 0),
        },
    }
}

#[derive(Clone, Copy)]
enum DoorSide {
    North,
    South,
    East,
    West,
}

fn build_well(
    b: &mut Builder,
    cx: i32,
    cz: i32,
    base_y: i32,
    pal: &VillagePalette,
    surface_y: &dyn Fn(i32, i32) -> i32,
) {
    let varied =
        (-2..=2).any(|dx| (-2..=2).any(|dz| ground_at(surface_y, cx + dx, cz + dz) != base_y));
    b.begin(
        "ViStart",
        0,
        vec![("Terrace".to_string(), Tag::Byte(if varied { 1 } else { 0 }))],
    );
    for dx in -2..=2 {
        for dz in -2..=2 {
            let (x, z) = (cx + dx, cz + dz);
            let perimeter = dx.abs() == 2 || dz.abs() == 2;
            if perimeter {
                fill_column(b, x, z, base_y, surface_y, pal.trim);
                b.put(x, base_y, z, pal.trim);
                b.put(x, base_y + 1, z, pal.trim);
            } else {
                b.put(x, base_y + 1, z, bs(BLOCK_WATER, 0));
            }
            if dx.abs() == 2 && dz.abs() == 2 {
                b.put(x, base_y + 2, z, pal.fence);
                b.put(x, base_y + 3, z, pal.fence);
            }
        }
    }
    b.fill(
        cx - 2,
        cx + 2,
        base_y + 4,
        base_y + 4,
        cz - 2,
        cz + 2,
        pal.roof_slab,
    );
    b.end();
}

#[allow(clippy::too_many_arguments)]
fn build_road(
    b: &mut Builder,
    cx: i32,
    cz: i32,
    dir: (i32, i32),
    len: i32,
    orientation: i32,
    pal: &VillagePalette,
    surface_y: &dyn Fn(i32, i32) -> i32,
) {
    b.begin(
        "ViDRoadPiece",
        orientation,
        vec![("Length".to_string(), Tag::Int(len))],
    );
    // Steps 0..=2 are inside the well footprint; the road starts at the
    // well edge.
    for step in 3..len {
        let (mx, mz) = (cx + dir.0 * step, cz + dir.1 * step);
        for perp in -1..=1 {
            let (x, z) = (mx + dir.1 * perp, mz + dir.0 * perp);
            b.put(x, ground_at(surface_y, x, z), z, pal.path);
        }
    }
    b.end();
}

fn build_lamp(b: &mut Builder, x: i32, z: i32, surface_y: &dyn Fn(i32, i32) -> i32) {
    let g = ground_at(surface_y, x, z);
    b.begin("ViLamp", 0, Vec::new());
    b.put(x, g + 1, z, bs(BLOCK_FENCE, 0));
    b.put(x, g + 2, z, bs(BLOCK_FENCE, 0));
    b.put(x, g + 3, z, bs(BLOCK_WOOL, 15));
    // Torch metas by facing side: +x=1, -x=2, +z=3, -z=4 (candidate).
    b.put(x + 1, g + 3, z, bs(BLOCK_TORCH, 1));
    b.put(x - 1, g + 3, z, bs(BLOCK_TORCH, 2));
    b.put(x, g + 3, z + 1, bs(BLOCK_TORCH, 3));
    b.put(x, g + 3, z - 1, bs(BLOCK_TORCH, 4));
    b.end();
}

#[allow(clippy::too_many_arguments)]
fn build_house(
    b: &mut Builder,
    cx: i32,
    cz: i32,
    w: i32,
    d: i32,
    h: i32,
    gable: bool,
    door: DoorSide,
    base_y: i32,
    pal: &VillagePalette,
    surface_y: &dyn Fn(i32, i32) -> i32,
    id: &str,
) {
    let (x0, x1) = (cx - w / 2, cx + w / 2);
    let (z0, z1) = (cz - d / 2, cz + d / 2);
    b.begin(id, 0, Vec::new());
    for x in x0..=x1 {
        for z in z0..=z1 {
            fill_column(b, x, z, base_y + 1, surface_y, pal.trim);
            b.put(x, base_y + 1, z, pal.floor);
        }
    }
    let door_cell = match door {
        DoorSide::North => (cx, z0),
        DoorSide::South => (cx, z1),
        DoorSide::West => (x0, cz),
        DoorSide::East => (x1, cz),
    };
    let top = base_y + 1 + h;
    for y in (base_y + 2)..=top {
        for x in x0..=x1 {
            for z in z0..=z1 {
                let perimeter = x == x0 || x == x1 || z == z0 || z == z1;
                if !perimeter {
                    b.put(x, y, z, AIR);
                    continue;
                }
                if (x, z) == door_cell && y <= base_y + 3 {
                    b.put(x, y, z, AIR);
                    continue;
                }
                let corner = (x == x0 || x == x1) && (z == z0 || z == z1);
                let window = y == top
                    && ((x == x0 || x == x1) && z == cz || (z == z0 || z == z1) && x == cx)
                    && (x, z) != door_cell;
                if window {
                    b.put(x, y, z, bs(BLOCK_GLASS, 0));
                } else if corner {
                    b.put(x, y, z, pal.log);
                } else {
                    b.put(x, y, z, pal.wall);
                }
            }
        }
    }
    let roof_y = top + 1;
    if gable {
        b.fill(
            x0 - 1,
            x1 + 1,
            roof_y,
            roof_y,
            z0 - 1,
            z1 + 1,
            pal.roof_slab,
        );
        b.fill(
            x0 + 1,
            x1 - 1,
            roof_y + 1,
            roof_y + 1,
            z0 + 1,
            z1 - 1,
            pal.roof_slab,
        );
        b.put(x0, roof_y + 1, z0, pal.trim);
        b.put(x0, roof_y + 2, z0, pal.trim);
        b.put(x1 - 1, base_y + 2, z1 - 1, bs(BLOCK_FURNACE, 0));
    } else {
        b.fill(
            x0 - 1,
            x1 + 1,
            roof_y,
            roof_y,
            z0 - 1,
            z1 + 1,
            pal.roof_slab,
        );
    }
    b.put(x0 + 1, base_y + 2, z0 + 1, bs(BLOCK_CRAFTING_TABLE, 0));
    b.end();
}

fn build_farm(
    b: &mut Builder,
    cx: i32,
    cz: i32,
    base_y: i32,
    pal: &VillagePalette,
    surface_y: &dyn Fn(i32, i32) -> i32,
    rand: &mut JavaRandom,
) {
    b.begin("ViField", 0, Vec::new());
    for x in (cx - 4)..=(cx + 4) {
        for z in (cz - 2)..=(cz + 2) {
            fill_column(b, x, z, base_y + 1, surface_y, bs(BLOCK_DIRT, 0));
            let dz = z - cz;
            if dz.abs() == 2 || x == cx - 4 || x == cx + 4 {
                b.put(x, base_y + 1, z, bs(BLOCK_DIRT, 0));
                if !(x == cx && z == cz + 2) {
                    b.put(x, base_y + 2, z, pal.fence);
                }
            } else if dz == 0 {
                b.put(x, base_y + 1, z, bs(BLOCK_WATER, 0));
            } else {
                b.put(x, base_y + 1, z, bs(BLOCK_FARMLAND, 0));
                b.put(
                    x,
                    base_y + 2,
                    z,
                    bs(BLOCK_WHEAT_CROPS, rand.next_int_bound(8) as u8),
                );
            }
        }
    }
    b.end();
}

/// Build a village for its start chunk. Layout (offsets from the well at
/// the start-chunk centre): four 3-wide roads, mid-road lamps, three small
/// houses north, one large gabled house and one farm south. Random draws,
/// in order: road lengths E/W/N/S (`10 + nextInt(7)` each), then farm
/// crop growth per farmland cell in scan order. Returns `None` when the
/// biome cannot host a village (see [`village_variant_for_biome`];
/// cold-taiga, snow and hills biomes included in the rejections).
/// Plains and desert forms are built in full from this layout; savanna
/// and taiga reuse the layout with their palettes (acacia / spruce) —
/// TODO: piece-level differences specific to the savanna and taiga
/// forms are not modelled.
pub fn generate_village(
    seed: i64,
    chunk_x: i32,
    chunk_z: i32,
    biome: BiomeId,
    surface_y: &dyn Fn(i32, i32) -> i32,
) -> Option<GeneratedStructure> {
    let variant = village_variant_for_biome(biome)?;
    let pal = village_palette(variant);
    let (cx, cz) = (chunk_x * 16 + 8, chunk_z * 16 + 8);
    let base_y = ground_at(surface_y, cx, cz);
    let mut rand = JavaRandom::new(gen_seed(seed, SALT_VILLAGE, chunk_x, chunk_z));
    let len_e = 10 + rand.next_int_bound(7);
    let len_w = 10 + rand.next_int_bound(7);
    let len_n = 10 + rand.next_int_bound(7);
    let len_s = 10 + rand.next_int_bound(7);

    let mut b = Builder::new();
    build_well(&mut b, cx, cz, base_y, &pal, surface_y);
    build_road(&mut b, cx, cz, (1, 0), len_e, 0, &pal, surface_y);
    build_road(&mut b, cx, cz, (-1, 0), len_w, 2, &pal, surface_y);
    build_road(&mut b, cx, cz, (0, -1), len_n, 1, &pal, surface_y);
    build_road(&mut b, cx, cz, (0, 1), len_s, 3, &pal, surface_y);
    build_lamp(&mut b, cx + 5, cz + 2, surface_y);
    build_lamp(&mut b, cx - 5, cz - 2, surface_y);
    build_lamp(&mut b, cx - 2, cz - 5, surface_y);
    build_lamp(&mut b, cx + 2, cz + 5, surface_y);
    build_house(
        &mut b,
        cx + 6,
        cz - 11,
        5,
        5,
        3,
        false,
        DoorSide::East,
        base_y,
        &pal,
        surface_y,
        "ViSmallHouse",
    );
    build_house(
        &mut b,
        cx - 6,
        cz - 11,
        5,
        5,
        3,
        false,
        DoorSide::South,
        base_y,
        &pal,
        surface_y,
        "ViSmallHouse",
    );
    build_house(
        &mut b,
        cx + 11,
        cz - 11,
        5,
        5,
        3,
        false,
        DoorSide::West,
        base_y,
        &pal,
        surface_y,
        "ViSmallHouse",
    );
    build_house(
        &mut b,
        cx - 7,
        cz + 11,
        7,
        5,
        4,
        true,
        DoorSide::North,
        base_y,
        &pal,
        surface_y,
        "ViLargeHouse",
    );
    build_farm(&mut b, cx + 7, cz + 11, base_y, &pal, surface_y, &mut rand);
    Some(b.finish("Village", chunk_x, chunk_z, Some(true)))
}

// ---------------------------------------------------------------------------
// Scattered structures
// ---------------------------------------------------------------------------

/// Desert temple (21x21 stepped sandstone pyramid): tiered rings, south
/// entrance, centre floor pattern, and a 3x3 TNT trap under a stone
/// pressure plate with four temple chests in the chamber. Simplified
/// tier profile; see the module generation notes.
pub fn generate_desert_temple(
    _seed: i64,
    chunk_x: i32,
    chunk_z: i32,
    surface_y: &dyn Fn(i32, i32) -> i32,
) -> GeneratedStructure {
    let (cx, cz) = (chunk_x * 16 + 8, chunk_z * 16 + 8);
    let base = ground_at(surface_y, cx, cz);
    let sand = bs(BLOCK_SANDSTONE, 0);
    let chiseled = bs(BLOCK_SANDSTONE, 1);
    let mut b = Builder::new();
    b.begin("DesertPyramid", 0, Vec::new());
    // Trap below the chamber floor.
    b.fill(
        cx - 1,
        cx + 1,
        base - 1,
        base - 1,
        cz - 1,
        cz + 1,
        bs(BLOCK_TNT, 0),
    );
    b.fill(
        cx - 1,
        cx + 1,
        base,
        base,
        cz - 1,
        cz + 1,
        bs(BLOCK_STONE, 0),
    );
    // Foundations.
    b.fill(cx - 10, cx + 10, base + 1, base + 1, cz - 10, cz + 10, sand);
    for dx in -10i32..=10 {
        for dz in -10i32..=10 {
            if dz == 10 && dx.abs() <= 1 {
                b.put(cx + dx, base + 2, cz + dz, AIR);
            } else {
                b.put(cx + dx, base + 2, cz + dz, sand);
            }
        }
    }
    for dx in -1..=1 {
        b.put(cx + dx, base + 1, cz + 11, bs(BLOCK_STONE_SLAB, 1));
        b.put(cx + dx, base, cz + 12, sand);
    }
    // Stepped tiers.
    for tier in 0..5 {
        let half = 10 - 2 * tier;
        let y0 = base + 2 + 2 * tier;
        for dx in -half..=half {
            for dz in -half..=half {
                if dx.abs() != half && dz.abs() != half {
                    continue;
                }
                if tier == 0 && dz == 10 && dx.abs() <= 1 {
                    b.put(cx + dx, y0, cz + dz, AIR);
                    b.put(cx + dx, y0 + 1, cz + dz, AIR);
                    continue;
                }
                b.put(cx + dx, y0, cz + dz, sand);
                let corner = dx.abs() == half && dz.abs() == half;
                let orange =
                    tier == 0 && ((dx == 0 && dz.abs() == 10) || (dz == 0 && dx.abs() == 10));
                b.put(
                    cx + dx,
                    y0 + 1,
                    cz + dz,
                    if corner {
                        chiseled
                    } else if orange {
                        bs(BLOCK_STAINED_CLAY, 1)
                    } else {
                        sand
                    },
                );
            }
        }
    }
    b.fill(cx - 2, cx + 2, base + 12, base + 12, cz - 2, cz + 2, sand);
    b.put(cx, base + 13, cz, chiseled);
    // Chamber floor wind-rose accents.
    b.put(cx, base + 2, cz, bs(BLOCK_STAINED_CLAY, 11));
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        b.put(cx + dx, base + 2, cz + dz, bs(BLOCK_STAINED_CLAY, 11));
    }
    for (dx, dz) in [(2, 0), (-2, 0), (0, 2), (0, -2)] {
        b.put(cx + dx, base + 2, cz + dz, bs(BLOCK_STAINED_CLAY, 1));
    }
    b.put(cx, base + 3, cz, bs(BLOCK_STONE_PRESSURE_PLATE, 0));
    for (dx, dz) in [(3, 3), (3, -3), (-3, 3), (-3, -3)] {
        b.put(cx + dx, base + 3, cz + dz, bs(BLOCK_CHEST, 0));
        b.chests.push(ChestPlacement {
            x: cx + dx,
            y: base + 3,
            z: cz + dz,
            loot: ChestLootKind::Temple,
        });
    }
    b.end();
    b.finish("Temple", chunk_x, chunk_z, None)
}

/// Jungle temple (simplified shell, 13x11, two floors): cobble/mossy
/// walls, a partitioned secret chest room with pistons and south-wall
/// levers, a dispenser corridor on the upper floor, and vines outside.
/// Stair/piston/lever orientation metas are candidates (see generation
/// notes); the layout is a basics model, not the original blueprint.
pub fn generate_jungle_temple(
    seed: i64,
    chunk_x: i32,
    chunk_z: i32,
    surface_y: &dyn Fn(i32, i32) -> i32,
) -> GeneratedStructure {
    let (cx, cz) = (chunk_x * 16 + 8, chunk_z * 16 + 8);
    let base = ground_at(surface_y, cx, cz);
    let cobble = bs(BLOCK_COBBLESTONE, 0);
    let mossy = bs(BLOCK_MOSSY_COBBLESTONE, 0);
    let mut rand = JavaRandom::new(gen_seed(seed, SALT_SCATTERED, chunk_x, chunk_z));
    let wall_at = |x: i32, z: i32| {
        if (x * 3 + z).rem_euclid(4) == 0 {
            mossy
        } else {
            cobble
        }
    };
    let mut b = Builder::new();
    b.begin("JunglePyramid", 0, Vec::new());
    for x in (cx - 6)..=(cx + 6) {
        for z in (cz - 5)..=(cz + 5) {
            fill_column(&mut b, x, z, base + 1, surface_y, bs(BLOCK_STONE, 0));
            b.put(x, base + 1, z, cobble);
        }
    }
    // Interior volumes (air) for both floors.
    b.fill(cx - 5, cx + 5, base + 2, base + 4, cz - 4, cz + 4, AIR);
    b.fill(cx - 5, cx + 5, base + 6, base + 8, cz - 4, cz + 4, AIR);
    let wall_ring = |b: &mut Builder, y0: i32, y1: i32, door_y0: i32, door_y1: i32| {
        for y in y0..=y1 {
            for x in (cx - 6)..=(cx + 6) {
                for z in [cz - 5, cz + 5] {
                    if z == cz + 5 && x == cx && y >= door_y0 && y <= door_y1 {
                        b.put(x, y, z, AIR);
                    } else {
                        b.put(x, y, z, wall_at(x, z));
                    }
                }
            }
            for z in (cz - 5)..=(cz + 5) {
                for x in [cx - 6, cx + 6] {
                    let window = z == cz && y == y0 + 1;
                    if window {
                        b.put(x, y, z, AIR);
                    } else {
                        b.put(x, y, z, wall_at(x, z));
                    }
                }
            }
        }
    };
    wall_ring(&mut b, base + 2, base + 4, base + 2, base + 3);
    // Secret room partition (west), pistons, chest, levers.
    for y in (base + 2)..=(base + 4) {
        for z in (cz - 4)..=(cz + 4) {
            if z == cz && y <= base + 3 {
                b.put(cx - 3, y, z, AIR);
            } else {
                b.put(cx - 3, y, z, cobble);
            }
        }
    }
    for dz in -2..=0 {
        b.put(cx - 2, base + 3, cz + dz, bs(BLOCK_STICKY_PISTON, 0));
    }
    b.put(cx - 5, base + 2, cz - 3, bs(BLOCK_CHEST, 0));
    b.chests.push(ChestPlacement {
        x: cx - 5,
        y: base + 2,
        z: cz - 3,
        loot: ChestLootKind::Temple,
    });
    for dx in -1..=1 {
        b.put(cx + dx, base + 4, cz + 6, bs(BLOCK_LEVER, 3));
    }
    // Upper floor slab with a stairwell hole, then cobble steps.
    for x in (cx - 6)..=(cx + 6) {
        for z in (cz - 5)..=(cz + 5) {
            if (x == cx + 4 || x == cx + 5) && (z == cz + 3 || z == cz + 4) {
                b.put(x, base + 5, z, AIR);
            } else {
                b.put(x, base + 5, z, bs(BLOCK_STONE_SLAB, 3));
            }
        }
    }
    b.put(cx + 5, base + 2, cz + 4, cobble);
    b.put(cx + 5, base + 3, cz + 3, cobble);
    b.put(cx + 4, base + 4, cz + 3, cobble);
    wall_ring(&mut b, base + 6, base + 8, base + 6, base + 7);
    // Dispenser corridor along the north wall of the upper floor.
    for dx in [-2, 2] {
        b.put(cx + dx, base + 7, cz - 5, bs(BLOCK_DISPENSER, 0));
        b.put(cx + dx, base + 6, cz - 4, bs(BLOCK_TRIPWIRE_HOOK, 0));
    }
    for x in (cx - 3)..=(cx + 3) {
        b.put(x, base + 6, cz - 4, bs(BLOCK_REDSTONE_DUST, 0));
    }
    b.put(cx + 4, base + 6, cz + 2, bs(BLOCK_CHEST, 0));
    b.chests.push(ChestPlacement {
        x: cx + 4,
        y: base + 6,
        z: cz + 2,
        loot: ChestLootKind::Temple,
    });
    // Roof slab, parapet, corner towers.
    b.fill(
        cx - 6,
        cx + 6,
        base + 9,
        base + 9,
        cz - 5,
        cz + 5,
        bs(BLOCK_STONE_SLAB, 3),
    );
    for x in (cx - 6)..=(cx + 6) {
        for z in [cz - 5, cz + 5] {
            b.put(x, base + 10, z, cobble);
        }
    }
    for z in (cz - 5)..=(cz + 5) {
        for x in [cx - 6, cx + 6] {
            b.put(x, base + 10, z, cobble);
        }
    }
    for (dx, dz) in [(-6, 5), (6, 5), (-6, -5), (6, -5)] {
        b.put(cx + dx, base + 11, cz + dz, cobble);
    }
    // Vines on the south/east/west exterior walls (draw order: south
    // wall west-to-east per height, then east, then west).
    for y in (base + 2)..=(base + 4) {
        for x in (cx - 6)..=(cx + 6) {
            if rand.next_int_bound(3) == 0 {
                b.put(x, y, cz + 6, bs(BLOCK_VINE, 1));
            }
        }
        for z in (cz - 5)..=(cz + 5) {
            if rand.next_int_bound(3) == 0 {
                b.put(cx + 7, y, z, bs(BLOCK_VINE, 8));
            }
            if rand.next_int_bound(3) == 0 {
                b.put(cx - 7, y, z, bs(BLOCK_VINE, 4));
            }
        }
    }
    b.end();
    b.finish("Temple", chunk_x, chunk_z, None)
}

/// Witch hut (7x7 spruce hut on log stilts): plank floor and walls with
/// oak-log corners, porch with fences, stepped slab roof, and the
/// cauldron / crafting table / flower pot interior. The red mushroom
/// inside the flower pot is a tile-entity content and is not emitted.
pub fn generate_witch_hut(
    _seed: i64,
    chunk_x: i32,
    chunk_z: i32,
    surface_y: &dyn Fn(i32, i32) -> i32,
) -> GeneratedStructure {
    let (cx, cz) = (chunk_x * 16 + 8, chunk_z * 16 + 8);
    let base = ground_at(surface_y, cx, cz);
    let planks = bs(BLOCK_PLANKS, 1);
    let oak_log = bs(BLOCK_LOG, 0);
    let mut b = Builder::new();
    b.begin("WitchHut", 0, Vec::new());
    for (dx, dz) in [(-3, -3), (3, -3), (-3, 3), (3, 3)] {
        let (x, z) = (cx + dx, cz + dz);
        for y in ground_at(surface_y, x, z)..=(base + 2) {
            b.put(x, y, z, oak_log);
        }
    }
    b.fill(cx - 3, cx + 3, base + 3, base + 3, cz - 3, cz + 3, planks);
    b.fill(cx - 2, cx + 2, base + 4, base + 5, cz - 2, cz + 2, AIR);
    for y in (base + 4)..=(base + 5) {
        for x in (cx - 3)..=(cx + 3) {
            for z in [cz - 3, cz + 3] {
                let corner = x == cx - 3 || x == cx + 3;
                if z == cz + 3 && x == cx {
                    b.put(x, y, z, AIR);
                } else {
                    b.put(x, y, z, if corner { oak_log } else { planks });
                }
            }
        }
        for z in (cz - 3)..=(cz + 3) {
            for x in [cx - 3, cx + 3] {
                let window = z == cz && y == base + 5;
                if window {
                    b.put(x, y, z, AIR);
                } else {
                    b.put(x, y, z, oak_log_or_planks(x, z, cx, cz, planks, oak_log));
                }
            }
        }
    }
    b.put(cx - 2, base + 4, cz - 1, bs(BLOCK_CAULDRON, 0));
    b.put(cx + 2, base + 4, cz - 1, bs(BLOCK_CRAFTING_TABLE, 0));
    b.put(cx, base + 4, cz - 2, bs(BLOCK_FLOWER_POT, 0));
    // Porch.
    b.fill(cx - 1, cx + 1, base + 3, base + 3, cz + 4, cz + 5, planks);
    b.put(cx - 1, base + 4, cz + 5, bs(BLOCK_FENCE, 0));
    b.put(cx + 1, base + 4, cz + 5, bs(BLOCK_FENCE, 0));
    // Stepped slab roof (spruce stairs with verified orientation metas
    // are TODO; slabs keep the pyramid profile without inventing).
    let slab = bs(BLOCK_WOOD_SLAB, 1);
    for half in [3, 2] {
        let y = base + 6 + (3 - half);
        for x in (cx - half)..=(cx + half) {
            for z in (cz - half)..=(cz + half) {
                if x == cx - half || x == cx + half || z == cz - half || z == cz + half {
                    b.put(x, y, z, slab);
                }
            }
        }
    }
    b.fill(cx - 1, cx + 1, base + 8, base + 8, cz - 1, cz + 1, slab);
    b.put(cx, base + 9, cz, slab);
    b.end();
    b.finish("Temple", chunk_x, chunk_z, None)
}

fn oak_log_or_planks(
    x: i32,
    z: i32,
    cx: i32,
    cz: i32,
    planks: BlockState,
    oak_log: BlockState,
) -> BlockState {
    if (x == cx - 3 || x == cx + 3) && (z == cz - 3 || z == cz + 3) {
        oak_log
    } else {
        planks
    }
}

/// Scattered structure for a start chunk, dispatched by candidate biome
/// (see [`scattered_kind_for_biome`]). Returns `None` for biomes with no
/// scattered form; igloos are a later-version form and are not generated.
pub fn generate_scattered(
    seed: i64,
    chunk_x: i32,
    chunk_z: i32,
    biome: BiomeId,
    surface_y: &dyn Fn(i32, i32) -> i32,
) -> Option<GeneratedStructure> {
    match scattered_kind_for_biome(biome)? {
        ScatteredKind::DesertTemple => {
            Some(generate_desert_temple(seed, chunk_x, chunk_z, surface_y))
        }
        ScatteredKind::JungleTemple => {
            Some(generate_jungle_temple(seed, chunk_x, chunk_z, surface_y))
        }
        ScatteredKind::WitchHut => Some(generate_witch_hut(seed, chunk_x, chunk_z, surface_y)),
    }
}

// ---------------------------------------------------------------------------
// Mineshafts (room + corridors; slopes/stairs pieces are TODO).
// ---------------------------------------------------------------------------

/// Candidate mineshaft room Y form: `10 + nextInt(80)` (LOW; the room
/// height draw is part of the unfinished mineshaft fit).
pub const MINESHAFT_ROOM_MIN_Y: i32 = 10;
/// Candidate mineshaft room Y spread (see [`MINESHAFT_ROOM_MIN_Y`]).
pub const MINESHAFT_ROOM_Y_SPREAD: i32 = 80;

/// Build a mineshaft for its start chunk: a 3x3 room with plank floor and
/// ceiling at a seeded Y, and four corridors (3 wide: plank floor, centre
/// walkway, fence/rail/torch dressing by seeded rolls) with one optional
/// horizontal turn each. Draw order per corridor, in walk order: segment
/// length, optional turn roll + direction roll + second length, then per
/// step a fence roll (`nextInt(3)`: 0 = near fence, 1 = far fence) and a
/// rail roll (`nextInt(5) == 0`). Room Y is drawn first. Corridor slopes
/// and stair pieces are not modelled (flat corridors are a simplification).
pub fn generate_mineshaft(seed: i64, chunk_x: i32, chunk_z: i32) -> GeneratedStructure {
    let (cx, cz) = (chunk_x * 16 + 8, chunk_z * 16 + 8);
    let mut rand = JavaRandom::new(gen_seed(seed, 0, chunk_x, chunk_z));
    let y0 = MINESHAFT_ROOM_MIN_Y + rand.next_int_bound(MINESHAFT_ROOM_Y_SPREAD);
    let planks = bs(BLOCK_PLANKS, 0);
    let fence = bs(BLOCK_FENCE, 0);
    let mut b = Builder::new();
    b.begin("MS", 0, Vec::new());
    b.fill(cx - 1, cx + 1, y0 - 1, y0 - 1, cz - 1, cz + 1, planks);
    b.fill(cx - 1, cx + 1, y0 + 3, y0 + 3, cz - 1, cz + 1, planks);
    b.fill(cx - 1, cx + 1, y0, y0 + 2, cz - 1, cz + 1, AIR);
    for (dx, dz) in [(-1, -1), (1, -1), (-1, 1), (1, 1)] {
        b.put(cx + dx, y0, cz + dz, fence);
        b.put(cx + dx, y0 + 1, cz + dz, fence);
    }
    b.end();

    let dirs: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
    for (di, dir0) in dirs.iter().enumerate() {
        let len1 = 8 + rand.next_int_bound(13);
        let turn = if rand.next_int_bound(2) == 0 {
            let left = rand.next_int_bound(2) == 0;
            let dir1 = if left {
                (-dir0.1, dir0.0)
            } else {
                (dir0.1, -dir0.0)
            };
            Some((dir1, 4 + rand.next_int_bound(9)))
        } else {
            None
        };
        b.begin("MSC", di as i32, Vec::new());
        let mut pos = (cx + dir0.0 * 2, cz + dir0.1 * 2);
        let mut segments: Vec<((i32, i32), i32)> = vec![(*dir0, len1)];
        if let Some(t) = turn {
            segments.push(t);
        }
        for (dir, len) in segments {
            for _step in 0..len {
                let fence_roll = rand.next_int_bound(3);
                let rail_roll = rand.next_int_bound(5);
                for perp in -1..=1 {
                    let (x, z) = (pos.0 + dir.1 * perp, pos.1 + dir.0 * perp);
                    b.put(x, y0 - 1, z, planks);
                    b.put(x, y0 + 2, z, bs(BLOCK_STONE, 0));
                    let fenced = (perp == -1 && fence_roll == 0) || (perp == 1 && fence_roll == 1);
                    if fenced {
                        b.put(x, y0, z, fence);
                        b.put(x, y0 + 1, z, AIR);
                    } else {
                        b.put(x, y0, z, AIR);
                        b.put(x, y0 + 1, z, AIR);
                    }
                }
                if rail_roll == 0 {
                    b.put(pos.0, y0, pos.1, bs(BLOCK_RAIL, 0));
                }
                pos = (pos.0 + dir.0, pos.1 + dir.1);
            }
        }
        b.end();
    }
    b.finish("Mineshaft", chunk_x, chunk_z, None)
}

/// Build any generated structure kind for a start chunk. Monument and
/// Stronghold return `None`: placement is implemented
/// ([`cell_candidate_chunk`], [`stronghold_positions_with_search`]),
/// generation is deferred explicitly.
pub fn generate_structure_start(
    kind: StructureKind,
    seed: i64,
    chunk_x: i32,
    chunk_z: i32,
    biome: BiomeId,
    surface_y: &dyn Fn(i32, i32) -> i32,
) -> Option<GeneratedStructure> {
    match kind {
        StructureKind::Village => generate_village(seed, chunk_x, chunk_z, biome, surface_y),
        StructureKind::Scattered => generate_scattered(seed, chunk_x, chunk_z, biome, surface_y),
        StructureKind::Mineshaft => Some(generate_mineshaft(seed, chunk_x, chunk_z)),
        StructureKind::Monument | StructureKind::Stronghold => None,
    }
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
                    let bound = if kind == StructureKind::Monument {
                        MONUMENT_OFFSET_BOUND
                    } else {
                        CANDIDATE_OFFSET_BOUND
                    } as i64;
                    assert!(
                        (0..bound).contains(&offset_x),
                        "offset_x {offset_x} for cell ({cell_x}, {cell_z})"
                    );
                    assert!(
                        (0..bound).contains(&offset_z),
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
        for allowed in [BIOME_PLAINS, BIOME_DESERT, BIOME_SAVANNA, BIOME_TAIGA] {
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
        // Ocean, Extreme Hills, Forest, Savanna Plateau (36), Cold
        // Taiga (30), Snowy Tundra/Ice Plains (12), and the mutated
        // Plains/Desert/Savanna-adjacent ids stored as negative bytes
        // (129 -> -127, 130 -> -126) must all reject.
        for rejected in [
            BiomeId(0),
            BiomeId(3),
            BiomeId(4),
            BiomeId(36),
            BIOME_COLD_TAIGA,
            BIOME_SNOWY_TUNDRA,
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
        for jungle in [BIOME_JUNGLE, BIOME_JUNGLE_HILLS] {
            assert_eq!(
                scattered_kind_for_biome(jungle),
                Some(ScatteredKind::JungleTemple)
            );
        }
        // Jungle Edge (23) hosts no jungle temple in 1.8.9.
        assert_eq!(scattered_kind_for_biome(BIOME_JUNGLE_EDGE), None);
        assert_eq!(
            scattered_kind_for_biome(BIOME_SWAMP),
            Some(ScatteredKind::WitchHut)
        );
        assert_eq!(scattered_kind_for_biome(BIOME_PLAINS), None);
        for biome in [BIOME_DESERT, BIOME_JUNGLE, BIOME_SWAMP] {
            assert!(structure_at_cell(5, StructureKind::Scattered, 1, 1, &|_, _| biome).is_some());
        }
        assert!(
            structure_at_cell(5, StructureKind::Scattered, 1, 1, &|_, _| BIOME_JUNGLE_EDGE)
                .is_none()
        );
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

    /// Empirical golden: seed `-3369461037977538742` stored a
    /// Village start at chunk `(17, -19)` (cell `(0, -1)`). Passes with
    /// [`SALT_VILLAGE`] and the `nextInt(24)` pair form.
    #[test]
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

    /// Empirical golden: seed `3364116392406593341` stored a
    /// Monument start at chunk `(-15, 9)` (cell `(-1, 0)`). Passes with
    /// [`SALT_MONUMENT`] and the averaged `nextInt(27)` pair form.
    #[test]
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

    #[test]
    fn placement_determinism_pins() {
        // Exact candidate pins (grid cell -> candidate chunk) for each
        // salted grid kind, plus the stronghold ring for seed 42.
        assert_eq!(
            structure_at_cell(42, StructureKind::Village, -2, 3, &|_, _| BIOME_PLAINS),
            Some((-63, 96))
        );
        assert_eq!(
            structure_at_cell(42, StructureKind::Monument, -2, 3, &|_, _| BIOME_DEEP_OCEAN),
            Some((-46, 114))
        );
        assert_eq!(
            structure_at_cell(5, StructureKind::Scattered, 1, 1, &|_, _| BIOME_DESERT),
            Some((50, 41))
        );
        assert_eq!(
            structure_at_cell(42, StructureKind::Scattered, 0, 0, &|_, _| BIOME_SWAMP),
            Some((1, 7))
        );
        assert_eq!(
            grid_cell_for_chunk(17, -19),
            (0, -1),
            "village golden chunk cell"
        );
        assert_eq!(
            grid_cell_for_chunk(-15, 9),
            (-1, 0),
            "monument golden chunk cell"
        );
        assert_eq!(grid_cell_for_chunk(-1, -1), (-1, -1));
        assert_eq!(grid_cell_for_chunk(32, 31), (1, 0));
        assert_eq!(
            stronghold_positions(42),
            [(-24, -165), (83, 33), (-130, 101)]
        );
        // Village variant mapping follows the placement gate exactly.
        assert_eq!(
            village_variant_for_biome(BIOME_PLAINS),
            Some(VillageVariant::Plains)
        );
        assert_eq!(
            village_variant_for_biome(BIOME_DESERT),
            Some(VillageVariant::Desert)
        );
        assert_eq!(
            village_variant_for_biome(BIOME_SAVANNA),
            Some(VillageVariant::Savanna)
        );
        assert_eq!(
            village_variant_for_biome(BIOME_TAIGA),
            Some(VillageVariant::Taiga)
        );
        assert_eq!(village_variant_for_biome(BIOME_COLD_TAIGA), None);
        assert_eq!(village_variant_for_biome(BIOME_SNOWY_TUNDRA), None);
        assert_eq!(
            village_variant_for_biome(BiomeId(19)),
            None,
            "Taiga Hills rejects"
        );
    }

    #[test]
    fn generation_smoke_20_seeds_in_range_deterministic() {
        let surface = |x: i32, z: i32| 64 + ((x * 7 + z * 13).rem_euclid(5));
        let mut mineshaft_sizes = std::collections::HashSet::new();
        let mut village_sizes = std::collections::HashSet::new();
        for seed in 0..20i64 {
            let (cx, cz) = ((seed % 5) as i32 - 2, (seed % 3) as i32 - 1);
            // Villages: every gated variant builds, in range, repeatable.
            for biome in [BIOME_PLAINS, BIOME_DESERT, BIOME_SAVANNA, BIOME_TAIGA] {
                let g =
                    generate_village(seed, cx, cz, biome, &surface).expect("village biome builds");
                assert_generated_in_range(&g);
                assert_eq!(g.start.id, "Village");
                assert_eq!(g.start.valid, Some(true));
                assert_eq!(g, generate_village(seed, cx, cz, biome, &surface).unwrap());
                if biome == BIOME_PLAINS {
                    village_sizes.insert(g.blocks.len());
                    let ids: Vec<&str> = g.start.children.iter().map(|c| c.id.as_str()).collect();
                    for want in [
                        "ViStart",
                        "ViDRoadPiece",
                        "ViLamp",
                        "ViSmallHouse",
                        "ViLargeHouse",
                        "ViField",
                    ] {
                        assert!(
                            ids.contains(&want),
                            "missing village component {want}: {ids:?}"
                        );
                    }
                }
            }
            assert!(generate_village(seed, cx, cz, BIOME_COLD_TAIGA, &surface).is_none());

            // Scattered: one form per candidate biome; no other form
            // (in particular no igloo) for snow biomes.
            let temple = generate_scattered(seed, cx, cz, BIOME_DESERT, &surface).unwrap();
            assert_generated_in_range(&temple);
            assert_eq!(temple.start.id, "Temple");
            assert_eq!(temple.start.children.len(), 1);
            assert_eq!(temple.chests.len(), 4, "desert temple trap-room chests");
            let jungle = generate_scattered(seed, cx, cz, BIOME_JUNGLE, &surface).unwrap();
            assert_generated_in_range(&jungle);
            assert_eq!(jungle.chests.len(), 2, "jungle temple chests");
            let hut = generate_scattered(seed, cx, cz, BIOME_SWAMP, &surface).unwrap();
            assert_generated_in_range(&hut);
            assert_eq!(hut.start.children[0].id, "WitchHut");
            assert!(hut.chests.is_empty());
            assert!(generate_scattered(seed, cx, cz, BIOME_SNOWY_TUNDRA, &surface).is_none());

            // Mineshaft: underground room/corridors, repeatable, varies.
            let mine = generate_mineshaft(seed, cx, cz);
            assert_generated_in_range(&mine);
            assert_eq!(mine, generate_mineshaft(seed, cx, cz));
            assert!(
                mine.blocks.iter().all(|b| b.y < 128),
                "mineshaft stays underground"
            );
            mineshaft_sizes.insert(mine.blocks.len());

            // Dispatcher defers monument/stronghold generation.
            assert!(generate_structure_start(
                StructureKind::Monument,
                seed,
                cx,
                cz,
                BIOME_DEEP_OCEAN,
                &surface
            )
            .is_none());
            assert!(generate_structure_start(
                StructureKind::Stronghold,
                seed,
                cx,
                cz,
                BIOME_PLAINS,
                &surface
            )
            .is_none());
        }
        assert!(
            mineshaft_sizes.len() > 1,
            "mineshaft generation must vary with seed"
        );
        assert!(
            village_sizes.len() > 1,
            "village generation must vary with seed"
        );
    }

    fn assert_generated_in_range(g: &GeneratedStructure) {
        assert!(
            !g.blocks.is_empty(),
            "generated structure must place blocks"
        );
        assert!(!g.start.children.is_empty());
        let bb = g.start.bounding_box;
        for b in &g.blocks {
            assert!((0..256).contains(&b.y), "block y out of range: {b:?}");
            assert!(
                b.x >= bb[0]
                    && b.x <= bb[3]
                    && b.y >= bb[1]
                    && b.y <= bb[4]
                    && b.z >= bb[2]
                    && b.z <= bb[5],
                "block outside start bounding box: {b:?} vs {bb:?}"
            );
        }
        for c in &g.chests {
            assert!(
                g.blocks.iter().any(|b| b.x == c.x
                    && b.y == c.y
                    && b.z == c.z
                    && b.state.id().get() == BLOCK_CHEST),
                "chest placement without a chest block: {c:?}"
            );
        }
    }
}
