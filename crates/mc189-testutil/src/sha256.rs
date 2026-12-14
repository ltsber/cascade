//! Streaming SHA-256 helpers (TESTING.md / Agent 32: NIST vectors,
//! streaming 8 KiB) and the domain-separated digest used to fence
//! semantic vs storage chunk hashes per abstraction.

use sha2::{Digest, Sha256};
use std::fmt;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;

/// Read/write chunk size for streaming hashing (8 KiB, Agent 32).
pub const STREAMING_BUFFER_SIZE: usize = 8 * 1024;

/// Incremental SHA-256 hasher usable through [`Write`] (streaming writer)
/// or directly via [`StreamingSha256::update`].
#[derive(Debug, Clone)]
pub struct StreamingSha256 {
    inner: Sha256,
}

impl StreamingSha256 {
    pub fn new() -> Self {
        Self {
            inner: Sha256::new(),
        }
    }

    pub fn update(&mut self, data: &[u8]) {
        self.inner.update(data);
    }

    pub fn finalize(self) -> [u8; 32] {
        let out = self.inner.finalize();
        let mut digest = [0u8; 32];
        digest.copy_from_slice(&out);
        digest
    }
}

impl Default for StreamingSha256 {
    fn default() -> Self {
        Self::new()
    }
}

impl Write for StreamingSha256 {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.update(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// One-shot SHA-256 of an in-memory slice.
pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let mut h = StreamingSha256::new();
    h.update(data);
    h.finalize()
}

/// Streaming SHA-256 of everything readable from `reader`, read in
/// [`STREAMING_BUFFER_SIZE`] chunks (never loads the whole input).
pub fn sha256_read<R: Read>(mut reader: R) -> io::Result<[u8; 32]> {
    let mut hasher = StreamingSha256::new();
    let mut buf = [0u8; STREAMING_BUFFER_SIZE];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize())
}

/// Streaming SHA-256 of a file: `sha256_file(path) -> [u8; 32]`.
pub fn sha256_file<P: AsRef<Path>>(path: P) -> io::Result<[u8; 32]> {
    sha256_read(File::open(path)?)
}

/// Domain-separated digest: `SHA256( u64le(len(domain)) || domain ||
/// for each part: u64le(len(part)) || part )`.
///
/// Length-prefixing every field makes the encoding unambiguous:
/// `sha256_domain("x", &[b"ab", b"c"]) != sha256_domain("x", &[b"a", b"bc"])`,
/// and different domains never collide by concatenation. Use one domain
/// per abstraction / hash class (e.g. `"mc189/chunk/terrain"`,
/// `"mc189/chunk/storage"`) so semantic and storage hashes are fenced
/// from each other by construction (Agent 32).
pub fn sha256_domain(domain: &str, parts: &[&[u8]]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update((domain.len() as u64).to_le_bytes());
    h.update(domain.as_bytes());
    for part in parts {
        h.update((part.len() as u64).to_le_bytes());
        h.update(part);
    }
    let out = h.finalize();
    let mut digest = [0u8; 32];
    digest.copy_from_slice(&out);
    digest
}

/// Lowercase hex encoding (no separators).
pub fn to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0f) as usize] as char);
    }
    s
}

/// Alias for [`to_hex`].
pub fn hex(bytes: &[u8]) -> String {
    to_hex(bytes)
}

/// Error returned by [`parse_hex32`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseHexError {
    message: String,
}

impl ParseHexError {
    fn new(message: String) -> Self {
        Self { message }
    }
}

impl fmt::Display for ParseHexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for ParseHexError {}

/// Parse exactly 64 hex characters (upper or lower case) into `[u8; 32]`.
pub fn parse_hex32(text: &str) -> Result<[u8; 32], ParseHexError> {
    let bytes = text.as_bytes();
    if bytes.len() != 64 {
        return Err(ParseHexError::new(format!(
            "expected 64 hex characters (32 bytes), got {} bytes",
            bytes.len()
        )));
    }
    let mut out = [0u8; 32];
    for i in 0..32 {
        let hi = hex_val(bytes[2 * i])?;
        let lo = hex_val(bytes[2 * i + 1])?;
        out[i] = (hi << 4) | lo;
    }
    Ok(out)
}

fn hex_val(b: u8) -> Result<u8, ParseHexError> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err(ParseHexError::new(format!(
            "invalid hex character {:?}",
            b as char
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temp::TempDirGuard;

    // NIST / FIPS 180-2 example vectors.
    const EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    const MSG_56: &str = "abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
    const MSG_56_HASH: &str = "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1";
    const MILLION_A_HASH: &str = "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0";

    #[test]
    fn nist_empty() {
        assert_eq!(to_hex(&sha256_bytes(b"")), EMPTY);
    }

    #[test]
    fn nist_abc() {
        assert_eq!(to_hex(&sha256_bytes(b"abc")), ABC);
    }

    #[test]
    fn nist_56_byte() {
        assert_eq!(MSG_56.len(), 56);
        assert_eq!(to_hex(&sha256_bytes(MSG_56.as_bytes())), MSG_56_HASH);
        // Same message through the streaming reader (odd-sized reads).
        let hashed = sha256_read(MSG_56.as_bytes()).unwrap();
        assert_eq!(to_hex(&hashed), MSG_56_HASH);
    }

    #[test]
    fn nist_million_a_via_streaming_writer() {
        // 1_000_000 x 'a', fed in irregular chunks through the Write impl
        // (never materialised as one buffer).
        let mut h = StreamingSha256::new();
        let chunk = [b'a'; 8192];
        let mut remaining = 1_000_000usize;
        while remaining > 0 {
            let n = remaining.min(7_919); // deliberately unaligned writes
            h.write_all(&chunk[..n]).unwrap();
            remaining -= n;
        }
        assert_eq!(to_hex(&h.finalize()), MILLION_A_HASH);
    }

    #[test]
    fn sha256_file_matches_and_streams() {
        let dir = TempDirGuard::new().unwrap();
        let path = dir.path().join("million-a.bin");
        {
            let mut f = std::fs::File::create(&path).unwrap();
            let chunk = [b'a'; STREAMING_BUFFER_SIZE];
            let mut remaining = 1_000_000usize;
            while remaining > 0 {
                let n = remaining.min(chunk.len());
                f.write_all(&chunk[..n]).unwrap();
                remaining -= n;
            }
        }
        assert_eq!(to_hex(&sha256_file(&path).unwrap()), MILLION_A_HASH);

        let empty_path = dir.path().join("empty.bin");
        std::fs::write(&empty_path, b"").unwrap();
        assert_eq!(to_hex(&sha256_file(&empty_path).unwrap()), EMPTY);

        assert!(sha256_file(dir.path().join("does-not-exist")).is_err());
    }

    #[test]
    fn hex_roundtrip_and_parse_edges() {
        let digest = sha256_bytes(b"abc");
        assert_eq!(parse_hex32(&to_hex(&digest)).unwrap(), digest);
        assert_eq!(
            parse_hex32(&to_hex(&digest).to_uppercase()).unwrap(),
            digest
        );
        assert_eq!(hex(&digest), to_hex(&digest));
        assert!(parse_hex32("abcd").is_err()); // too short
        assert!(parse_hex32(&"z".repeat(64)).is_err()); // bad character
        assert!(parse_hex32(&"a".repeat(65)).is_err()); // too long
    }

    #[test]
    fn domain_separation() {
        let a = sha256_domain("mc189/chunk/terrain", &[b"ab", b"c"]);
        let split = sha256_domain("mc189/chunk/terrain", &[b"a", b"bc"]);
        let other_domain = sha256_domain("mc189/chunk/storage", &[b"ab", b"c"]);
        let plain = sha256_bytes(b"abc");
        assert_ne!(a, split, "part boundaries must matter");
        assert_ne!(a, other_domain, "domain must matter");
        assert_ne!(a, plain, "domain framing differs from bare hash");
        // Deterministic.
        assert_eq!(a, sha256_domain("mc189/chunk/terrain", &[b"ab", b"c"]));
        // One empty part is not the same as no parts (length framing).
        assert_ne!(sha256_domain("d", &[]), sha256_domain("d", &[b""]));
        assert_eq!(sha256_domain("d", &[]), sha256_domain("d", &[]));
    }
}
