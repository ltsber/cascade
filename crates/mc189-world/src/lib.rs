//! 1.8.9 chunk model + world-access traits.
//!
//! Logical storage layout (self-tested against a known asymmetric
//! chunk before any golden claim):
//!   section-local index `idx = (y&15)*256 + (z&15)*16 + (x&15)`;
//!   nibble arrays: byte `idx>>1`, even idx = LOW nibble, odd = HIGH nibble
//!   (Anvil storage spec; Protocol-47 wire packing may differ:
//!   even=HIGH there. Keep contexts separate.)
//! In memory, section cells use palette/direct block storage and
//! light planes use a zero/uniform/nibbles encoding; the logical
//! layout above is unchanged and is what the expansion accessors
//! (`Section::block_id_bytes`, `Section::data_nibbles`,
//! `Section::block_light_nibbles`, `Section::sky_light_nibbles`)
//! and `Section::iter_blocks` expose.
//!
//! Sections are sparse (`None` = absent). Absent section reads as all-air;
//! light queries on absent sections return 0 in v1 (provisional — the
//! mesher snapshot layer will apply heightmap rules when it lands).
//! Unknown chunk NBT keys are preserved opaquely in `Chunk::extra_nbt`
//! so load→save never drops Forge/mod data. `TileEntities` is the one
//! formerly-opaque key now parsed into typed storage: `Chunk` holds
//! block-entity compounds keyed by world position (see
//! `Chunk::set_tile_entity`); the Anvil layer owns the on-disk shape.

use mc189_core::{BiomeId, BlockPos, BlockState, ChunkPos};
use mc189_nbt::Tag;
use std::collections::{BTreeMap, HashMap};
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

/// Number of cells in one section (16³).
const SECTION_CELLS: usize = 4096;

/// Distinct-state count above which block storage switches from a
/// packed palette to direct `u16` cells. A palette for ≤2048 states
/// needs ≤11 bits/cell (≤5.6 KiB); beyond that the per-cell unpack
/// cost stops paying for its size, and near-random sections (the
/// only realistic occupants of this range) read faster direct.
const DIRECT_THRESHOLD: usize = 2048;

/// Bits needed to index `len` palette entries (`len >= 2`): the bit
/// length of the largest index, `len - 1`.
fn bits_for_palette(len: usize) -> u8 {
    debug_assert!(len >= 2);
    32 - (len as u32 - 1).leading_zeros() as u8
}

#[inline]
fn packed_words(bits: u8) -> usize {
    (SECTION_CELLS * bits as usize).div_ceil(64)
}

#[inline]
fn packed_mask(bits: u8) -> u32 {
    debug_assert!((1..=12).contains(&bits));
    (1u32 << bits) - 1
}

/// Read the `i`-th packed palette index, LSB-first across `u64`
/// words; values straddle the word boundary when `off + bits > 64`.
#[inline]
fn get_packed(data: &[u64], bits: u8, i: usize) -> u32 {
    let bit = i * bits as usize;
    let word = bit / 64;
    let off = (bit % 64) as u32;
    let mut v = data[word] >> off;
    if off + bits as u32 > 64 {
        v |= data[word + 1] << (64 - off);
    }
    (v as u32) & packed_mask(bits)
}

#[inline]
fn set_packed(data: &mut [u64], bits: u8, i: usize, v: u32) {
    debug_assert!(v <= packed_mask(bits));
    let bit = i * bits as usize;
    let word = bit / 64;
    let off = (bit % 64) as u32;
    let mask = packed_mask(bits) as u64;
    data[word] = (data[word] & !(mask << off)) | ((v as u64 & mask) << off);
    if off + bits as u32 > 64 {
        let hi_bits = off + bits as u32 - 64;
        let hi_mask = (1u64 << hi_bits) - 1;
        data[word + 1] = (data[word + 1] & !hi_mask) | ((v as u64 >> (64 - off)) & hi_mask);
    }
}

/// The enumerable cell encoding of a block state as stored in a
/// section: id truncated to `u8`, meta to the low nibble. This is
/// exactly what the dense id+meta arrays preserved, so palette and
/// direct entries both hold this normalized form.
#[inline]
fn normalize_state(s: BlockState) -> BlockState {
    BlockState::new(s.id(), s.meta())
}

/// Block cells of one section, encoded at the width the contents
/// need: a single repeated state, a palette of packed indices, or
/// direct `u16` raws. All variants decode to the same logical
/// 4096-cell array; equality and iteration are logical, never
/// representation-based.
#[derive(Debug, Clone, PartialEq, Eq)]
enum BlockStorage {
    Single(BlockState),
    Paletted {
        palette: Vec<BlockState>,
        bits: u8,
        data: Vec<u64>,
    },
    Direct(Box<[u16; SECTION_CELLS]>),
}

impl BlockStorage {
    #[inline]
    fn get_idx(&self, i: usize) -> BlockState {
        match self {
            BlockStorage::Single(s) => *s,
            BlockStorage::Paletted {
                palette,
                bits,
                data,
            } => palette[get_packed(data, *bits, i) as usize],
            BlockStorage::Direct(cells) => BlockState::from_raw(cells[i]),
        }
    }

    fn set_idx(&mut self, i: usize, state: BlockState) {
        match self {
            BlockStorage::Single(s) => {
                if *s != state {
                    let old = *s;
                    let mut data = vec![0u64; packed_words(1)];
                    set_packed(&mut data, 1, i, 1);
                    *self = BlockStorage::Paletted {
                        palette: vec![old, state],
                        bits: 1,
                        data,
                    };
                }
            }
            BlockStorage::Paletted {
                palette,
                bits,
                data,
            } => {
                if let Some(pos) = palette.iter().position(|&p| p == state) {
                    set_packed(data, *bits, i, pos as u32);
                    return;
                }
                if palette.len() >= DIRECT_THRESHOLD {
                    // Promote: materialize direct cells, then write.
                    let mut cells = Box::new([0u16; SECTION_CELLS]);
                    for (cell, slot) in cells.iter_mut().enumerate() {
                        *slot = palette[get_packed(data, *bits, cell) as usize].raw();
                    }
                    cells[i] = state.raw();
                    *self = BlockStorage::Direct(cells);
                    return;
                }
                palette.push(state);
                if palette.len() > (1usize << *bits) {
                    // Index space grew: repack every cell one bit wider.
                    let new_bits = *bits + 1;
                    let mut new_data = vec![0u64; packed_words(new_bits)];
                    for cell in 0..SECTION_CELLS {
                        let v = get_packed(data, *bits, cell);
                        set_packed(&mut new_data, new_bits, cell, v);
                    }
                    *bits = new_bits;
                    *data = new_data;
                }
                let pos = palette.len() - 1;
                set_packed(data, *bits, i, pos as u32);
            }
            BlockStorage::Direct(cells) => cells[i] = state.raw(),
        }
    }

    /// Build the narrowest encoding of a normalized cell array.
    fn from_cells(cells: &[u16; SECTION_CELLS]) -> Self {
        // Raw -> palette index table (raws are 12-bit by construction).
        let mut table = [-1i32; 4096];
        let mut palette: Vec<BlockState> = Vec::new();
        for &raw in cells.iter() {
            if table[raw as usize] < 0 {
                table[raw as usize] = palette.len() as i32;
                palette.push(BlockState::from_raw(raw));
            }
        }
        if palette.len() == 1 {
            return BlockStorage::Single(palette[0]);
        }
        if palette.len() > DIRECT_THRESHOLD {
            return BlockStorage::Direct(Box::new(*cells));
        }
        let bits = bits_for_palette(palette.len());
        let mut data = vec![0u64; packed_words(bits)];
        for (i, &raw) in cells.iter().enumerate() {
            set_packed(&mut data, bits, i, table[raw as usize] as u32);
        }
        BlockStorage::Paletted {
            palette,
            bits,
            data,
        }
    }

    /// Logical equality: same 4096 cells, regardless of encoding.
    /// Derived equality is the fast path for identical encodings.
    fn logical_eq(&self, other: &Self) -> bool {
        if self == other {
            return true;
        }
        (0..SECTION_CELLS).all(|i| self.get_idx(i) == other.get_idx(i))
    }

    /// Heap bytes held by this storage (palette capacity included).
    fn stored_bytes(&self) -> usize {
        match self {
            BlockStorage::Single(_) => 0,
            BlockStorage::Paletted { palette, data, .. } => {
                palette.capacity() * size_of::<BlockState>() + data.capacity() * size_of::<u64>()
            }
            BlockStorage::Direct(_) => SECTION_CELLS * size_of::<u16>(),
        }
    }
}

/// One light plane of a section (block or sky), holding 4096
/// nibble values. Uniform planes — including the all-zero plane
/// that dominates block light — carry no array at all; the first
/// write of a different value materializes the nibble array filled
/// with the uniform value. Reads are representation-independent.
#[derive(Debug, Clone)]
pub enum LightPlane {
    Zero,
    Uniform(u8),
    Nibbles(Box<[u8; 2048]>),
}

impl LightPlane {
    #[inline]
    pub(crate) fn get_idx(&self, i: usize) -> u8 {
        match self {
            LightPlane::Zero => 0,
            LightPlane::Uniform(v) => *v,
            LightPlane::Nibbles(a) => get_nibble(a, i),
        }
    }

    pub(crate) fn set_idx(&mut self, i: usize, v: u8) {
        debug_assert!(v <= 15);
        let needs_promote = match self {
            LightPlane::Zero => v != 0,
            LightPlane::Uniform(u) => *u != v,
            LightPlane::Nibbles(_) => false,
        };
        if needs_promote {
            let mut arr = self.to_nibbles();
            set_nibble(&mut arr, i, v);
            *self = LightPlane::Nibbles(arr);
        } else if let LightPlane::Nibbles(a) = self {
            set_nibble(a, i, v);
        }
    }

    fn from_nibbles(arr: [u8; 2048]) -> Self {
        let v0 = get_nibble(&arr, 0);
        if (1..SECTION_CELLS).all(|i| get_nibble(&arr, i) == v0) {
            if v0 == 0 {
                LightPlane::Zero
            } else {
                LightPlane::Uniform(v0)
            }
        } else {
            LightPlane::Nibbles(Box::new(arr))
        }
    }

    /// Expand to the packed nibble array (even idx = LOW nibble).
    pub(crate) fn to_nibbles(&self) -> Box<[u8; 2048]> {
        match self {
            LightPlane::Zero => Box::new([0; 2048]),
            LightPlane::Uniform(v) => Box::new([v | (v << 4); 2048]),
            LightPlane::Nibbles(a) => a.clone(),
        }
    }

    fn stored_bytes(&self) -> usize {
        match self {
            LightPlane::Zero | LightPlane::Uniform(_) => 0,
            LightPlane::Nibbles(_) => 2048,
        }
    }
}

impl PartialEq for LightPlane {
    /// Logical equality: same 4096 values, regardless of encoding
    /// (`Zero` ≡ `Uniform(0)` ≡ all-zero nibbles).
    fn eq(&self, other: &Self) -> bool {
        let uniform = |p: &LightPlane| match p {
            LightPlane::Zero => Some(0),
            LightPlane::Uniform(v) => Some(*v),
            LightPlane::Nibbles(_) => None,
        };
        match (uniform(self), uniform(other)) {
            (Some(a), Some(b)) => a == b,
            (Some(v), None) => (0..SECTION_CELLS).all(|i| other.get_idx(i) == v),
            (None, Some(v)) => (0..SECTION_CELLS).all(|i| self.get_idx(i) == v),
            (None, None) => self.eq_nibbles(other),
        }
    }
}

impl LightPlane {
    fn eq_nibbles(&self, other: &Self) -> bool {
        match (self, other) {
            (LightPlane::Nibbles(a), LightPlane::Nibbles(b)) => a == b,
            // Unreachable: called only when neither side is uniform-free
            // is false; kept total by falling back to per-cell compare.
            _ => (0..SECTION_CELLS).all(|i| self.get_idx(i) == other.get_idx(i)),
        }
    }
}

impl Eq for LightPlane {}

/// One 16×16×16 section: block states in palette/direct storage,
/// block/sky light in singleton-aware planes. Logical contents are
/// identical to the dense id+meta+nibble arrays this replaces;
/// [`Section::stored_bytes`] reports the heap actually held.
#[derive(Debug, Clone)]
pub struct Section {
    pub y: u8,
    blocks: BlockStorage,
    block_light: LightPlane,
    sky_light: LightPlane,
    /// Derived counter: cells whose block id is a fluid (8..=11).
    /// Maintained in [`Section::set_block`] (the single write funnel)
    /// and computed in [`Section::from_anvil_arrays`]; never
    /// serialized. Lets rebuilds skip fluid-free sections without
    /// scanning their cells.
    fluid_count: u16,
    /// Derived counter: cells emitting light (emission > 0 in the
    /// classic table). Maintained in the same write funnel as
    /// `fluid_count`; lets block-light recomputes skip emitter-free
    /// neighbourhoods in O(sections) instead of scanning cells.
    emitter_count: u16,
}

#[inline]
fn is_fluid_id(id: u8) -> bool {
    matches!(id, 8..=11)
}

impl PartialEq for Section {
    /// Logical equality: same `y`, same 4096 block cells, same
    /// light values — encodings may differ freely.
    fn eq(&self, other: &Self) -> bool {
        self.y == other.y
            && self.blocks.logical_eq(&other.blocks)
            && self.block_light == other.block_light
            && self.sky_light == other.sky_light
    }
}

impl Eq for Section {}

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
            blocks: BlockStorage::Single(BlockState::AIR),
            block_light: LightPlane::Zero,
            sky_light: LightPlane::Zero,
            fluid_count: 0,
            emitter_count: 0,
        }
    }

    /// Build from the dense on-disk arrays (Anvil `Blocks`/`Data`/
    /// `BlockLight`/`SkyLight`, even idx = LOW nibble). The
    /// narrowest encoding of the same logical contents is chosen.
    pub fn from_anvil_arrays(
        y: u8,
        blocks: &[u8; 4096],
        data: &[u8; 2048],
        block_light: &[u8; 2048],
        sky_light: &[u8; 2048],
    ) -> Self {
        let mut cells = [0u16; SECTION_CELLS];
        let mut fluid_count = 0u16;
        let mut emitter_count = 0u16;
        for (i, cell) in cells.iter_mut().enumerate() {
            *cell = ((blocks[i] as u16) << 4) | get_nibble(data, i) as u16;
            if is_fluid_id(blocks[i]) {
                fluid_count += 1;
            }
            if crate::lighting::emission_table(BlockState::from_raw(*cell)) > 0 {
                emitter_count += 1;
            }
        }
        Self {
            y,
            blocks: BlockStorage::from_cells(&cells),
            block_light: LightPlane::from_nibbles(*block_light),
            sky_light: LightPlane::from_nibbles(*sky_light),
            fluid_count,
            emitter_count,
        }
    }

    #[inline]
    pub fn get_block(&self, x: u8, y: u8, z: u8) -> BlockState {
        self.blocks.get_idx(idx(x, y, z))
    }

    #[inline]
    pub fn set_block(&mut self, x: u8, y: u8, z: u8, s: BlockState) {
        // Normalizing here preserves the dense arrays' truncation
        // of raw bits above the 12-bit id+meta form.
        let s = normalize_state(s);
        let i = idx(x, y, z);
        let old_state = self.blocks.get_idx(i);
        let old_fluid = is_fluid_id(old_state.id().get());
        let new_fluid = is_fluid_id(s.id().get());
        match (old_fluid, new_fluid) {
            (false, true) => self.fluid_count += 1,
            (true, false) => {
                debug_assert!(self.fluid_count > 0);
                self.fluid_count -= 1;
            }
            _ => {}
        }
        let old_emitter = crate::lighting::emission_table(old_state) > 0;
        let new_emitter = crate::lighting::emission_table(s) > 0;
        match (old_emitter, new_emitter) {
            (false, true) => self.emitter_count += 1,
            (true, false) => {
                debug_assert!(self.emitter_count > 0);
                self.emitter_count -= 1;
            }
            _ => {}
        }
        self.blocks.set_idx(i, s);
    }

    /// Derived fluid-cell count (block ids 8..=11) for this section,
    /// maintained on every [`Section::set_block`].
    #[inline]
    pub fn fluid_count(&self) -> u16 {
        self.fluid_count
    }

    /// Derived emitter-cell count (emission > 0), maintained on
    /// every [`Section::set_block`].
    #[inline]
    pub fn emitter_count(&self) -> u16 {
        self.emitter_count
    }

    /// Whether the block-light plane is all zero (the common case
    /// for sections that never computed a lit neighbourhood).
    #[inline]
    pub fn block_light_is_zero(&self) -> bool {
        matches!(self.block_light, LightPlane::Zero | LightPlane::Uniform(0))
    }

    /// Whether this section contains any fluid cell. Rebuild scans
    /// (fluid-cell enumeration, spawn probes) skip sections for
    /// which this is false.
    #[inline]
    pub fn has_fluid(&self) -> bool {
        self.fluid_count > 0
    }

    /// Legacy predicate: every cell's block *id* is air (meta
    /// ignored), matching the dense-array check it replaces.
    pub fn is_all_air(&self) -> bool {
        match &self.blocks {
            BlockStorage::Single(s) => s.id().get() == 0,
            BlockStorage::Paletted {
                palette,
                bits,
                data,
            } => (0..SECTION_CELLS)
                .all(|i| palette[get_packed(data, *bits, i) as usize].id().get() == 0),
            BlockStorage::Direct(cells) => cells.iter().all(|&c| c >> 4 == 0),
        }
    }

    /// All 4096 block states in section index order
    /// (`(y&15)*256 + (z&15)*16 + (x&15)`).
    pub fn iter_blocks(&self) -> impl Iterator<Item = BlockState> + '_ {
        (0..SECTION_CELLS).map(|i| self.blocks.get_idx(i))
    }

    /// Expand to the dense block-id array (Anvil `Blocks` bytes).
    pub fn block_id_bytes(&self) -> Box<[u8; 4096]> {
        let mut out = Box::new([0u8; 4096]);
        for (i, slot) in out.iter_mut().enumerate() {
            *slot = self.blocks.get_idx(i).id().get();
        }
        out
    }

    /// Expand to the dense meta nibble array (Anvil `Data` bytes,
    /// even idx = LOW nibble).
    pub fn data_nibbles(&self) -> Box<[u8; 2048]> {
        let mut out = Box::new([0u8; 2048]);
        for i in 0..SECTION_CELLS {
            set_nibble(&mut out, i, self.blocks.get_idx(i).meta());
        }
        out
    }

    /// Expand the block-light plane to its nibble array.
    pub fn block_light_nibbles(&self) -> Box<[u8; 2048]> {
        self.block_light.to_nibbles()
    }

    /// Expand the sky-light plane to its nibble array.
    pub fn sky_light_nibbles(&self) -> Box<[u8; 2048]> {
        self.sky_light.to_nibbles()
    }

    /// Heap bytes held by this section's block and light storage
    /// (inline `Section` size excluded). A fresh section holds 0.
    pub fn stored_bytes(&self) -> usize {
        self.blocks.stored_bytes() + self.block_light.stored_bytes() + self.sky_light.stored_bytes()
    }

    #[inline]
    pub fn get_block_light(&self, x: u8, y: u8, z: u8) -> u8 {
        self.block_light.get_idx(idx(x, y, z))
    }
    #[inline]
    pub fn get_sky_light(&self, x: u8, y: u8, z: u8) -> u8 {
        self.sky_light.get_idx(idx(x, y, z))
    }
    #[inline]
    pub fn set_block_light(&mut self, x: u8, y: u8, z: u8, v: u8) -> Result<(), WorldError> {
        if v > 15 {
            return Err(WorldError::InvalidLight(v));
        }
        self.block_light.set_idx(idx(x, y, z), v);
        Ok(())
    }
    #[inline]
    pub fn set_sky_light(&mut self, x: u8, y: u8, z: u8, v: u8) -> Result<(), WorldError> {
        if v > 15 {
            return Err(WorldError::InvalidLight(v));
        }
        self.sky_light.set_idx(idx(x, y, z), v);
        Ok(())
    }
}

/// A 16×256×16 chunk column. Sparse sections, raw biome bytes preserved,
/// heightmap stored as u16[256] in RAM (NBT IntArray conversion is the
/// Anvil layer's job). No live entities: saved entity NBT rides in
/// `extra_nbt`; block entities live in the tile-entity store
/// (`set_tile_entity`, kept entirely separate from section palettes,
/// which only encode block states).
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
    /// Block-entity (tile entity) compounds keyed by world position,
    /// in sorted-position order. `None` until the first entity is
    /// stored, so a chunk without block entities holds no heap here;
    /// removing the last entry restores `None`. Each value is the
    /// on-disk compound for the entity at that position (1.8.9 shape:
    /// `x`/`y`/`z`/`id` plus type fields — see the tile-entity
    /// accessors below); this crate stores it verbatim and never
    /// inspects its contents.
    tile_entities: Option<BTreeMap<BlockPos, Tag>>,
    /// Unknown Level-compound keys preserved verbatim (e.g. TileTicks,
    /// Entities). `TileEntities` no longer rides here — it is parsed
    /// into the tile-entity store above.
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
            tile_entities: None,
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
        // Precondition: `section_y <= 15` (valid section index; callers
        // compute `(pos.y >> 4) as u8` where `pos.y` is in `0..=255`).
        // No `& 15` mask: `ensure_section(16)` must not silently alias
        // section 0 (KD#19).
        let slot = &mut self.sections[section_y as usize];
        slot.get_or_insert_with(|| Box::new(Section::new(section_y)))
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

    /// Block entity stored at world position `pos`, if any. Positions
    /// outside this chunk never resolve here (see `set_tile_entity`).
    #[inline]
    pub fn tile_entity(&self, pos: BlockPos) -> Option<&Tag> {
        self.tile_entities.as_ref()?.get(&pos)
    }

    /// Mutable access to the block entity at `pos`. Never allocates:
    /// an absent entity (or an unused store) yields `None`.
    #[inline]
    pub fn tile_entity_mut(&mut self, pos: BlockPos) -> Option<&mut Tag> {
        self.tile_entities.as_mut()?.get_mut(&pos)
    }

    /// Store `tag` as the block entity at `pos`, returning the
    /// previously stored compound if any. The first store allocates
    /// the map; an unused chunk holds no heap for this store.
    ///
    /// Only positions inside this chunk are accepted: a position in
    /// another chunk stores nothing and returns `None` (the would-be
    /// compound is dropped), so the map can never carry a foreign key
    /// — the persistence layer relies on that when it writes the
    /// stored compounds back under this chunk. `tag` should be the
    /// entity's on-disk compound (a `Tag::Compound` carrying matching
    /// `x`/`y`/`z`/`id` keys); it is stored verbatim.
    pub fn set_tile_entity(&mut self, pos: BlockPos, tag: Tag) -> Option<Tag> {
        if pos.chunk_pos() != self.pos {
            return None;
        }
        self.tile_entities
            .get_or_insert_with(BTreeMap::new)
            .insert(pos, tag)
    }

    /// Remove the block entity at `pos`, returning its compound.
    /// Removing the last entry releases the map, restoring the
    /// no-heap state of a chunk that never had block entities.
    pub fn remove_tile_entity(&mut self, pos: BlockPos) -> Option<Tag> {
        let (old, empty) = {
            let map = self.tile_entities.as_mut()?;
            let old = map.remove(&pos);
            (old, map.is_empty())
        };
        if empty {
            self.tile_entities = None;
        }
        old
    }

    /// Drop every stored block entity and release the map.
    pub fn clear_tile_entities(&mut self) {
        self.tile_entities = None;
    }

    /// Number of block entities stored in this chunk.
    #[inline]
    pub fn tile_entity_count(&self) -> usize {
        self.tile_entities.as_ref().map_or(0, BTreeMap::len)
    }

    /// Every stored block entity as `(world position, compound)`, in
    /// ascending position order (the persistence layer's save order).
    /// Empty when no block entity was ever stored.
    pub fn tile_entities(&self) -> impl Iterator<Item = (BlockPos, &Tag)> + '_ {
        self.tile_entities
            .iter()
            .flat_map(|map| map.iter())
            .map(|(&pos, tag)| (pos, tag))
    }
}

/// Read-only world view (frozen semantics).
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
    /// blocking provide semantics — never silently air-drop).
    fn set_block(&mut self, pos: BlockPos, s: BlockState) -> Result<(), WorldError>;
    fn set_sky_light(&mut self, pos: BlockPos, v: u8) -> Result<(), WorldError>;
    fn set_block_light(&mut self, pos: BlockPos, v: u8) -> Result<(), WorldError>;
}

pub trait ChunkStorage: WorldAccessMut {
    fn insert_chunk(&mut self, c: Chunk) -> Option<Chunk>;
    fn remove_chunk(&mut self, pos: ChunkPos) -> Option<Chunk>;
}

/// HashMap-backed single-owner store (v1 threading model).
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
    /// (the eviction/fluid-scan enumeration API — the
    /// store previously exposed no way to list loaded chunks).
    pub fn loaded_positions(&self) -> Vec<ChunkPos> {
        let mut positions: Vec<ChunkPos> = self.chunks.keys().copied().collect();
        positions.sort_unstable();
        positions
    }
    /// Every fluid cell (block ids 8..=11) in every loaded chunk, as
    /// world `(x, y, z)`. Order matches a full scan: chunks in
    /// [`ChunkStore::loaded_positions`] order, then y, z, x ascending
    /// within the chunk. Sections with no fluid (per the maintained
    /// [`Section::fluid_count`]) are skipped without scanning their
    /// cells, so the cost is proportional to fluid-bearing sections
    /// plus one counter check per allocated section.
    pub fn fluid_cells(&self) -> Vec<(i32, i32, i32)> {
        let mut cells = Vec::new();
        for pos in self.loaded_positions() {
            let Some(chunk) = self.chunks.get(&pos) else {
                continue;
            };
            let base_x = pos.x * 16;
            let base_z = pos.z * 16;
            for sy in 0..16u8 {
                let Some(section) = chunk.section(sy) else {
                    continue;
                };
                if !section.has_fluid() {
                    continue;
                }
                for ly in 0..16u8 {
                    let wy = i32::from(sy) * 16 + i32::from(ly);
                    for lz in 0..16u8 {
                        for lx in 0..16u8 {
                            if is_fluid_id(section.get_block(lx, ly, lz).id().get()) {
                                cells.push((base_x + i32::from(lx), wy, base_z + i32::from(lz)));
                            }
                        }
                    }
                }
            }
        }
        cells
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
            s.sky_light.set_idx(i, v);
        } else {
            s.block_light.set_idx(i, v);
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
        // Dense expansion carries the same bytes the arrays held.
        assert_eq!(s.data_nibbles()[i >> 1] >> 4, 14);
        assert_eq!(s.block_id_bytes()[i], 35);
        // Neighbour even index shares the byte's low nibble.
        s.set_block(0, 2, 3, BlockState::new(BlockId(1), 5));
        assert_eq!(s.data_nibbles()[280] & 0xF, 5);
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
        // Enumeration for eviction candidates + the fluid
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

    // -- Palette / light-plane storage equivalence --------------------

    fn xorshift32(state: &mut u32) -> u32 {
        let mut x = *state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        *state = x;
        x
    }

    /// Section-local (x, y, z) for cell index `i`.
    fn coords(i: usize) -> (u8, u8, u8) {
        ((i & 15) as u8, ((i >> 8) & 15) as u8, ((i >> 4) & 15) as u8)
    }

    fn assert_section_matches_model(s: &Section, model: &[BlockState; 4096]) {
        for (i, &want) in model.iter().enumerate() {
            let (x, y, z) = coords(i);
            assert_eq!(s.get_block(x, y, z), want, "cell {i}");
        }
        assert!(s.iter_blocks().eq(model.iter().copied()));
        assert_eq!(
            s.is_all_air(),
            model.iter().all(|b| b.id().get() == 0),
            "is_all_air"
        );
        let ids = s.block_id_bytes();
        let data = s.data_nibbles();
        for i in 0..SECTION_CELLS {
            assert_eq!(ids[i], model[i].id().get(), "ids cell {i}");
            assert_eq!(get_nibble(&data, i), model[i].meta(), "data cell {i}");
        }
    }

    #[test]
    fn section_palette_random_roundtrip_matches_dense_model() {
        for distinct in [1usize, 2, 3, 16, 17, 32, 100, 257] {
            let mut rng = 0x1234_5678u32 ^ (distinct as u32).wrapping_mul(0x9E37_79B9);
            if rng == 0 {
                rng = 1;
            }
            let choices: Vec<BlockState> = (0..distinct)
                .map(|k| BlockState::from_raw(k as u16))
                .collect();
            let mut model = [BlockState::AIR; SECTION_CELLS];
            let mut s = Section::new(5);
            // Two random fill passes: the second overwrites cells in
            // an established palette (stale-entry path included).
            for _pass in 0..2 {
                for (i, slot) in model.iter_mut().enumerate() {
                    let st = choices[(xorshift32(&mut rng) as usize) % distinct];
                    *slot = st;
                    let (x, y, z) = coords(i);
                    s.set_block(x, y, z, st);
                }
                assert_section_matches_model(&s, &model);
            }
        }
        // Single non-air state: promotion is one-way, so the section
        // keeps a 2-entry 1-bit palette (516 heap bytes) rather than
        // demoting back to Single; contents are uniform stone.
        let mut s = Section::new(0);
        for i in 0..SECTION_CELLS {
            let (x, y, z) = coords(i);
            s.set_block(x, y, z, BlockState::new(BlockId(1), 0));
        }
        assert!(matches!(s.blocks, BlockStorage::Paletted { .. }));
        assert_eq!(s.stored_bytes(), 516);
        assert!(!s.is_all_air());
        assert!(s.iter_blocks().all(|b| b == BlockState::new(BlockId(1), 0)));
    }

    #[test]
    fn section_random_ops_match_dense_model() {
        for seed in [1u32, 7, 0xDEAD_BEEF] {
            let mut rng = seed;
            let mut s = Section::new(3);
            let mut blocks = [BlockState::AIR; SECTION_CELLS];
            let mut block_light = [0u8; SECTION_CELLS];
            let mut sky_light = [0u8; SECTION_CELLS];
            for _ in 0..8000 {
                let i = (xorshift32(&mut rng) % SECTION_CELLS as u32) as usize;
                let (x, y, z) = coords(i);
                match xorshift32(&mut rng) % 4 {
                    0 => {
                        let st =
                            BlockState::from_raw(((xorshift32(&mut rng) % 8192) as u16) & 0xFFF);
                        s.set_block(x, y, z, st);
                        blocks[i] = st;
                        assert_eq!(s.get_block(x, y, z), st);
                    }
                    1 => {
                        let v = (xorshift32(&mut rng) % 16) as u8;
                        s.set_block_light(x, y, z, v).unwrap();
                        block_light[i] = v;
                        assert_eq!(s.get_block_light(x, y, z), v);
                    }
                    2 => {
                        let v = (xorshift32(&mut rng) % 16) as u8;
                        s.set_sky_light(x, y, z, v).unwrap();
                        sky_light[i] = v;
                        assert_eq!(s.get_sky_light(x, y, z), v);
                    }
                    _ => {
                        assert_eq!(s.get_block(x, y, z), blocks[i]);
                        assert_eq!(s.get_block_light(x, y, z), block_light[i]);
                        assert_eq!(s.get_sky_light(x, y, z), sky_light[i]);
                    }
                }
            }
            assert_section_matches_model(&s, &blocks);
            let bl = s.block_light_nibbles();
            let sl = s.sky_light_nibbles();
            for i in 0..SECTION_CELLS {
                assert_eq!(get_nibble(&bl, i), block_light[i], "block light {i}");
                assert_eq!(get_nibble(&sl, i), sky_light[i], "sky light {i}");
            }
            assert_eq!(
                s.set_block_light(0, 0, 0, 16),
                Err(WorldError::InvalidLight(16))
            );
            assert_eq!(
                s.set_sky_light(15, 15, 15, 16),
                Err(WorldError::InvalidLight(16))
            );
        }
    }

    #[test]
    fn section_logical_equality_across_encodings() {
        let states = [
            BlockState::AIR,
            BlockState::new(BlockId(1), 0),
            BlockState::new(BlockId(3), 2),
            BlockState::new(BlockId(35), 14),
            BlockState::new(BlockId(50), 7),
        ];
        let mut model = [BlockState::AIR; SECTION_CELLS];
        // Incremental build (first-use palette order).
        let mut a = Section::new(2);
        for i in 0..SECTION_CELLS {
            let st = states[i % states.len()];
            model[i] = st;
            let (x, y, z) = coords(i);
            a.set_block(x, y, z, st);
            a.set_sky_light(x, y, z, 15).unwrap();
        }
        // Bulk build from dense arrays (sky becomes Uniform(15)).
        let mut ids = [0u8; 4096];
        let mut data = [0u8; 2048];
        for i in 0..SECTION_CELLS {
            ids[i] = model[i].id().get();
            set_nibble(&mut data, i, model[i].meta());
        }
        let b = Section::from_anvil_arrays(2, &ids, &data, &[0; 2048], &[0xFF; 2048]);
        assert_eq!(a, b);
        // Stale palette entries (overwrite then restore) compare equal.
        let mut c = a.clone();
        c.set_block(0, 0, 0, BlockState::new(BlockId(1), 0));
        let (x, y, z) = coords(0);
        c.set_block(x, y, z, model[0]);
        assert_eq!(a, c);
        // Differing y, cell, or light value breaks equality.
        let mut d = a.clone();
        d.y = 3;
        assert_ne!(a, d);
        let mut e = a.clone();
        e.set_block(0, 0, 0, BlockState::new(BlockId(1), 0));
        assert_ne!(a, e);
        let mut f = a.clone();
        f.set_block_light(0, 0, 0, 1).unwrap();
        assert_ne!(a, f);
        // Zero plane ≡ Uniform(0) ≡ all-zero nibbles.
        let fresh = Section::new(9);
        let bulk_zero =
            Section::from_anvil_arrays(9, &[0; 4096], &[0; 2048], &[0; 2048], &[0; 2048]);
        let mut rewritten = bulk_zero.clone();
        rewritten.set_block_light(0, 0, 0, 7).unwrap();
        rewritten.set_block_light(0, 0, 0, 0).unwrap();
        assert_eq!(fresh, bulk_zero);
        assert_eq!(fresh, rewritten);
        assert_eq!(fresh.stored_bytes(), 0);
    }

    #[test]
    fn section_light_singleton_promotes_on_write() {
        let mut s = Section::new(0);
        assert_eq!(s.stored_bytes(), 0);
        // Writing the singleton value allocates nothing.
        s.set_sky_light(0, 0, 0, 0).unwrap();
        assert_eq!(s.stored_bytes(), 0);
        // First differing write materializes the plane; other cells
        // keep the previous uniform value.
        s.set_sky_light(15, 15, 15, 15).unwrap();
        assert_eq!(s.sky_light.stored_bytes(), 2048);
        assert_eq!(s.get_sky_light(0, 0, 0), 0);
        assert_eq!(s.get_sky_light(15, 15, 15), 15);
        assert_eq!(s.get_sky_light(1, 1, 1), 0);
        assert_eq!(s.get_block_light(15, 15, 15), 0);
        assert_eq!(s.block_light.stored_bytes(), 0);
        // Uniform bulk planes stay array-free until written.
        let mut u =
            Section::from_anvil_arrays(0, &[0; 4096], &[0; 2048], &[0; 2048], &[0xFF; 2048]);
        assert_eq!(u.stored_bytes(), 0);
        for &(x, y, z) in &[(0u8, 0u8, 0u8), (15, 15, 15), (15, 0, 15), (0, 15, 0)] {
            assert_eq!(u.get_sky_light(x, y, z), 15, "uniform cell {x},{y},{z}");
        }
        u.set_sky_light(0, 0, 0, 3).unwrap();
        assert_eq!(u.get_sky_light(0, 0, 0), 3);
        assert_eq!(u.get_sky_light(15, 15, 15), 15);
        assert_eq!(u.stored_bytes(), 2048);
        assert_eq!(
            u.set_sky_light(0, 0, 0, 255),
            Err(WorldError::InvalidLight(255))
        );
    }

    #[test]
    fn section_direct_fallback_over_threshold() {
        // 3000 distinct raws via bulk build.
        let mut ids = [0u8; 4096];
        let mut data = [0u8; 2048];
        let mut model = [BlockState::AIR; SECTION_CELLS];
        for i in 0..SECTION_CELLS {
            let raw = (i % 3000) as u16;
            model[i] = BlockState::from_raw(raw);
            ids[i] = (raw >> 4) as u8;
            set_nibble(&mut data, i, (raw & 0xF) as u8);
        }
        let s = Section::from_anvil_arrays(1, &ids, &data, &[0; 2048], &[0; 2048]);
        assert!(matches!(s.blocks, BlockStorage::Direct(_)));
        assert_eq!(s.stored_bytes(), 8192);
        assert_section_matches_model(&s, &model);
        // Incremental promotion at the same threshold.
        let mut t = Section::new(1);
        let mut model_t = [BlockState::AIR; SECTION_CELLS];
        for (i, slot) in model_t[..3000].iter_mut().enumerate() {
            *slot = BlockState::from_raw(i as u16);
            let (x, y, z) = coords(i);
            t.set_block(x, y, z, *slot);
        }
        assert!(matches!(t.blocks, BlockStorage::Direct(_)));
        t.set_block(15, 15, 15, BlockState::new(BlockId(1), 9));
        model_t[SECTION_CELLS - 1] = BlockState::new(BlockId(1), 9);
        assert_section_matches_model(&t, &model_t);
    }

    #[test]
    fn chunk_store_light_at_world_bounds() {
        let mut store = ChunkStore::new();
        assert!(store
            .insert_chunk(Chunk::new(ChunkPos::new(0, 0)))
            .is_none());
        let top = BlockPos::new(15, 255, 15);
        store.set_sky_light(top, 15).unwrap();
        store.set_block_light(BlockPos::new(0, 0, 0), 9).unwrap();
        assert_eq!(store.sky_light(top), 15);
        assert_eq!(store.block_light(BlockPos::new(0, 0, 0)), 9);
        assert_eq!(store.sky_light(BlockPos::new(0, 0, 0)), 0);
        assert_eq!(
            store.set_sky_light(BlockPos::new(0, 256, 0), 1),
            Err(WorldError::OutOfRangeY(256))
        );
        assert_eq!(store.sky_light(BlockPos::new(0, 256, 0)), 0);
    }

    #[test]
    fn typical_terrain_section_stored_bytes() {
        // Layered surface section: stone, dirt, grass, sparse water,
        // air above; sky light 15 at/above the grass line.
        let mut s = Section::new(4);
        for i in 0..SECTION_CELLS {
            let (x, y, z) = coords(i);
            let st = match y {
                0..=9 => BlockState::new(BlockId(1), 0),
                10..=12 => BlockState::new(BlockId(3), 0),
                13 => BlockState::new(BlockId(2), 0),
                14 if i % 97 == 0 => BlockState::new(BlockId(9), 0),
                _ => BlockState::AIR,
            };
            s.set_block(x, y, z, st);
            let sky = if y >= 13 { 15 } else { 0 };
            s.set_sky_light(x, y, z, sky).unwrap();
        }
        let kind = match &s.blocks {
            BlockStorage::Single(_) => "single",
            BlockStorage::Paletted { bits, palette, .. } => {
                eprintln!(
                    "terrain blocks: paletted bits={bits} palette={} heap={}",
                    palette.len(),
                    s.blocks.stored_bytes()
                );
                "paletted"
            }
            BlockStorage::Direct(_) => "direct",
        };
        eprintln!(
            "typical terrain section: kind={kind} stored_bytes={} \
             (dense arrays held 10240)",
            s.stored_bytes()
        );
        // 5 states -> 3 bits/cell, plus one materialized sky plane.
        assert!(s.stored_bytes() < 10240 / 2);
        assert_eq!(s.get_block(0, 13, 0), BlockState::new(BlockId(2), 0));
        assert_eq!(s.get_sky_light(0, 13, 0), 15);
        assert_eq!(s.get_sky_light(0, 0, 0), 0);
    }
    #[test]
    fn section_fluid_count_maintained_on_set_block() {
        let water = BlockState::new(BlockId(9), 0);
        let lava = BlockState::new(BlockId(10), 3);
        let stone = BlockState::new(BlockId(1), 0);
        let mut s = Section::new(4);
        assert_eq!(s.fluid_count(), 0);
        assert!(!s.has_fluid());
        s.set_block(1, 2, 3, water);
        s.set_block(2, 2, 3, lava);
        s.set_block(3, 2, 3, stone);
        assert_eq!(s.fluid_count(), 2);
        assert!(s.has_fluid());
        // Overwrites in both directions, fluid→fluid keeps the count.
        s.set_block(1, 2, 3, lava);
        assert_eq!(s.fluid_count(), 2);
        s.set_block(1, 2, 3, stone);
        assert_eq!(s.fluid_count(), 1);
        s.set_block(2, 2, 3, BlockState::AIR);
        assert_eq!(s.fluid_count(), 0);
        assert!(!s.has_fluid());
        // Invariant: count equals a fresh scan of the cells.
        s.set_block(15, 15, 15, water);
        s.set_block(0, 0, 0, BlockState::new(BlockId(8), 8));
        let scanned = s
            .iter_blocks()
            .filter(|b| is_fluid_id(b.id().get()))
            .count();
        assert_eq!(s.fluid_count() as usize, scanned);
    }

    #[test]
    fn section_fluid_count_from_anvil_arrays() {
        let mut ids = [0u8; 4096];
        ids[0] = 9; // still water
        ids[100] = 8; // flowing water
        ids[4095] = 11; // still lava
        ids[7] = 1; // stone: not fluid
        let s = Section::from_anvil_arrays(0, &ids, &[0; 2048], &[0; 2048], &[0; 2048]);
        assert_eq!(s.fluid_count(), 3);
        assert!(s.has_fluid());
    }

    #[test]
    fn store_fluid_cells_skip_scan_matches_naive_scan() {
        let mut store = ChunkStore::new();
        // Chunk (0,0): fluids in sections 3 (y48..63) and 4 (y64..79),
        // stone-only section 3-adjacent and absent sections elsewhere.
        let mut c0 = Chunk::new(ChunkPos::new(0, 0));
        c0.set(1, 63, 2, BlockState::new(BlockId(9), 0)).unwrap();
        c0.set(2, 64, 2, BlockState::new(BlockId(8), 1)).unwrap();
        c0.set(0, 0, 0, BlockState::new(BlockId(11), 0)).unwrap();
        c0.set(5, 100, 5, BlockState::new(BlockId(1), 0)).unwrap();
        let _ = store.insert_chunk(c0);
        // Chunk (-1,2): one lava cell near the max corner; negative x/z.
        let mut c1 = Chunk::new(ChunkPos::new(-1, 2));
        c1.set(15, 200, 15, BlockState::new(BlockId(10), 7))
            .unwrap();
        let _ = store.insert_chunk(c1);
        // Chunk (3,-2): loaded but entirely fluid-free.
        let mut c2 = Chunk::new(ChunkPos::new(3, -2));
        c2.set(0, 10, 0, BlockState::new(BlockId(1), 0)).unwrap();
        let _ = store.insert_chunk(c2);

        // Naive reference: full y/z/x scan of every loaded chunk in
        // loaded_positions order (the canonical rebuild order).
        let mut want: Vec<(i32, i32, i32)> = Vec::new();
        for pos in store.loaded_positions() {
            let chunk = store.chunk_if_loaded(pos).unwrap();
            for y in 0..256u16 {
                for z in 0..16u8 {
                    for x in 0..16u8 {
                        if matches!(chunk.get(x, y, z).id().get(), 8..=11) {
                            want.push((
                                pos.x * 16 + i32::from(x),
                                i32::from(y),
                                pos.z * 16 + i32::from(z),
                            ));
                        }
                    }
                }
            }
        }
        assert_eq!(store.fluid_cells(), want);
        assert_eq!(
            store.fluid_cells(),
            vec![(-1, 200, 47), (0, 0, 0), (1, 63, 2), (2, 64, 2)]
        );
    }

    // -- Tile-entity store ---------------------------------------------

    fn chest_tag(x: i32, y: i32, z: i32) -> Tag {
        Tag::Compound(vec![
            ("x".into(), Tag::Int(x)),
            ("y".into(), Tag::Int(y)),
            ("z".into(), Tag::Int(z)),
            ("id".into(), Tag::Str("Chest".into())),
            (
                "Items".into(),
                Tag::List {
                    elem_type: 10,
                    items: vec![Tag::Compound(vec![
                        ("Slot".into(), Tag::Byte(0)),
                        ("id".into(), Tag::Short(260)),
                        ("Count".into(), Tag::Byte(3)),
                        ("Damage".into(), Tag::Short(0)),
                    ])],
                },
            ),
        ])
    }

    #[test]
    fn chunk_tile_entity_store_set_get_remove() {
        let mut c = Chunk::new(ChunkPos::new(2, -1));
        let p = BlockPos::new(33, 64, -3); // chunk (2, -1)
        assert_eq!(c.tile_entity_count(), 0);
        assert_eq!(c.tile_entity(p), None);
        assert_eq!(c.tile_entities().count(), 0);
        assert_eq!(c.tile_entity_mut(p), None);

        let tag = chest_tag(p.x, p.y, p.z);
        assert_eq!(c.set_tile_entity(p, tag.clone()), None);
        assert_eq!(c.tile_entity(p), Some(&tag));
        assert_eq!(c.tile_entity_count(), 1);
        // Sections are untouched by the store: still all air here.
        assert_eq!(c.allocated_sections(), 0);
        assert_eq!(c.get(1, 64, 13), BlockState::AIR);

        // Overwrite returns the previous compound.
        let p2 = BlockPos::new(47, 70, -16); // also chunk (2, -1)
        let tag2 = chest_tag(p2.x, p2.y, p2.z);
        assert_eq!(c.set_tile_entity(p, tag2.clone()), Some(tag));
        assert_eq!(c.tile_entity(p), Some(&tag2));
        assert_eq!(c.set_tile_entity(p2, chest_tag(p2.x, p2.y, p2.z)), None);
        assert_eq!(c.tile_entity_count(), 2);

        // Mutable access sees and edits the stored compound.
        let m = c.tile_entity_mut(p).unwrap();
        assert_eq!(m.get("id").and_then(|t| t.as_str()), Some("Chest"));

        // Remove returns the compound and shrinks the store.
        assert_eq!(c.remove_tile_entity(p), Some(tag2));
        assert_eq!(c.tile_entity(p), None);
        assert_eq!(c.remove_tile_entity(p), None);
        assert_eq!(c.tile_entity_count(), 1);
    }

    #[test]
    fn chunk_tile_entity_store_rejects_foreign_positions() {
        let mut c = Chunk::new(ChunkPos::new(0, 0));
        // (16, 64, 0) lives in chunk (1, 0); (-1, 64, 15) in (-1, 0).
        for p in [BlockPos::new(16, 64, 0), BlockPos::new(-1, 64, 15)] {
            let tag = chest_tag(p.x, p.y, p.z);
            assert_eq!(c.set_tile_entity(p, tag), None);
            assert_eq!(c.tile_entity(p), None);
        }
        assert_eq!(c.tile_entity_count(), 0);
        assert_eq!(c.tile_entities().count(), 0);
    }

    #[test]
    fn chunk_tile_entity_iter_sorted_and_empty_state_restored() {
        let mut c = Chunk::new(ChunkPos::new(-1, 0));
        // A fresh chunk and a chunk whose last entity was removed
        // compare equal and both iterate empty.
        let fresh = Chunk::new(ChunkPos::new(-1, 0));
        assert_eq!(c, fresh);

        let positions = [
            BlockPos::new(-1, 10, 15),
            BlockPos::new(-16, 200, 0),
            BlockPos::new(-1, 10, 0),
        ];
        for p in positions {
            assert_eq!(c.set_tile_entity(p, chest_tag(p.x, p.y, p.z)), None);
        }
        let seen: Vec<BlockPos> = c.tile_entities().map(|(p, _)| p).collect();
        let mut sorted = positions.to_vec();
        sorted.sort();
        assert_eq!(seen, sorted);
        assert_eq!(c.tile_entity_count(), 3);

        for p in positions {
            assert!(c.remove_tile_entity(p).is_some());
        }
        assert_eq!(c.tile_entity_count(), 0);
        assert_eq!(c.tile_entities().count(), 0);
        assert_eq!(c, fresh);

        // Clear also restores the empty state.
        assert_eq!(c.set_tile_entity(positions[0], chest_tag(-1, 10, 15)), None);
        c.clear_tile_entities();
        assert_eq!(c, fresh);
    }
}
