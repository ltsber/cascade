//! Wire types: Slot (ItemStack) and entity metadata (Agent A owns extends).

use super::varint::{PacketReader, PacketWriter};
use super::ProtoError;

/// ItemStack on the wire: id i16 (-1 = empty, nothing follows);
/// else count i8, damage i16, NBT: single 0x00 byte = none, otherwise a
/// raw named-root NBT span retained verbatim (echoed back unchanged).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    pub id: i16,
    pub count: u8,
    pub damage: i16,
    pub nbt_raw: Option<Vec<u8>>,
}

impl Slot {
    pub fn empty() -> Self {
        Self {
            id: -1,
            count: 0,
            damage: 0,
            nbt_raw: None,
        }
    }
    pub fn is_empty(&self) -> bool {
        self.id < 0
    }

    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        let id = r.i16()?;
        if id < 0 {
            return Ok(Self::empty());
        }
        let count = r.u8()?;
        let damage = r.i16()?;
        if r.remaining() == 0 {
            return Err(ProtoError::Truncated);
        }
        if r.rest()[0] == 0 {
            r.u8()?;
            return Ok(Self {
                id,
                count,
                damage,
                nbt_raw: None,
            });
        }
        // Full NBT root: measure consumed span with the NBT parser.
        let (_, _, used) = mc189_nbt::parse_root_allow_trailing(r.rest())
            .map_err(|e| ProtoError::Protocol(format!("slot nbt: {e}")))?;
        let raw = r.take(used)?.to_vec();
        Ok(Self {
            id,
            count,
            damage,
            nbt_raw: Some(raw),
        })
    }

    pub fn encode(&self, w: &mut PacketWriter) {
        w.i16(self.id);
        if self.id < 0 {
            return;
        }
        w.u8(self.count);
        w.i16(self.damage);
        match &self.nbt_raw {
            None => w.u8(0),
            Some(raw) => w.raw(raw),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum MetadataValue {
    Byte(i8),
    Short(i16),
    Int(i32),
    Float(f32),
    Str(String),
    Slot(Slot),
    Vec3i([i32; 3]),
    /// `[pitch, yaw, roll]` in that wire order (PROTOCOL.md).
    Rotations([f32; 3]),
}

#[derive(Debug, Clone, PartialEq)]
pub struct MetadataEntry {
    pub index: u8,
    pub value: MetadataValue,
}

impl MetadataEntry {
    pub fn type_id(&self) -> u8 {
        match &self.value {
            MetadataValue::Byte(_) => 0,
            MetadataValue::Short(_) => 1,
            MetadataValue::Int(_) => 2,
            MetadataValue::Float(_) => 3,
            MetadataValue::Str(_) => 4,
            MetadataValue::Slot(_) => 5,
            MetadataValue::Vec3i(_) => 6,
            MetadataValue::Rotations(_) => 7,
        }
    }
}

/// Decode a metadata loop terminated by 0x7F.
pub fn decode_metadata(r: &mut PacketReader) -> Result<Vec<MetadataEntry>, ProtoError> {
    let mut out = Vec::new();
    loop {
        let header = r.u8()?;
        if header == 0x7F {
            break;
        }
        // `ty` is a 3-bit field of a u8 header, so values 8+ ("type 8")
        // are unencodable on the wire; the `_` arm below is defensive.
        let ty = header >> 5;
        let index = header & 0x1F;
        let value = match ty {
            0 => MetadataValue::Byte(r.i8()?),
            1 => MetadataValue::Short(r.i16()?),
            2 => MetadataValue::Int(r.i32()?),
            3 => MetadataValue::Float(r.f32()?),
            4 => MetadataValue::Str(r.string()?),
            5 => MetadataValue::Slot(Slot::decode(r)?),
            6 => MetadataValue::Vec3i([r.i32()?, r.i32()?, r.i32()?]),
            7 => MetadataValue::Rotations([r.f32()?, r.f32()?, r.f32()?]),
            _ => return Err(ProtoError::Protocol(format!("metadata type {ty}"))),
        };
        out.push(MetadataEntry { index, value });
    }
    Ok(out)
}

pub fn encode_metadata(w: &mut PacketWriter, entries: &[MetadataEntry]) {
    for e in entries {
        w.u8((e.type_id() << 5) | (e.index & 0x1F));
        match &e.value {
            MetadataValue::Byte(v) => w.i8(*v),
            MetadataValue::Short(v) => w.i16(*v),
            MetadataValue::Int(v) => w.i32(*v),
            MetadataValue::Float(v) => w.f32(*v),
            MetadataValue::Str(s) => w.string(s),
            MetadataValue::Slot(s) => s.encode(w),
            MetadataValue::Vec3i([x, y, z]) => {
                w.i32(*x);
                w.i32(*y);
                w.i32(*z);
            }
            // Wire order: pitch, yaw, roll (PROTOCOL.md).
            MetadataValue::Rotations([pitch, yaw, roll]) => {
                w.f32(*pitch);
                w.f32(*yaw);
                w.f32(*roll);
            }
        }
    }
    w.u8(0x7F);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::varint::PacketReader;

    #[test]
    fn slot_empty_and_stone_goldens() {
        // empty = FFFF
        let mut r = PacketReader::new(&[0xFF, 0xFF]);
        let s = Slot::decode(&mut r).unwrap();
        assert!(s.is_empty());
        let mut w = PacketWriter::new();
        s.encode(&mut w);
        assert_eq!(w.finish(), vec![0xFF, 0xFF]);

        // stone x64 dmg0 no-NBT = 0001 40 0000 00
        let bytes = [0x00, 0x01, 0x40, 0x00, 0x00, 0x00];
        let mut r = PacketReader::new(&bytes);
        let s = Slot::decode(&mut r).unwrap();
        assert_eq!((s.id, s.count, s.damage), (1, 64, 0));
        assert_eq!(s.nbt_raw, None);
        let mut w = PacketWriter::new();
        s.encode(&mut w);
        assert_eq!(w.finish(), bytes);
    }

    #[test]
    fn slot_with_nbt_roundtrip_preserves_raw() {
        let nbt = mc189_nbt::write_root(
            "",
            &mc189_nbt::Tag::Compound(vec![("x".into(), mc189_nbt::Tag::Int(42))]),
        )
        .unwrap();
        let slot = Slot {
            id: 267,
            count: 1,
            damage: 0,
            nbt_raw: Some(nbt.clone()),
        };
        let mut w = PacketWriter::new();
        slot.encode(&mut w);
        let bytes = w.finish();
        let mut r = PacketReader::new(&bytes);
        let back = Slot::decode(&mut r).unwrap();
        assert_eq!(back, slot);
        assert!(r.is_empty());
    }

    #[test]
    fn metadata_golden_and_roundtrip() {
        // type0/index0/value5, terminator => 00 05 7f
        let mut r = PacketReader::new(&[0x00, 0x05, 0x7F]);
        let entries = decode_metadata(&mut r).unwrap();
        assert_eq!(
            entries,
            vec![MetadataEntry {
                index: 0,
                value: MetadataValue::Byte(5)
            }]
        );
        let mut w = PacketWriter::new();
        encode_metadata(&mut w, &entries);
        assert_eq!(w.finish(), vec![0x00, 0x05, 0x7F]);

        let entries = vec![
            MetadataEntry {
                index: 6,
                value: MetadataValue::Float(19.5),
            },
            MetadataEntry {
                index: 16,
                value: MetadataValue::Slot(Slot {
                    id: 276,
                    count: 1,
                    damage: 0,
                    nbt_raw: None,
                }),
            },
        ];
        let mut w = PacketWriter::new();
        encode_metadata(&mut w, &entries);
        let bytes = w.finish();
        let mut r = PacketReader::new(&bytes);
        assert_eq!(decode_metadata(&mut r).unwrap(), entries);
    }

    fn sample_nbt() -> Vec<u8> {
        mc189_nbt::write_root(
            "",
            &mc189_nbt::Tag::Compound(vec![("x".into(), mc189_nbt::Tag::Int(42))]),
        )
        .unwrap()
    }

    fn slot_with_nbt() -> Slot {
        Slot {
            id: 267,
            count: 1,
            damage: 0,
            nbt_raw: Some(sample_nbt()),
        }
    }

    #[test]
    fn slot_nbt_span_stops_at_next_slot() {
        let first = slot_with_nbt();
        let second = Slot {
            id: 1,
            count: 64,
            damage: 0,
            nbt_raw: None,
        };
        let mut w = PacketWriter::new();
        first.encode(&mut w);
        let first_len = w.buf.len();
        second.encode(&mut w);
        let slots_len = w.buf.len();
        // Trailing sentinel bytes that belong to neither slot.
        w.raw(&[0xEE, 0xDD]);
        let bytes = w.finish();

        let mut r = PacketReader::new(&bytes);
        assert_eq!(Slot::decode(&mut r).unwrap(), first);
        assert_eq!(r.pos, first_len, "NBT span consumed exactly slot 1");
        assert_eq!(Slot::decode(&mut r).unwrap(), second);
        assert_eq!(r.pos, slots_len, "slot 2 consumed exactly its bytes");
        assert_eq!(r.rest(), &[0xEE, 0xDD]);

        // Re-encoding both decoded slots reproduces the slot prefix.
        let mut w = PacketWriter::new();
        first.encode(&mut w);
        second.encode(&mut w);
        assert_eq!(w.finish(), &bytes[..slots_len]);
    }

    #[test]
    fn metadata_all_types_roundtrip() {
        let entries = vec![
            MetadataEntry {
                index: 0,
                value: MetadataValue::Byte(-5),
            },
            MetadataEntry {
                index: 1,
                value: MetadataValue::Short(-300),
            },
            MetadataEntry {
                index: 2,
                value: MetadataValue::Int(123456789),
            },
            MetadataEntry {
                index: 3,
                value: MetadataValue::Float(19.5),
            },
            MetadataEntry {
                index: 4,
                value: MetadataValue::Str("héllo".into()),
            },
            MetadataEntry {
                index: 5,
                value: MetadataValue::Slot(slot_with_nbt()),
            },
            MetadataEntry {
                index: 6,
                value: MetadataValue::Slot(Slot::empty()),
            },
            MetadataEntry {
                index: 7,
                value: MetadataValue::Vec3i([1, -2, 3]),
            },
            MetadataEntry {
                index: 8,
                value: MetadataValue::Rotations([10.0, -20.5, 3.25]),
            },
        ];
        // Notably the type-5 slot carries NBT followed by more entries:
        // decoding must stop the NBT span exactly at the next header.
        let mut w = PacketWriter::new();
        encode_metadata(&mut w, &entries);
        let bytes = w.finish();
        let mut r = PacketReader::new(&bytes);
        assert_eq!(decode_metadata(&mut r).unwrap(), entries);
        assert!(r.is_empty());

        // Per-type: header byte is (type << 5) | index, payload, then 0x7F.
        let single_cases: Vec<(MetadataEntry, u8)> = vec![
            (
                MetadataEntry {
                    index: 31,
                    value: MetadataValue::Byte(-1),
                },
                0,
            ),
            (
                MetadataEntry {
                    index: 2,
                    value: MetadataValue::Short(7),
                },
                1,
            ),
            (
                MetadataEntry {
                    index: 3,
                    value: MetadataValue::Int(-9),
                },
                2,
            ),
            (
                MetadataEntry {
                    index: 4,
                    value: MetadataValue::Float(0.5),
                },
                3,
            ),
            (
                MetadataEntry {
                    index: 5,
                    value: MetadataValue::Str("s".into()),
                },
                4,
            ),
            (
                MetadataEntry {
                    index: 6,
                    value: MetadataValue::Slot(Slot::empty()),
                },
                5,
            ),
            (
                MetadataEntry {
                    index: 7,
                    value: MetadataValue::Vec3i([4, 5, 6]),
                },
                6,
            ),
            (
                MetadataEntry {
                    index: 8,
                    value: MetadataValue::Rotations([1.5, -2.5, 3.5]),
                },
                7,
            ),
        ];
        for (entry, ty) in single_cases {
            assert_eq!(entry.type_id(), ty);
            let mut w = PacketWriter::new();
            encode_metadata(&mut w, std::slice::from_ref(&entry));
            let bytes = w.finish();
            assert_eq!(bytes[0], (ty << 5) | (entry.index & 0x1F));
            assert_eq!(*bytes.last().unwrap(), 0x7F);
            let mut r = PacketReader::new(&bytes);
            assert_eq!(decode_metadata(&mut r).unwrap(), vec![entry.clone()]);
            assert!(r.is_empty());
        }
    }

    #[test]
    fn metadata_rotations_and_vec3i_wire_order() {
        // Hand-built wire bytes pin the field order independently of a
        // symmetric encode/decode roundtrip (pitch, yaw, roll).
        let (pitch, yaw, roll) = (1.5f32, -2.5f32, 3.5f32);
        let mut wire = vec![(7u8 << 5) | 2];
        wire.extend_from_slice(&pitch.to_be_bytes());
        wire.extend_from_slice(&yaw.to_be_bytes());
        wire.extend_from_slice(&roll.to_be_bytes());
        wire.push(0x7F);
        let mut r = PacketReader::new(&wire);
        assert_eq!(
            decode_metadata(&mut r).unwrap(),
            vec![MetadataEntry {
                index: 2,
                value: MetadataValue::Rotations([pitch, yaw, roll]),
            }]
        );
        assert!(r.is_empty());
        let mut w = PacketWriter::new();
        encode_metadata(
            &mut w,
            &[MetadataEntry {
                index: 2,
                value: MetadataValue::Rotations([pitch, yaw, roll]),
            }],
        );
        assert_eq!(w.finish(), wire);

        // Vec3i likewise: x, y, z as three big-endian i32s.
        let mut wire = vec![(6u8 << 5) | 5];
        for v in [10i32, -20, 30] {
            wire.extend_from_slice(&v.to_be_bytes());
        }
        wire.push(0x7F);
        let mut r = PacketReader::new(&wire);
        assert_eq!(
            decode_metadata(&mut r).unwrap(),
            vec![MetadataEntry {
                index: 5,
                value: MetadataValue::Vec3i([10, -20, 30]),
            }]
        );
    }

    #[test]
    fn metadata_type_8_is_unencodable_in_three_bit_header() {
        // A metadata header is one byte: type in the top 3 bits, index
        // in the low 5. Type 8 would need (8 << 5) = 256, which does
        // not fit in a u8, so no wire byte can carry it and decode can
        // never observe ty > 7 (its `_` error arm is defensive only).
        assert!((8u16 << 5) > u16::from(u8::MAX));
        for header in 0u16..=255 {
            assert!((header as u8) >> 5 <= 7, "header {header}");
        }
        // Every constructible value maps to a type id in 0..=7.
        let values = [
            MetadataValue::Byte(0),
            MetadataValue::Short(0),
            MetadataValue::Int(0),
            MetadataValue::Float(0.0),
            MetadataValue::Str(String::new()),
            MetadataValue::Slot(Slot::empty()),
            MetadataValue::Vec3i([0; 3]),
            MetadataValue::Rotations([0.0; 3]),
        ];
        for (expected, value) in values.into_iter().enumerate() {
            let entry = MetadataEntry { index: 0, value };
            assert_eq!(u16::from(entry.type_id()), expected as u16);
        }
        // 0x7F is the terminator, not a type-3/index-31 entry, and the
        // largest header 0xFF is type 7/index 31 (rotations), so with no
        // payload it is Truncated rather than a type error.
        let mut r = PacketReader::new(&[0x7F]);
        assert_eq!(decode_metadata(&mut r).unwrap(), Vec::new());
        assert_eq!(r.pos, 1);
        let mut r = PacketReader::new(&[0xFF]);
        assert_eq!(decode_metadata(&mut r), Err(ProtoError::Truncated));
    }
}
