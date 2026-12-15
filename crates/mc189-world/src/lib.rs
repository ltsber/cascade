//! 1.8.9 chunk model + world-access traits (chief-architect freeze, Agent 1).
//!
//! Storage layout (candidate, Agent 10 §9.3 / Agent 8 §1 — MUST be
//! self-tested against a known asymmetric chunk before any golden claim):
//!   section-local index `idx = (y&15)*256 + (z&15)*16 + (x&15)`;
//!   nibble arrays: byte `idx>>1`, even idx = LOW nibble, odd = HIGH nibble
//!   (Anvil storage spec; Protocol-47 wire packing may differ — Agent 25
//!   flagged even=HIGH as CAP there. Keep contexts separate.)
//!
//! Sections are sparse (`None` = absent). Absent section reads as all-air;
//! light queries on absent sections return 0 in v1 (provisional — the
//! mesher snapshot layer will apply heightmap rules when it lands).
//! Unknown chunk NBT keys are preserved opaquely in `Chunk::extra_nbt`
//! so load→save never drops Forge/mod data (Agent 31).

use mc189_core::{BiomeId, BlockPos, BlockState, ChunkPos};
use mc189_nbt::Tag;
use std::collections::HashMap;
pub mod lighting;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorldError {
    OutOfRangeY(i32),
    ChunkNotLoaded(ChunkPos),
    InvalidLight(u8),
}

impl std::fmt::Display for WorldError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WorldError::OutOfRangeY(y) => write!(f, "y {y} outside 0..256"),
            WorldError::ChunkNotLoaded(p) => write!(f, "chunk {}:{} not loaded", p.x, p.z),
            WorldError::InvalidLight(v) => write!(f, "light value {v} exceeds 15"),
        }
    }
}
impl std::error::Error for WorldError {}

/// One 16×16×16 section: block IDs (bytes, vanilla <256), meta nibbles,
/// block/sky light nibbles. 10 KiB of arrays (Agent 35).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub y: u8,
    pub blocks: Box<[u8; 4096]>,
    pub data: Box<[u8; 2048]>,
    pub block_light: Box<[u8; 2048]>,
    pub sky_light: Box<[u8; 2048]>,
}

#[inline(always)]
fn idx(x: u8, y: u8, z: u8) -> usize {
    ((y & 15) as usize) * 256 + ((z & 15) as usize) * 16 + ((x & 15) as usize)
}

#[inline(always)]
fn get_nibble(arr: &[u8; 2048], i: usize) -> u8 {
    let b = arr[i >> 1];
    if i & 1 == 0 {
        b & 0xF
    } else {
        b >> 4
    }
}

#[inline(always)]
fn set_nibble(arr: &mut [u8; 2048], i: usize, v: u8) {
    debug_assert!(v <= 15);
    let byte = &mut arr[i >> 1];
    if i & 1 == 0 {
        *byte = (*byte & 0xF0) | v;
    } else {
        *byte = (*byte & 0x0F) | (v << 4);
    }
}

impl Section {
    pub fn new(y: u8) -> Self {
        Self {
            y,
            blocks: Box::new([0; 4096]),
            data: Box::new([0; 2048]),
            block_light: Box::new([0; 2048]),
            sky_light: Box::new([0; 2048]),
        }
    }

    #[inline]
    pub fn get_block(&self, x: u8, y: u8, z: u8) -> BlockState {
        let i = idx(x, y, z);
        BlockState::from_raw(((self.blocks[i] as u16) << 4) | get_nibble(&self.data, i) as u16)
    }

    #[inline]
    pub fn set_block(&mut self, x: u8, y: u8, z: u8, s: BlockState) {
        let i = idx(x, y, z);
        self.blocks[i] = s.id().get();
        set_nibble(&mut self.data, i, s.meta());
    }

    pub fn is_all_air(&self) -> bool {
        self.blocks.iter().all(|&b| b == 0)
    }

    #[inline]
    pub fn get_block_light(&self, x: u8, y: u8, z: u8) -> u8 {
        get_nibble(&self.block_light, idx(x, y, z))
    }
    #[inline]
    pub fn get_sky_light(&self, x: u8, y: u8, z: u8) -> u8 {
        get_nibble(&self.sky_light, idx(x, y, z))
    }
    #[inline]
    pub fn set_block_light(&mut self, x: u8, y: u8, z: u8, v: u8) -> Result<(), WorldError> {
        if v > 15 {
            return Err(WorldError::InvalidLight(v));
        }
        set_nibble(&mut self.block_light, idx(x, y, z), v);
        Ok(())
    }
    #[inline]
    pub fn set_sky_light(&mut self, x: u8, y: u8, z: u8, v: u8) -> Result<(), WorldError> {
        if v > 15 {
            return Err(WorldError::InvalidLight(v));
        }
        set_nibble(&mut self.sky_light, idx(x, y, z), v);
        Ok(())
    }
}

/// A 16×256×16 chunk column. Sparse sections, raw biome bytes preserved,
/// heightmap stored as u16[256] in RAM (NBT IntArray conversion is the
/// Anvil layer's job). No live entities: saved entity/block-entity NBT
/// rides in `extra_nbt` / dedicated fields owned by later crates.
#[derive(Debug, Clone, PartialEq)]
pub struct Chunk {
    pub pos: ChunkPos,
    pub sections: [Option<Box<Section>>; 16],
    /// Raw signed bytes, index `z*16 + x` (local). 129 stays 0x81/-127.
    pub biomes: [i8; 256],
    pub heightmap: [u16; 256],
    pub terrain_populated: bool,
    pub light_populated: bool,
    pub last_update: i64,
    pub inhabited_time: i64,
    pub version: u8,
    /// Unknown Level-compound keys preserved verbatim (e.g. TileTicks,
    /// Entities, TileEntities until their owning crates land).
    pub extra_nbt: Vec<(String, Tag)>,
}

impl Chunk {
    pub fn new(pos: ChunkPos) -> Self {
        Self {
            pos,
            sections: std::array::from_fn(|_| None),
            biomes: [0; 256],
            heightmap: [0; 256],
            terrain_populated: false,
            light_populated: false,
            last_update: 0,
            inhabited_time: 0,
            version: 1,
            extra_nbt: Vec::new(),
        }
    }

    #[inline]
    pub fn section(&self, section_y: u8) -> Option<&Section> {
        self.sections
            .get(section_y as usize)
            .and_then(|s| s.as_deref())
    }

    #[inline]
    pub fn section_mut(&mut self, section_y: u8) -> Option<&mut Section> {
        self.sections
            .get_mut(section_y as usize)
            .and_then(|s| s.as_deref_mut())
    }

    /// Allocate the section for `section_y` if absent, then return it.
    #[inline]
    pub fn ensure_section(&mut self, section_y: u8) -> &mut Section {
        let slot = &mut self.sections[(section_y & 15) as usize];
        slot.get_or_insert_with(|| Box::new(Section::new(section_y & 15)))
    }

    /// Local coordinates: x,z in 0..16; y in 0..256.
    #[inline]
    pub fn get(&self, x: u8, y: u16, z: u8) -> BlockState {
        if y >= 256 {
            return BlockState::AIR;
        }
        // y < 256 here, so (y >> 4) is provably in 0..16: direct indexing
        // is identical to section()'s bounds-checked lookup.
        match &self.sections[(y >> 4) as usize] {
            Some(s) => s.get_block(x, (y & 15) as u8, z),
            None => BlockState::AIR,
        }
    }

    #[inline]
    pub fn set(&mut self, x: u8, y: u16, z: u8, state: BlockState) -> Result<(), WorldError> {
        if y >= 256 {
            return Err(WorldError::OutOfRangeY(y as i32));
        }
        // y < 256 here, so sy is provably in 0..16 (== sy & 15).
        let sy = (y >> 4) as u8;
        let slot = &mut self.sections[sy as usize];
        match slot.as_deref_mut() {
            Some(s) => s.set_block(x, (y & 15) as u8, z, state),
            // Setting air into an absent section stays allocation-free.
            None if state.is_air() => {}
            None => slot
                .insert(Box::new(Section::new(sy)))
                .set_block(x, (y & 15) as u8, z, state),
        }
        Ok(())
    }

    pub fn biome(&self, local_x: u8, local_z: u8) -> BiomeId {
        BiomeId(self.biomes[((local_z & 15) as usize) * 16 + (local_x & 15) as usize])
    }

    pub fn set_biome(&mut self, local_x: u8, local_z: u8, b: BiomeId) {
        self.biomes[((local_z & 15) as usize) * 16 + (local_x & 15) as usize] = b.get();
    }

    pub fn allocated_sections(&self) -> usize {
        self.sections.iter().filter(|s| s.is_some()).count()
    }
}

/// Read-only world view (frozen semantics, Agent 1 §2.2).
/// Missing chunk vs loaded-but-absent-section is distinguished via
/// `is_chunk_loaded`; block/light defaults are documented per method.
pub trait WorldAccess {
    /// Air if y∉[0,256) or chunk unloaded or section absent.
    fn block(&self, pos: BlockPos) -> BlockState;
    /// Raw biome byte at (x,z); Ocean(0) if chunk unloaded.
    fn biome(&self, x: i32, z: i32) -> BiomeId;
    /// 0..=15; 0 if chunk/section absent (v1 provisional, see crate docs).
    fn sky_light(&self, pos: BlockPos) -> u8;
    fn block_light(&self, pos: BlockPos) -> u8;
    fn is_chunk_loaded(&self, pos: ChunkPos) -> bool;
    fn chunk_if_loaded(&self, pos: ChunkPos) -> Option<&Chunk>;
    /// Stored heightmap value; 0 if chunk unloaded.
    fn height_at(&self, x: i32, z: i32) -> u16;
}

pub trait WorldAccessMut: WorldAccess {
    /// Fails with ChunkNotLoaded if the chunk is absent (game glue owns
    /// blocking provide semantics, Agent 9 — never silently air-drop).
    fn set_block(&mut self, pos: BlockPos, s: BlockState) -> Result<(), WorldError>;
    fn set_sky_light(&mut self, pos: BlockPos, v: u8) -> Result<(), WorldError>;
    fn set_block_light(&mut self, pos: BlockPos, v: u8) -> Result<(), WorldError>;
}

pub trait ChunkStorage: WorldAccessMut {
    fn insert_chunk(&mut self, c: Chunk) -> Option<Chunk>;
    fn remove_chunk(&mut self, pos: ChunkPos) -> Option<Chunk>;
}

/// HashMap-backed single-owner store (v1 threading model, Agent 1 D6).
#[derive(Debug, Default, Clone)]
pub struct ChunkStore {
    chunks: HashMap<ChunkPos, Chunk>,
}

impl ChunkStore {
    pub fn new() -> Self {
        Self::default()
    }
    /// Store pre-sized for `capacity` chunks (avoids HashMap growth
    /// rehashing when bulk-loading a known number of chunks).
    #[inline]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            chunks: HashMap::with_capacity(capacity),
        }
    }
    pub fn len(&self) -> usize {
        self.chunks.len()
    }
    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }
    pub fn chunk_mut(&mut self, pos: ChunkPos) -> Option<&mut Chunk> {
        self.chunks.get_mut(&pos)
    }
    /// All loaded chunk positions, sorted ascending by `(x, z)`
    /// (Wave 7 I7: the eviction/fluid-scan enumeration API — the
    /// store previously exposed no way to list loaded chunks).
    pub fn loaded_positions(&self) -> Vec<ChunkPos> {
        let mut positions: Vec<ChunkPos> = self.chunks.keys().copied().collect();
        positions.sort_unstable();
        positions
    }
}

impl WorldAccess for ChunkStore {
    fn block(&self, pos: BlockPos) -> BlockState {
        if !(0..256).contains(&pos.y) {
            return BlockState::AIR;
        }
        match self.chunks.get(&pos.chunk_pos()) {
            Some(c) => c.get((pos.x & 15) as u8, pos.y as u16, (pos.z & 15) as u8),
            None => BlockState::AIR,
        }
    }
    fn biome(&self, x: i32, z: i32) -> BiomeId {
        match self.chunks.get(&ChunkPos::new(x >> 4, z >> 4)) {
            Some(c) => c.biome((x & 15) as u8, (z & 15) as u8),
            None => BiomeId(0),
        }
    }
    fn sky_light(&self, pos: BlockPos) -> u8 {
        self.light_at(pos, true)
    }
    fn block_light(&self, pos: BlockPos) -> u8 {
        self.light_at(pos, false)
    }
    fn is_chunk_loaded(&self, pos: ChunkPos) -> bool {
        self.chunks.contains_key(&pos)
    }
    fn chunk_if_loaded(&self, pos: ChunkPos) -> Option<&Chunk> {
        self.chunks.get(&pos)
    }
    fn height_at(&self, x: i32, z: i32) -> u16 {
        match self.chunks.get(&ChunkPos::new(x >> 4, z >> 4)) {
            Some(c) => c.heightmap[(((z & 15) * 16) + (x & 15)) as usize],
            None => 0,
        }
    }
}

impl ChunkStore {
    #[inline]
    fn light_at(&self, pos: BlockPos, sky: bool) -> u8 {
        if !(0..256).contains(&pos.y) {
            return 0;
        }
        let c = match self.chunks.get(&pos.chunk_pos()) {
            Some(c) => c,
            None => return 0,
        };
        // pos.y ∈ 0..256 here, so (pos.y >> 4) is provably in 0..16:
        // direct indexing is identical to section()'s checked lookup.
        match &c.sections[(pos.y >> 4) as usize] {
            Some(s) => {
                let (x, y, z) = ((pos.x & 15) as u8, (pos.y & 15) as u8, (pos.z & 15) as u8);
                if sky {
                    s.get_sky_light(x, y, z)
                } else {
                    s.get_block_light(x, y, z)
                }
            }
            None => 0,
        }
    }
}

impl WorldAccessMut for ChunkStore {
    fn set_block(&mut self, pos: BlockPos, s: BlockState) -> Result<(), WorldError> {
        if !(0..256).contains(&pos.y) {
            return Err(WorldError::OutOfRangeY(pos.y));
        }
        let cp = pos.chunk_pos();
        let c = self
            .chunks
            .get_mut(&cp)
            .ok_or(WorldError::ChunkNotLoaded(cp))?;
        c.set((pos.x & 15) as u8, pos.y as u16, (pos.z & 15) as u8, s)
    }
    fn set_sky_light(&mut self, pos: BlockPos, v: u8) -> Result<(), WorldError> {
        self.set_light(pos, v, true)
    }
    fn set_block_light(&mut self, pos: BlockPos, v: u8) -> Result<(), WorldError> {
        self.set_light(pos, v, false)
    }
}

impl ChunkStore {
    #[inline]
    fn set_light(&mut self, pos: BlockPos, v: u8, sky: bool) -> Result<(), WorldError> {
        if v > 15 {
            return Err(WorldError::InvalidLight(v));
        }
        if !(0..256).contains(&pos.y) {
            return Err(WorldError::OutOfRangeY(pos.y));
        }
        let cp = pos.chunk_pos();
        let c = self
            .chunks
            .get_mut(&cp)
            .ok_or(WorldError::ChunkNotLoaded(cp))?;
        let s = c.ensure_section((pos.y >> 4) as u8);
        let (x, y, z) = ((pos.x & 15) as u8, (pos.y & 15) as u8, (pos.z & 15) as u8);
        // v <= 15 was proven above, so the re-validation inside
        // set_{sky,block}_light could never fail here; write directly.
        let i = idx(x, y, z);
        if sky {
            set_nibble(&mut s.sky_light, i, v);
        } else {
            set_nibble(&mut s.block_light, i, v);
        }
        Ok(())
    }
}

impl ChunkStorage for ChunkStore {
    fn insert_chunk(&mut self, c: Chunk) -> Option<Chunk> {
        self.chunks.insert(c.pos, c)
    }
    fn remove_chunk(&mut self, pos: ChunkPos) -> Option<Chunk> {
        self.chunks.remove(&pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc189_core::BlockId;

    #[test]
    fn section_block_and_meta_nibbles() {
        let mut s = Section::new(0);
        s.set_block(1, 2, 3, BlockState::new(BlockId(35), 14));
        assert_eq!(s.get_block(1, 2, 3), BlockState::new(BlockId(35), 14));
        assert_eq!(s.get_block(0, 0, 0), BlockState::AIR);
        // idx = 2*256+3*16+1 = 561 (odd) -> HIGH nibble of byte 280.
        let i = idx(1, 2, 3);
        assert_eq!(i, 561);
        assert_eq!(s.data[i >> 1] >> 4, 14);
        assert_eq!(s.blocks[i], 35);
        // Neighbour even index shares the byte's low nibble.
        s.set_block(0, 2, 3, BlockState::new(BlockId(1), 5));
        assert_eq!(s.data[280] & 0xF, 5);
        assert_eq!(s.get_block(1, 2, 3).meta(), 14);
    }

    #[test]
    fn section_light_nibbles_and_validation() {
        let mut s = Section::new(4);
        s.set_sky_light(15, 15, 15, 15).unwrap();
        s.set_block_light(15, 15, 15, 3).unwrap();
        assert_eq!(s.get_sky_light(15, 15, 15), 15);
        assert_eq!(s.get_block_light(15, 15, 15), 3);
        assert_eq!(
            s.set_sky_light(0, 0, 0, 16),
            Err(WorldError::InvalidLight(16))
        );
    }

    #[test]
    fn chunk_sparse_sections_and_air() {
        let mut c = Chunk::new(ChunkPos::new(-1, 2));
        assert_eq!(c.allocated_sections(), 0);
        assert_eq!(c.get(0, 0, 0), BlockState::AIR);
        // Setting air into absent section allocates nothing.
        c.set(3, 100, 4, BlockState::AIR).unwrap();
        assert_eq!(c.allocated_sections(), 0);
        c.set(3, 100, 4, BlockState::new(BlockId(1), 0)).unwrap();
        assert_eq!(c.allocated_sections(), 1);
        assert_eq!(c.get(3, 100, 4), BlockState::new(BlockId(1), 0));
        assert_eq!(
            c.set(0, 256, 0, BlockState::AIR),
            Err(WorldError::OutOfRangeY(256))
        );
        assert_eq!(c.get(0, 256, 0), BlockState::AIR);
    }

    #[test]
    fn chunk_biome_raw_preserved() {
        let mut c = Chunk::new(ChunkPos::new(0, 0));
        c.set_biome(1, 2, BiomeId::from_raw_u8(129));
        assert_eq!(c.biome(1, 2).to_raw_u8(), 129);
        assert_eq!(c.biomes[2 * 16 + 1], -127);
    }

    #[test]
    fn store_world_access_missing_vs_loaded() {
        let mut store = ChunkStore::new();
        let p = BlockPos::new(-1, 64, -1); // chunk (-1,-1)
        assert!(!store.is_chunk_loaded(ChunkPos::new(-1, -1)));
        assert_eq!(store.block(p), BlockState::AIR);
        assert_eq!(store.biome(-1, -1), BiomeId(0));
        assert_eq!(
            store.set_block(p, BlockState::new(BlockId(1), 0)),
            Err(WorldError::ChunkNotLoaded(ChunkPos::new(-1, -1)))
        );

        let mut c = Chunk::new(ChunkPos::new(-1, -1));
        c.set(15, 64, 15, BlockState::new(BlockId(50), 0)).unwrap();
        c.set_biome(15, 15, BiomeId::from_raw_u8(129));
        c.heightmap[15 * 16 + 15] = 65;
        assert!(store.insert_chunk(c).is_none());
        assert!(store.is_chunk_loaded(ChunkPos::new(-1, -1)));
        assert_eq!(store.block(p), BlockState::new(BlockId(50), 0));
        assert_eq!(store.biome(-1, -1).to_raw_u8(), 129);
        assert_eq!(store.height_at(-1, -1), 65);

        store.set_sky_light(p, 12).unwrap();
        assert_eq!(store.sky_light(p), 12);
        assert_eq!(
            store.set_block_light(p, 16),
            Err(WorldError::InvalidLight(16))
        );
        assert_eq!(
            store.set_block(BlockPos::new(0, 300, 0), BlockState::AIR),
            Err(WorldError::OutOfRangeY(300))
        );

        let removed = store.remove_chunk(ChunkPos::new(-1, -1)).unwrap();
        assert_eq!(removed.pos, ChunkPos::new(-1, -1));
        assert!(store.is_empty());
    }

    #[test]
    fn loaded_positions_sorted_by_x_then_z() {
        // Wave 7 I7: enumeration for eviction candidates + the fluid
        // cache scan; sorted `(x, z)` asc regardless of insert order.
        let mut store = ChunkStore::new();
        assert!(store.loaded_positions().is_empty());
        for pos in [
            ChunkPos::new(2, -1),
            ChunkPos::new(-1, 5),
            ChunkPos::new(2, -3),
            ChunkPos::new(-1, -5),
            ChunkPos::new(0, 0),
        ] {
            let _ = store.insert_chunk(Chunk::new(pos));
        }
        assert_eq!(
            store.loaded_positions(),
            vec![
                ChunkPos::new(-1, -5),
                ChunkPos::new(-1, 5),
                ChunkPos::new(0, 0),
                ChunkPos::new(2, -3),
                ChunkPos::new(2, -1),
            ]
        );
        let _ = store.remove_chunk(ChunkPos::new(0, 0));
        assert_eq!(store.loaded_positions().len(), 4);
        assert!(!store.loaded_positions().contains(&ChunkPos::new(0, 0)));
    }
}
