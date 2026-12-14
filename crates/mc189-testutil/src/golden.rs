//! Chunk golden files: one file per seed+dimension (Agent 32).
//!
//! Canonical text format v1 (hashes committed, raw data local):
//!
//! ```text
//! # mc189 chunk golden v1
//! seed -4731273322343239275
//! dim 0
//! generator default
//! chunk x=0 z=0 presence_mask=0x00ff terrain_hash=<64hex> chunk_hash=<64hex> storage_hash=<64hex> biome_hash=<64hex> heightmap_hash=<64hex> features_hash=<64hex> structures_hash=<64hex>
//! section y=0 section_hash=<64hex>
//! section y=1 section_hash=<64hex>
//! chunk x=1 z=0 presence_mask=0x0000 terrain_hash=<64hex> ...
//! ```
//!
//! - Header: `seed <i64>`, `dim <i32>`, `generator <tokens to end of
//!   line>`, each exactly once, before any chunk. An optional
//!   `format_version <n>` header is accepted only when `n == 1`.
//! - Per chunk: coordinates, `presence_mask` (bit `y` = section `y` of the
//!   16 sections in a chunk column is present; decimal or `0x` hex) and
//!   the seven hashes `terrain_hash` (semantic terrain),
//!   `chunk_hash` (semantic chunk), `storage_hash` (storage encoding —
//!   fenced from the semantic hashes, Agent 32), `biome_hash`,
//!   `heightmap_hash`, `features_hash`, `structures_hash`.
//! - `section` lines follow their chunk and carry that section's hash.
//! - Blank lines and `#` comments are ignored. Hashes are 64 lowercase
//!   hex chars when written; parsing accepts upper case too.
//! - Parser aliases (canonical form is always written): `biome=`,
//!   `heightmap=`, `features=`, `structures=` for the corresponding
//!   `*_hash=` keys, and `hash=` for `section_hash=`.
//!
//! Parsing is strict about unknown keys/records, duplicate headers,
//! duplicate chunk coordinates and duplicate section `y` within a chunk
//! so a typo in a committed golden fails loudly instead of silently
//! dropping a field.

use crate::sha256::{parse_hex32, to_hex};
use std::collections::HashSet;
use std::fmt;
use std::io::{self, Write as _};
use std::path::Path;
use std::str::FromStr;

/// Golden format version written by this crate.
pub const GOLDEN_FORMAT_VERSION: u32 = 1;

/// First (comment) line of every written golden file.
pub const GOLDEN_HEADER_LINE: &str = "# mc189 chunk golden v1";

/// Parse error with a 1-based line number (`0` = whole-file problem such
/// as a missing header field detected at end of input).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoldenParseError {
    line: usize,
    message: String,
}

impl GoldenParseError {
    pub fn line(&self) -> usize {
        self.line
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    fn new(line: usize, message: impl Into<String>) -> Self {
        Self {
            line,
            message: message.into(),
        }
    }
}

impl fmt::Display for GoldenParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line == 0 {
            write!(f, "golden parse error: {}", self.message)
        } else {
            write!(
                f,
                "golden parse error at line {}: {}",
                self.line, self.message
            )
        }
    }
}

impl std::error::Error for GoldenParseError {}

/// Error for file-level golden operations (parse or I/O).
#[derive(Debug)]
pub enum GoldenError {
    Parse(GoldenParseError),
    Io(io::Error),
}

impl fmt::Display for GoldenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GoldenError::Parse(e) => write!(f, "{e}"),
            GoldenError::Io(e) => write!(f, "golden io error: {e}"),
        }
    }
}

impl std::error::Error for GoldenError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            GoldenError::Parse(e) => Some(e),
            GoldenError::Io(e) => Some(e),
        }
    }
}

impl From<GoldenParseError> for GoldenError {
    fn from(e: GoldenParseError) -> Self {
        GoldenError::Parse(e)
    }
}

impl From<io::Error> for GoldenError {
    fn from(e: io::Error) -> Self {
        GoldenError::Io(e)
    }
}

/// Hash of one 16x16x16 chunk section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SectionGolden {
    /// Section index within the chunk column, `0..16`.
    pub y: u8,
    pub hash: [u8; 32],
}

impl SectionGolden {
    pub fn new(y: u8, hash: [u8; 32]) -> Self {
        Self { y, hash }
    }
}

/// One chunk column's golden record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkGoldenEntry {
    pub x: i32,
    pub z: i32,
    /// Bit `y` set = section `y` (of 16) present in this chunk column.
    pub presence_mask: u16,
    /// Semantic terrain hash (fenced from `storage_hash`).
    pub terrain_hash: [u8; 32],
    /// Semantic whole-chunk hash.
    pub chunk_hash: [u8; 32],
    /// Storage-encoding hash (e.g. Anvil/packed bytes); never compared
    /// against the semantic hashes.
    pub storage_hash: [u8; 32],
    pub biome_hash: [u8; 32],
    pub heightmap_hash: [u8; 32],
    pub features_hash: [u8; 32],
    pub structures_hash: [u8; 32],
    pub sections: Vec<SectionGolden>,
}

impl ChunkGoldenEntry {
    /// Whether section `y` is present per `presence_mask` (`y >= 16` is
    /// never present).
    pub fn section_present(&self, y: u8) -> bool {
        y < 16 && (self.presence_mask >> y) & 1 == 1
    }
}

/// A whole golden file: header (seed/dim/generator) + chunk records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkGolden {
    pub seed: i64,
    pub dim: i32,
    pub generator: String,
    pub chunks: Vec<ChunkGoldenEntry>,
}

impl ChunkGolden {
    /// Parse canonical v1 text (see module docs).
    pub fn parse(text: &str) -> Result<Self, GoldenParseError> {
        parse_golden(text)
    }

    /// Read and parse a golden file.
    pub fn from_file<P: AsRef<Path>>(path: P) -> Result<Self, GoldenError> {
        let text = std::fs::read_to_string(path)?;
        Ok(parse_golden(&text)?)
    }

    /// Write the canonical text form to `writer`.
    pub fn write_to<W: io::Write>(&self, writer: &mut W) -> io::Result<()> {
        write!(writer, "{self}")
    }

    /// Write the canonical text form to a file (truncating).
    pub fn write_file<P: AsRef<Path>>(&self, path: P) -> io::Result<()> {
        let mut f = std::fs::File::create(path)?;
        self.write_to(&mut f)?;
        f.flush()
    }

    /// Look up a chunk by coordinates.
    pub fn chunk(&self, x: i32, z: i32) -> Option<&ChunkGoldenEntry> {
        self.chunks.iter().find(|c| c.x == x && c.z == z)
    }
}

impl fmt::Display for ChunkGolden {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{GOLDEN_HEADER_LINE}")?;
        writeln!(f, "seed {}", self.seed)?;
        writeln!(f, "dim {}", self.dim)?;
        writeln!(f, "generator {}", self.generator)?;
        for c in &self.chunks {
            writeln!(
                f,
                "chunk x={} z={} presence_mask=0x{:04x} terrain_hash={} chunk_hash={} \
                 storage_hash={} biome_hash={} heightmap_hash={} features_hash={} \
                 structures_hash={}",
                c.x,
                c.z,
                c.presence_mask,
                to_hex(&c.terrain_hash),
                to_hex(&c.chunk_hash),
                to_hex(&c.storage_hash),
                to_hex(&c.biome_hash),
                to_hex(&c.heightmap_hash),
                to_hex(&c.features_hash),
                to_hex(&c.structures_hash),
            )?;
            for s in &c.sections {
                writeln!(f, "section y={} section_hash={}", s.y, to_hex(&s.hash))?;
            }
        }
        Ok(())
    }
}

impl FromStr for ChunkGolden {
    type Err = GoldenParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_golden(s)
    }
}

/// Free-function form of [`ChunkGolden::parse`].
pub fn parse_golden(text: &str) -> Result<ChunkGolden, GoldenParseError> {
    let mut seed: Option<i64> = None;
    let mut dim: Option<i32> = None;
    let mut generator: Option<String> = None;
    let mut chunks: Vec<ChunkGoldenEntry> = Vec::new();
    let mut seen_coords: HashSet<(i32, i32)> = HashSet::new();
    let mut started_chunks = false;

    for (idx, raw) in text.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut words = line.splitn(2, char::is_whitespace);
        let head = words.next().unwrap_or("");
        let rest = words.next().unwrap_or("").trim();

        // Support `seed=<v>` / `dim=<v>` / `generator=<v>` single-token
        // spellings alongside the canonical two-token form.
        let (head, inline_value) = match head.split_once('=') {
            Some((k, v)) if matches!(k, "seed" | "dim" | "generator" | "format_version") => {
                (k, Some(v.trim()))
            }
            _ => (head, None),
        };

        match head {
            "seed" | "dim" | "generator" | "format_version" => {
                if started_chunks {
                    return Err(err(
                        line_no,
                        format!("header `{head}` appears after chunk records"),
                    ));
                }
                let value: &str = match inline_value {
                    Some(v) => v,
                    None => {
                        if head == "generator" {
                            rest // generator takes the rest of the line
                        } else {
                            let mut it = rest.split_whitespace();
                            let first = it.next().unwrap_or("");
                            if it.next().is_some() {
                                return Err(err(
                                    line_no,
                                    format!("`{head}` header takes exactly one value"),
                                ));
                            }
                            first
                        }
                    }
                };
                if value.is_empty() {
                    return Err(err(line_no, format!("`{head}` header is missing a value")));
                }
                match head {
                    "seed" => {
                        if seed.is_some() {
                            return Err(err(line_no, "duplicate `seed` header"));
                        }
                        seed = Some(parse_value(line_no, "seed", value)?);
                    }
                    "dim" => {
                        if dim.is_some() {
                            return Err(err(line_no, "duplicate `dim` header"));
                        }
                        dim = Some(parse_value(line_no, "dim", value)?);
                    }
                    "generator" => {
                        if generator.is_some() {
                            return Err(err(line_no, "duplicate `generator` header"));
                        }
                        generator = Some(value.to_string());
                    }
                    "format_version" => {
                        let v: u32 = parse_value(line_no, "format_version", value)?;
                        if v != GOLDEN_FORMAT_VERSION {
                            return Err(err(
                                line_no,
                                format!(
                                    "unsupported golden format_version {v} (expected {GOLDEN_FORMAT_VERSION})"
                                ),
                            ));
                        }
                    }
                    _ => unreachable!(),
                }
            }
            "chunk" => {
                require_headers(line_no, seed, dim, &generator)?;
                started_chunks = true;
                let kv = parse_kv(line_no, rest, "chunk")?;
                let entry = parse_chunk_record(line_no, &kv)?;
                if !seen_coords.insert((entry.x, entry.z)) {
                    return Err(err(
                        line_no,
                        format!("duplicate chunk coordinates x={} z={}", entry.x, entry.z),
                    ));
                }
                chunks.push(entry);
            }
            "section" => {
                let current = chunks
                    .last_mut()
                    .ok_or_else(|| err(line_no, "`section` record before any `chunk` record"))?;
                let kv = parse_kv(line_no, rest, "section")?;
                let section = parse_section_record(line_no, &kv)?;
                if current.sections.iter().any(|s| s.y == section.y) {
                    return Err(err(
                        line_no,
                        format!(
                            "duplicate section y={} in chunk x={} z={}",
                            section.y, current.x, current.z
                        ),
                    ));
                }
                current.sections.push(section);
            }
            other => {
                return Err(err(line_no, format!("unknown record `{other}`")));
            }
        }
    }

    let seed = seed.ok_or_else(|| err(0, "missing `seed` header"))?;
    let dim = dim.ok_or_else(|| err(0, "missing `dim` header"))?;
    let generator = generator.ok_or_else(|| err(0, "missing `generator` header"))?;
    Ok(ChunkGolden {
        seed,
        dim,
        generator,
        chunks,
    })
}

fn err(line: usize, message: impl Into<String>) -> GoldenParseError {
    GoldenParseError::new(line, message)
}

fn require_headers(
    line_no: usize,
    seed: Option<i64>,
    dim: Option<i32>,
    generator: &Option<String>,
) -> Result<(), GoldenParseError> {
    if seed.is_none() {
        return Err(err(line_no, "`chunk` record before `seed` header"));
    }
    if dim.is_none() {
        return Err(err(line_no, "`chunk` record before `dim` header"));
    }
    if generator.is_none() {
        return Err(err(line_no, "`chunk` record before `generator` header"));
    }
    Ok(())
}

fn parse_value<T>(line_no: usize, name: &str, value: &str) -> Result<T, GoldenParseError>
where
    T: FromStr,
    T::Err: fmt::Display,
{
    value
        .parse::<T>()
        .map_err(|e| err(line_no, format!("invalid `{name}` value `{value}`: {e}")))
}

fn parse_kv(
    line_no: usize,
    rest: &str,
    record: &str,
) -> Result<Vec<(String, String)>, GoldenParseError> {
    let mut out = Vec::new();
    for tok in rest.split_whitespace() {
        let (k, v) = tok.split_once('=').ok_or_else(|| {
            err(
                line_no,
                format!("`{record}` token `{tok}` is not key=value"),
            )
        })?;
        if k.is_empty() || v.is_empty() {
            return Err(err(
                line_no,
                format!("`{record}` token `{tok}` has an empty key or value"),
            ));
        }
        if out.iter().any(|(ek, _): &(String, String)| ek == k) {
            return Err(err(line_no, format!("`{record}` duplicate key `{k}`")));
        }
        out.push((k.to_string(), v.to_string()));
    }
    Ok(out)
}

fn require_kv<'a>(
    line_no: usize,
    kv: &'a [(String, String)],
    canonical: &str,
    aliases: &[&str],
) -> Result<&'a str, GoldenParseError> {
    // Reject alias+canonical both present as a duplicate.
    let mut found: Option<&str> = None;
    let mut found_key: Option<&str> = None;
    for key in std::iter::once(&canonical).chain(aliases.iter()) {
        if let Some((_, v)) = kv.iter().find(|(ek, _)| ek == *key) {
            if found.is_some() {
                return Err(err(
                    line_no,
                    format!(
                        "keys `{}` and `{}` both name `{canonical}`",
                        found_key.unwrap(),
                        key
                    ),
                ));
            }
            found = Some(v.as_str());
            found_key = Some(*key);
        }
    }
    found.ok_or_else(|| err(line_no, format!("missing required key `{canonical}`")))
}

fn parse_mask(line_no: usize, value: &str) -> Result<u16, GoldenParseError> {
    let parsed = if let Some(hex) = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
    {
        u16::from_str_radix(hex, 16)
    } else {
        value.parse::<u16>()
    };
    parsed.map_err(|e| err(line_no, format!("invalid presence_mask `{value}`: {e}")))
}

fn parse_hash(line_no: usize, key: &str, value: &str) -> Result<[u8; 32], GoldenParseError> {
    parse_hex32(value).map_err(|e| err(line_no, format!("invalid `{key}` hash: {e}")))
}

fn parse_chunk_record(
    line_no: usize,
    kv: &[(String, String)],
) -> Result<ChunkGoldenEntry, GoldenParseError> {
    const KNOWN: &[&str] = &[
        "x",
        "z",
        "presence_mask",
        "terrain_hash",
        "chunk_hash",
        "storage_hash",
        "biome_hash",
        "biome",
        "heightmap_hash",
        "heightmap",
        "features_hash",
        "features",
        "structures_hash",
        "structures",
    ];
    for (k, _) in kv {
        if !KNOWN.contains(&k.as_str()) {
            return Err(err(line_no, format!("unknown `chunk` key `{k}`")));
        }
    }
    Ok(ChunkGoldenEntry {
        x: parse_value(line_no, "x", require_kv(line_no, kv, "x", &[])?)?,
        z: parse_value(line_no, "z", require_kv(line_no, kv, "z", &[])?)?,
        presence_mask: parse_mask(line_no, require_kv(line_no, kv, "presence_mask", &[])?)?,
        terrain_hash: parse_hash(
            line_no,
            "terrain_hash",
            require_kv(line_no, kv, "terrain_hash", &[])?,
        )?,
        chunk_hash: parse_hash(
            line_no,
            "chunk_hash",
            require_kv(line_no, kv, "chunk_hash", &[])?,
        )?,
        storage_hash: parse_hash(
            line_no,
            "storage_hash",
            require_kv(line_no, kv, "storage_hash", &[])?,
        )?,
        biome_hash: parse_hash(
            line_no,
            "biome_hash",
            require_kv(line_no, kv, "biome_hash", &["biome"])?,
        )?,
        heightmap_hash: parse_hash(
            line_no,
            "heightmap_hash",
            require_kv(line_no, kv, "heightmap_hash", &["heightmap"])?,
        )?,
        features_hash: parse_hash(
            line_no,
            "features_hash",
            require_kv(line_no, kv, "features_hash", &["features"])?,
        )?,
        structures_hash: parse_hash(
            line_no,
            "structures_hash",
            require_kv(line_no, kv, "structures_hash", &["structures"])?,
        )?,
        sections: Vec::new(),
    })
}

fn parse_section_record(
    line_no: usize,
    kv: &[(String, String)],
) -> Result<SectionGolden, GoldenParseError> {
    for (k, _) in kv {
        if !matches!(k.as_str(), "y" | "section_hash" | "hash") {
            return Err(err(line_no, format!("unknown `section` key `{k}`")));
        }
    }
    let y: u8 = parse_value(line_no, "y", require_kv(line_no, kv, "y", &[])?)?;
    if y >= 16 {
        return Err(err(
            line_no,
            format!("section y={y} out of range (expected 0..16)"),
        ));
    }
    let hash = parse_hash(
        line_no,
        "section_hash",
        require_kv(line_no, kv, "section_hash", &["hash"])?,
    )?;
    Ok(SectionGolden { y, hash })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sha256::sha256_bytes;

    fn sample() -> ChunkGolden {
        ChunkGolden {
            seed: -4731273322343239275,
            dim: 0,
            generator: "default".to_string(),
            chunks: vec![
                ChunkGoldenEntry {
                    x: 0,
                    z: 0,
                    presence_mask: 0x00ff,
                    terrain_hash: sha256_bytes(b"terrain-0-0"),
                    chunk_hash: sha256_bytes(b"chunk-0-0"),
                    storage_hash: sha256_bytes(b"storage-0-0"),
                    biome_hash: sha256_bytes(b"biome-0-0"),
                    heightmap_hash: sha256_bytes(b"heightmap-0-0"),
                    features_hash: sha256_bytes(b"features-0-0"),
                    structures_hash: sha256_bytes(b"structures-0-0"),
                    sections: vec![
                        SectionGolden::new(0, sha256_bytes(b"section-0-0-0")),
                        SectionGolden::new(1, sha256_bytes(b"section-0-0-1")),
                    ],
                },
                ChunkGoldenEntry {
                    x: -1,
                    z: 2,
                    presence_mask: 0xffff,
                    terrain_hash: sha256_bytes(b"terrain--1-2"),
                    chunk_hash: sha256_bytes(b"chunk--1-2"),
                    storage_hash: sha256_bytes(b"storage--1-2"),
                    biome_hash: sha256_bytes(b"biome--1-2"),
                    heightmap_hash: sha256_bytes(b"heightmap--1-2"),
                    features_hash: sha256_bytes(b"features--1-2"),
                    structures_hash: sha256_bytes(b"structures--1-2"),
                    sections: vec![],
                },
            ],
        }
    }

    #[test]
    fn write_parse_roundtrip() {
        let golden = sample();
        let text = golden.to_string();
        assert!(text.starts_with(
            "# mc189 chunk golden v1\nseed -4731273322343239275\ndim 0\ngenerator default\n"
        ));
        assert!(text.contains("presence_mask=0x00ff"));
        assert!(text.contains("section y=0 section_hash="));
        let parsed = ChunkGolden::parse(&text).unwrap();
        assert_eq!(parsed, golden);
        // FromStr agrees, and re-writing is a fixed point.
        let parsed2: ChunkGolden = text.parse().unwrap();
        assert_eq!(parsed2.to_string(), text);
        assert_eq!(parsed.chunk(0, 0).unwrap().sections.len(), 2);
        assert!(parsed.chunk(0, 0).unwrap().section_present(7));
        assert!(!parsed.chunk(0, 0).unwrap().section_present(8));
        assert!(parsed.chunk(-1, 2).is_some());
        assert!(parsed.chunk(9, 9).is_none());
    }

    #[test]
    fn parse_handwritten_fixture_with_aliases_and_decimal_mask() {
        // abc hash reused as arbitrary golden hash bytes.
        const H: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let text = format!(
            "# comment\n\nseed 3364116392406593341\ndim -1\ngenerator amplified\n\
             chunk x=3 z=-4 presence_mask=255 terrain_hash={H} chunk_hash={H} \
             storage_hash={H} biome={H} heightmap={H} features={H} structures={H}\n\
             section y=15 hash={H}\n"
        );
        let g = ChunkGolden::parse(&text).unwrap();
        assert_eq!(g.seed, 3364116392406593341);
        assert_eq!(g.dim, -1);
        assert_eq!(g.generator, "amplified");
        assert_eq!(g.chunks[0].presence_mask, 0x00ff);
        assert_eq!(g.chunks[0].biome_hash, sha256_bytes(b"abc"));
        assert_eq!(g.chunks[0].sections[0].y, 15);
        // Canonical write uses *_hash keys.
        let out = g.to_string();
        assert!(out.contains("biome_hash="));
        assert!(out.contains("section_hash="));
    }

    #[test]
    fn file_roundtrip_via_tempdir() {
        let dir = crate::temp::TempDirGuard::new().unwrap();
        let path = dir.path().join("seed_-3369461037977538742_dim0.golden.txt");
        let golden = sample();
        golden.write_file(&path).unwrap();
        assert_eq!(ChunkGolden::from_file(&path).unwrap(), golden);
    }

    #[test]
    fn parse_rejects_bad_inputs() {
        let ok_hash = "a".repeat(64);
        let chunk_line = format!(
            "chunk x=0 z=0 presence_mask=0x0001 terrain_hash={0} chunk_hash={0} \
             storage_hash={0} biome_hash={0} heightmap_hash={0} features_hash={0} structures_hash={0}",
            ok_hash
        );
        let header = "seed 1\ndim 0\ngenerator default\n";

        // Missing headers.
        assert_eq!(
            ChunkGolden::parse("dim 0\ngenerator d\n")
                .unwrap_err()
                .line(),
            0
        );
        // Chunk before generator header -> error at chunk line.
        let e = ChunkGolden::parse(&format!("seed 1\ndim 0\n{chunk_line}\n")).unwrap_err();
        assert_eq!(e.line(), 3);
        // Duplicate seed header.
        assert!(ChunkGolden::parse("seed 1\nseed 2\ndim 0\ngenerator d\n").is_err());
        // Unsupported format_version.
        assert!(ChunkGolden::parse("format_version 2\nseed 1\ndim 0\ngenerator d\n").is_err());
        // Section before chunk.
        let e = ChunkGolden::parse(&format!("{header}section y=0 section_hash={ok_hash}\n"))
            .unwrap_err();
        assert_eq!(e.line(), 4);
        // Unknown record / unknown chunk key / bad hash / bad mask.
        assert!(ChunkGolden::parse(&format!("{header}bogus 1\n")).is_err());
        assert!(ChunkGolden::parse(&format!("{header}{chunk_line} bogus=1\n")).is_err());
        let bad_hash = chunk_line.replace(&ok_hash, "xyz");
        assert!(ChunkGolden::parse(&format!("{header}{bad_hash}\n")).is_err());
        let bad_mask = chunk_line.replace("0x0001", "0x1ffff");
        assert!(ChunkGolden::parse(&format!("{header}{bad_mask}\n")).is_err());
        // Duplicate chunk coords and duplicate section y.
        assert!(ChunkGolden::parse(&format!("{header}{chunk_line}\n{chunk_line}\n")).is_err());
        let dup_section = format!("{header}{chunk_line}\nsection y=0 section_hash={ok_hash}\nsection y=0 section_hash={ok_hash}\n");
        assert!(ChunkGolden::parse(&dup_section).is_err());
        // Section y out of range.
        let bad_y = format!("{header}{chunk_line}\nsection y=16 section_hash={ok_hash}\n");
        assert!(ChunkGolden::parse(&bad_y).is_err());
        // Header after chunks.
        assert!(ChunkGolden::parse(&format!("{header}{chunk_line}\nseed 5\n")).is_err());
        // Missing required hash key.
        let missing = chunk_line
            .replace(" structures_hash=", " structures=")
            .replace(&format!("structures={ok_hash}"), "");
        assert!(missing.contains("structures=") || !missing.contains("structures_hash"));
        assert!(ChunkGolden::parse(&format!("{header}{missing}\n")).is_err());
    }
}
