//! VarInt/VarLong codec + packet cursor (Agent A owns hardening/extends).

use super::ProtoError;
use std::io::Read;

/// Read a VarInt from a stream (max 5 bytes, signed reinterpretation).
pub fn read_varint<R: Read>(r: &mut R) -> Result<i32, ProtoError> {
    let mut result: u32 = 0;
    let mut shift = 0u32;
    loop {
        let mut b = [0u8; 1];
        r.read_exact(&mut b).map_err(|e| {
            if e.kind() == std::io::ErrorKind::UnexpectedEof {
                ProtoError::Truncated
            } else {
                ProtoError::Io(e.to_string())
            }
        })?;
        result |= ((b[0] & 0x7F) as u32) << shift;
        if b[0] & 0x80 == 0 {
            return Ok(result as i32);
        }
        shift += 7;
        if shift >= 35 {
            return Err(ProtoError::InvalidVarint);
        }
    }
}

pub fn read_varlong<R: Read>(r: &mut R) -> Result<i64, ProtoError> {
    let mut result: u64 = 0;
    let mut shift = 0u32;
    loop {
        let mut b = [0u8; 1];
        r.read_exact(&mut b).map_err(|e| {
            if e.kind() == std::io::ErrorKind::UnexpectedEof {
                ProtoError::Truncated
            } else {
                ProtoError::Io(e.to_string())
            }
        })?;
        result |= ((b[0] & 0x7F) as u64) << shift;
        if b[0] & 0x80 == 0 {
            return Ok(result as i64);
        }
        shift += 7;
        if shift >= 70 {
            return Err(ProtoError::InvalidVarint);
        }
    }
}

pub fn write_varint(out: &mut Vec<u8>, value: i32) {
    let mut v = value as u32;
    loop {
        if v & !0x7F == 0 {
            out.push(v as u8);
            break;
        }
        out.push(((v & 0x7F) | 0x80) as u8);
        v >>= 7;
    }
}

pub fn write_varlong(out: &mut Vec<u8>, value: i64) {
    let mut v = value as u64;
    loop {
        if v & !0x7F == 0 {
            out.push(v as u8);
            break;
        }
        out.push(((v & 0x7F) | 0x80) as u8);
        v >>= 7;
    }
}

pub fn encode_varint(value: i32) -> Vec<u8> {
    let mut v = Vec::with_capacity(5);
    write_varint(&mut v, value);
    v
}

/// Cursor over one packet's payload bytes.
pub struct PacketReader<'a> {
    buf: &'a [u8],
    pub pos: usize,
}

impl<'a> PacketReader<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }
    pub fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }
    pub fn is_empty(&self) -> bool {
        self.remaining() == 0
    }
    pub fn rest(&self) -> &'a [u8] {
        // `pos` is public, so it may have been moved past the end by a
        // caller; return an empty slice instead of panicking.
        self.buf.get(self.pos..).unwrap_or(&[])
    }
    pub fn take(&mut self, n: usize) -> Result<&'a [u8], ProtoError> {
        // Checked end bound also covers a caller-mutated `pos` past the
        // buffer (and `pos + n` overflow) without panicking.
        let end = self.pos.checked_add(n).ok_or(ProtoError::Truncated)?;
        if end > self.buf.len() {
            return Err(ProtoError::Truncated);
        }
        let s = &self.buf[self.pos..end];
        self.pos = end;
        Ok(s)
    }
    pub fn u8(&mut self) -> Result<u8, ProtoError> {
        Ok(self.take(1)?[0])
    }
    pub fn i8(&mut self) -> Result<i8, ProtoError> {
        Ok(self.u8()? as i8)
    }
    pub fn boolean(&mut self) -> Result<bool, ProtoError> {
        Ok(self.u8()? != 0)
    }
    pub fn i16(&mut self) -> Result<i16, ProtoError> {
        let b = self.take(2)?;
        Ok(i16::from_be_bytes([b[0], b[1]]))
    }
    pub fn u16(&mut self) -> Result<u16, ProtoError> {
        let b = self.take(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }
    pub fn i32(&mut self) -> Result<i32, ProtoError> {
        let b = self.take(4)?;
        Ok(i32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }
    pub fn i64(&mut self) -> Result<i64, ProtoError> {
        let b = self.take(8)?;
        Ok(i64::from_be_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }
    pub fn f32(&mut self) -> Result<f32, ProtoError> {
        let b = self.take(4)?;
        Ok(f32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }
    pub fn f64(&mut self) -> Result<f64, ProtoError> {
        let b = self.take(8)?;
        Ok(f64::from_be_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }
    pub fn varint(&mut self) -> Result<i32, ProtoError> {
        let mut result: u32 = 0;
        let mut shift = 0u32;
        loop {
            let byte = self.u8()?;
            result |= ((byte & 0x7F) as u32) << shift;
            if byte & 0x80 == 0 {
                return Ok(result as i32);
            }
            shift += 7;
            if shift >= 35 {
                return Err(ProtoError::InvalidVarint);
            }
        }
    }
    pub fn varlong(&mut self) -> Result<i64, ProtoError> {
        let mut result: u64 = 0;
        let mut shift = 0u32;
        loop {
            let byte = self.u8()?;
            result |= ((byte & 0x7F) as u64) << shift;
            if byte & 0x80 == 0 {
                return Ok(result as i64);
            }
            shift += 7;
            if shift >= 70 {
                return Err(ProtoError::InvalidVarint);
            }
        }
    }
    /// Read a VarInt-length-prefixed UTF-8 string with a character cap.
    ///
    /// The length must be non-negative and at most `max_chars * 4` bytes:
    /// a Rust `char` encodes to at most 4 UTF-8 bytes, so a longer byte
    /// length cannot decode to `max_chars` characters (mirrors vanilla's
    /// pre-check before reading, adapted from its 3-byte modified-UTF-8
    /// factor to UTF-8's 4). The decoded character count is then also
    /// checked against `max_chars`, since short ASCII strings can pass
    /// the byte bound while exceeding the character bound. Violations
    /// return `InvalidLength(byte_len)`; the byte bound is checked
    /// before any payload bytes are consumed/copied.
    pub fn string_with_max(&mut self, max_chars: usize) -> Result<String, ProtoError> {
        let len = self.varint()?;
        if len < 0 {
            return Err(ProtoError::InvalidLength(len));
        }
        let byte_len = len as usize;
        // Saturating: a huge `max_chars` degrades to "no byte cap beyond
        // the buffer" instead of wrapping to a small cap in release.
        if byte_len > max_chars.saturating_mul(4) {
            return Err(ProtoError::InvalidLength(len));
        }
        let bytes = self.take(byte_len)?;
        let s = String::from_utf8(bytes.to_vec()).map_err(|_| ProtoError::InvalidUtf8)?;
        if s.chars().count() > max_chars {
            return Err(ProtoError::InvalidLength(len));
        }
        Ok(s)
    }
    /// Read a string with the generous vanilla cap of 32767 characters
    /// (at most 32767 * 4 bytes on the wire).
    pub fn string(&mut self) -> Result<String, ProtoError> {
        self.string_with_max(32767)
    }
    pub fn bytes(&mut self) -> Result<Vec<u8>, ProtoError> {
        let len = self.varint()?;
        if len < 0 {
            return Err(ProtoError::InvalidLength(len));
        }
        Ok(self.take(len as usize)?.to_vec())
    }
}

/// Builder for packet payloads.
#[derive(Default)]
pub struct PacketWriter {
    pub buf: Vec<u8>,
}

impl PacketWriter {
    pub fn new() -> Self {
        Self { buf: Vec::new() }
    }
    pub fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }
    pub fn i8(&mut self, v: i8) {
        self.buf.push(v as u8);
    }
    pub fn boolean(&mut self, v: bool) {
        self.buf.push(if v { 1 } else { 0 });
    }
    pub fn i16(&mut self, v: i16) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }
    pub fn u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }
    pub fn i32(&mut self, v: i32) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }
    pub fn i64(&mut self, v: i64) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }
    pub fn f32(&mut self, v: f32) {
        self.buf.extend_from_slice(&v.to_bits().to_be_bytes());
    }
    pub fn f64(&mut self, v: f64) {
        self.buf.extend_from_slice(&v.to_bits().to_be_bytes());
    }
    pub fn varint(&mut self, v: i32) {
        write_varint(&mut self.buf, v);
    }
    pub fn varlong(&mut self, v: i64) {
        write_varlong(&mut self.buf, v);
    }
    pub fn string(&mut self, s: &str) {
        self.varint(s.len() as i32);
        self.buf.extend_from_slice(s.as_bytes());
    }
    pub fn bytes(&mut self, b: &[u8]) {
        self.varint(b.len() as i32);
        self.buf.extend_from_slice(b);
    }
    pub fn raw(&mut self, b: &[u8]) {
        self.buf.extend_from_slice(b);
    }
    pub fn finish(self) -> Vec<u8> {
        self.buf
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// Reader that returns at most one byte per `read` call (even when
    /// given a larger buffer), exercising short-read handling in the
    /// stream VarInt/VarLong decoders.
    struct DripReader<'a> {
        buf: &'a [u8],
        pos: usize,
    }

    impl<'a> DripReader<'a> {
        fn new(buf: &'a [u8]) -> Self {
            Self { buf, pos: 0 }
        }
    }

    impl Read for DripReader<'_> {
        fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
            if out.is_empty() || self.pos >= self.buf.len() {
                return Ok(0);
            }
            out[0] = self.buf[self.pos];
            self.pos += 1;
            Ok(1)
        }
    }

    #[test]
    fn varint_goldens() {
        let cases: &[(i32, &[u8])] = &[
            (0, &[0x00]),
            (1, &[0x01]),
            (127, &[0x7F]),
            (128, &[0x80, 0x01]),
            (255, &[0xFF, 0x01]),
            (300, &[0xAC, 0x02]),
            (47, &[0x2F]),
            (i32::MAX, &[0xFF, 0xFF, 0xFF, 0xFF, 0x07]),
            (-1, &[0xFF, 0xFF, 0xFF, 0xFF, 0x0F]),
            (i32::MIN, &[0x80, 0x80, 0x80, 0x80, 0x08]),
        ];
        for (value, expected) in cases {
            assert_eq!(&encode_varint(*value), expected, "encode {value}");
            let mut cur = Cursor::new(expected.to_vec());
            assert_eq!(read_varint(&mut cur).unwrap(), *value);
            let mut r = PacketReader::new(expected);
            assert_eq!(r.varint().unwrap(), *value);
        }
    }

    #[test]
    fn varlong_minus_one_golden() {
        let mut out = Vec::new();
        write_varlong(&mut out, -1);
        assert_eq!(
            out,
            vec![0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x01]
        );
        let mut r = PacketReader::new(&out);
        assert_eq!(r.varlong().unwrap(), -1);
    }

    #[test]
    fn overlong_varint_rejected() {
        let bytes = [0x80u8, 0x80, 0x80, 0x80, 0x80, 0x80, 0x01];
        let mut r = PacketReader::new(&bytes);
        assert_eq!(r.varint(), Err(ProtoError::InvalidVarint));
        let mut cur = Cursor::new(bytes.to_vec());
        assert_eq!(read_varint(&mut cur), Err(ProtoError::InvalidVarint));
    }

    #[test]
    fn writer_reader_roundtrip() {
        let mut w = PacketWriter::new();
        w.varint(-12345);
        w.i16(-300);
        w.i64(1234567890123);
        w.f32(1.5);
        w.string("héllo");
        w.boolean(true);
        let bytes = w.finish();
        let mut r = PacketReader::new(&bytes);
        assert_eq!(r.varint().unwrap(), -12345);
        assert_eq!(r.i16().unwrap(), -300);
        assert_eq!(r.i64().unwrap(), 1234567890123);
        assert_eq!(r.f32().unwrap(), 1.5);
        assert_eq!(r.string().unwrap(), "héllo");
        assert!(r.boolean().unwrap());
        assert!(r.is_empty());
    }

    #[test]
    fn stream_varint_via_drip_reader() {
        // The wrapper really is one-byte-at-a-time, even for a big buffer.
        let mut probe = DripReader::new(&[0xAC, 0x02]);
        let mut big = [0u8; 8];
        assert_eq!(probe.read(&mut big).unwrap(), 1);
        assert_eq!(big[0], 0xAC);
        assert_eq!(probe.pos, 1);

        for value in [0, 1, 127, 128, 300, 47, i32::MAX, -1, i32::MIN] {
            let encoded = encode_varint(value);
            let mut drip = DripReader::new(&encoded);
            assert_eq!(read_varint(&mut drip).unwrap(), value, "value {value}");
            assert_eq!(drip.pos, encoded.len(), "consumed for {value}");
        }

        // Consecutive values share one stream without losing alignment.
        let mut stream = Vec::new();
        for value in [300, -1, 42] {
            write_varint(&mut stream, value);
        }
        let mut drip = DripReader::new(&stream);
        assert_eq!(read_varint(&mut drip).unwrap(), 300);
        assert_eq!(read_varint(&mut drip).unwrap(), -1);
        assert_eq!(read_varint(&mut drip).unwrap(), 42);
        assert_eq!(drip.pos, stream.len());

        // Truncated (continuation byte then EOF, and empty) and overlong.
        let mut drip = DripReader::new(&[0x80]);
        assert_eq!(read_varint(&mut drip), Err(ProtoError::Truncated));
        let mut drip = DripReader::new(&[]);
        assert_eq!(read_varint(&mut drip), Err(ProtoError::Truncated));
        let mut drip = DripReader::new(&[0x80u8, 0x80, 0x80, 0x80, 0x80, 0x80, 0x01]);
        assert_eq!(read_varint(&mut drip), Err(ProtoError::InvalidVarint));

        // VarLong through the same drip feed.
        for value in [0i64, 300, -1, i64::MIN, i64::MAX] {
            let mut encoded = Vec::new();
            write_varlong(&mut encoded, value);
            let mut drip = DripReader::new(&encoded);
            assert_eq!(read_varlong(&mut drip).unwrap(), value, "value {value}");
            assert_eq!(drip.pos, encoded.len(), "consumed for {value}");
        }
    }

    fn encoded_string(s: &str) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.string(s);
        w.finish()
    }

    #[test]
    fn string_with_max_enforces_byte_and_char_caps() {
        // At the cap: "héllo" is 5 chars / 6 bytes.
        let bytes = encoded_string("héllo");
        let mut r = PacketReader::new(&bytes);
        assert_eq!(r.string_with_max(5).unwrap(), "héllo");
        assert!(r.is_empty());
        // Byte cap: 6 bytes > 1*4.
        let mut r = PacketReader::new(&bytes);
        assert_eq!(r.string_with_max(1), Err(ProtoError::InvalidLength(6)));
        // Char cap with bytes inside the bound: 6 <= 2*4 but 5 chars > 2.
        let mut r = PacketReader::new(&bytes);
        assert_eq!(r.string_with_max(2), Err(ProtoError::InvalidLength(6)));
        // ASCII: 4 bytes <= 2*4 but 4 chars > 2.
        let bytes = encoded_string("abcd");
        let mut r = PacketReader::new(&bytes);
        assert_eq!(r.string_with_max(2), Err(ProtoError::InvalidLength(4)));
        // Multi-byte chars at exactly 4 bytes/char.
        let bytes = encoded_string("🦀");
        let mut r = PacketReader::new(&bytes);
        assert_eq!(r.string_with_max(1).unwrap(), "🦀");
        let bytes = encoded_string("🦀🦀");
        let mut r = PacketReader::new(&bytes);
        assert_eq!(r.string_with_max(1), Err(ProtoError::InvalidLength(8)));
        // Empty string with a zero cap.
        let bytes = encoded_string("");
        let mut r = PacketReader::new(&bytes);
        assert_eq!(r.string_with_max(0).unwrap(), "");
        let bytes = encoded_string("a");
        let mut r = PacketReader::new(&bytes);
        assert_eq!(r.string_with_max(0), Err(ProtoError::InvalidLength(1)));

        // Negative length.
        let neg_one = encode_varint(-1);
        let mut r = PacketReader::new(&neg_one);
        assert_eq!(r.string_with_max(10), Err(ProtoError::InvalidLength(-1)));
        // Oversized length is rejected before payload is touched: a
        // declared length with no payload at all still reports the
        // length, not Truncated.
        let mut w = PacketWriter::new();
        w.varint(1_000_000);
        let bytes = w.finish();
        let mut r = PacketReader::new(&bytes);
        assert_eq!(
            r.string_with_max(10),
            Err(ProtoError::InvalidLength(1_000_000))
        );
        // Within cap but payload short: Truncated.
        let mut w = PacketWriter::new();
        w.varint(5);
        w.raw(b"ab");
        let bytes = w.finish();
        let mut r = PacketReader::new(&bytes);
        assert_eq!(r.string_with_max(100), Err(ProtoError::Truncated));
        // Within cap but not UTF-8.
        let mut w = PacketWriter::new();
        w.varint(1);
        w.u8(0xFF);
        let bytes = w.finish();
        let mut r = PacketReader::new(&bytes);
        assert_eq!(r.string_with_max(100), Err(ProtoError::InvalidUtf8));
    }

    #[test]
    fn string_default_cap_is_32767_chars() {
        let ok = "a".repeat(32767);
        let bytes = encoded_string(&ok);
        let mut r = PacketReader::new(&bytes);
        assert_eq!(r.string().unwrap(), ok);
        assert!(r.is_empty());

        let too_many = "a".repeat(32768);
        let bytes = encoded_string(&too_many);
        let mut r = PacketReader::new(&bytes);
        assert_eq!(r.string(), Err(ProtoError::InvalidLength(32768)));

        // 4-byte chars: 32767 * 4 bytes exactly passes the byte cap,
        // one more char (131072 bytes) exceeds 32767*4.
        let ok = "🦀".repeat(32767);
        let bytes = encoded_string(&ok);
        let mut r = PacketReader::new(&bytes);
        assert_eq!(r.string().unwrap(), ok);
        let too_many = "🦀".repeat(32768);
        let bytes = encoded_string(&too_many);
        let mut r = PacketReader::new(&bytes);
        assert_eq!(r.string(), Err(ProtoError::InvalidLength(131072)));
    }

    #[test]
    fn packet_reader_pos_past_end_does_not_panic() {
        let mut r = PacketReader::new(&[1, 2, 3]);
        r.pos = 99;
        assert_eq!(r.remaining(), 0);
        assert!(r.is_empty());
        assert_eq!(r.rest(), &[] as &[u8]);
        assert_eq!(r.take(0), Err(ProtoError::Truncated));
        assert_eq!(r.take(1), Err(ProtoError::Truncated));
        assert_eq!(r.u8(), Err(ProtoError::Truncated));

        let mut r = PacketReader::new(&[1]);
        r.pos = usize::MAX;
        assert_eq!(r.rest(), &[] as &[u8]);
        assert_eq!(r.take(1), Err(ProtoError::Truncated));
    }
}
