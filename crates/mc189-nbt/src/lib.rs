//! NBT (Named Binary Tag) reading/writing for Minecraft 1.8.9 save formats
//! (Anvil chunk data, `level.dat`, playerdata).
//!
//! Independent implementation of the public NBT wire format: big-endian,
//! type-prefixed named tags. Compression (gzip/zlib) is handled by callers
//! (this crate works on the decompressed byte stream). 1.8.9-era files use
//! tag ids 0..=12, including `LongArray` (12).

use std::collections::HashMap;
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum Tag {
    End,
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<i8>),
    /// Modified UTF-8 on the wire (Java flavor); decoded to Rust String.
    Str(String),
    List {
        elem_type: u8,
        items: Vec<Tag>,
    },
    Compound(Vec<(String, Tag)>),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

impl Tag {
    pub fn type_id(&self) -> u8 {
        match self {
            Tag::End => 0,
            Tag::Byte(_) => 1,
            Tag::Short(_) => 2,
            Tag::Int(_) => 3,
            Tag::Long(_) => 4,
            Tag::Float(_) => 5,
            Tag::Double(_) => 6,
            Tag::ByteArray(_) => 7,
            Tag::Str(_) => 8,
            Tag::List { .. } => 9,
            Tag::Compound(_) => 10,
            Tag::IntArray(_) => 11,
            Tag::LongArray(_) => 12,
        }
    }

    pub fn as_compound(&self) -> Option<&[(String, Tag)]> {
        match self {
            Tag::Compound(m) => Some(m),
            _ => None,
        }
    }

    /// First value for `key` in a compound tag.
    pub fn get<'a>(&'a self, key: &str) -> Option<&'a Tag> {
        match self {
            Tag::Compound(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_i32(&self) -> Option<i32> {
        match self {
            Tag::Byte(v) => Some(*v as i32),
            Tag::Short(v) => Some(*v as i32),
            Tag::Int(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Tag::Byte(v) => Some(*v as i64),
            Tag::Short(v) => Some(*v as i64),
            Tag::Int(v) => Some(*v as i64),
            Tag::Long(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Tag::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_list(&self) -> Option<&[Tag]> {
        match self {
            Tag::List { items, .. } => Some(items),
            _ => None,
        }
    }

    /// Convenience: collect a compound into a name -> tag map (references).
    pub fn as_map(&self) -> Option<HashMap<&str, &Tag>> {
        self.as_compound().map(|m| {
            let mut map = HashMap::with_capacity(m.len());
            map.extend(m.iter().map(|(k, v)| (k.as_str(), v)));
            map
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Truncated,
    InvalidTagId(u8),
    InvalidLength(i32),
    InvalidUtf8,
    TrailingBytes(usize),
    /// Nesting deeper than the save format ever legitimately goes (corrupt input guard).
    TooDeep,
    Io(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Truncated => write!(f, "unexpected end of NBT data"),
            Error::InvalidTagId(id) => write!(f, "invalid NBT tag id {id}"),
            Error::InvalidLength(n) => write!(f, "invalid NBT length {n}"),
            Error::InvalidUtf8 => write!(f, "invalid modified UTF-8 in NBT string"),
            Error::TrailingBytes(n) => write!(f, "{n} trailing bytes after NBT root"),
            Error::TooDeep => write!(f, "NBT nesting too deep"),
            Error::Io(m) => write!(f, "NBT io error: {m}"),
        }
    }
}
impl std::error::Error for Error {}

const MAX_DEPTH: usize = 512;

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    #[inline(always)]
    fn take(&mut self, n: usize) -> Result<&'a [u8], Error> {
        // `pos <= buf.len()` is an invariant (only `take` advances it), so
        // the subtraction cannot underflow and avoids an overflowing add.
        if n > self.buf.len() - self.pos {
            return Err(Error::Truncated);
        }
        let s = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }
    #[inline(always)]
    fn u8(&mut self) -> Result<u8, Error> {
        Ok(self.take(1)?[0])
    }
    #[inline(always)]
    fn i8(&mut self) -> Result<i8, Error> {
        Ok(self.u8()? as i8)
    }
    #[inline(always)]
    fn i16(&mut self) -> Result<i16, Error> {
        let b = self.take(2)?;
        Ok(i16::from_be_bytes([b[0], b[1]]))
    }
    #[inline(always)]
    fn i32(&mut self) -> Result<i32, Error> {
        let b = self.take(4)?;
        Ok(i32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }
    #[inline(always)]
    fn i64(&mut self) -> Result<i64, Error> {
        let b = self.take(8)?;
        Ok(i64::from_be_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }
    #[inline(always)]
    fn f32(&mut self) -> Result<f32, Error> {
        let b = self.take(4)?;
        Ok(f32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }
    #[inline(always)]
    fn f64(&mut self) -> Result<f64, Error> {
        let b = self.take(8)?;
        Ok(f64::from_be_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }
    #[inline(always)]
    fn len(&mut self) -> Result<usize, Error> {
        let n = self.i32()?;
        if n < 0 {
            return Err(Error::InvalidLength(n));
        }
        Ok(n as usize)
    }
    #[inline]
    fn string(&mut self) -> Result<String, Error> {
        let n = self.i16()?;
        if n < 0 {
            return Err(Error::InvalidLength(n as i32));
        }
        let raw = self.take(n as usize)?;
        decode_modified_utf8(raw)
    }

    fn payload(&mut self, type_id: u8, depth: usize) -> Result<Tag, Error> {
        if depth > MAX_DEPTH {
            return Err(Error::TooDeep);
        }
        Ok(match type_id {
            0 => Tag::End,
            1 => Tag::Byte(self.i8()?),
            2 => Tag::Short(self.i16()?),
            3 => Tag::Int(self.i32()?),
            4 => Tag::Long(self.i64()?),
            5 => Tag::Float(self.f32()?),
            6 => Tag::Double(self.f64()?),
            7 => {
                let n = self.len()?;
                // `take` has already validated `n` against the buffer, so
                // reserving exactly `n` cannot over-allocate past the input.
                let b = self.take(n)?;
                let mut v = Vec::with_capacity(n);
                v.extend(b.iter().map(|x| *x as i8));
                Tag::ByteArray(v)
            }
            8 => Tag::Str(self.string()?),
            9 => {
                let elem = self.u8()?;
                let n = self.len()?;
                if n == 0 {
                    Tag::List {
                        elem_type: elem,
                        items: Vec::new(),
                    }
                } else {
                    if elem == 0 || elem > 12 {
                        return Err(Error::InvalidTagId(elem));
                    }
                    let mut items = Vec::with_capacity(n.min(1 << 20));
                    for _ in 0..n {
                        items.push(self.payload(elem, depth + 1)?);
                    }
                    Tag::List {
                        elem_type: elem,
                        items,
                    }
                }
            }
            10 => {
                // Compounds carry no length prefix, so bound the reserve by
                // the bytes left (each entry needs at least ~4 bytes on the
                // wire) and cap it small: tiny compounds stay cheap while
                // large ones skip the first few vector growth steps.
                let cap = ((self.buf.len() - self.pos) / 8).min(16);
                let mut entries = Vec::with_capacity(cap);
                loop {
                    let t = self.u8()?;
                    if t == 0 {
                        break;
                    }
                    let name = self.string()?;
                    let val = self.payload(t, depth + 1)?;
                    entries.push((name, val));
                }
                Tag::Compound(entries)
            }
            11 => {
                let n = self.len()?;
                let mut v = Vec::with_capacity(n.min(1 << 20));
                for _ in 0..n {
                    v.push(self.i32()?);
                }
                Tag::IntArray(v)
            }
            12 => {
                let n = self.len()?;
                let mut v = Vec::with_capacity(n.min(1 << 20));
                for _ in 0..n {
                    v.push(self.i64()?);
                }
                Tag::LongArray(v)
            }
            other => return Err(Error::InvalidTagId(other)),
        })
    }
}

/// Decode Java modified UTF-8 (as used by NBT strings) one encoded
/// character at a time: 1-byte ASCII (a raw `0x00` byte also decodes
/// to `'\0'`, as in Java's 1-byte branch); 2-byte BMP including the
/// modified NUL pair `0xC0 0x80`; 3-byte BMP; and supplementary
/// scalars encoded as a high+low UTF-16 surrogate pair (each three
/// bytes). Lone surrogates are rejected because Rust `String` cannot
/// hold them (Java's `DataInput.readUTF` can, as a `char`); truncated
/// sequences, standard 4-byte UTF-8, and overlong forms other than
/// the NUL pair are rejected too.
fn decode_modified_utf8(raw: &[u8]) -> Result<String, Error> {
    let mut out = String::with_capacity(raw.len());
    let mut i = 0usize;
    while i < raw.len() {
        let b0 = raw[i];
        if b0 < 0x80 {
            out.push(b0 as char);
            i += 1;
        } else if (0xC0..=0xDF).contains(&b0) {
            let b1 = *raw.get(i + 1).ok_or(Error::InvalidUtf8)?;
            if b0 == 0xC0 {
                if b1 != 0x80 {
                    return Err(Error::InvalidUtf8);
                }
                out.push('\0');
            } else {
                if b0 < 0xC2 || (b1 & 0xC0) != 0x80 {
                    return Err(Error::InvalidUtf8);
                }
                let cp = (u32::from(b0 & 0x1F) << 6) | u32::from(b1 & 0x3F);
                let ch = char::from_u32(cp).ok_or(Error::InvalidUtf8)?;
                out.push(ch);
            }
            i += 2;
        } else if (0xE0..=0xEF).contains(&b0) {
            let b1 = *raw.get(i + 1).ok_or(Error::InvalidUtf8)?;
            let b2 = *raw.get(i + 2).ok_or(Error::InvalidUtf8)?;
            if (b1 & 0xC0) != 0x80 || (b2 & 0xC0) != 0x80 {
                return Err(Error::InvalidUtf8);
            }
            let cp =
                (u32::from(b0 & 0x0F) << 12) | (u32::from(b1 & 0x3F) << 6) | u32::from(b2 & 0x3F);
            if cp < 0x800 {
                return Err(Error::InvalidUtf8);
            }
            i += 3;
            if (0xD800..=0xDBFF).contains(&cp) {
                let c0 = *raw.get(i).ok_or(Error::InvalidUtf8)?;
                let c1 = *raw.get(i + 1).ok_or(Error::InvalidUtf8)?;
                let c2 = *raw.get(i + 2).ok_or(Error::InvalidUtf8)?;
                if !(0xE0..=0xEF).contains(&c0) || (c1 & 0xC0) != 0x80 || (c2 & 0xC0) != 0x80 {
                    return Err(Error::InvalidUtf8);
                }
                let low = (u32::from(c0 & 0x0F) << 12)
                    | (u32::from(c1 & 0x3F) << 6)
                    | u32::from(c2 & 0x3F);
                if !(0xDC00..=0xDFFF).contains(&low) {
                    return Err(Error::InvalidUtf8);
                }
                let scalar = 0x1_0000 + ((cp - 0xD800) << 10) + (low - 0xDC00);
                let ch = char::from_u32(scalar).ok_or(Error::InvalidUtf8)?;
                out.push(ch);
                i += 3;
            } else if (0xDC00..=0xDFFF).contains(&cp) {
                return Err(Error::InvalidUtf8);
            } else {
                let ch = char::from_u32(cp).ok_or(Error::InvalidUtf8)?;
                out.push(ch);
            }
        } else {
            // Continuation byte at a character boundary, a 4-byte
            // UTF-8 lead, or 0xF8..=0xFF: never modified UTF-8.
            return Err(Error::InvalidUtf8);
        }
    }
    Ok(out)
}

fn encode_modified_utf8(s: &str, out: &mut Vec<u8>) -> Result<(), Error> {
    // Java modified UTF-8, one char at a time (mirror of the decoder):
    // NUL as C0 80; BMP as standard 1/2/3-byte UTF-8; supplementary
    // scalars as a UTF-16 surrogate pair, each in 3-byte form. The
    // u16 length prefix bounds the encoded byte count, which can
    // exceed `s.len()` (NULs and supplementary chars expand).
    let mut buf = Vec::with_capacity(s.len());
    let push3 = |buf: &mut Vec<u8>, cp: u32| {
        buf.push((0xE0 | (cp >> 12)) as u8);
        buf.push((0x80 | ((cp >> 6) & 0x3F)) as u8);
        buf.push((0x80 | (cp & 0x3F)) as u8);
    };
    for ch in s.chars() {
        let cp = ch as u32;
        if cp == 0 {
            buf.extend_from_slice(&[0xC0, 0x80]);
        } else if cp < 0x80 {
            buf.push(cp as u8);
        } else if cp < 0x800 {
            buf.push((0xC0 | (cp >> 6)) as u8);
            buf.push((0x80 | (cp & 0x3F)) as u8);
        } else if cp < 0x1_0000 {
            push3(&mut buf, cp);
        } else {
            let v = cp - 0x1_0000;
            push3(&mut buf, 0xD800 + (v >> 10));
            push3(&mut buf, 0xDC00 + (v & 0x3FF));
        }
    }
    if buf.len() > u16::MAX as usize {
        return Err(Error::InvalidLength(buf.len() as i32));
    }
    out.extend_from_slice(&(buf.len() as u16).to_be_bytes());
    out.extend_from_slice(&buf);
    Ok(())
}

/// Parse a root named tag. Returns (root_name, tag, bytes_consumed).
/// Errors if trailing bytes remain (use `parse_root_allow_trailing` for
/// streams where NBT is embedded, e.g. inside a larger record).
pub fn parse_root(data: &[u8]) -> Result<(String, Tag, usize), Error> {
    let (name, tag, consumed) = parse_root_allow_trailing(data)?;
    if consumed != data.len() {
        return Err(Error::TrailingBytes(data.len() - consumed));
    }
    Ok((name, tag, consumed))
}

pub fn parse_root_allow_trailing(data: &[u8]) -> Result<(String, Tag, usize), Error> {
    let mut r = Reader { buf: data, pos: 0 };
    let type_id = r.u8()?;
    if type_id == 0 {
        return Err(Error::InvalidTagId(0));
    }
    if type_id > 12 {
        return Err(Error::InvalidTagId(type_id));
    }
    let name = r.string()?;
    let tag = r.payload(type_id, 0)?;
    Ok((name, tag, r.pos))
}

fn write_payload(tag: &Tag, out: &mut Vec<u8>) -> Result<(), Error> {
    match tag {
        Tag::End => {}
        Tag::Byte(v) => out.push(*v as u8),
        Tag::Short(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::Int(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::Long(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::Float(v) => out.extend_from_slice(&v.to_bits().to_be_bytes()),
        Tag::Double(v) => out.extend_from_slice(&v.to_bits().to_be_bytes()),
        Tag::ByteArray(v) => {
            // One reserve for the whole array instead of growing `out`
            // incrementally / checking capacity per element.
            out.reserve(v.len().saturating_add(4));
            out.extend_from_slice(&(v.len() as i32).to_be_bytes());
            out.extend(v.iter().map(|x| *x as u8));
        }
        Tag::Str(s) => encode_modified_utf8(s, out)?,
        Tag::List { elem_type, items } => {
            out.push(*elem_type);
            out.extend_from_slice(&(items.len() as i32).to_be_bytes());
            for it in items {
                write_payload(it, out)?;
            }
        }
        Tag::Compound(entries) => {
            for (name, val) in entries {
                out.push(val.type_id());
                encode_modified_utf8(name, out)?;
                write_payload(val, out)?;
            }
            out.push(0);
        }
        Tag::IntArray(v) => {
            out.reserve(v.len().saturating_mul(4).saturating_add(4));
            out.extend_from_slice(&(v.len() as i32).to_be_bytes());
            for x in v {
                out.extend_from_slice(&x.to_be_bytes());
            }
        }
        Tag::LongArray(v) => {
            out.reserve(v.len().saturating_mul(8).saturating_add(4));
            out.extend_from_slice(&(v.len() as i32).to_be_bytes());
            for x in v {
                out.extend_from_slice(&x.to_be_bytes());
            }
        }
    }
    Ok(())
}

/// Serialize a root named tag.
pub fn write_root(name: &str, tag: &Tag) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    out.push(tag.type_id());
    encode_modified_utf8(name, &mut out)?;
    write_payload(tag, &mut out)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_hand_built_root() {
        // 0A "root" { 03 "x" = 42 } 00
        let bytes: &[u8] = &[
            0x0A, 0x00, 0x04, b'r', b'o', b'o', b't', // compound "root"
            0x03, 0x00, 0x01, b'x', 0x00, 0x00, 0x00, 0x2A, // int x = 42
            0x00, // end
        ];
        let (name, tag, n) = parse_root(bytes).unwrap();
        assert_eq!(name, "root");
        assert_eq!(n, bytes.len());
        assert_eq!(tag.get("x").and_then(|t| t.as_i32()), Some(42));
    }

    #[test]
    fn roundtrip_all_tag_kinds() {
        let root = Tag::Compound(vec![
            ("b".into(), Tag::Byte(-5)),
            ("s".into(), Tag::Short(-300)),
            ("i".into(), Tag::Int(123456)),
            ("l".into(), Tag::Long(-9876543210)),
            ("f".into(), Tag::Float(1.5)),
            ("d".into(), Tag::Double(-2.25)),
            ("ba".into(), Tag::ByteArray(vec![1, -2, 3])),
            ("str".into(), Tag::Str("hello".into())),
            (
                "list".into(),
                Tag::List {
                    elem_type: 3,
                    items: vec![Tag::Int(7), Tag::Int(8)],
                },
            ),
            ("ia".into(), Tag::IntArray(vec![-1, 0, 1])),
            ("la".into(), Tag::LongArray(vec![5, -6])),
            (
                "empty_list".into(),
                Tag::List {
                    elem_type: 0,
                    items: vec![],
                },
            ),
            (
                "nested".into(),
                Tag::Compound(vec![("deep".into(), Tag::Str("v".into()))]),
            ),
        ]);
        let bytes = write_root("", &root).unwrap();
        let (name, back, _) = parse_root(&bytes).unwrap();
        assert_eq!(name, "");
        assert_eq!(back, root);
    }

    #[test]
    fn truncated_and_bad_inputs_error() {
        assert_eq!(parse_root(&[0x0A, 0x00]), Err(Error::Truncated));
        assert_eq!(
            parse_root(&[0x63, 0x00, 0x00]),
            Err(Error::InvalidTagId(0x63))
        );
        assert_eq!(parse_root(&[0x00]), Err(Error::InvalidTagId(0)));
        // trailing
        let mut v = write_root("r", &Tag::Compound(vec![])).unwrap();
        v.push(0xFF);
        assert!(matches!(parse_root(&v), Err(Error::TrailingBytes(1))));
    }

    #[test]
    fn negative_length_rejected() {
        // compound "r" { ByteArray "b" len=-1 }
        let bytes: &[u8] = &[
            0x0A, 0x00, 0x01, b'r', 0x07, 0x00, 0x01, b'b', 0xFF, 0xFF, 0xFF, 0xFF,
        ];
        assert_eq!(parse_root(bytes), Err(Error::InvalidLength(-1)));
    }

    #[test]
    fn modified_utf8_per_char_decoder_pins() {
        // ASCII regression (including both allowed NUL encodings).
        assert_eq!(decode_modified_utf8(b"hello"), Ok("hello".into()));
        assert_eq!(decode_modified_utf8(b""), Ok(String::new()));
        assert_eq!(decode_modified_utf8(&[0x00]), Ok("\0".into()));
        assert_eq!(decode_modified_utf8(&[0xC0, 0x80]), Ok("\0".into()));
        // 2-byte and 3-byte BMP.
        assert_eq!(decode_modified_utf8(&[0xC3, 0xA9]), Ok("é".into()));
        assert_eq!(decode_modified_utf8(&[0xE2, 0x82, 0xAC]), Ok("€".into()));
        // Multibyte before the modified NUL pair in one string.
        assert_eq!(
            decode_modified_utf8(&[0xC3, 0xA9, 0xC0, 0x80, b'z']),
            Ok("é\0z".into())
        );
        // Supplementary scalar U+1F600 as encoded D83D DE00 surrogate
        // pair (ED A0 BD ED B8 80).
        assert_eq!(
            decode_modified_utf8(&[0xED, 0xA0, 0xBD, 0xED, 0xB8, 0x80]),
            Ok("\u{1F600}".into())
        );
        // Lone surrogates: high alone, low alone, high+high.
        assert_eq!(
            decode_modified_utf8(&[0xED, 0xA0, 0xBD]),
            Err(Error::InvalidUtf8)
        );
        assert_eq!(
            decode_modified_utf8(&[0xED, 0xB8, 0x80]),
            Err(Error::InvalidUtf8)
        );
        assert_eq!(
            decode_modified_utf8(&[0xED, 0xA0, 0xBD, 0xED, 0xA0, 0xBD]),
            Err(Error::InvalidUtf8)
        );
        // Truncated sequences.
        assert_eq!(decode_modified_utf8(&[0xC0]), Err(Error::InvalidUtf8));
        assert_eq!(decode_modified_utf8(&[0xC3]), Err(Error::InvalidUtf8));
        assert_eq!(decode_modified_utf8(&[0xE2, 0x82]), Err(Error::InvalidUtf8));
        assert_eq!(
            decode_modified_utf8(&[0xED, 0xA0, 0xBD, 0xED, 0xB8]),
            Err(Error::InvalidUtf8)
        );
        // Overlong outside the NUL pair, and 4-byte standard UTF-8.
        assert_eq!(decode_modified_utf8(&[0xC0, 0x81]), Err(Error::InvalidUtf8));
        assert_eq!(decode_modified_utf8(&[0xC1, 0xBF]), Err(Error::InvalidUtf8));
        assert_eq!(
            decode_modified_utf8(&[0xE0, 0x80, 0xAF]),
            Err(Error::InvalidUtf8)
        );
        assert_eq!(
            decode_modified_utf8(&[0xF0, 0x9F, 0x98, 0x80]),
            Err(Error::InvalidUtf8)
        );
        // Multibyte + NUL survives the full NBT string wire round-trip.
        let root = Tag::Str("é\0z".into());
        let bytes = write_root("", &root).unwrap();
        let (_, back, consumed) = parse_root(&bytes).unwrap();
        assert_eq!(consumed, bytes.len());
        assert_eq!(back, root);
        // Supplementary scalars encode as a surrogate pair (Java
        // modified UTF-8), never as standard 4-byte UTF-8, and the
        // encoded form round-trips through the decoder above.
        let mut enc = Vec::new();
        encode_modified_utf8("\u{1F600}", &mut enc).unwrap();
        assert_eq!(enc, vec![0x00, 0x06, 0xED, 0xA0, 0xBD, 0xED, 0xB8, 0x80]);
        let root = Tag::Str("\u{1F600}\0é".into());
        let bytes = write_root("", &root).unwrap();
        let (_, back, _) = parse_root(&bytes).unwrap();
        assert_eq!(back, root);
        // The length prefix bounds the encoded byte count (NULs
        // expand to two bytes), so an overlong encoding errors
        // instead of wrapping the u16 prefix.
        let mut enc = Vec::new();
        assert_eq!(
            encode_modified_utf8(&"\0".repeat(40_000), &mut enc),
            Err(Error::InvalidLength(80_000))
        );
    }
}
