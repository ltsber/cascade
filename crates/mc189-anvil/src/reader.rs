//! Anvil / `level.dat` reading.
//!
//! Region files (`.mca`): bytes 0..4096 are the location table
//! (1024 × `offset_be24 | sector_count_u8`), bytes 4096..8192 the
//! timestamps (ignored on read). A present chunk lives at sector
//! `offset`: `length_i32_be | compression_u8 | payload`, where
//! `length` counts the compression byte plus the payload (so the
//! payload is `length - 1` bytes starting 5 bytes into the record),
//! zero-padded to whole 4 KiB sectors. Compression 2 = zlib,
//! 1 = gzip; 0 and 3 are rejected as corrupt (per crate contract).
//! Decompressed data is capped at 16 MiB per chunk (read through a
//! `take(cap + 1)` so a zip-bomb stream never allocates past the cap).
//!
//! Chunk NBT: root name `""`, root compound containing `Level`.
//! `xPos`/`zPos` (integral numeric) must agree with the slot's local
//! coordinates and, when the filename parses as `r.<x>.<z>.mca`, with
//! the region coordinates in the filename. Sections are stored
//! sparsely by their `Y` byte (0..=15); absent sections stay `None`.
//! `Blocks` (4096), `Data`/`BlockLight`/`SkyLight` (2048 nibbles
//! each) are copied verbatim — nibble packing is NOT flipped (even
//! index = low nibble; see crate docs). A present section `Add`
//! array must be all-zero nibbles, otherwise the block ids exceed
//! what `Section`'s `u8` ids can represent and the chunk is corrupt.
//! Other unknown keys inside a section compound are ignored:
//! `Section` has nowhere to preserve them (unlike unknown `Level`
//! keys, which ride in `Chunk::extra_nbt`).
//! `HeightMap` `IntArray[256]` values must fit `u16` (`0..=65535`);
//! out-of-range values are corrupt (never clamped — a clamped height
//! would silently fabricate terrain). Missing optional fields take
//! Java-like defaults (`V` = 1, populated flags false, times 0,
//! zero arrays), mirroring `NBTTagCompound` getters. Chunk numeric
//! fields accept any integral NBT numeric tag (Byte/Short/Int/Long)
//! with range checks, again mirroring the Java getters — real
//! 1.8.9 saves store `V` as a Byte, not an Int (verified against
//! the Flatpak saves by the ignored differential test). Non-numeric
//! tags for numeric fields are corrupt. (`level.dat` `Data` fields
//! below are stricter: exact tag types as written by 1.8.9.)
//!
//! `level.dat`: gzip NBT (raw accepted via magic sniffing — see
//! [`read_nbt_file_auto`], which also covers the raw
//! `forcedchunks.dat` exception) with root `{FML, Forge, Data}`.
//! Typed `Data` fields are extracted with exact tag types when
//! present (missing → Java-like zero/empty defaults, `Player` →
//! `None`); unknown root keys go to `LevelData::extra_root` and
//! unknown `Data` keys to `LevelData::data_extra`, verbatim and in
//! file order.

use crate::AnvilError;
use flate2::read::{GzDecoder, ZlibDecoder};
use mc189_core::{BlockPos, ChunkPos};
use mc189_nbt::Tag;
use mc189_world::{Chunk, Section};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;

const SECTOR_BYTES: usize = 4096;
const NUM_SLOTS: usize = 1024;
const HEADER_BYTES: usize = 2 * SECTOR_BYTES;
/// Per-chunk decompressed size cap (zip-bomb / corrupt-save guard).
const MAX_DECOMPRESSED: usize = 16 * 1024 * 1024;
const COMPRESSION_GZIP: u8 = 1;
const COMPRESSION_ZLIB: u8 = 2;

/// `level.dat` `Data` fields extracted into typed [`LevelData`]
/// fields; every other `Data` key is preserved in `data_extra`.
const DATA_TYPED_KEYS: [&str; 16] = [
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

/// Keys consumed from a chunk `Level` compound into typed `Chunk`
/// fields; every other `Level` key goes to `Chunk::extra_nbt`
/// (mirrors the writer's core-key list).
const LEVEL_TYPED_KEYS: [&str; 11] = [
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

fn corrupt(msg: String) -> AnvilError {
    AnvilError::Corrupt(msg)
}

/// Decompress `reader` fully, rejecting anything over
/// [`MAX_DECOMPRESSED`] bytes. Decoder I/O errors here are format
/// errors in the compressed bytes, hence `Corrupt` (the payloads
/// decompressed from are in-memory slices, never real files).
fn decompress_capped<R: Read>(reader: R, context: &str) -> Result<Vec<u8>, AnvilError> {
    let mut out = Vec::new();
    reader
        .take(MAX_DECOMPRESSED as u64 + 1)
        .read_to_end(&mut out)
        .map_err(|e| corrupt(format!("{context}: decompression failed: {e}")))?;
    if out.len() > MAX_DECOMPRESSED {
        return Err(corrupt(format!(
            "{context}: decompressed size {} exceeds the {MAX_DECOMPRESSED}-byte cap",
            out.len()
        )));
    }
    Ok(out)
}

/// Read an NBT file whose compression is auto-detected from the
/// gzip magic (`1f 8b`): gzip files are decompressed (16 MiB cap),
/// anything else is parsed as raw NBT. This covers `level.dat`
/// (gzip) and the `forcedchunks.dat` raw-uncompressed exception.
///
/// Returns `(root_name, root_tag)` exactly as parsed; callers
/// validate the root name/shape for their format.
pub fn read_nbt_file_auto(path: &Path) -> Result<(String, Tag), AnvilError> {
    let data = std::fs::read(path)?;
    let plain = if data.starts_with(&[0x1f, 0x8b]) {
        decompress_capped(
            GzDecoder::new(&data[..]),
            &format!("gzip NBT file {}", path.display()),
        )?
    } else {
        data
    };
    let (name, tag, _consumed) = mc189_nbt::parse_root(&plain)?;
    Ok((name, tag))
}

/// Region coordinates from a `r.<x>.<z>.mca` (or `.mcr`) filename.
fn region_coords_from_path(path: &Path) -> Option<(i32, i32)> {
    let name = path.file_name()?.to_str()?;
    let stem = name.strip_prefix("r.")?;
    let stem = stem
        .strip_suffix(".mca")
        .or_else(|| stem.strip_suffix(".mcr"))?;
    let (x, z) = stem.split_once('.')?;
    Some((x.parse().ok()?, z.parse().ok()?))
}

/// Read every chunk from a `.mca` region file, keyed by chunk
/// position. Empty slots are skipped; a file with only the two
/// header sectors yields an empty map. See module docs for the
/// exact validation/corruption rules. The whole region file is
/// read into memory first (real region files are a few MiB;
/// per-chunk decompression stays capped at 16 MiB).
pub fn read_region_file(path: &Path) -> Result<BTreeMap<ChunkPos, Chunk>, AnvilError> {
    let data = std::fs::read(path)?;
    if data.len() < HEADER_BYTES || data.len() % SECTOR_BYTES != 0 {
        return Err(corrupt(format!(
            "region file {} has size {}, not a whole number of \
             {SECTOR_BYTES}-byte sectors (at least {HEADER_BYTES})",
            path.display(),
            data.len()
        )));
    }
    let file_sectors = (data.len() / SECTOR_BYTES) as u32;
    let region_coords = region_coords_from_path(path);
    let mut chunks = BTreeMap::new();

    for slot in 0..NUM_SLOTS {
        let at = slot * 4;
        let raw = u32::from_be_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]);
        let offset = raw >> 8;
        let count = raw as u8;
        if offset == 0 && count == 0 {
            continue; // absent slot
        }
        let bad_entry = || {
            corrupt(format!(
                "invalid location entry for slot {slot} in {}: \
                 offset={offset}, count={count}, file_sectors={file_sectors}",
                path.display()
            ))
        };
        if offset < 2 || count == 0 || offset + count as u32 > file_sectors {
            return Err(bad_entry());
        }
        let start = offset as usize * SECTOR_BYTES;
        let extent_end = start + count as usize * SECTOR_BYTES;
        // Extent verified inside the file above, so the length field
        // and compression byte are in-bounds; checked arithmetic
        // keeps the record-end computation panic-free regardless.
        let length_i32 = i32::from_be_bytes([
            data[start],
            data[start + 1],
            data[start + 2],
            data[start + 3],
        ]);
        if length_i32 < 1 {
            return Err(corrupt(format!(
                "chunk at slot {slot} in {} has invalid record length {length_i32}",
                path.display()
            )));
        }
        let length = length_i32 as usize; // compression byte + payload
        let record_end = start
            .checked_add(4)
            .and_then(|s| s.checked_add(length))
            .filter(|&end| end <= extent_end);
        let Some(record_end) = record_end else {
            return Err(corrupt(format!(
                "chunk at slot {slot} in {}: record length {length} \
                 exceeds its {count}-sector extent",
                path.display()
            )));
        };
        let compression = data[start + 4];
        let payload = &data[start + 5..record_end];
        let context = format!("chunk at slot {slot} in {}", path.display());
        let plain = match compression {
            COMPRESSION_ZLIB => decompress_capped(ZlibDecoder::new(payload), &context)?,
            COMPRESSION_GZIP => decompress_capped(GzDecoder::new(payload), &context)?,
            other => {
                return Err(corrupt(format!(
                    "{context}: unsupported compression byte {other} \
                     (expected 1=gzip or 2=zlib)"
                )))
            }
        };
        let chunk = parse_chunk_nbt(&plain, slot, region_coords, &context)?;
        if chunks.insert(chunk.pos, chunk).is_some() {
            return Err(corrupt(format!(
                "{context}: duplicate chunk position {}",
                // `chunk` was moved by insert on the success path;
                // recompute from the slot for the message.
                format_chunk_pos(slot, region_coords)
            )));
        }
    }
    Ok(chunks)
}

/// Like [`read_region_file`], but recovers per-chunk (and per-slot)
/// errors instead of failing the whole region file. Valid chunks are
/// returned in the map; each unreadable slot/region error is appended
/// to the `errors` vector as `(slot, message)`. Whole-file failures
/// (bad size, unreadable file) still return [`Err`].
#[allow(clippy::type_complexity)]
pub fn read_region_file_recovering(
    path: &Path,
) -> Result<(BTreeMap<ChunkPos, Chunk>, Vec<(u8, String)>), AnvilError> {
    let data = std::fs::read(path)?;
    if data.len() < HEADER_BYTES || data.len() % SECTOR_BYTES != 0 {
        return Err(corrupt(format!(
            "region file {} has size {}, not a whole number of \
             {SECTOR_BYTES}-byte sectors (at least {HEADER_BYTES})",
            path.display(),
            data.len()
        )));
    }
    let file_sectors = (data.len() / SECTOR_BYTES) as u32;
    let region_coords = region_coords_from_path(path);
    let mut chunks = BTreeMap::new();
    let mut errors: Vec<(u8, String)> = Vec::new();

    for slot in 0..NUM_SLOTS {
        let at = slot * 4;
        let raw = u32::from_be_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]);
        let offset = raw >> 8;
        let count = raw as u8;
        if offset == 0 && count == 0 {
            continue; // absent slot
        }
        let bad_entry = || {
            format!(
                "invalid location entry for slot {slot}: \
                 offset={offset}, count={count}, file_sectors={file_sectors}"
            )
        };
        if offset < 2 || count == 0 || offset + count as u32 > file_sectors {
            errors.push((slot as u8, bad_entry()));
            continue;
        }
        let start = offset as usize * SECTOR_BYTES;
        let extent_end = start + count as usize * SECTOR_BYTES;
        let length_i32 = i32::from_be_bytes([
            data[start],
            data[start + 1],
            data[start + 2],
            data[start + 3],
        ]);
        if length_i32 < 1 {
            errors.push((
                slot as u8,
                format!(
                    "chunk at slot {slot} in {} has invalid record length {length_i32}",
                    path.display()
                ),
            ));
            continue;
        }
        let length = length_i32 as usize;
        let record_end = match start
            .checked_add(4)
            .and_then(|s| s.checked_add(length))
            .filter(|&end| end <= extent_end)
        {
            Some(end) => end,
            None => {
                errors.push((
                    slot as u8,
                    format!(
                        "chunk at slot {slot} in {}: record length {length} \
                         exceeds its {count}-sector extent",
                        path.display()
                    ),
                ));
                continue;
            }
        };
        let compression = data[start + 4];
        let payload = &data[start + 5..record_end];
        let context = format!("chunk at slot {slot} in {}", path.display());
        let plain = match compression {
            COMPRESSION_ZLIB => match decompress_capped(ZlibDecoder::new(payload), &context) {
                Ok(p) => p,
                Err(e) => {
                    errors.push((slot as u8, format!("{context}: {e}")));
                    continue;
                }
            },
            COMPRESSION_GZIP => match decompress_capped(GzDecoder::new(payload), &context) {
                Ok(p) => p,
                Err(e) => {
                    errors.push((slot as u8, format!("{context}: {e}")));
                    continue;
                }
            },
            other => {
                errors.push((
                    slot as u8,
                    format!(
                        "{context}: unsupported compression byte {other} \
                         (expected 1=gzip or 2=zlib)"
                    ),
                ));
                continue;
            }
        };
        match parse_chunk_nbt(&plain, slot, region_coords, &context) {
            Ok(chunk) => {
                if chunks.insert(chunk.pos, chunk).is_some() {
                    errors.push((
                        slot as u8,
                        format!(
                            "{context}: duplicate chunk position {}",
                            format_chunk_pos(slot, region_coords)
                        ),
                    ));
                }
            }
            Err(e) => {
                errors.push((slot as u8, format!("{context}: {e}")));
            }
        }
    }
    Ok((chunks, errors))
}

fn format_chunk_pos(slot: usize, region_coords: Option<(i32, i32)>) -> String {
    match region_coords {
        Some((rx, rz)) => format!(
            "({}, {})",
            rx * 32 + (slot % 32) as i32,
            rz * 32 + (slot / 32) as i32
        ),
        None => format!("slot {slot}"),
    }
}

// ---------------------------------------------------------------------
// Chunk NBT -> mc189_world::Chunk
// ---------------------------------------------------------------------

fn entry<'a>(entries: &'a [(String, Tag)], key: &str) -> Option<&'a Tag> {
    entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn exact_int(
    entries: &[(String, Tag)],
    key: &str,
    context: &str,
) -> Result<Option<i32>, AnvilError> {
    match entry(entries, key) {
        None => Ok(None),
        Some(Tag::Int(v)) => Ok(Some(*v)),
        Some(other) => Err(corrupt(format!(
            "{context}: key \"{key}\" must be Int (tag {}), got {}",
            Tag::Int(0).type_id(),
            other.type_id()
        ))),
    }
}

fn exact_long(
    entries: &[(String, Tag)],
    key: &str,
    context: &str,
) -> Result<Option<i64>, AnvilError> {
    match entry(entries, key) {
        None => Ok(None),
        Some(Tag::Long(v)) => Ok(Some(*v)),
        Some(other) => Err(corrupt(format!(
            "{context}: key \"{key}\" must be Long (tag {}), got {}",
            Tag::Long(0).type_id(),
            other.type_id()
        ))),
    }
}

fn exact_byte(
    entries: &[(String, Tag)],
    key: &str,
    context: &str,
) -> Result<Option<i8>, AnvilError> {
    match entry(entries, key) {
        None => Ok(None),
        Some(Tag::Byte(v)) => Ok(Some(*v)),
        Some(other) => Err(corrupt(format!(
            "{context}: key \"{key}\" must be Byte (tag {}), got {}",
            Tag::Byte(0).type_id(),
            other.type_id()
        ))),
    }
}

/// Chunk-field numeric getter with Java `NBTTagCompound`
/// semantics: any integral numeric tag (Byte/Short/Int/Long) is
/// accepted; non-numeric tags are corrupt. Used for chunk `Level`
/// fields only — `level.dat` fields keep the strict exact-type
/// getters above (real 1.8.9 chunk `V` is a Byte, see module docs).
fn numeric_i64(
    entries: &[(String, Tag)],
    key: &str,
    context: &str,
) -> Result<Option<i64>, AnvilError> {
    match entry(entries, key) {
        None => Ok(None),
        Some(tag) => tag.as_i64().map(Some).ok_or_else(|| {
            corrupt(format!(
                "{context}: key \"{key}\" must be an integral numeric tag \
                 (Byte/Short/Int/Long), got tag {}",
                tag.type_id()
            ))
        }),
    }
}

fn numeric_i32(
    entries: &[(String, Tag)],
    key: &str,
    context: &str,
) -> Result<Option<i32>, AnvilError> {
    match numeric_i64(entries, key, context)? {
        None => Ok(None),
        Some(v) => i32::try_from(v).map(Some).map_err(|_| {
            corrupt(format!(
                "{context}: key \"{key}\" value {v} outside i32 range"
            ))
        }),
    }
}

fn numeric_byte(
    entries: &[(String, Tag)],
    key: &str,
    context: &str,
) -> Result<Option<i8>, AnvilError> {
    match numeric_i64(entries, key, context)? {
        None => Ok(None),
        Some(v) => i8::try_from(v).map(Some).map_err(|_| {
            corrupt(format!(
                "{context}: key \"{key}\" value {v} outside i8 range"
            ))
        }),
    }
}

fn exact_str(
    entries: &[(String, Tag)],
    key: &str,
    context: &str,
) -> Result<Option<String>, AnvilError> {
    match entry(entries, key) {
        None => Ok(None),
        Some(Tag::Str(s)) => Ok(Some(s.clone())),
        Some(other) => Err(corrupt(format!(
            "{context}: key \"{key}\" must be String (tag {}), got {}",
            Tag::Str(String::new()).type_id(),
            other.type_id()
        ))),
    }
}

/// `ByteArray` of exactly `len` bytes → boxed `u8` array with the
/// raw bits preserved (signed i8 values re-interpreted as bytes).
fn byte_array_box<const N: usize>(
    tag: &Tag,
    context: &str,
    key: &str,
) -> Result<Box<[u8; N]>, AnvilError> {
    match tag {
        Tag::ByteArray(v) if v.len() == N => {
            let mut arr = Box::new([0u8; N]);
            for (dst, &src) in arr.iter_mut().zip(v.iter()) {
                *dst = src as u8;
            }
            Ok(arr)
        }
        Tag::ByteArray(v) => Err(corrupt(format!(
            "{context}: key \"{key}\" must have {N} bytes, got {}",
            v.len()
        ))),
        other => Err(corrupt(format!(
            "{context}: key \"{key}\" must be ByteArray (tag {}), got {}",
            Tag::ByteArray(Vec::new()).type_id(),
            other.type_id()
        ))),
    }
}

/// Optional nibble array (`Data`/`BlockLight`/`SkyLight`): absent
/// means all-zero (Java sections default missing arrays to empty).
fn optional_nibbles(
    entries: &[(String, Tag)],
    key: &str,
    context: &str,
) -> Result<Box<[u8; 2048]>, AnvilError> {
    match entry(entries, key) {
        None => Ok(Box::new([0u8; 2048])),
        Some(tag) => byte_array_box(tag, context, key),
    }
}

fn parse_chunk_nbt(
    plain: &[u8],
    slot: usize,
    region_coords: Option<(i32, i32)>,
    context: &str,
) -> Result<Chunk, AnvilError> {
    let (root_name, root, _consumed) = mc189_nbt::parse_root(plain)?;
    if !root_name.is_empty() {
        return Err(corrupt(format!(
            "{context}: chunk NBT root name must be \"\", got {root_name:?}"
        )));
    }
    let level_tag = root.get("Level").ok_or_else(|| {
        corrupt(format!(
            "{context}: chunk NBT root compound has no \"Level\" key"
        ))
    })?;
    let level = level_tag.as_compound().ok_or_else(|| {
        corrupt(format!(
            "{context}: \"Level\" must be a Compound (tag {}), got {}",
            Tag::Compound(Vec::new()).type_id(),
            level_tag.type_id()
        ))
    })?;

    let x_pos = numeric_i32(level, "xPos", context)?
        .ok_or_else(|| corrupt(format!("{context}: \"Level\" is missing \"xPos\"")))?;
    let z_pos = numeric_i32(level, "zPos", context)?
        .ok_or_else(|| corrupt(format!("{context}: \"Level\" is missing \"zPos\"")))?;
    let local_x = (slot % 32) as i32;
    let local_z = (slot / 32) as i32;
    if (x_pos & 31) != local_x || (z_pos & 31) != local_z {
        return Err(corrupt(format!(
            "{context}: xPos/zPos ({x_pos}, {z_pos}) disagree with slot {slot} \
             local coords ({local_x}, {local_z})"
        )));
    }
    if let Some((rx, rz)) = region_coords {
        if (x_pos >> 5) != rx || (z_pos >> 5) != rz {
            return Err(corrupt(format!(
                "{context}: xPos/zPos ({x_pos}, {z_pos}) disagree with \
                 region filename r.{rx}.{rz}.mca"
            )));
        }
    }
    let pos = ChunkPos::new(x_pos, z_pos);
    let pos_context = format!("{context} chunk ({x_pos}, {z_pos})");

    let version_raw = numeric_i32(level, "V", &pos_context)?.unwrap_or(1);
    let version = u8::try_from(version_raw).map_err(|_| {
        corrupt(format!(
            "{pos_context}: \"V\" value {version_raw} does not fit in u8"
        ))
    })?;

    let mut chunk = Chunk::new(pos);
    chunk.version = version;
    chunk.terrain_populated =
        numeric_byte(level, "TerrainPopulated", &pos_context)?.is_some_and(|b| b != 0);
    chunk.light_populated =
        numeric_byte(level, "LightPopulated", &pos_context)?.is_some_and(|b| b != 0);
    chunk.last_update = numeric_i64(level, "LastUpdate", &pos_context)?.unwrap_or(0);
    chunk.inhabited_time = numeric_i64(level, "InhabitedTime", &pos_context)?.unwrap_or(0);

    if let Some(tag) = entry(level, "HeightMap") {
        match tag {
            Tag::IntArray(values) if values.len() == 256 => {
                for (dst, &v) in chunk.heightmap.iter_mut().zip(values.iter()) {
                    *dst = u16::try_from(v).map_err(|_| {
                        corrupt(format!(
                            "{pos_context}: HeightMap value {v} outside 0..=65535"
                        ))
                    })?;
                }
            }
            Tag::IntArray(values) => {
                return Err(corrupt(format!(
                    "{pos_context}: HeightMap must have 256 entries, got {}",
                    values.len()
                )))
            }
            other => {
                return Err(corrupt(format!(
                    "{pos_context}: \"HeightMap\" must be IntArray (tag {}), got {}",
                    Tag::IntArray(Vec::new()).type_id(),
                    other.type_id()
                )))
            }
        }
    }

    if let Some(tag) = entry(level, "Biomes") {
        match tag {
            Tag::ByteArray(values) if values.len() == 256 => {
                chunk.biomes.copy_from_slice(values);
            }
            Tag::ByteArray(values) => {
                return Err(corrupt(format!(
                    "{pos_context}: Biomes must have 256 bytes, got {}",
                    values.len()
                )))
            }
            other => {
                return Err(corrupt(format!(
                    "{pos_context}: \"Biomes\" must be ByteArray (tag {}), got {}",
                    Tag::ByteArray(Vec::new()).type_id(),
                    other.type_id()
                )))
            }
        }
    }

    if let Some(tag) = entry(level, "Sections") {
        let sections = tag.as_list().ok_or_else(|| {
            corrupt(format!(
                "{pos_context}: \"Sections\" must be a List (tag {}), got {}",
                Tag::List {
                    elem_type: 10,
                    items: Vec::new()
                }
                .type_id(),
                tag.type_id()
            ))
        })?;
        for item in sections {
            let section = parse_section(item, &pos_context)?;
            let y = section.y as usize;
            if chunk.sections[y].is_some() {
                return Err(corrupt(format!("{pos_context}: duplicate section Y={y}")));
            }
            chunk.sections[y] = Some(Box::new(section));
        }
    }

    // Block entities: `Level.TileEntities` is a list of compounds,
    // each carrying integral `x`/`y`/`z` (world position, checked to
    // lie inside this chunk) plus `id` and type fields. Compounds are
    // stored verbatim in the chunk's tile-entity store — this layer
    // validates the addressing fields only.
    if let Some(tag) = entry(level, "TileEntities") {
        let items = tag.as_list().ok_or_else(|| {
            corrupt(format!(
                "{pos_context}: \"TileEntities\" must be a List (tag {}), got {}",
                Tag::List {
                    elem_type: 10,
                    items: Vec::new()
                }
                .type_id(),
                tag.type_id()
            ))
        })?;
        for item in items {
            let entries = item.as_compound().ok_or_else(|| {
                corrupt(format!(
                    "{pos_context}: each TileEntities entry must be a Compound \
                     (tag {}), got {}",
                    Tag::Compound(Vec::new()).type_id(),
                    item.type_id()
                ))
            })?;
            let te_context = format!("{pos_context} TileEntities entry");
            let coord = |key: &str| -> Result<i32, AnvilError> {
                numeric_i32(entries, key, &te_context)?
                    .ok_or_else(|| corrupt(format!("{te_context}: missing \"{key}\"")))
            };
            let (x, y, z) = (coord("x")?, coord("y")?, coord("z")?);
            if !(0..256).contains(&y) {
                return Err(corrupt(format!(
                    "{te_context}: \"y\" value {y} outside 0..256"
                )));
            }
            let te_pos = BlockPos::new(x, y, z);
            if te_pos.chunk_pos() != pos {
                return Err(corrupt(format!(
                    "{te_context}: position ({x}, {y}, {z}) is outside \
                     chunk ({}, {})",
                    pos.x, pos.z
                )));
            }
            if chunk.set_tile_entity(te_pos, item.clone()).is_some() {
                return Err(corrupt(format!(
                    "{te_context}: duplicate block entity at ({x}, {y}, {z})"
                )));
            }
        }
    }

    // Unknown Level keys preserved verbatim, in file order.
    chunk.extra_nbt = level
        .iter()
        .filter(|(k, _)| !LEVEL_TYPED_KEYS.contains(&k.as_str()))
        .cloned()
        .collect();

    Ok(chunk)
}

fn parse_section(item: &Tag, pos_context: &str) -> Result<Section, AnvilError> {
    let entries = item.as_compound().ok_or_else(|| {
        corrupt(format!(
            "{pos_context}: each Sections entry must be a Compound (tag {}), got {}",
            Tag::Compound(Vec::new()).type_id(),
            item.type_id()
        ))
    })?;
    let ctx = |y: i8| format!("{pos_context} section Y={y}");
    let y_raw = numeric_byte(entries, "Y", pos_context)?
        .ok_or_else(|| corrupt(format!("{pos_context}: section is missing \"Y\"")))?;
    if !(0..=15).contains(&y_raw) {
        return Err(corrupt(format!(
            "{pos_context}: section Y={y_raw} outside 0..=15"
        )));
    }
    let context = ctx(y_raw);

    // Extended block ids (`Add` nibbles): only an all-zero array is
    // representable in Section's u8 ids; anything else is corrupt
    // rather than silently truncated.
    if let Some(tag) = entry(entries, "Add") {
        let add = byte_array_box::<2048>(tag, &context, "Add")?;
        if add.iter().any(|&b| b != 0) {
            return Err(corrupt(format!(
                "{context}: non-zero \"Add\" nibbles (block ids > 255) \
                 are not representable"
            )));
        }
    }

    let blocks_tag = entry(entries, "Blocks")
        .ok_or_else(|| corrupt(format!("{context}: section is missing \"Blocks\"")))?;
    let blocks = byte_array_box(blocks_tag, &context, "Blocks")?;
    let data = optional_nibbles(entries, "Data", &context)?;
    let block_light = optional_nibbles(entries, "BlockLight", &context)?;
    let sky_light = optional_nibbles(entries, "SkyLight", &context)?;
    Ok(Section::from_anvil_arrays(
        y_raw as u8,
        &blocks,
        &data,
        &block_light,
        &sky_light,
    ))
}

// ---------------------------------------------------------------------
// level.dat -> LevelData
// ---------------------------------------------------------------------

/// Typed view of a 1.8.9 `level.dat` (root `""` compound
/// `{FML, Forge, Data}`). Fields missing from `Data` take
/// Java-like defaults (0 / empty / `None`); fields present with a
/// wrong NBT tag type are corrupt (see [`read_level_dat`]).
#[derive(Debug, Clone, PartialEq)]
pub struct LevelData {
    /// `Data.RandomSeed` (Long).
    pub seed: i64,
    /// `Data.SpawnX/Y/Z` (Int each).
    pub spawn: (i32, i32, i32),
    /// `Data.Time` (Long).
    pub time: i64,
    /// `Data.DayTime` (Long).
    pub day_time: i64,
    /// `Data.GameType` (Int; 0 survival, 1 creative, …).
    pub game_type: i32,
    /// `Data.Difficulty` (Byte).
    pub difficulty: i8,
    /// `Data.generatorName` (String).
    pub generator_name: String,
    /// `Data.generatorVersion` (Int).
    pub generator_version: i32,
    /// `Data.generatorOptions` (String).
    pub generator_options: String,
    /// `Data.Version` (Int; 19133 in 1.8.9).
    pub version: i32,
    /// `Data.LevelName` (String; empty when absent).
    pub level_name: String,
    /// `Data.LastPlayed` (Long milliseconds since epoch; 0 when absent).
    pub last_played: i64,
    /// `Data.Player` compound, cloned opaquely when present.
    pub player: Option<Tag>,
    /// `Data.GameRules` string→string map.
    pub game_rules: BTreeMap<String, String>,
    /// Root keys other than `Data` (`FML`, `Forge`, any future
    /// siblings), verbatim and in file order.
    pub extra_root: Vec<(String, Tag)>,
    /// `Data` keys not extracted into typed fields (e.g.
    /// `allowCommands`, mod data), verbatim and in file order.
    pub data_extra: Vec<(String, Tag)>,
}

/// Read a `level.dat` file (gzip or raw — see
/// [`read_nbt_file_auto`]) into [`LevelData`]. The root must be
/// named `""` and contain a `Data` compound; typed `Data` fields
/// present with the wrong NBT tag type are corrupt.
pub fn read_level_dat(path: &Path) -> Result<LevelData, AnvilError> {
    let (root_name, root) = read_nbt_file_auto(path)?;
    let context = format!("level.dat {}", path.display());
    if !root_name.is_empty() {
        return Err(corrupt(format!(
            "{context}: root name must be \"\", got {root_name:?}"
        )));
    }
    let root_entries = root.as_compound().ok_or_else(|| {
        corrupt(format!(
            "{context}: root must be a Compound (tag {}), got {}",
            Tag::Compound(Vec::new()).type_id(),
            root.type_id()
        ))
    })?;
    let data_tag = entry(root_entries, "Data")
        .ok_or_else(|| corrupt(format!("{context}: root compound has no \"Data\" key")))?;
    let data = data_tag.as_compound().ok_or_else(|| {
        corrupt(format!(
            "{context}: \"Data\" must be a Compound (tag {}), got {}",
            Tag::Compound(Vec::new()).type_id(),
            data_tag.type_id()
        ))
    })?;

    let player = match entry(data, "Player") {
        None => None,
        Some(tag @ Tag::Compound(_)) => Some(tag.clone()),
        Some(other) => {
            return Err(corrupt(format!(
                "{context}: \"Player\" must be a Compound (tag {}), got {}",
                Tag::Compound(Vec::new()).type_id(),
                other.type_id()
            )))
        }
    };

    let mut game_rules = BTreeMap::new();
    if let Some(tag) = entry(data, "GameRules") {
        let rules = tag.as_compound().ok_or_else(|| {
            corrupt(format!(
                "{context}: \"GameRules\" must be a Compound (tag {}), got {}",
                Tag::Compound(Vec::new()).type_id(),
                tag.type_id()
            ))
        })?;
        for (key, value) in rules {
            match value {
                Tag::Str(s) => {
                    game_rules.insert(key.clone(), s.clone());
                }
                other => {
                    return Err(corrupt(format!(
                        "{context}: GameRules entry \"{key}\" must be String \
                         (tag {}), got {}",
                        Tag::Str(String::new()).type_id(),
                        other.type_id()
                    )))
                }
            }
        }
    }

    Ok(LevelData {
        seed: exact_long(data, "RandomSeed", &context)?.unwrap_or(0),
        spawn: (
            exact_int(data, "SpawnX", &context)?.unwrap_or(0),
            exact_int(data, "SpawnY", &context)?.unwrap_or(0),
            exact_int(data, "SpawnZ", &context)?.unwrap_or(0),
        ),
        time: exact_long(data, "Time", &context)?.unwrap_or(0),
        day_time: exact_long(data, "DayTime", &context)?.unwrap_or(0),
        game_type: exact_int(data, "GameType", &context)?.unwrap_or(0),
        difficulty: exact_byte(data, "Difficulty", &context)?.unwrap_or(0),
        generator_name: exact_str(data, "generatorName", &context)?.unwrap_or_default(),
        generator_version: exact_int(data, "generatorVersion", &context)?.unwrap_or(0),
        generator_options: exact_str(data, "generatorOptions", &context)?.unwrap_or_default(),
        version: exact_int(data, "Version", &context)?.unwrap_or(0),
        level_name: exact_str(data, "LevelName", &context)?.unwrap_or_default(),
        last_played: exact_long(data, "LastPlayed", &context)?.unwrap_or(0),
        player,
        game_rules,
        extra_root: root_entries
            .iter()
            .filter(|(k, _)| k != "Data")
            .cloned()
            .collect(),
        data_extra: data
            .iter()
            .filter(|(k, _)| !DATA_TYPED_KEYS.contains(&k.as_str()))
            .cloned()
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::{GzEncoder, ZlibEncoder};
    use flate2::Compression;
    use mc189_core::{BlockId, BlockPos, BlockState};
    use std::io::Write as _;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_ID: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(label: &str) -> PathBuf {
        let n = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "mc189-anvil-reader-{label}-{}-{nanos}-{n}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn ba(bytes: &[u8]) -> Tag {
        Tag::ByteArray(bytes.iter().map(|&b| b as i8).collect())
    }

    fn zlib(data: &[u8]) -> Vec<u8> {
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
        enc.write_all(data).unwrap();
        enc.finish().unwrap()
    }

    fn gzip(data: &[u8]) -> Vec<u8> {
        let mut enc = GzEncoder::new(Vec::new(), Compression::default());
        enc.write_all(data).unwrap();
        enc.finish().unwrap()
    }

    fn set_entry(entries: &mut Vec<(String, Tag)>, key: &str, tag: Tag) {
        if let Some(slot) = entries.iter_mut().find(|(k, _)| k == key) {
            slot.1 = tag;
        } else {
            entries.push((key.into(), tag));
        }
    }

    fn remove_entry(entries: &mut Vec<(String, Tag)>, key: &str) {
        entries.retain(|(k, _)| k != key);
    }

    /// One sparse section compound. Only the bytes the tests assert
    /// on are non-zero:
    /// - section 0 (`y` param 0): blocks[560]=1 (even idx 560),
    ///   blocks[561]=35 (odd idx 561); Data[280]=0xE5 (even idx 560
    ///   low nibble 5, odd idx 561 high nibble 14);
    ///   SkyLight[0]=0x3F (idx0=15, idx1=3), BlockLight[0]=0x72
    ///   (idx0=2, idx1=7) — these pin the even=low nibble order.
    /// - section 6: blocks[4095]=7, Data[2047]=0x90 (odd idx 4095
    ///   high nibble 9), SkyLight[2047]=0xF0 (idx 4095 = 15).
    fn section_tag(y: i8) -> Tag {
        let mut blocks = vec![0u8; 4096];
        let mut data = vec![0u8; 2048];
        let mut block_light = vec![0u8; 2048];
        let mut sky_light = vec![0u8; 2048];
        if y == 0 {
            blocks[560] = 1;
            blocks[561] = 35;
            data[280] = 0xE5;
            sky_light[0] = 0x3F;
            block_light[0] = 0x72;
        } else {
            blocks[4095] = 7;
            data[2047] = 0x90;
            sky_light[2047] = 0xF0;
        }
        Tag::Compound(vec![
            ("Y".into(), Tag::Byte(y)),
            ("Blocks".into(), ba(&blocks)),
            ("Data".into(), ba(&data)),
            ("BlockLight".into(), ba(&block_light)),
            ("SkyLight".into(), ba(&sky_light)),
        ])
    }

    /// A valid `Level` compound for `pos` (sections Y=0 and Y=6,
    /// known biomes/heightmap, one unknown mod key each kind).
    fn level_entries(pos: ChunkPos) -> Vec<(String, Tag)> {
        let mut heightmap = vec![0i32; 256];
        heightmap[0] = 64;
        heightmap[17] = 71;
        heightmap[255] = 200;
        let mut biomes = vec![0i8; 256];
        biomes[0] = 1;
        biomes[17] = -127; // raw byte 0x81 (mutated biome 129)
        biomes[255] = 4;
        vec![
            ("xPos".into(), Tag::Int(pos.x)),
            ("zPos".into(), Tag::Int(pos.z)),
            ("TerrainPopulated".into(), Tag::Byte(1)),
            ("LightPopulated".into(), Tag::Byte(0)),
            ("LastUpdate".into(), Tag::Long(1_122_334_455_667_788)),
            ("InhabitedTime".into(), Tag::Long(4242)),
            ("V".into(), Tag::Int(1)),
            ("HeightMap".into(), Tag::IntArray(heightmap)),
            ("Biomes".into(), Tag::ByteArray(biomes)),
            (
                "Sections".into(),
                Tag::List {
                    elem_type: 10,
                    items: vec![section_tag(0), section_tag(6)],
                },
            ),
            (
                "TileTicks".into(),
                Tag::List {
                    elem_type: 10,
                    items: vec![],
                },
            ),
            ("ModData".into(), Tag::Str("keep-me".into())),
        ]
    }

    fn chunk_nbt_bytes(level: Vec<(String, Tag)>) -> Vec<u8> {
        let root = Tag::Compound(vec![("Level".into(), Tag::Compound(level))]);
        mc189_nbt::write_root("", &root).unwrap()
    }

    /// Manual `.mca` builder: two zeroed header sectors, then each
    /// `(slot, compression_byte, payload)` record (`length |
    /// compression | payload`, length counts the compression byte)
    /// allocated consecutively from sector 2 and zero-padded to a
    /// whole sector. Timestamps get a fixed plausible value.
    struct RegionEntry {
        slot: usize,
        compression: u8,
        payload: Vec<u8>,
    }

    fn build_region(entries: &[RegionEntry]) -> Vec<u8> {
        let mut file = vec![0u8; HEADER_BYTES];
        let mut next_sector: u32 = 2;
        for entry in entries {
            let record_len = (entry.payload.len() + 1) as u32; // + compression byte
            let total = 4 + record_len as usize;
            let sectors = total.div_ceil(SECTOR_BYTES) as u32;
            let start = next_sector as usize * SECTOR_BYTES;
            file.resize(start + sectors as usize * SECTOR_BYTES, 0);
            file[start..start + 4].copy_from_slice(&record_len.to_be_bytes());
            file[start + 4] = entry.compression;
            file[start + 5..start + total].copy_from_slice(&entry.payload);
            let raw = (next_sector << 8) | sectors;
            file[entry.slot * 4..entry.slot * 4 + 4].copy_from_slice(&raw.to_be_bytes());
            let ts_at = SECTOR_BYTES + entry.slot * 4;
            file[ts_at..ts_at + 4].copy_from_slice(&1_700_000_000i32.to_be_bytes());
            next_sector += sectors;
        }
        file
    }

    fn write_region(dir: &Path, name: &str, entries: &[RegionEntry]) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, build_region(entries)).unwrap();
        path
    }

    fn assert_fixture_chunk(chunk: &Chunk, pos: ChunkPos) {
        assert_eq!(chunk.pos, pos);
        assert!(chunk.terrain_populated);
        assert!(!chunk.light_populated);
        assert_eq!(chunk.last_update, 1_122_334_455_667_788);
        assert_eq!(chunk.inhabited_time, 4242);
        assert_eq!(chunk.version, 1);
        assert_eq!(
            (
                chunk.heightmap[0],
                chunk.heightmap[17],
                chunk.heightmap[255]
            ),
            (64, 71, 200)
        );
        assert_eq!(
            (chunk.biomes[0], chunk.biomes[17], chunk.biomes[255]),
            (1, -127, 4)
        );
        // Biome index 17 is local (x=1, z=1); raw byte 0x81 survives.
        assert_eq!(chunk.biome(1, 1).to_raw_u8(), 129);
        // Even idx 560 (x0,y2,z3): low nibble 5. Odd idx 561 (x1):
        // high nibble 14. Copying Data verbatim must NOT flip these.
        assert_eq!(chunk.get(0, 2, 3), BlockState::new(BlockId(1), 5));
        assert_eq!(chunk.get(1, 2, 3), BlockState::new(BlockId(35), 14));
        // Sparse: only Y=0 and Y=6 allocated.
        assert_eq!(chunk.allocated_sections(), 2);
        assert!(chunk.section(1).is_none());
        assert!(chunk.section(6).is_some());
        // Section Y=6, local (15,15,15) -> global y=111, odd idx.
        assert_eq!(chunk.get(15, 111, 15), BlockState::new(BlockId(7), 9));
        // Light nibbles copied verbatim, even=low.
        let s0 = chunk.section(0).unwrap();
        assert_eq!(s0.get_sky_light(0, 0, 0), 15);
        assert_eq!(s0.get_sky_light(1, 0, 0), 3);
        assert_eq!(s0.get_block_light(0, 0, 0), 2);
        assert_eq!(s0.get_block_light(1, 0, 0), 7);
        let s6 = chunk.section(6).unwrap();
        assert_eq!(s6.get_sky_light(15, 15, 15), 15);
        // Unknown Level keys verbatim.
        assert!(matches!(
            chunk.extra_nbt.iter().find(|(k, _)| k == "TileTicks"),
            Some((_, Tag::List { elem_type: 10, items })) if items.is_empty()
        ));
        assert_eq!(
            chunk
                .extra_nbt
                .iter()
                .find(|(k, _)| k == "ModData")
                .map(|(_, v)| v.as_str()),
            Some(Some("keep-me"))
        );
        assert_eq!(chunk.extra_nbt.len(), 2);
    }

    #[test]
    fn region_file_zlib_and_gzip_chunks_roundtrip() {
        let dir = temp_dir("roundtrip");
        // Region (1, -1): chunk (33, -2) zlib, chunk (34, -2) gzip.
        // Chunk B stores `V` as a Byte (the real 1.8.9 on-disk type)
        // while chunk A keeps the writer's Int form — both must read.
        let pos_a = ChunkPos::new(33, -2);
        let pos_b = ChunkPos::new(34, -2);
        let mut level_b = level_entries(pos_b);
        set_entry(&mut level_b, "V", Tag::Byte(1));
        let path = write_region(
            &dir,
            "r.1.-1.mca",
            &[
                RegionEntry {
                    slot: pos_a.region_slot(),
                    compression: COMPRESSION_ZLIB,
                    payload: zlib(&chunk_nbt_bytes(level_entries(pos_a))),
                },
                RegionEntry {
                    slot: pos_b.region_slot(),
                    compression: COMPRESSION_GZIP,
                    payload: gzip(&chunk_nbt_bytes(level_b)),
                },
            ],
        );
        let chunks = read_region_file(&path).unwrap();
        assert_eq!(chunks.len(), 2);
        assert_fixture_chunk(&chunks[&pos_a], pos_a);
        assert_fixture_chunk(&chunks[&pos_b], pos_b);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn region_file_corrupt_cases() {
        let dir = temp_dir("corrupt");
        let pos = ChunkPos::new(33, -2);
        let nbt = chunk_nbt_bytes(level_entries(pos));

        // Unsupported compression bytes (0 and 3 per contract, and 99).
        for comp in [0u8, 3, 99] {
            let path = write_region(
                &dir,
                &format!("r.1.-1-comp{comp}.mca"),
                &[RegionEntry {
                    slot: pos.region_slot(),
                    compression: comp,
                    payload: zlib(&nbt),
                }],
            );
            assert!(
                matches!(read_region_file(&path), Err(AnvilError::Corrupt(_))),
                "compression {comp} must be Corrupt"
            );
        }

        // xPos disagrees with the slot (34 would live in slot+1).
        let mut level = level_entries(pos);
        set_entry(&mut level, "xPos", Tag::Int(34));
        let path = write_region(
            &dir,
            "r.1.-1-xmismatch.mca",
            &[RegionEntry {
                slot: pos.region_slot(),
                compression: COMPRESSION_ZLIB,
                payload: zlib(&chunk_nbt_bytes(level)),
            }],
        );
        assert!(matches!(
            read_region_file(&path),
            Err(AnvilError::Corrupt(_))
        ));

        // HeightMap values outside u16 range are corrupt, not clamped.
        for bad in [70_000i32, -1] {
            let mut level = level_entries(pos);
            let mut hm = vec![0i32; 256];
            hm[3] = bad;
            set_entry(&mut level, "HeightMap", Tag::IntArray(hm));
            let path = write_region(
                &dir,
                &format!("r.1.-1-hm{bad}.mca"),
                &[RegionEntry {
                    slot: pos.region_slot(),
                    compression: COMPRESSION_ZLIB,
                    payload: zlib(&chunk_nbt_bytes(level)),
                }],
            );
            assert!(
                matches!(read_region_file(&path), Err(AnvilError::Corrupt(_))),
                "HeightMap value {bad} must be Corrupt"
            );
        }

        // Wrong array length (Blocks 4095 instead of 4096).
        let mut level = level_entries(pos);
        if let Some(Tag::List { items, .. }) = level
            .iter_mut()
            .find(|(k, _)| k == "Sections")
            .map(|(_, v)| v)
        {
            if let Some(Tag::Compound(section)) = items.first_mut() {
                set_entry(section, "Blocks", ba(&vec![0u8; 4095]));
            }
        }
        let path = write_region(
            &dir,
            "r.1.-1-shortblocks.mca",
            &[RegionEntry {
                slot: pos.region_slot(),
                compression: COMPRESSION_ZLIB,
                payload: zlib(&chunk_nbt_bytes(level)),
            }],
        );
        assert!(matches!(
            read_region_file(&path),
            Err(AnvilError::Corrupt(_))
        ));

        // Truncated / non-sector-aligned file.
        let trunc = dir.join("r.1.-1-trunc.mca");
        std::fs::write(&trunc, vec![0u8; 100]).unwrap();
        assert!(matches!(
            read_region_file(&trunc),
            Err(AnvilError::Corrupt(_))
        ));

        // Header-only file (writer's empty case) reads as empty.
        let empty = dir.join("r.0.0.mca");
        std::fs::write(&empty, vec![0u8; HEADER_BYTES]).unwrap();
        assert_eq!(read_region_file(&empty).unwrap().len(), 0);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn region_file_decompression_cap() {
        let dir = temp_dir("cap");
        let pos = ChunkPos::new(0, 0);
        // Valid zlib stream expanding past the 16 MiB cap: the cap
        // must fire (Corrupt) before any NBT parsing / allocation
        // blow-up. Zeros compress to a few KiB.
        let payload = zlib(&vec![0u8; MAX_DECOMPRESSED + 1]);
        let path = write_region(
            &dir,
            "r.0.0.mca",
            &[RegionEntry {
                slot: pos.region_slot(),
                compression: COMPRESSION_ZLIB,
                payload,
            }],
        );
        match read_region_file(&path) {
            Err(AnvilError::Corrupt(m)) => assert!(m.contains("cap"), "msg: {m}"),
            other => panic!("expected cap Corrupt, got {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn chest_te_tag(x: i32, y: i32, z: i32) -> Tag {
        Tag::Compound(vec![
            ("x".into(), Tag::Int(x)),
            ("y".into(), Tag::Int(y)),
            ("z".into(), Tag::Int(z)),
            ("id".into(), Tag::Str("Chest".into())),
            ("Lock".into(), Tag::Str(String::new())),
            (
                "Items".into(),
                Tag::List {
                    elem_type: 10,
                    items: vec![Tag::Compound(vec![
                        ("Slot".into(), Tag::Byte(4)),
                        ("id".into(), Tag::Short(260)),
                        ("Count".into(), Tag::Byte(3)),
                        ("Damage".into(), Tag::Short(0)),
                    ])],
                },
            ),
        ])
    }

    #[test]
    fn tile_entities_parsed_into_store() {
        let dir = temp_dir("tile-entities");
        let pos = ChunkPos::new(33, -2); // x 528..543, z -32..-17
        let p_chest = BlockPos::new(530, 64, -20);
        let p_furnace = BlockPos::new(529, 63, -31);
        let chest = chest_te_tag(p_chest.x, p_chest.y, p_chest.z);
        let furnace = Tag::Compound(vec![
            ("x".into(), Tag::Int(p_furnace.x)),
            ("y".into(), Tag::Int(p_furnace.y)),
            ("z".into(), Tag::Int(p_furnace.z)),
            ("id".into(), Tag::Str("Furnace".into())),
            ("BurnTime".into(), Tag::Short(120)),
            ("CookTime".into(), Tag::Short(55)),
            ("CookTimeTotal".into(), Tag::Short(200)),
            (
                "Items".into(),
                Tag::List {
                    elem_type: 10,
                    items: vec![],
                },
            ),
        ]);

        let mut level = level_entries(pos);
        level.push((
            "TileEntities".into(),
            Tag::List {
                elem_type: 10,
                items: vec![chest.clone(), furnace.clone()],
            },
        ));
        let path = write_region(
            &dir,
            "r.1.-1-tes.mca",
            &[RegionEntry {
                slot: pos.region_slot(),
                compression: COMPRESSION_ZLIB,
                payload: zlib(&chunk_nbt_bytes(level)),
            }],
        );
        let chunks = read_region_file(&path).unwrap();
        let chunk = &chunks[&pos];
        assert_eq!(chunk.tile_entity_count(), 2);
        assert_eq!(chunk.tile_entity(p_chest), Some(&chest));
        assert_eq!(chunk.tile_entity(p_furnace), Some(&furnace));
        // TileEntities is typed now: it must not also ride in extras.
        assert!(
            chunk.extra_nbt.iter().all(|(k, _)| k != "TileEntities"),
            "TileEntities leaked into extra_nbt"
        );
        assert_eq!(chunk.extra_nbt.len(), 2);
        // Iteration is in ascending position order (x, then y, then z):
        // (529, 63, -31) precedes (530, 64, -20).
        let keys: Vec<BlockPos> = chunk.tile_entities().map(|(p, _)| p).collect();
        assert_eq!(keys, vec![p_furnace, p_chest]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tile_entities_corrupt_cases() {
        let dir = temp_dir("tile-entities-corrupt");
        let pos = ChunkPos::new(33, -2);

        let expect_corrupt = |label: &str, tes: Vec<Tag>| {
            let mut level = level_entries(pos);
            level.push((
                "TileEntities".into(),
                Tag::List {
                    elem_type: 10,
                    items: tes,
                },
            ));
            let path = write_region(
                &dir,
                &format!("r.1.-1-te-{label}.mca"),
                &[RegionEntry {
                    slot: pos.region_slot(),
                    compression: COMPRESSION_ZLIB,
                    payload: zlib(&chunk_nbt_bytes(level)),
                }],
            );
            assert!(
                matches!(read_region_file(&path), Err(AnvilError::Corrupt(_))),
                "{label} must be Corrupt"
            );
        };

        // Missing coordinate.
        let missing_y = Tag::Compound(vec![
            ("x".into(), Tag::Int(530)),
            ("z".into(), Tag::Int(-20)),
            ("id".into(), Tag::Str("Chest".into())),
        ]);
        expect_corrupt("missing-y", vec![missing_y]);

        // Position outside this chunk.
        expect_corrupt("outside", vec![chest_te_tag(544, 64, -20)]);

        // Duplicate position.
        let dup = chest_te_tag(530, 64, -20);
        expect_corrupt("duplicate", vec![dup.clone(), dup]);

        // Non-list TileEntities.
        let mut level = level_entries(pos);
        level.push(("TileEntities".into(), Tag::Int(7)));
        let path = write_region(
            &dir,
            "r.1.-1-te-notlist.mca",
            &[RegionEntry {
                slot: pos.region_slot(),
                compression: COMPRESSION_ZLIB,
                payload: zlib(&chunk_nbt_bytes(level)),
            }],
        );
        assert!(matches!(
            read_region_file(&path),
            Err(AnvilError::Corrupt(_))
        ));

        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- level.dat ---------------------------------------------------

    fn player_tag() -> Tag {
        Tag::Compound(vec![
            (
                "Pos".into(),
                Tag::List {
                    elem_type: 6,
                    items: vec![Tag::Double(1.5), Tag::Double(64.0), Tag::Double(-2.5)],
                },
            ),
            ("Health".into(), Tag::Short(20)),
            ("UUIDMost".into(), Tag::Long(-12345)),
            (
                "Inventory".into(),
                Tag::List {
                    elem_type: 10,
                    items: vec![],
                },
            ),
        ])
    }

    fn data_entries() -> Vec<(String, Tag)> {
        vec![
            // Golden seed ("New World").
            ("RandomSeed".into(), Tag::Long(-4_731_273_322_343_239_275)),
            ("SpawnX".into(), Tag::Int(128)),
            ("SpawnY".into(), Tag::Int(64)),
            ("SpawnZ".into(), Tag::Int(-256)),
            ("Time".into(), Tag::Long(123_456_789)),
            ("DayTime".into(), Tag::Long(6000)),
            ("GameType".into(), Tag::Int(1)),
            ("Difficulty".into(), Tag::Byte(2)),
            ("generatorName".into(), Tag::Str("default".into())),
            ("generatorVersion".into(), Tag::Int(1)),
            ("generatorOptions".into(), Tag::Str("".into())),
            ("Version".into(), Tag::Int(19133)),
            ("Player".into(), player_tag()),
            (
                "GameRules".into(),
                Tag::Compound(vec![
                    ("doDaylightCycle".into(), Tag::Str("true".into())),
                    ("keepInventory".into(), Tag::Str("false".into())),
                    ("announceAdvancements".into(), Tag::Str("true".into())),
                ]),
            ),
            ("LevelName".into(), Tag::Str("New World".into())),
            ("LastPlayed".into(), Tag::Long(1_700_000_000_000)),
            // Unknown Data keys: must land in data_extra verbatim.
            ("allowCommands".into(), Tag::Byte(1)),
            (
                "CustomModData".into(),
                Tag::Compound(vec![("k".into(), Tag::Str("v".into()))]),
            ),
        ]
    }

    fn level_root() -> Tag {
        Tag::Compound(vec![
            (
                "FML".into(),
                Tag::Compound(vec![(
                    "ModList".into(),
                    Tag::List {
                        elem_type: 8,
                        items: vec![Tag::Str("minecraft".into()), Tag::Str("forge".into())],
                    },
                )]),
            ),
            (
                "Forge".into(),
                Tag::Compound(vec![
                    ("internalVersion".into(), Tag::Int(1)),
                    ("blockRegistry".into(), Tag::IntArray(vec![198])),
                ]),
            ),
            ("Data".into(), Tag::Compound(data_entries())),
            ("FutureRootKey".into(), Tag::Str("preserve".into())),
        ])
    }

    fn level_nbt_bytes(root: &Tag) -> Vec<u8> {
        mc189_nbt::write_root("", root).unwrap()
    }

    fn assert_level_fields(ld: &LevelData) {
        assert_eq!(ld.seed, -4_731_273_322_343_239_275);
        assert_eq!(ld.spawn, (128, 64, -256));
        assert_eq!(ld.time, 123_456_789);
        assert_eq!(ld.day_time, 6000);
        assert_eq!(ld.game_type, 1);
        assert_eq!(ld.difficulty, 2);
        assert_eq!(ld.generator_name, "default");
        assert_eq!(ld.generator_version, 1);
        assert_eq!(ld.generator_options, "");
        assert_eq!(ld.version, 19133);
        assert_eq!(ld.level_name, "New World");
        assert_eq!(ld.last_played, 1_700_000_000_000);
        assert_eq!(ld.player, Some(player_tag()));
        assert_eq!(ld.game_rules.len(), 3);
        assert_eq!(ld.game_rules["doDaylightCycle"], "true");
        assert_eq!(ld.game_rules["keepInventory"], "false");
        assert_eq!(ld.game_rules["announceAdvancements"], "true");
        // extra_root: everything but Data, verbatim, order kept.
        let root_keys: Vec<&str> = ld.extra_root.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(root_keys, ["FML", "Forge", "FutureRootKey"]);
        assert_eq!(ld.extra_root[2].1, Tag::Str("preserve".into()));
        // data_extra: unknown Data keys only, verbatim, order kept.
        let data_keys: Vec<&str> = ld.data_extra.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(data_keys, ["allowCommands", "CustomModData"]);
        assert_eq!(ld.data_extra[0].1, Tag::Byte(1));
    }

    #[test]
    fn level_dat_gzip_roundtrip_fields() {
        let dir = temp_dir("level-gzip");
        let path = dir.join("level.dat");
        std::fs::write(&path, gzip(&level_nbt_bytes(&level_root()))).unwrap();
        let ld = read_level_dat(&path).unwrap();
        assert_level_fields(&ld);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn level_dat_raw_and_forcedchunks_auto() {
        let dir = temp_dir("level-raw");
        let raw = level_nbt_bytes(&level_root());

        // Raw (uncompressed) level.dat: magic sniffing falls back.
        let path = dir.join("level.dat");
        std::fs::write(&path, &raw).unwrap();
        assert_level_fields(&read_level_dat(&path).unwrap());

        // forcedchunks.dat exception: raw NBT via read_nbt_file_auto.
        let forced = dir.join("forcedchunks.dat");
        std::fs::write(&forced, &raw).unwrap();
        let (name, tag) = read_nbt_file_auto(&forced).unwrap();
        assert_eq!(name, "");
        assert_eq!(tag, level_root());

        // Gzip through the same auto helper.
        let gzpath = dir.join("level.dat.gz");
        std::fs::write(&gzpath, gzip(&raw)).unwrap();
        let (name, tag) = read_nbt_file_auto(&gzpath).unwrap();
        assert_eq!(name, "");
        assert_eq!(tag, level_root());

        // No Player compound (fps test world shape) -> None.
        let mut root = level_root();
        if let Some(entries) = root.as_compound().map(<[(String, Tag)]>::to_vec) {
            let mut entries = entries;
            if let Some((_, data_tag)) = entries.iter_mut().find(|(k, _)| k == "Data") {
                if let Some(data) = data_tag.as_compound().map(<[(String, Tag)]>::to_vec) {
                    let mut data = data;
                    remove_entry(&mut data, "Player");
                    *data_tag = Tag::Compound(data);
                }
            }
            root = Tag::Compound(entries);
        }
        let path = dir.join("level-noplayer.dat");
        std::fs::write(&path, gzip(&level_nbt_bytes(&root))).unwrap();
        assert_eq!(read_level_dat(&path).unwrap().player, None);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn level_dat_wrong_tag_types_are_corrupt() {
        let dir = temp_dir("level-corrupt");
        // RandomSeed as Int instead of Long.
        for (key, bad) in [
            ("RandomSeed", Tag::Int(7)),
            ("Difficulty", Tag::Int(2)),
            ("Time", Tag::Int(3)),
            ("GameType", Tag::Long(1)),
            ("generatorName", Tag::Int(0)),
        ] {
            let mut data = data_entries();
            set_entry(&mut data, key, bad);
            let root = Tag::Compound(vec![("Data".into(), Tag::Compound(data))]);
            let path = dir.join(format!("level-{key}.dat"));
            std::fs::write(&path, gzip(&level_nbt_bytes(&root))).unwrap();
            assert!(
                matches!(read_level_dat(&path), Err(AnvilError::Corrupt(_))),
                "{key} with wrong tag type must be Corrupt"
            );
        }
        // Missing Data entirely.
        let root = Tag::Compound(vec![("FML".into(), Tag::Compound(vec![]))]);
        let path = dir.join("level-nodata.dat");
        std::fs::write(&path, gzip(&level_nbt_bytes(&root))).unwrap();
        assert!(matches!(read_level_dat(&path), Err(AnvilError::Corrupt(_))));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- real saves (ignored, read-only) ------------------------------

    /// The user's three Flatpak worlds.
    const REAL_WORLD_NAMES: [&str; 3] = ["New World", "fps test cr", "fps test world"];

    fn home_dir() -> PathBuf {
        std::env::var_os("HOME").map_or_else(|| PathBuf::from("."), PathBuf::from)
    }

    fn is_saves_dir_with_real_worlds(dir: &Path) -> bool {
        dir.is_dir() && REAL_WORLD_NAMES.iter().any(|name| dir.join(name).is_dir())
    }

    /// Default Flatpak saves candidates: ElyPrismLauncher profile
    /// roots, each `<instance>/minecraft/saves` (the observed
    /// layout), plus vanilla-style locations as fallbacks.
    fn candidate_saves_dirs() -> Vec<PathBuf> {
        let home = home_dir();
        let mut roots = vec![
            home.join(".var/app/io.github.elyprismlauncher.ElyPrismLauncher/data/ElyPrismLauncher"),
            home.join(".local/share/ElyPrismLauncher"),
            home.join(".minecraft"),
        ];
        let mut dirs = Vec::new();
        for root in roots.drain(..) {
            for sub in [".minecraft/saves", "minecraft/saves", "saves"] {
                dirs.push(root.join(sub));
            }
            let instances = root.join("instances");
            if let Ok(entries) = std::fs::read_dir(&instances) {
                for entry in entries.flatten() {
                    let instance = entry.path();
                    if instance.is_dir() {
                        for sub in ["minecraft/saves", ".minecraft/saves", "saves"] {
                            dirs.push(instance.join(sub));
                        }
                    }
                }
            }
        }
        dirs.into_iter()
            .filter(|d| is_saves_dir_with_real_worlds(d))
            .collect()
    }

    fn worlds_under(dir: &Path) -> Vec<PathBuf> {
        // Named goldens first…
        let mut worlds: Vec<PathBuf> = REAL_WORLD_NAMES
            .iter()
            .map(|name| dir.join(name))
            .filter(|p| p.is_dir())
            .collect();
        if worlds.is_empty() {
            // …otherwise any child that looks like a world folder.
            if let Ok(entries) = std::fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir()
                        && (path.join("level.dat").exists() || path.join("region").is_dir())
                    {
                        worlds.push(path);
                    }
                }
            }
            worlds.sort();
        }
        worlds
    }

    fn resolve_real_worlds() -> Vec<PathBuf> {
        if let Ok(dir) = std::env::var("MC189_REAL_SAVES") {
            if !dir.trim().is_empty() {
                let base = PathBuf::from(dir);
                // A single world folder…
                if base.join("region").is_dir() || base.join("level.dat").exists() {
                    return vec![base];
                }
                // …or a saves directory containing worlds.
                let worlds = worlds_under(&base);
                assert!(
                    !worlds.is_empty(),
                    "MC189_REAL_SAVES={} contains no world folders \
                     (expected one of {:?} or a folder with level.dat/region)",
                    base.display(),
                    REAL_WORLD_NAMES
                );
                return worlds;
            }
        }
        let candidates = candidate_saves_dirs();
        assert!(
            !candidates.is_empty(),
            "no Flatpak saves dir with worlds {:?} found under the \
             ElyPrismLauncher profile; set MC189_REAL_SAVES to the \
             saves directory (read-only use)",
            REAL_WORLD_NAMES
        );
        // Prefer the candidate holding all three goldens.
        for cand in &candidates {
            if REAL_WORLD_NAMES.iter().all(|n| cand.join(n).is_dir()) {
                return worlds_under(cand);
            }
        }
        worlds_under(&candidates[0])
    }

    fn collect_mca_files(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_mca_files(&path, out);
            } else if path.extension().is_some_and(|e| e == "mca")
                && path
                    .parent()
                    .and_then(|p| p.file_name())
                    .is_some_and(|n| n == "region")
            {
                out.push(path);
            }
        }
    }

    /// Read-only differential test against the user's real saves.
    ///
    /// Ignored by default. Run (read-only; this test never writes
    /// to the saves) with either the default Flatpak discovery:
    ///
    ///   cargo test --manifest-path crates/mc189-anvil/Cargo.toml \
    ///       --offline real_flatpak_saves -- --ignored --nocapture
    ///
    /// or an explicit saves/world directory:
    ///
    ///   MC189_REAL_SAVES=/path/to/saves cargo test \
    ///       --manifest-path crates/mc189-anvil/Cargo.toml --offline \
    ///       real_flatpak_saves -- --ignored --nocapture
    ///
    /// Asserts the golden chunk total (1,895 across the three
    /// worlds) and the `level.dat` seeds when all three named worlds are present.
    #[test]
    #[ignore = "read-only real-saves differential: run with --ignored; \
                defaults to the Flatpak ElyPrism saves dir, or set \
                MC189_REAL_SAVES to a saves/world directory"]
    fn real_flatpak_saves_chunks_and_seeds() {
        let worlds = resolve_real_worlds();
        assert!(!worlds.is_empty());

        let mut total = 0usize;
        let mut per_world = Vec::new();
        for world in &worlds {
            let mut files = Vec::new();
            collect_mca_files(world, &mut files);
            files.sort();
            let mut count = 0usize;
            for file in &files {
                count += read_region_file(file)
                    .unwrap_or_else(|e| panic!("region file {} must parse: {e}", file.display()))
                    .len();
            }
            per_world.push(format!(
                "{}: {} files, {} chunks",
                world.display(),
                files.len(),
                count
            ));
            total += count;
        }
        for line in &per_world {
            eprintln!("{line}");
        }
        eprintln!("total chunks: {total}");

        let all_three = REAL_WORLD_NAMES.iter().all(|name| {
            worlds
                .iter()
                .any(|w| w.file_name().is_some_and(|n| n.to_str() == Some(name)))
        });
        if all_three {
            // Golden seeds.
            let expected_seeds: [(&str, i64); 3] = [
                ("New World", -4_731_273_322_343_239_275),
                ("fps test cr", 3_364_116_392_406_593_341),
                ("fps test world", -3_369_461_037_977_538_742),
            ];
            for world in &worlds {
                let name = world.file_name().unwrap().to_str().unwrap();
                if let Some((_, seed)) = expected_seeds.iter().find(|(n, _)| *n == name) {
                    let ld = read_level_dat(&world.join("level.dat"))
                        .expect("real level.dat must parse");
                    assert_eq!(ld.seed, *seed, "seed of world {name}");
                }
            }
            assert_eq!(
                total,
                1895,
                "golden chunk total across {:?} (per-world: {})",
                REAL_WORLD_NAMES,
                per_world.join("; ")
            );
        } else {
            assert!(total > 0, "no chunks found under {worlds:?}");
        }
    }
}
