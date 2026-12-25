//! Anvil persistence for Minecraft 1.8.9 saves: region files (`.mca`),
//! chunk NBT, and `level.dat`.
//!
//! Read side ([`reader`]):
//! - [`read_region_file`] parses a `.mca` file (4 KiB sector location +
//!   timestamp header tables, per-chunk `length | compression | payload`
//!   records; compression 1 = gzip, 2 = zlib, 0/3 rejected as corrupt)
//!   into `BTreeMap<ChunkPos, Chunk>` ([`mc189_world::Chunk`]). Section
//!   `Blocks`/`Data`/`BlockLight`/`SkyLight` byte arrays become the
//!   world [`mc189_world::Section`] via `Section::from_anvil_arrays`
//!   (the writer expands back through the matching accessors) —
//!   nibble packing is NOT flipped: even index = low nibble here and
//!   in Anvil storage (candidate; see `mc189-world` crate docs).
//!   `Level.TileEntities` compounds are parsed into the chunk's
//!   tile-entity store (`Chunk::set_tile_entity`); every other
//!   unknown `Level` key rides in `Chunk::extra_nbt` verbatim.
//! - [`read_level_dat`] parses a (gzip or raw) `level.dat` root
//!   `{FML, Forge, Data}` into [`LevelData`]: typed `Data` fields
//!   (exact NBT tag types enforced when present), `GameRules` as a
//!   string map, `Player` cloned opaquely, and every unknown key
//!   preserved (`extra_root` / `data_extra`).
//! - [`read_nbt_file_auto`] sniffs the gzip magic (`1f 8b`) and
//!   decompresses when present, otherwise parses raw NBT — this covers
//!   the `forcedchunks.dat` raw-uncompressed exception.
//!
//! Write side ([`writer`]): chunk → `Level` NBT → zlib → `.mca`
//! (owned by the parallel writer module; kept independent of the
//! reader's header parsing on purpose).
//!
//! Corruption policy (a corrupt save must surface, never silently
//! regenerate or truncate): header entries pointing into the header
//! sectors or past EOF, bad compression bytes, decompressed chunks
//! over 16 MiB, wrong array lengths, `xPos`/`zPos` disagreeing with
//! the containing slot / region filename, `HeightMap` values outside
//! `0..=65535`, a section `Add` array with non-zero nibbles (block
//! ids > 255 are not representable in `Section`'s `u8` ids), and
//! wrong tag types for typed fields are all [`AnvilError::Corrupt`].

pub mod atomic;
pub mod reader;
pub mod writer;

use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum AnvilError {
    /// Filesystem / stream I/O failure (message from `std::io::Error`).
    Io(String),
    /// NBT wire-format error from `mc189-nbt` (truncated, bad tag, …).
    Nbt(mc189_nbt::Error),
    /// Structurally invalid Anvil/level.dat content (see crate docs).
    Corrupt(String),
}

impl fmt::Display for AnvilError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AnvilError::Io(m) => write!(f, "io error: {m}"),
            AnvilError::Nbt(e) => write!(f, "nbt error: {e}"),
            AnvilError::Corrupt(m) => write!(f, "corrupt save data: {m}"),
        }
    }
}
impl std::error::Error for AnvilError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            AnvilError::Nbt(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for AnvilError {
    fn from(e: std::io::Error) -> Self {
        AnvilError::Io(e.to_string())
    }
}

impl From<mc189_nbt::Error> for AnvilError {
    fn from(e: mc189_nbt::Error) -> Self {
        AnvilError::Nbt(e)
    }
}

pub use atomic::write_file_atomic;
pub use reader::{
    read_level_dat, read_nbt_file_auto, read_region_file, read_region_file_recovering, LevelData,
};
pub use writer::{
    chunk_to_nbt_tag, level_data_to_nbt_tag, serialize_chunk_nbt, write_level_dat,
    write_region_file,
};
