//! Anvil region-file (`.mca`) writing for 1.8.9 chunks.
//!
//! Contract: this module is deliberately independent of `reader.rs`
//! (the header-table parsing it needs is duplicated locally in
//! [`parse_header`]):
//! - [`chunk_to_nbt_tag`] builds the `Level` compound for a
//!   [`mc189_world::Chunk`]: core keys first (in the order listed in the
//!   crate contract), then `Chunk::extra_nbt` verbatim, except that an
//!   extra whose key collides with a core key is dropped (core wins, so
//!   the compound never carries a key twice). `TileEntities` is a core
//!   key emitted from the chunk's tile-entity store when non-empty.
//! - [`serialize_chunk_nbt`] emits the vanilla 1.8.9 Anvil chunk bytes:
//!   root `""` compound containing `Level`, uncompressed (via
//!   `mc189_nbt::write_root`). Real 1.8.9 saves store the `Level`
//!   compound under that key, and the reader
//!   looks it up the same way (`root.get("Level")`).
//! - [`write_region_file`] merges chunks into one region file: existing
//!   header tables are read if the file is present, each chunk is
//!   zlib-compressed (fresh `flate2::ZlibEncoder`, default level) into
//!   4 KiB sectors — reusing the chunk's own slot when the new extent
//!   fits, otherwise appended at the free end (holes are never reused;
//!   the orphaned old extent is simply leaked until a future rewrite).
//!   Header tables are written last, so a crash mid-write leaves the
//!   previous location entries pointing at still-valid old extents
//!   ("new-extent hardening"). The caller groups chunks by
//!   region file; slots come from `ChunkPos::region_slot`. Chunks absent
//!   from the map are left untouched. Tantamount invariants: entry
//!   counts fit in a `u8`, offsets in 24 bits, final size multiple of
//!   4096.
//!
//! Error handling goes through `crate::AnvilError`
//! (`Io(String)`, `Nbt(mc189_nbt::Error)`, `Corrupt(String)`, verified
//! against `lib.rs`); all construction is centralized in the three
//! `err_*` helpers below. Deps (`Cargo.toml`): `mc189-core`,
//! `mc189-world`, `mc189-nbt`, `flate2 = "1.1"`.

use crate::reader::LevelData;
use crate::AnvilError;
use flate2::write::{GzEncoder, ZlibEncoder};
use flate2::Compression;
use mc189_core::ChunkPos;
use mc189_nbt::Tag;
use mc189_world::Chunk;
use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const SECTOR_BYTES: usize = 4096;
const HEADER_SECTORS: u32 = 2;
const NUM_SLOTS: usize = 1024;
const LOCATION_TABLE_BYTES: usize = SECTOR_BYTES;
const HEADER_BYTES: usize = 2 * SECTOR_BYTES;
const COMPRESSION_ZLIB: u8 = 2;
/// Location-table sector count is stored in one byte (1..=255).
const MAX_SECTORS_PER_CHUNK: usize = u8::MAX as usize;
/// Location-table sector offset is stored in 24 bits.
const MAX_SECTOR_OFFSET: u32 = 0x00FF_FFFF;

/// Keys emitted from typed `Chunk` fields; colliding `extra_nbt` keys
/// are dropped (see module docs).
const CORE_KEYS: [&str; 11] = [
    "xPos",
    "zPos",
    "TerrainPopulated",
    "LightPopulated",
    "LastUpdate",
    "InhabitedTime",
    "V",
    "HeightMap",
    "Biomes",
    "Sections",
    "TileEntities",
];

fn err_io(e: io::Error) -> AnvilError {
    AnvilError::Io(e.to_string())
}

fn err_nbt(e: mc189_nbt::Error) -> AnvilError {
    AnvilError::Nbt(e)
}

fn err_corrupt(msg: String) -> AnvilError {
    AnvilError::Corrupt(msg)
}

fn byte_array(bytes: &[u8]) -> Tag {
    Tag::ByteArray(bytes.iter().map(|&b| b as i8).collect())
}

fn sectors_for(payload_len: usize) -> usize {
    payload_len.div_ceil(SECTOR_BYTES)
}

/// Build the `Level` compound for `chunk` (no root wrapper; see
/// [`serialize_chunk_nbt`] for the on-disk root `""` `{Level}` shape).
pub fn chunk_to_nbt_tag(chunk: &Chunk) -> Tag {
    let mut level: Vec<(String, Tag)> = Vec::with_capacity(11 + chunk.extra_nbt.len());
    level.push(("xPos".into(), Tag::Int(chunk.pos.x)));
    level.push(("zPos".into(), Tag::Int(chunk.pos.z)));
    level.push((
        "TerrainPopulated".into(),
        Tag::Byte(if chunk.terrain_populated { 1 } else { 0 }),
    ));
    level.push((
        "LightPopulated".into(),
        Tag::Byte(if chunk.light_populated { 1 } else { 0 }),
    ));
    level.push(("LastUpdate".into(), Tag::Long(chunk.last_update)));
    level.push(("InhabitedTime".into(), Tag::Long(chunk.inhabited_time)));
    // `Chunk::version` is the on-disk `V` (1 in every 1.8.9 save).
    level.push(("V".into(), Tag::Int(chunk.version as i32)));
    level.push((
        "HeightMap".into(),
        Tag::IntArray(chunk.heightmap.iter().map(|&h| h as i32).collect()),
    ));
    // `Chunk::biomes` is already raw signed bytes; copy bits verbatim.
    level.push(("Biomes".into(), Tag::ByteArray(chunk.biomes.to_vec())));
    // Sparse sections, ascending by slot index (the slot is the
    // authoritative Y; `Section::y` carries the same value).
    let mut sections = Vec::with_capacity(chunk.allocated_sections());
    for (y, slot) in chunk.sections.iter().enumerate() {
        let Some(s) = slot else { continue };
        sections.push(Tag::Compound(vec![
            ("Y".into(), Tag::Byte(y as i8)),
            ("Blocks".into(), byte_array(&s.block_id_bytes()[..])),
            ("Data".into(), byte_array(&s.data_nibbles()[..])),
            (
                "BlockLight".into(),
                byte_array(&s.block_light_nibbles()[..]),
            ),
            ("SkyLight".into(), byte_array(&s.sky_light_nibbles()[..])),
        ]));
    }
    level.push((
        "Sections".into(),
        Tag::List {
            elem_type: 10, // Compound, even when empty.
            items: sections,
        },
    ));
    // Block entities, in ascending position order (the store's
    // iteration order), compounds verbatim. The key is emitted only
    // when the chunk holds at least one entity, so chunks without
    // block entities serialize exactly as before this store existed;
    // the reader treats a missing key as an empty list.
    if chunk.tile_entity_count() > 0 {
        let items = chunk.tile_entities().map(|(_, tag)| tag.clone()).collect();
        level.push((
            "TileEntities".into(),
            Tag::List {
                elem_type: 10, // Compound
                items,
            },
        ));
    }
    for (key, value) in &chunk.extra_nbt {
        if !CORE_KEYS.contains(&key.as_str()) {
            level.push((key.clone(), value.clone()));
        }
    }
    Tag::Compound(level)
}

/// Serialize `chunk` to uncompressed NBT bytes: root name `""`, root
/// compound `{"Level": <Level compound>}` (vanilla 1.8.9 Anvil layout).
pub fn serialize_chunk_nbt(chunk: &Chunk) -> Result<Vec<u8>, AnvilError> {
    let root = Tag::Compound(vec![("Level".into(), chunk_to_nbt_tag(chunk))]);
    mc189_nbt::write_root("", &root).map_err(err_nbt)
}

fn compress_zlib(data: &[u8]) -> Result<Vec<u8>, AnvilError> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(data).map_err(err_io)?;
    encoder.finish().map_err(err_io)
}

/// One location-table entry (decoded; absent = offset 0, count 0).
#[derive(Clone, Copy, Default)]
struct Location {
    offset: u32, // sector index (24-bit on disk)
    count: u8,   // sector count (0 = absent)
}

/// Parse the two header sectors of an existing region file.
/// Duplicates the reader's logic on purpose (modules stay independent).
/// Present entries must point inside the file past the header sectors;
/// anything else is refused as corrupt rather than written over.
fn parse_header(
    header: &[u8],
    file_sectors: u32,
) -> Result<([Location; NUM_SLOTS], [i32; NUM_SLOTS]), AnvilError> {
    debug_assert_eq!(header.len(), HEADER_BYTES);
    let mut locations = [Location::default(); NUM_SLOTS];
    let mut timestamps = [0i32; NUM_SLOTS];
    for slot in 0..NUM_SLOTS {
        let at = slot * 4;
        let raw = u32::from_be_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]]);
        let loc = Location {
            offset: raw >> 8,
            count: raw as u8,
        };
        if (loc.offset != 0 || loc.count != 0)
            && (loc.offset < HEADER_SECTORS
                || loc.count == 0
                || loc.offset + loc.count as u32 > file_sectors)
        {
            return Err(err_corrupt(format!(
                "invalid location entry for slot {slot}: \
                 offset={}, count={}, file_sectors={}",
                loc.offset, loc.count, file_sectors
            )));
        }
        locations[slot] = loc;
        let at = LOCATION_TABLE_BYTES + slot * 4;
        timestamps[slot] =
            i32::from_be_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]]);
    }
    Ok((locations, timestamps))
}

fn encode_header(
    locations: &[Location; NUM_SLOTS],
    timestamps: &[i32; NUM_SLOTS],
) -> [u8; HEADER_BYTES] {
    let mut out = [0u8; HEADER_BYTES];
    for slot in 0..NUM_SLOTS {
        let raw = (locations[slot].offset << 8) | locations[slot].count as u32;
        out[slot * 4..slot * 4 + 4].copy_from_slice(&raw.to_be_bytes());
        let at = LOCATION_TABLE_BYTES + slot * 4;
        out[at..at + 4].copy_from_slice(&timestamps[slot].to_be_bytes());
    }
    out
}

/// Write one chunk record (`BE length | compression byte | zlib data`,
/// zero-padded) at `offset_sector`. Length counts the compression byte
/// plus the compressed payload (i.e. everything after the length field).
fn write_chunk_record(
    file: &mut File,
    offset_sector: u32,
    compressed: &[u8],
    sector_count: usize,
) -> Result<(), AnvilError> {
    let mut record_header = [0u8; 5];
    record_header[..4].copy_from_slice(&((compressed.len() + 1) as u32).to_be_bytes());
    record_header[4] = COMPRESSION_ZLIB;
    file.seek(SeekFrom::Start(offset_sector as u64 * SECTOR_BYTES as u64))
        .map_err(err_io)?;
    file.write_all(&record_header).map_err(err_io)?;
    file.write_all(compressed).map_err(err_io)?;
    let written = record_header.len() + compressed.len();
    let total = sector_count * SECTOR_BYTES;
    if written < total {
        file.write_all(&vec![0u8; total - written])
            .map_err(err_io)?;
    }
    Ok(())
}

/// Write `chunks` into the region file at `path`, creating parent
/// directories plus the file (header only, if `chunks` is empty) as
/// needed. If the file exists, its header tables are read first and
/// slots not present in `chunks` keep their existing entries and
/// timestamps. A pre-existing file that is neither empty nor a whole
/// number of 4 KiB sectors of at least the two header sectors is
/// refused as corrupt instead of being clobbered.
///
/// The map key must equal `chunk.pos` (the slot and the on-disk
/// `xPos`/`zPos` both derive from it; a mismatch is an error, never a
/// silent rewrite).
pub fn write_region_file(
    path: &Path,
    chunks: &BTreeMap<ChunkPos, &Chunk>,
) -> Result<(), AnvilError> {
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty());
    if let Some(parent) = parent {
        std::fs::create_dir_all(parent).map_err(err_io)?;
    }
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(err_io)?;
    let file_len = file.metadata().map_err(err_io)?.len();

    let (mut locations, mut timestamps, mut next_sector);
    if file_len == 0 {
        locations = [Location::default(); NUM_SLOTS];
        timestamps = [0i32; NUM_SLOTS];
        next_sector = HEADER_SECTORS;
    } else {
        if file_len < HEADER_BYTES as u64 || file_len % SECTOR_BYTES as u64 != 0 {
            return Err(err_corrupt(format!(
                "existing region file {} has size {file_len}, not a multiple \
                 of {SECTOR_BYTES} with at least {HEADER_BYTES} bytes",
                path.display()
            )));
        }
        let file_sectors = (file_len / SECTOR_BYTES as u64) as u32;
        let mut header = [0u8; HEADER_BYTES];
        file.seek(SeekFrom::Start(0)).map_err(err_io)?;
        file.read_exact(&mut header).map_err(err_io)?;
        let parsed = parse_header(&header, file_sectors)?;
        locations = parsed.0;
        timestamps = parsed.1;
        // Free end = end of file. Holes (e.g. from slots that shrank
        // on an earlier reuse) are intentionally not recycled.
        next_sector = file_sectors;
    }

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i32)
        .unwrap_or(0);

    for (key, chunk) in chunks {
        if *key != chunk.pos {
            return Err(err_corrupt(format!(
                "chunk map key ({}, {}) != chunk.pos ({}, {})",
                key.x, key.z, chunk.pos.x, chunk.pos.z
            )));
        }
        let slot = chunk.pos.region_slot();
        let nbt = serialize_chunk_nbt(chunk)?;
        let compressed = compress_zlib(&nbt)?;
        // Record = 4-byte length + 1 compression byte + payload.
        let needed = sectors_for(compressed.len() + 5);
        if needed > MAX_SECTORS_PER_CHUNK {
            return Err(err_corrupt(format!(
                "chunk ({}, {}) needs {needed} sectors, \
                 exceeding the per-chunk maximum {MAX_SECTORS_PER_CHUNK}",
                chunk.pos.x, chunk.pos.z
            )));
        }
        let existing = locations[slot];
        let offset = if existing.count > 0 && needed <= existing.count as usize {
            // Reuse this chunk's own slot (data is fully overwritten
            // and zero-padded to the new, possibly smaller, count).
            existing.offset
        } else {
            // New extent at the free end; the in-memory header flips
            // only after every record below has been written.
            if next_sector > MAX_SECTOR_OFFSET {
                return Err(err_corrupt(format!(
                    "region file {} exceeds the 24-bit sector offset limit",
                    path.display()
                )));
            }
            let offset = next_sector;
            next_sector += needed as u32;
            offset
        };
        write_chunk_record(&mut file, offset, &compressed, needed)?;
        locations[slot] = Location {
            offset,
            count: needed as u8,
        };
        timestamps[slot] = now;
    }

    // Flip the header tables last (see module docs). `set_len` at the
    // final sector count guarantees a 4096-byte multiple and never
    // truncates existing data: `next_sector` starts at the old EOF
    // sector and only grows.
    let header = encode_header(&locations, &timestamps);
    file.seek(SeekFrom::Start(0)).map_err(err_io)?;
    file.write_all(&header).map_err(err_io)?;
    file.set_len(next_sector as u64 * SECTOR_BYTES as u64)
        .map_err(err_io)?;
    file.flush().map_err(err_io)?;
    file.sync_all().map_err(err_io)?;
    Ok(())
}

/// `Data` keys this module always emits from typed [`LevelData`]
/// fields; a `data_extra` entry with one of these keys is dropped
/// (typed field wins, mirroring the chunk writer's core-key rule).
const LEVEL_DAT_TYPED_KEYS: [&str; 16] = [
    "RandomSeed",
    "SpawnX",
    "SpawnY",
    "SpawnZ",
    "Time",
    "DayTime",
    "GameType",
    "Difficulty",
    "generatorName",
    "generatorVersion",
    "generatorOptions",
    "Version",
    "Player",
    "GameRules",
    "LevelName",
    "LastPlayed",
];

impl LevelData {
    /// A fresh 1.8.9 singleplayer world header: default generator,
    /// daytime start, normal difficulty, vanilla default game rules.
    /// `LevelName`/`LastPlayed` ride in `data_extra` (they are not
    /// typed reader fields), as does `allowCommands`.
    pub fn fresh(
        seed: i64,
        game_type: i32,
        level_name: impl Into<String>,
        last_played_ms: i64,
        spawn: (i32, i32, i32),
    ) -> LevelData {
        let mut game_rules = BTreeMap::new();
        for (key, value) in [
            ("doDaylightCycle", "true"),
            ("doFireTick", "true"),
            ("keepInventory", "false"),
            ("mobGriefing", "true"),
        ] {
            game_rules.insert(key.to_string(), value.to_string());
        }
        LevelData {
            seed,
            spawn,
            time: 0,
            day_time: 6000,
            game_type,
            difficulty: 2,
            generator_name: "default".to_string(),
            generator_version: 1,
            generator_options: String::new(),
            version: 19133,
            level_name: level_name.into(),
            last_played: last_played_ms,
            player: None,
            game_rules,
            extra_root: Vec::new(),
            data_extra: vec![("allowCommands".to_string(), Tag::Byte(0))],
        }
    }
}

/// Root compound for [`LevelData`]: `extra_root` verbatim (minus any
/// `Data` entry, the typed compound below wins), then the typed
/// `Data` compound. `LevelName`/`LastPlayed` are emitted from their
/// typed fields immediately after `GameRules`; every other
/// `data_extra` entry follows verbatim (collisions with typed keys
/// dropped).
pub fn level_data_to_nbt_tag(data: &LevelData) -> Tag {
    let mut entries: Vec<(String, Tag)> = Vec::with_capacity(16 + data.game_rules.len());
    entries.push(("RandomSeed".into(), Tag::Long(data.seed)));
    entries.push(("SpawnX".into(), Tag::Int(data.spawn.0)));
    entries.push(("SpawnY".into(), Tag::Int(data.spawn.1)));
    entries.push(("SpawnZ".into(), Tag::Int(data.spawn.2)));
    entries.push(("Time".into(), Tag::Long(data.time)));
    entries.push(("DayTime".into(), Tag::Long(data.day_time)));
    entries.push(("GameType".into(), Tag::Int(data.game_type)));
    entries.push(("Difficulty".into(), Tag::Byte(data.difficulty)));
    entries.push((
        "generatorName".into(),
        Tag::Str(data.generator_name.clone()),
    ));
    entries.push(("generatorVersion".into(), Tag::Int(data.generator_version)));
    entries.push((
        "generatorOptions".into(),
        Tag::Str(data.generator_options.clone()),
    ));
    entries.push(("Version".into(), Tag::Int(data.version)));
    if let Some(player) = &data.player {
        entries.push(("Player".into(), player.clone()));
    }
    let rules: Vec<(String, Tag)> = data
        .game_rules
        .iter()
        .map(|(k, v)| (k.clone(), Tag::Str(v.clone())))
        .collect();
    entries.push(("GameRules".into(), Tag::Compound(rules)));
    entries.push(("LevelName".into(), Tag::Str(data.level_name.clone())));
    entries.push(("LastPlayed".into(), Tag::Long(data.last_played)));
    for (key, value) in &data.data_extra {
        if !LEVEL_DAT_TYPED_KEYS.contains(&key.as_str()) {
            entries.push((key.clone(), value.clone()));
        }
    }
    let mut root: Vec<(String, Tag)> = data
        .extra_root
        .iter()
        .filter(|(k, _)| k != "Data")
        .cloned()
        .collect();
    root.push(("Data".into(), Tag::Compound(entries)));
    Tag::Compound(root)
}

/// Write `data` as a gzip-compressed `level.dat` (root name `""`),
/// creating parent directories. The bytes go to a `<name>.tmp`
/// sibling first and are renamed over `path`, so a crash mid-write
/// leaves the previous `level.dat` intact.
pub fn write_level_dat(path: &Path, data: &LevelData) -> Result<(), AnvilError> {
    let plain = mc189_nbt::write_root("", &level_data_to_nbt_tag(data)).map_err(err_nbt)?;
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty());
    if let Some(parent) = parent {
        std::fs::create_dir_all(parent).map_err(err_io)?;
    }
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&plain).map_err(err_io)?;
    let compressed = encoder.finish().map_err(err_io)?;
    let tmp = match (parent, path.file_name().and_then(|n| n.to_str())) {
        (Some(parent), Some(name)) => parent.join(format!("{name}.tmp")),
        _ => path.with_extension("dat.tmp"),
    };
    std::fs::write(&tmp, &compressed).map_err(err_io)?;
    std::fs::rename(&tmp, path).map_err(err_io)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::read::ZlibDecoder;
    use mc189_core::{BlockId, BlockPos, BlockState};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn fixture_chunk() -> Chunk {
        let mut c = Chunk::new(ChunkPos::new(-3, 5));
        c.terrain_populated = true;
        c.light_populated = false;
        c.last_update = 1_234_567_890_123;
        c.inhabited_time = 987_654_321;
        c.heightmap[0] = 64;
        c.heightmap[17] = 1;
        c.heightmap[255] = 200;
        c.biomes[0] = 1;
        c.biomes[255] = -127; // raw byte 0x81 (mutated biome 129)
        {
            let s0 = c.ensure_section(0);
            // idx(1,2,3) = 561 (odd) -> Data byte 280, HIGH nibble.
            s0.set_block(1, 2, 3, BlockState::new(BlockId(35), 14));
            s0.set_sky_light(0, 0, 0, 15).unwrap();
            s0.set_block_light(0, 0, 0, 3).unwrap();
        }
        // y=70 -> section 4, local y=6.
        c.set(15, 70, 0, BlockState::new(BlockId(1), 0)).unwrap();
        c.extra_nbt.push((
            "TileTicks".into(),
            Tag::List {
                elem_type: 10,
                items: vec![],
            },
        ));
        c.extra_nbt.push((
            "ModData".into(),
            Tag::Compound(vec![("k".into(), Tag::Str("v".into()))]),
        ));
        // Colliding core key in extras: the typed field must win.
        c.extra_nbt.push(("xPos".into(), Tag::Int(999)));
        c
    }

    fn filled_chunk(pos: ChunkPos) -> Chunk {
        // Deterministic pseudo-random block bytes (incompressible, so
        // the chunk spans many sectors and cannot fit a 1-sector slot).
        let mut c = Chunk::new(pos);
        for sy in 0..16u8 {
            let s = c.ensure_section(sy);
            let mut state = 0x1234_5678u32 ^ (sy as u32).wrapping_mul(0x9E37_79B9);
            for i in 0..4096usize {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let id = (state >> 24) as u8;
                // Cell index decomposition: idx = y*256 + z*16 + x.
                let x = (i & 15) as u8;
                let z = ((i >> 4) & 15) as u8;
                let y = ((i >> 8) & 15) as u8;
                s.set_block(x, y, z, BlockState::from_raw((id as u16) << 4));
            }
        }
        c
    }

    fn assert_level_fields(level: &Tag) {
        assert_eq!(level.get("xPos").and_then(|t| t.as_i32()), Some(-3));
        assert_eq!(level.get("zPos").and_then(|t| t.as_i32()), Some(5));
        assert_eq!(level.get("V").and_then(|t| t.as_i32()), Some(1));
        assert_eq!(
            level.get("TerrainPopulated").and_then(|t| t.as_i32()),
            Some(1)
        );
        assert_eq!(
            level.get("LightPopulated").and_then(|t| t.as_i32()),
            Some(0)
        );
        assert_eq!(
            level.get("LastUpdate").and_then(|t| t.as_i64()),
            Some(1_234_567_890_123)
        );
        assert_eq!(
            level.get("InhabitedTime").and_then(|t| t.as_i64()),
            Some(987_654_321)
        );
        match level.get("HeightMap") {
            Some(Tag::IntArray(h)) => {
                assert_eq!(h.len(), 256);
                assert_eq!((h[0], h[17], h[255]), (64, 1, 200));
            }
            other => panic!("HeightMap: {other:?}"),
        }
        match level.get("Biomes") {
            Some(Tag::ByteArray(b)) => {
                assert_eq!(b.len(), 256);
                assert_eq!((b[0], b[255]), (1, -127));
            }
            other => panic!("Biomes: {other:?}"),
        }
        match level.get("Sections").and_then(|t| t.as_list()) {
            Some(sections) => {
                assert_eq!(sections.len(), 2);
                let ys: Vec<i32> = sections
                    .iter()
                    .map(|s| s.get("Y").and_then(|t| t.as_i32()).unwrap())
                    .collect();
                assert_eq!(ys, [0, 4]); // sparse, ascending
                let s0 = &sections[0];
                let byte_len = |s: &Tag, k: &str| match s.get(k) {
                    Some(Tag::ByteArray(v)) => v.len(),
                    other => panic!("{k}: {other:?}"),
                };
                assert_eq!(byte_len(s0, "Blocks"), 4096);
                assert_eq!(byte_len(s0, "Data"), 2048);
                assert_eq!(byte_len(s0, "BlockLight"), 2048);
                assert_eq!(byte_len(s0, "SkyLight"), 2048);
                match (
                    s0.get("Blocks"),
                    s0.get("Data"),
                    s0.get("SkyLight"),
                    s0.get("BlockLight"),
                ) {
                    (
                        Some(Tag::ByteArray(blocks)),
                        Some(Tag::ByteArray(data)),
                        Some(Tag::ByteArray(sky)),
                        Some(Tag::ByteArray(block_light)),
                    ) => {
                        assert_eq!(blocks[561], 35);
                        assert_eq!((data[280] as u8) >> 4, 14);
                        assert_eq!(sky[0] & 0xF, 15);
                        assert_eq!(block_light[0] & 0xF, 3);
                    }
                    other => panic!("section arrays: {other:?}"),
                }
            }
            other => panic!("Sections: {other:?}"),
        }
        // Extras verbatim; colliding xPos extra dropped (count == 1).
        assert!(matches!(
            level.get("TileTicks"),
            Some(Tag::List { elem_type: 10, items }) if items.is_empty()
        ));
        assert_eq!(
            level
                .get("ModData")
                .and_then(|t| t.get("k"))
                .and_then(|t| t.as_str()),
            Some("v")
        );
        let xpos_count = level
            .as_compound()
            .unwrap()
            .iter()
            .filter(|(k, _)| k == "xPos")
            .count();
        assert_eq!(xpos_count, 1);
    }

    #[test]
    fn level_tag_fields_and_extras() {
        let c = fixture_chunk();
        assert_eq!(c.version, 1);
        let level = chunk_to_nbt_tag(&c);
        assert_level_fields(&level);
        // No section allocated -> empty Compound list.
        let empty = chunk_to_nbt_tag(&Chunk::new(ChunkPos::new(0, 0)));
        assert!(matches!(
            empty.get("Sections"),
            Some(Tag::List { elem_type: 10, items }) if items.is_empty()
        ));
    }

    #[test]
    fn serialize_roundtrip_through_nbt() {
        let c = fixture_chunk();
        let bytes = serialize_chunk_nbt(&c).unwrap();
        let (name, root, consumed) = mc189_nbt::parse_root(&bytes).unwrap();
        assert_eq!(name, "");
        assert_eq!(consumed, bytes.len());
        let level = root.get("Level").expect("root must contain Level");
        assert_level_fields(level);
        assert_eq!(level, &chunk_to_nbt_tag(&c));
    }

    static NEXT_ID: AtomicU64 = AtomicU64::new(0);

    /// (temp root to remove afterwards, nested region path whose
    /// parent directories do not exist yet)
    fn temp_region_path(name: &str) -> (PathBuf, PathBuf) {
        let n = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let root = std::env::temp_dir().join(format!(
            "mc189-anvil-writer-{name}-{}-{nanos}-{n}",
            std::process::id()
        ));
        (root.clone(), root.join("region").join("r.-1.0.mca"))
    }

    fn raw_location(path: &Path, slot: usize) -> (u32, u8) {
        let data = std::fs::read(path).unwrap();
        let e = &data[slot * 4..slot * 4 + 4];
        let raw = u32::from_be_bytes([e[0], e[1], e[2], e[3]]);
        (raw >> 8, raw as u8)
    }

    /// Read back the `Level` tag stored at `slot`, verifying the
    /// sector record framing and zlib layer on the way.
    fn read_level(path: &Path, slot: usize) -> Tag {
        let data = std::fs::read(path).unwrap();
        assert!(data.len() >= HEADER_BYTES && data.len() % SECTOR_BYTES == 0);
        let (offset, count) = raw_location(path, slot);
        assert!(count > 0, "slot {slot} must be present");
        let start = offset as usize * SECTOR_BYTES;
        let len = u32::from_be_bytes([
            data[start],
            data[start + 1],
            data[start + 2],
            data[start + 3],
        ]) as usize;
        assert_eq!(data[start + 4], COMPRESSION_ZLIB);
        assert!(5 + len <= count as usize * SECTOR_BYTES);
        let mut plain = Vec::new();
        ZlibDecoder::new(&data[start + 5..start + 4 + len])
            .read_to_end(&mut plain)
            .unwrap();
        let (name, root, _) = mc189_nbt::parse_root(&plain).unwrap();
        assert_eq!(name, "");
        root.get("Level").unwrap().clone()
    }

    #[test]
    fn write_creates_parents_and_roundtrips() {
        let (root, path) = temp_region_path("create");
        let a = fixture_chunk();
        let mut b = Chunk::new(ChunkPos::new(-1, -1));
        b.set(0, 0, 0, BlockState::new(BlockId(7), 2)).unwrap();
        let mut map = BTreeMap::new();
        map.insert(a.pos, &a);
        map.insert(b.pos, &b);
        write_region_file(&path, &map).unwrap();

        let size = std::fs::metadata(&path).unwrap().len();
        assert_eq!(size % SECTOR_BYTES as u64, 0);
        assert!(size >= HEADER_BYTES as u64);
        assert_level_fields(&read_level(&path, a.pos.region_slot()));
        let b_level = read_level(&path, b.pos.region_slot());
        assert_eq!(b_level.get("xPos").and_then(|t| t.as_i32()), Some(-1));
        assert_eq!(b_level.get("zPos").and_then(|t| t.as_i32()), Some(-1));
        // Timestamp table updated for written slots.
        let data = std::fs::read(&path).unwrap();
        let slot = a.pos.region_slot();
        let ts = &data[LOCATION_TABLE_BYTES + slot * 4..LOCATION_TABLE_BYTES + slot * 4 + 4];
        let ts = i32::from_be_bytes([ts[0], ts[1], ts[2], ts[3]]);
        assert!(ts > 1_000_000_000, "timestamp {ts}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rewrite_reuses_slot_then_appends_at_free_end() {
        let (root, path) = temp_region_path("rewrite");
        let small = fixture_chunk(); // also lives at (-3, 5)
        let mut map = BTreeMap::new();
        map.insert(small.pos, &small);
        write_region_file(&path, &map).unwrap();
        let slot = small.pos.region_slot();
        let (off1, count1) = raw_location(&path, slot);
        assert_eq!(count1, 1);
        let sectors1 = (std::fs::metadata(&path).unwrap().len() / SECTOR_BYTES as u64) as u32;
        assert_eq!(off1 + count1 as u32, sectors1);

        // Same chunk again: fits its own slot -> same offset.
        write_region_file(&path, &map).unwrap();
        assert_eq!(raw_location(&path, slot), (off1, count1));

        // Incompressible 16-section chunk at the same pos: cannot fit
        // the 1-sector slot -> new extent at the free end (old EOF).
        let big = filled_chunk(small.pos);
        let mut map = BTreeMap::new();
        map.insert(big.pos, &big);
        write_region_file(&path, &map).unwrap();
        let (off2, count2) = raw_location(&path, slot);
        assert_eq!(off2, sectors1);
        assert!(count2 > count1);
        let level = read_level(&path, slot);
        let n_sections = level
            .get("Sections")
            .and_then(|t| t.as_list())
            .unwrap()
            .len();
        assert_eq!(n_sections, 16);
        let sectors2 = (std::fs::metadata(&path).unwrap().len() / SECTOR_BYTES as u64) as u32;
        assert_eq!(off2 + count2 as u32, sectors2);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn empty_map_creates_header_only_file() {
        let (root, path) = temp_region_path("empty");
        let map: BTreeMap<ChunkPos, &Chunk> = BTreeMap::new();
        write_region_file(&path, &map).unwrap();
        let data = std::fs::read(&path).unwrap();
        assert_eq!(data.len(), HEADER_BYTES);
        assert!(data.iter().all(|&b| b == 0));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn mismatched_map_key_is_rejected() {
        let (root, path) = temp_region_path("mismatch");
        let c = fixture_chunk();
        let mut map = BTreeMap::new();
        map.insert(ChunkPos::new(0, 0), &c);
        assert!(write_region_file(&path, &map).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn tile_entity_chest_roundtrip_through_region_bytes() {
        let (root, path) = temp_region_path("tile-entities");
        // Fixture chunk is (-3, 5): x -48..-33, z 80..95.
        let p = BlockPos::new(-47, 64, 81);
        let chest = Tag::Compound(vec![
            ("x".into(), Tag::Int(p.x)),
            ("y".into(), Tag::Int(p.y)),
            ("z".into(), Tag::Int(p.z)),
            ("id".into(), Tag::Str("Chest".into())),
            (
                "Items".into(),
                Tag::List {
                    elem_type: 10,
                    items: vec![
                        Tag::Compound(vec![
                            ("Slot".into(), Tag::Byte(0)),
                            ("id".into(), Tag::Short(260)),
                            ("Count".into(), Tag::Byte(3)),
                            ("Damage".into(), Tag::Short(0)),
                        ]),
                        Tag::Compound(vec![
                            ("Slot".into(), Tag::Byte(13)),
                            ("id".into(), Tag::Short(403)),
                            ("Count".into(), Tag::Byte(1)),
                            ("Damage".into(), Tag::Short(0)),
                            (
                                "tag".into(),
                                Tag::Compound(vec![(
                                    "display".into(),
                                    Tag::Compound(vec![(
                                        "Name".into(),
                                        Tag::Str("Excalibur".into()),
                                    )]),
                                )]),
                            ),
                        ]),
                    ],
                },
            ),
        ]);
        let mut c = fixture_chunk();
        assert_eq!(c.set_tile_entity(p, chest.clone()), None);
        let bytes_before = serialize_chunk_nbt(&c).unwrap();

        let mut map = BTreeMap::new();
        map.insert(c.pos, &c);
        write_region_file(&path, &map).unwrap();

        let chunks = crate::reader::read_region_file(&path).unwrap();
        let loaded = &chunks[&c.pos];
        assert_eq!(loaded.tile_entity_count(), 1);
        assert_eq!(loaded.tile_entity(p), Some(&chest));
        // Re-serializing the loaded chunk reproduces the exact bytes
        // (section expansions, key order and TE compounds included).
        assert_eq!(serialize_chunk_nbt(loaded).unwrap(), bytes_before);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn tile_entities_absent_when_store_empty() {
        // A chunk with no block entities serializes without the key,
        // exactly as before the tile-entity store existed.
        let level = chunk_to_nbt_tag(&fixture_chunk());
        assert!(level.get("TileEntities").is_none());
    }

    fn sample_level_data() -> LevelData {
        let mut ld = LevelData::fresh(-42, 1, "My World", 1_700_000_000_000, (8, 72, 8));
        ld.time = 777;
        ld.player = Some(Tag::Compound(vec![
            ("Health".into(), Tag::Short(20)),
            ("LevelName".into(), Tag::Str("stale extra must lose".into())),
        ]));
        ld.extra_root = vec![
            (
                "FML".into(),
                Tag::Compound(vec![(
                    "ModList".into(),
                    Tag::List {
                        elem_type: 8,
                        items: vec![Tag::Str("minecraft".into())],
                    },
                )]),
            ),
            ("FutureRootKey".into(), Tag::Str("preserve".into())),
        ];
        ld.data_extra.push((
            "CustomModData".into(),
            Tag::Compound(vec![("k".into(), Tag::Str("v".into()))]),
        ));
        ld
    }

    #[test]
    fn level_dat_write_read_roundtrip() {
        let (root, _) = temp_region_path("leveldat");
        let dir = root.join("world");
        let ld = sample_level_data();
        let path = dir.join("level.dat");
        write_level_dat(&path, &ld).unwrap();
        // Gzip magic on disk, no leftover temp sibling.
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[..2], &[0x1f, 0x8b]);
        assert!(!dir.join("level.dat.tmp").exists());
        let back = crate::read_level_dat(&path).unwrap();
        assert_eq!(back, ld);
        // Rewrite (modified LastPlayed) replaces cleanly.
        let mut ld2 = ld.clone();
        ld2.last_played = 1_800_000_000_000;
        write_level_dat(&path, &ld2).unwrap();
        assert_eq!(crate::read_level_dat(&path).unwrap(), ld2);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn level_dat_fresh_defaults() {
        let ld = LevelData::fresh(99, 0, "New World", 123, (8, 72, 8));
        assert_eq!(ld.seed, 99);
        assert_eq!(ld.game_type, 0);
        assert_eq!(ld.level_name, "New World");
        assert_eq!(ld.last_played, 123);
        assert_eq!(ld.day_time, 6000);
        assert_eq!(ld.difficulty, 2);
        assert_eq!(ld.generator_name, "default");
        assert_eq!(ld.version, 19133);
        assert_eq!(ld.game_rules["keepInventory"], "false");
        let tag = level_data_to_nbt_tag(&ld);
        let data = tag.get("Data").expect("Data compound");
        assert_eq!(
            data.get("LevelName").and_then(|t| t.as_str()),
            Some("New World")
        );
        assert_eq!(data.get("LastPlayed").and_then(|t| t.as_i64()), Some(123));
        assert!(data.get("Player").is_none());
    }
}
