//! Leaf value types shared across crates (chief-architect DAG level 0).
//!
//! Invariants frozen here (Agent 1 review): unknown/modded IDs are always
//! preserved raw; lookups elsewhere return `None` for them, never an error
//! or a substituted value. No I/O, no allocation, no panics on data formed
//! from untrusted saves/packets except documented constructor asserts on
//! metadata width (a programmer-error invariant, not input-dependent when
//! constructed via `from_raw`).

/// Block numeric ID. Vanilla 1.8.9 range 0..=197 (0 = air).
/// Values above the vanilla range are preserved raw (Forge-era saves).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BlockId(pub u8);

impl BlockId {
    pub const AIR: Self = Self(0);
    #[inline]
    pub const fn new(v: u8) -> Self {
        Self(v)
    }
    #[inline]
    pub const fn get(self) -> u8 {
        self.0
    }
}

/// Item/stack numeric ID. Vanilla item-only IDs are 256..=431, music discs
/// 2256..=2267 (medium confidence, Agent 12/13), and IDs 0..=197 double as
/// block forms. Never assume `id < 256` ⇔ block in consumers — use the
/// registry's `places`/form mapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ItemId(pub u16);

impl ItemId {
    #[inline]
    pub const fn new(v: u16) -> Self {
        Self(v)
    }
    #[inline]
    pub const fn get(self) -> u16 {
        self.0
    }
    /// Raw signed wire representation (protocol Slot uses i16; -1 = empty).
    #[inline]
    pub const fn as_wire_i16(self) -> i16 {
        self.0 as i16
    }
}

/// A block + 4-bit metadata pair — the native 1.8.9 encoding.
/// `raw = (block_id << 4) | meta`, meta in 0..=15.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BlockState {
    raw: u16,
}

impl BlockState {
    pub const AIR: Self = Self { raw: 0 };

    #[inline]
    pub const fn new(id: BlockId, meta: u8) -> Self {
        debug_assert!(meta <= 15, "block metadata must fit in 4 bits");
        Self {
            raw: ((id.0 as u16) << 4) | (meta as u16 & 0xF),
        }
    }

    /// Preserve any raw wire/saved value exactly (meta is low 4 bits by
    /// construction). Unknown IDs round-trip untouched.
    #[inline]
    pub const fn from_raw(raw: u16) -> Self {
        Self { raw }
    }

    #[inline]
    pub const fn raw(self) -> u16 {
        self.raw
    }
    #[inline]
    pub const fn id(self) -> BlockId {
        BlockId((self.raw >> 4) as u8)
    }
    #[inline]
    pub const fn meta(self) -> u8 {
        (self.raw & 0xF) as u8
    }
    #[inline]
    pub const fn is_air(self) -> bool {
        self.raw == 0
    }
}

/// Biome ID as stored on disk/in chunk data: a raw signed byte.
/// E.g. mutated biome 129 is stored as the byte 0x81 (-127 as i8) in real
/// 1.8.9 saves — preserve bits, never reinterpret.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BiomeId(pub i8);

impl BiomeId {
    #[inline]
    pub const fn from_raw_u8(v: u8) -> Self {
        Self(v as i8)
    }
    #[inline]
    pub const fn to_raw_u8(self) -> u8 {
        self.0 as u8
    }
    #[inline]
    pub const fn get(self) -> i8 {
        self.0
    }
}

/// Dimension ID, raw signed (vanilla: -1 Nether, 0 Overworld, 1 End).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DimId(pub i32);

impl DimId {
    pub const NETHER: Self = Self(-1);
    pub const OVERWORLD: Self = Self(0);
    pub const END: Self = Self(1);
    #[inline]
    pub const fn new(v: i32) -> Self {
        Self(v)
    }
    #[inline]
    pub const fn get(self) -> i32 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct BlockPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl BlockPos {
    #[inline]
    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }

    /// Chunk containing this position. Floor division by 16 — arithmetic
    /// shift on i32 is floor semantics for negatives (e.g. x=-1 -> -1,
    /// x=-17 -> -2). Truncating division here is a classic desync bug.
    #[inline]
    pub const fn chunk_pos(self) -> ChunkPos {
        ChunkPos {
            x: self.x >> 4,
            z: self.z >> 4,
        }
    }

    /// Local coordinate within its chunk, 0..=15 per axis.
    #[inline]
    pub const fn local(self) -> (u8, u8, u8) {
        (
            (self.x & 15) as u8,
            (self.y & 15) as u8,
            (self.z & 15) as u8,
        )
    }

    #[inline]
    pub const fn section_y(self) -> i32 {
        self.y >> 4
    }

    /// Protocol 47 packed long (see PROTOCOL.md):
    /// ((x & 0x3FFFFFF) << 38) | ((y & 0xFFF) << 26) | (z & 0x3FFFFFF)
    /// Returned as i64 bits (send big-endian on the wire).
    /// Goldens: (1,2,3) -> 0x0000004008000003, (-1,-1,-1) -> -1.
    #[inline]
    pub const fn pack_protocol47(self) -> i64 {
        (((self.x & 0x3FF_FFFF) as i64) << 38)
            | (((self.y & 0xFFF) as i64) << 26)
            | ((self.z & 0x3FF_FFFF) as i64)
    }

    #[inline]
    pub const fn unpack_protocol47(packed: i64) -> Self {
        // Sign-extend fields: x occupies the top 26 bits (arithmetic
        // >>38 already sign-extends it); y is bits 37..26 (<<26 >>52);
        // z is bits 25..0 (<<38 >>38). These paired shifts are the
        // branch-free sign-extension; tests prove equivalence to an
        // independent mask-and-adjust reference over edge values and a
        // deterministic pseudo-random sweep of the full i64 range.
        let x = (packed >> 38) as i32;
        let y = ((packed << 26) >> 52) as i32;
        let z = ((packed << 38) >> 38) as i32;
        Self { x, y, z }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ChunkPos {
    pub x: i32,
    pub z: i32,
}

impl ChunkPos {
    #[inline]
    pub const fn new(x: i32, z: i32) -> Self {
        Self { x, z }
    }

    /// Unique packing over the full i32 range (Agent 9): do NOT use
    /// `x * 31 + z`-style hash keys as identity.
    #[inline]
    pub const fn pack(self) -> u64 {
        ((self.x as u64) << 32) | (self.z as u64 & 0xFFFF_FFFF)
    }

    #[inline]
    pub const fn unpack(packed: u64) -> Self {
        Self {
            x: (packed >> 32) as i32,
            z: packed as u32 as i32,
        }
    }

    /// Region coordinates (32x32 chunks per region file), floor semantics.
    #[inline]
    pub const fn region_pos(self) -> (i32, i32) {
        (self.x >> 5, self.z >> 5)
    }

    /// Slot index inside a region file: local (x&31, z&31) -> z*32 + x.
    #[inline]
    pub const fn region_slot(self) -> usize {
        (((self.z & 31) * 32) + (self.x & 31)) as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blockstate_raw_roundtrip() {
        let s = BlockState::new(BlockId(197), 15);
        assert_eq!(s.raw(), (197u16 << 4) | 15);
        assert_eq!(s.id(), BlockId(197));
        assert_eq!(s.meta(), 15);
        assert!(!s.is_air());
        assert_eq!(BlockState::AIR.id(), BlockId::AIR);
        assert!(BlockState::AIR.is_air());
        // Unknown/modded raw values preserved exactly.
        let weird = BlockState::from_raw(0xABCD);
        assert_eq!(weird.raw(), 0xABCD);
        assert_eq!(weird.meta(), 0xD);
    }

    #[test]
    fn blockpos_protocol47_goldens() {
        assert_eq!(BlockPos::new(0, 0, 0).pack_protocol47(), 0);
        assert_eq!(
            BlockPos::new(1, 2, 3).pack_protocol47(),
            0x0000_0040_0800_0003i64
        );
        assert_eq!(BlockPos::new(-1, -1, -1).pack_protocol47(), -1);
        for p in [
            BlockPos::new(0, 0, 0),
            BlockPos::new(1, 2, 3),
            BlockPos::new(-1, -1, -1),
            BlockPos::new(30_000_000, 255, -30_000_000),
            BlockPos::new(-30_000_000, 0, 30_000_000),
            BlockPos::new(26, 26, 12),
        ] {
            assert_eq!(BlockPos::unpack_protocol47(p.pack_protocol47()), p);
        }
    }

    /// Independent reference: extract each unsigned field by mask, then
    /// subtract 2^bits when the field's sign bit is set. Shares no shift
    /// logic with `unpack_protocol47`, so agreement is real evidence the
    /// paired-shift sign-extension is identical for every field value.
    fn ref_unpack(packed: i64) -> BlockPos {
        fn field(bits: u64, width: u32) -> i32 {
            let v = bits & ((1u64 << width) - 1);
            let signed = if v >> (width - 1) != 0 {
                v as i64 - (1i64 << width)
            } else {
                v as i64
            };
            signed as i32
        }
        let u = packed as u64;
        BlockPos {
            x: field(u >> 38, 26),
            y: field(u >> 26, 12),
            z: field(u, 26),
        }
    }

    #[test]
    fn protocol47_unpack_matches_mask_reference_edges() {
        // Field-range extremes: 26-bit signed [-2^25, 2^25-1], 12-bit [-2^11, 2^11-1].
        let xz = [
            -33_554_432i32,
            -33_554_431,
            -1,
            0,
            1,
            33_554_430,
            33_554_431,
        ];
        let ys = [-2048i32, -2047, -1, 0, 1, 2046, 2047];
        for &x in &xz {
            for &y in &ys {
                for &z in &xz {
                    let p = BlockPos::new(x, y, z);
                    let packed = p.pack_protocol47();
                    assert_eq!(BlockPos::unpack_protocol47(packed), p, "roundtrip {p:?}");
                    assert_eq!(BlockPos::unpack_protocol47(packed), ref_unpack(packed));
                    // Re-packing a decoded in-range value is a fixed point.
                    assert_eq!(
                        BlockPos::unpack_protocol47(packed).pack_protocol47(),
                        packed
                    );
                }
            }
        }
        // Raw packed-longs at bit patterns covering every sign-bit position.
        for packed in [
            0i64,
            -1,
            i64::MIN,
            i64::MAX,
            0x0000_0040_0800_0003,
            // sign bits of x (bit 63/38+25), y (bit 37), z (bit 25) individually and combined
            1i64 << 63,
            1i64 << 37,
            1i64 << 25,
            (1i64 << 63) | (1i64 << 37) | (1i64 << 25),
            0x3FF_FFFF_FFFF_FFFFi64.wrapping_neg(),
        ] {
            assert_eq!(
                BlockPos::unpack_protocol47(packed),
                ref_unpack(packed),
                "packed={packed:#x}"
            );
        }
    }

    #[test]
    fn protocol47_truncation_and_full_range_sweep() {
        // Out-of-range inputs are truncated by pack's masks; the result must
        // equal the mask-reference decode of the packed bits.
        for p in [
            BlockPos::new(1 << 25, 1 << 11, 1 << 25),
            BlockPos::new(i32::MAX, i32::MAX, i32::MAX),
            BlockPos::new(i32::MIN, i32::MIN, i32::MIN),
            BlockPos::new(-(1 << 25) - 1, -(1 << 11) - 1, (1 << 25) + 1),
        ] {
            let packed = p.pack_protocol47();
            assert_eq!(BlockPos::unpack_protocol47(packed), ref_unpack(packed));
        }
        assert_eq!(
            BlockPos::unpack_protocol47(BlockPos::new(1 << 25, 1 << 11, 1 << 25).pack_protocol47()),
            BlockPos::new(-33_554_432, -2048, -33_554_432)
        );
        // Deterministic LCG sweep over the full i64 bit pattern space.
        let mut state: u64 = 0x853c_49e6_748f_ea9b;
        for _ in 0..100_000 {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let packed = state as i64;
            assert_eq!(BlockPos::unpack_protocol47(packed), ref_unpack(packed));
        }
    }

    #[test]
    fn chunk_pos_floor_semantics_for_negatives() {
        assert_eq!(BlockPos::new(0, 0, 0).chunk_pos(), ChunkPos::new(0, 0));
        assert_eq!(BlockPos::new(15, 0, 15).chunk_pos(), ChunkPos::new(0, 0));
        assert_eq!(BlockPos::new(16, 0, 16).chunk_pos(), ChunkPos::new(1, 1));
        assert_eq!(BlockPos::new(-1, 0, -1).chunk_pos(), ChunkPos::new(-1, -1));
        assert_eq!(
            BlockPos::new(-16, 0, -16).chunk_pos(),
            ChunkPos::new(-1, -1)
        );
        assert_eq!(
            BlockPos::new(-17, 0, -17).chunk_pos(),
            ChunkPos::new(-2, -2)
        );
        assert_eq!(BlockPos::new(-1, 64, -1).local(), (15, 0, 15));
        assert_eq!(BlockPos::new(31, 17, 33).local(), (15, 1, 1));
        assert_eq!(BlockPos::new(0, 255, 0).section_y(), 15);
        // Range extremes: floor shift keeps local in 0..=15 even at i32 edges.
        assert_eq!(
            BlockPos::new(i32::MIN, i32::MIN, i32::MIN).chunk_pos(),
            ChunkPos::new(i32::MIN >> 4, i32::MIN >> 4)
        );
        assert_eq!(BlockPos::new(i32::MIN, i32::MAX, -1).local(), (0, 15, 15));
        assert_eq!(BlockPos::new(i32::MAX, 0, 0).section_y(), 0);
        assert_eq!(BlockPos::new(0, i32::MIN, 0).section_y(), i32::MIN >> 4);
    }

    #[test]
    fn chunkpos_pack_region_roundtrip() {
        for c in [
            ChunkPos::new(0, 0),
            ChunkPos::new(-1, 1),
            ChunkPos::new(i32::MAX, i32::MIN),
            ChunkPos::new(-32, 31),
        ] {
            assert_eq!(ChunkPos::unpack(c.pack()), c);
        }
        assert_eq!(ChunkPos::new(-1, -1).region_pos(), (-1, -1));
        assert_eq!(ChunkPos::new(32, 0).region_pos(), (1, 0));
        assert_eq!(ChunkPos::new(0, 0).region_slot(), 0);
        assert_eq!(ChunkPos::new(1, 0).region_slot(), 1);
        assert_eq!(ChunkPos::new(0, 1).region_slot(), 32);
        assert_eq!(ChunkPos::new(-1, -1).region_slot(), 1023);
    }

    #[test]
    fn biome_raw_bits_preserved() {
        // Mutated biome 129 is stored as byte 0x81 (-127 i8) in real saves.
        let b = BiomeId::from_raw_u8(129);
        assert_eq!(b.get(), -127);
        assert_eq!(b.to_raw_u8(), 129);
        assert_eq!(BiomeId::from_raw_u8(0), BiomeId(0));
    }

    #[test]
    fn item_id_wire_empty_sentinel() {
        assert_eq!(ItemId(0xFFFF).as_wire_i16(), -1);
        assert_eq!(ItemId(431).get(), 431);
        assert_eq!(DimId::NETHER.get(), -1);
        assert_eq!(DimId::END.get(), 1);
    }

    #[test]
    fn const_constructors_evaluate_at_compile_time() {
        // Compile-time proof the hot constructors/accessors are `const fn`.
        const P: BlockPos = BlockPos::new(1, 2, 3);
        const PACKED: i64 = P.pack_protocol47();
        const BACK: BlockPos = BlockPos::unpack_protocol47(PACKED);
        const CP: ChunkPos = P.chunk_pos();
        const S: BlockState = BlockState::new(BlockId::new(7), 9);
        const S2: BlockState = BlockState::from_raw(0xABCD);
        assert_eq!(BACK, P);
        assert_eq!(CP, ChunkPos::new(0, 0));
        assert_eq!(S.raw(), (7u16 << 4) | 9);
        assert_eq!(S2.raw(), 0xABCD);
        assert_eq!(PACKED, 0x0000_0040_0800_0003i64);
        const _: () = assert!(BlockId::new(3).get() == 3);
        const _: () = assert!(ItemId::new(0xFFFF).as_wire_i16() == -1);
        const _: () = assert!(BiomeId::from_raw_u8(129).to_raw_u8() == 129);
        const _: () = assert!(DimId::new(-1).get() == -1);
        const _: () = assert!(ChunkPos::unpack(ChunkPos::new(-1, 2).pack()).z == 2);
    }
}
