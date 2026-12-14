//! Frame codec: length-prefixed frames + zlib compression (Agent B owns).

use super::varint::{write_varint, PacketReader};
use super::ProtoError;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use std::io::{self, Cursor, Read, Write};

pub const MAX_FRAME_BYTES: usize = 2_097_151;
pub const MAX_DECOMPRESSED_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct FrameCodec {
    /// None = compression disabled. Some(t>=0): compress payloads >= t
    /// bytes; smaller payloads go raw with DataLength=0. Set from the
    /// server's Set Compression packet (0x03 login / 0x46 play).
    pub threshold: Option<i32>,
}

impl Default for FrameCodec {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameCodec {
    pub fn new() -> Self {
        Self { threshold: None }
    }

    pub fn set_threshold(&mut self, threshold: i32) {
        self.threshold = if threshold < 0 { None } else { Some(threshold) };
    }

    /// Encode one packet (id + already-encoded payload) into a full frame.
    ///
    /// Wire form: `VarInt(body.len()) || body`, where body is either the
    /// plain packet (`VarInt(id) || payload`, compression disabled) or,
    /// with a threshold `t`: `VarInt(0) || plain` when `plain.len() < t`,
    /// else `VarInt(plain.len()) || zlib(plain)` (RFC 1950, fresh encoder
    /// per packet).
    pub fn encode_packet(&self, id: i32, payload: &[u8]) -> Result<Vec<u8>, ProtoError> {
        let mut plain = Vec::with_capacity(5 + payload.len());
        write_varint(&mut plain, id);
        plain.extend_from_slice(payload);

        let body = match self.threshold {
            Some(t) if t >= 0 => {
                if plain.len() < t as usize {
                    let mut body = Vec::with_capacity(1 + plain.len());
                    write_varint(&mut body, 0);
                    body.extend_from_slice(&plain);
                    body
                } else {
                    if plain.len() > i32::MAX as usize {
                        return Err(ProtoError::FrameTooLarge(plain.len()));
                    }
                    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
                    encoder.write_all(&plain)?;
                    let compressed = encoder.finish()?;
                    let mut body = Vec::with_capacity(5 + compressed.len());
                    write_varint(&mut body, plain.len() as i32);
                    body.extend_from_slice(&compressed);
                    body
                }
            }
            // None (or a negative value assigned directly to the pub field).
            _ => plain,
        };

        if body.len() > i32::MAX as usize {
            return Err(ProtoError::FrameTooLarge(body.len()));
        }
        let mut frame = Vec::with_capacity(5 + body.len());
        write_varint(&mut frame, body.len() as i32);
        frame.extend_from_slice(&body);
        Ok(frame)
    }

    /// Decode one packet from a blocking stream: returns (packet id, payload).
    pub fn decode_packet<R: Read>(&mut self, r: &mut R) -> Result<(i32, Vec<u8>), ProtoError> {
        match self.decode_packet_opt(r)? {
            Some(packet) => Ok(packet),
            // Clean EOF at a frame boundary is reported as Truncated at
            // this layer; `Connection::poll` uses the `_opt` form to map
            // it to a clean close instead.
            None => Err(ProtoError::Truncated),
        }
    }

    /// Like [`Self::decode_packet`], but returns `Ok(None)` on a clean EOF
    /// at a frame boundary (zero bytes read). EOF part-way through a
    /// frame-length VarInt, the body, or decompression is an error.
    pub(crate) fn decode_packet_opt<R: Read>(
        &mut self,
        r: &mut R,
    ) -> Result<Option<(i32, Vec<u8>)>, ProtoError> {
        let frame_len = match read_frame_length(r)? {
            Some(len) => len as usize,
            None => return Ok(None),
        };
        // Cap BEFORE allocating or reading the body. A negative VarInt
        // length reinterprets as a huge u32 and lands here too. The body
        // bytes are deliberately not consumed on this path.
        if frame_len > MAX_FRAME_BYTES {
            return Err(ProtoError::FrameTooLarge(frame_len));
        }

        let mut body = vec![0u8; frame_len];
        r.read_exact(&mut body).map_err(|e| {
            if e.kind() == io::ErrorKind::UnexpectedEof {
                ProtoError::Truncated
            } else {
                ProtoError::Io(e.to_string())
            }
        })?;

        let plain = self.unframe_body(&body)?;
        let mut reader = PacketReader::new(&plain);
        let id = reader.varint()?;
        Ok(Some((id, reader.rest().to_vec())))
    }

    /// Strip compression framing from a complete frame body, returning the
    /// plain packet (`VarInt(id) || payload`).
    fn unframe_body(&self, body: &[u8]) -> Result<Vec<u8>, ProtoError> {
        let threshold = match self.threshold {
            Some(t) if t >= 0 => t,
            _ => return Ok(body.to_vec()),
        };

        let mut reader = PacketReader::new(body);
        let data_length = reader.varint()?;
        if data_length < 0 {
            return Err(ProtoError::InvalidLength(data_length));
        }
        if data_length == 0 {
            return Ok(reader.rest().to_vec());
        }

        let expected = data_length as usize;
        if expected < threshold as usize {
            return Err(ProtoError::Protocol(format!(
                "compressed DataLength {data_length} below threshold {threshold}"
            )));
        }
        if expected > MAX_DECOMPRESSED_BYTES {
            return Err(ProtoError::DecompressedTooLarge(expected));
        }

        let compressed = reader.rest();
        let mut decoder =
            ZlibDecoder::new(Cursor::new(compressed)).take((MAX_DECOMPRESSED_BYTES + 1) as u64);
        let mut plain = Vec::with_capacity(expected);
        decoder
            .read_to_end(&mut plain)
            .map_err(|e| ProtoError::Protocol(format!("zlib decompression failed: {e}")))?;

        if plain.len() > MAX_DECOMPRESSED_BYTES {
            return Err(ProtoError::DecompressedTooLarge(plain.len()));
        }
        if plain.len() != expected {
            return Err(ProtoError::Protocol(format!(
                "decompressed length {} != DataLength {expected}",
                plain.len()
            )));
        }
        Ok(plain)
    }
}

/// Read one byte, retrying on `Interrupted`. `Ok(None)` is a clean EOF.
fn read_one_byte<R: Read>(r: &mut R) -> Result<Option<u8>, ProtoError> {
    let mut buf = [0u8; 1];
    loop {
        match r.read(&mut buf) {
            Ok(0) => return Ok(None),
            Ok(_) => return Ok(Some(buf[0])),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(ProtoError::Io(e.to_string())),
        }
    }
}

/// Read the frame-length VarInt byte-by-byte (max 5 bytes). Returns the raw
/// u32 bit pattern; the caller caps it, which also rejects negative lengths
/// (huge u32). `Ok(None)` means clean EOF before the first byte.
fn read_frame_length<R: Read>(r: &mut R) -> Result<Option<u32>, ProtoError> {
    let first = match read_one_byte(r)? {
        Some(b) => b,
        None => return Ok(None),
    };
    let mut result = (first & 0x7F) as u32;
    if first & 0x80 == 0 {
        return Ok(Some(result));
    }
    for shift in [7u32, 14, 21, 28] {
        let byte = read_one_byte(r)?.ok_or(ProtoError::Truncated)?;
        result |= ((byte & 0x7F) as u32) << shift;
        if byte & 0x80 == 0 {
            return Ok(Some(result));
        }
    }
    // Five bytes read and the continuation bit is still set: a 6th byte
    // would exceed the VarInt maximum.
    Err(ProtoError::InvalidVarint)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::varint::{encode_varint, PacketReader};
    use flate2::read::GzDecoder;
    use flate2::write::GzEncoder;
    use std::io::Cursor;

    /// Reader that yields at most one byte per `read` call, exercising
    /// fragmented TCP delivery.
    struct OneByteReader<R: Read>(R);

    impl<R: Read> Read for OneByteReader<R> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if buf.is_empty() {
                return Ok(0);
            }
            self.0.read(&mut buf[..1])
        }
    }

    fn zlib_compress(data: &[u8]) -> Vec<u8> {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(data).unwrap();
        encoder.finish().unwrap()
    }

    /// Split a raw encoded frame into (frame length, body).
    fn parse_raw_frame(frame: &[u8]) -> (i32, Vec<u8>) {
        let mut reader = PacketReader::new(frame);
        let len = reader.varint().unwrap();
        assert!(len >= 0, "frame length must be non-negative");
        assert_eq!(reader.remaining(), len as usize);
        (len, reader.rest().to_vec())
    }

    /// Split a compression-enabled body into (DataLength, remaining bytes).
    fn parse_body(body: &[u8]) -> (i32, Vec<u8>) {
        let mut reader = PacketReader::new(body);
        let data_length = reader.varint().unwrap();
        (data_length, reader.rest().to_vec())
    }

    #[test]
    fn roundtrip_no_compression() {
        let codec = FrameCodec::new();
        assert_eq!(codec.threshold, None);

        let payload1 = b"hello framed world".to_vec();
        let payload2: Vec<u8> = (0u8..=255).collect();
        let frame1 = codec.encode_packet(0x02, &payload1).unwrap();
        let frame2 = codec.encode_packet(0x21, &payload2).unwrap();

        // Raw form: VarInt(body.len()) || VarInt(id) || payload.
        let (_, body) = parse_raw_frame(&frame1);
        let mut expected_plain = encode_varint(0x02);
        expected_plain.extend_from_slice(&payload1);
        assert_eq!(body, expected_plain);

        let mut stream = Cursor::new([frame1, frame2].concat());
        let mut decoder = FrameCodec::new();
        assert_eq!(
            decoder.decode_packet(&mut stream).unwrap(),
            (0x02, payload1)
        );
        assert_eq!(
            decoder.decode_packet(&mut stream).unwrap(),
            (0x21, payload2)
        );
    }

    #[test]
    fn threshold_boundary_255_256_257() {
        let mut encoder = FrameCodec::new();
        encoder.set_threshold(256);
        let mut decoder = FrameCodec::new();
        decoder.set_threshold(256);

        // id 0x00 is a 1-byte VarInt, so payload sizes 254/255/256 make
        // plain (id + payload) exactly 255/256/257 bytes.
        for plain_len in [255usize, 256, 257] {
            let payload: Vec<u8> = (0..plain_len - 1).map(|i| (i % 251) as u8).collect();
            let frame = encoder.encode_packet(0x00, &payload).unwrap();

            let mut expected_plain = encode_varint(0x00);
            expected_plain.extend_from_slice(&payload);
            assert_eq!(expected_plain.len(), plain_len);

            let (_, body) = parse_raw_frame(&frame);
            let (data_length, rest) = parse_body(&body);
            if plain_len < 256 {
                assert_eq!(data_length, 0, "plain {plain_len} must go raw");
                assert_eq!(rest, expected_plain);
            } else {
                assert_eq!(
                    data_length as usize, plain_len,
                    "plain {plain_len} must be compressed with its length"
                );
                // RFC 1950 zlib, not gzip (gzip starts 1f 8b).
                assert_eq!(rest[0], 0x78);
                assert_ne!(&rest[..2], b"\x1f\x8b");
                let mut inflated = Vec::new();
                ZlibDecoder::new(Cursor::new(&rest))
                    .read_to_end(&mut inflated)
                    .unwrap();
                assert_eq!(inflated, expected_plain);
            }

            let mut stream = Cursor::new(frame);
            assert_eq!(decoder.decode_packet(&mut stream).unwrap(), (0x00, payload));
        }
    }

    #[test]
    fn fragmented_one_byte_reader() {
        let mut encoder = FrameCodec::new();
        encoder.set_threshold(256);
        // Compressed (>256) and raw (<256) packets back to back.
        let big_payload: Vec<u8> = (0..1000).map(|i| (i % 251) as u8).collect();
        let small_payload = b"tiny".to_vec();
        let mut wire = encoder.encode_packet(0x21, &big_payload).unwrap();
        wire.extend_from_slice(&encoder.encode_packet(0x00, &small_payload).unwrap());

        let mut decoder = FrameCodec::new();
        decoder.set_threshold(256);
        let mut fragmented = OneByteReader(Cursor::new(wire));
        assert_eq!(
            decoder.decode_packet(&mut fragmented).unwrap(),
            (0x21, big_payload)
        );
        assert_eq!(
            decoder.decode_packet(&mut fragmented).unwrap(),
            (0x00, small_payload)
        );
    }

    #[test]
    fn oversized_frame_length_rejected_without_reading_body() {
        let header = encode_varint(3_000_000);
        let mut stream = Cursor::new(header.clone());
        let mut decoder = FrameCodec::new();
        assert_eq!(
            decoder.decode_packet(&mut stream),
            Err(ProtoError::FrameTooLarge(3_000_000))
        );
        // Only the header bytes were consumed; no body was read.
        assert_eq!(stream.position() as usize, header.len());

        // A negative length reinterprets as a huge u32 and is also capped.
        let mut stream = Cursor::new(encode_varint(-1));
        assert_eq!(
            decoder.decode_packet(&mut stream),
            Err(ProtoError::FrameTooLarge(u32::MAX as usize))
        );
    }

    #[test]
    fn lying_data_length_rejected() {
        let mut decoder = FrameCodec::new();
        decoder.set_threshold(256);

        // Valid zlib of "abc", but the header claims 999 bytes.
        let mut body = encode_varint(999);
        body.extend_from_slice(&zlib_compress(b"abc"));
        let mut frame = encode_varint(body.len() as i32);
        frame.extend_from_slice(&body);

        let mut stream = Cursor::new(frame);
        let err = decoder.decode_packet(&mut stream).unwrap_err();
        assert!(
            matches!(err, ProtoError::Protocol(_)),
            "expected protocol error, got {err:?}"
        );

        // A compressed DataLength below the threshold is also a protocol
        // error, even when the zlib payload itself is honest.
        let mut body = encode_varint(3);
        body.extend_from_slice(&zlib_compress(b"abc"));
        let mut frame = encode_varint(body.len() as i32);
        frame.extend_from_slice(&body);
        let mut stream = Cursor::new(frame);
        let err = decoder.decode_packet(&mut stream).unwrap_err();
        assert!(
            matches!(err, ProtoError::Protocol(_)),
            "expected protocol error, got {err:?}"
        );
    }

    #[test]
    fn gzip_framed_as_zlib_rejected() {
        let payload: Vec<u8> = (0..300).map(|i| (i % 251) as u8).collect();
        let mut plain = encode_varint(0x21);
        plain.extend_from_slice(&payload);

        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&plain).unwrap();
        let gzipped = encoder.finish().unwrap();
        assert_eq!(&gzipped[..2], b"\x1f\x8b");

        let mut body = encode_varint(plain.len() as i32);
        body.extend_from_slice(&gzipped);
        let mut frame = encode_varint(body.len() as i32);
        frame.extend_from_slice(&body);

        let mut decoder = FrameCodec::new();
        decoder.set_threshold(256);
        let mut stream = Cursor::new(frame);
        let err = decoder.decode_packet(&mut stream).unwrap_err();
        assert!(
            matches!(err, ProtoError::Protocol(_)),
            "expected protocol error, got {err:?}"
        );

        // Sanity: the same bytes really are valid gzip of the plain packet.
        let mut inflated = Vec::new();
        GzDecoder::new(Cursor::new(gzipped.as_slice()))
            .read_to_end(&mut inflated)
            .unwrap();
        assert_eq!(inflated, plain);
    }

    #[test]
    fn negative_threshold_disables_compression() {
        let mut codec = FrameCodec::new();
        codec.set_threshold(256);
        assert_eq!(codec.threshold, Some(256));
        codec.set_threshold(-1);
        assert_eq!(codec.threshold, None);

        let payload = vec![b'z'; 1000];
        let frame = codec.encode_packet(0x01, &payload).unwrap();
        let (_, body) = parse_raw_frame(&frame);
        let mut expected_plain = encode_varint(0x01);
        expected_plain.extend_from_slice(&payload);
        // No DataLength prefix: body is exactly the plain packet.
        assert_eq!(body, expected_plain);

        let mut stream = Cursor::new(frame);
        let mut decoder = FrameCodec::new();
        assert_eq!(decoder.decode_packet(&mut stream).unwrap(), (0x01, payload));
    }

    #[test]
    fn mid_varint_eof_and_overlong_frame_length() {
        let mut decoder = FrameCodec::new();

        // EOF after a continuation byte: truncated, not clean.
        let mut stream = Cursor::new(vec![0x80u8]);
        assert_eq!(
            decoder.decode_packet(&mut stream),
            Err(ProtoError::Truncated)
        );

        // Six-byte VarInt exceeds the 5-byte maximum.
        let mut stream = Cursor::new(vec![0x80u8, 0x80, 0x80, 0x80, 0x80, 0x01]);
        assert_eq!(
            decoder.decode_packet(&mut stream),
            Err(ProtoError::InvalidVarint)
        );
    }
}
