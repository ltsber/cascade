//! Test-only utilities for Minecraft 1.8.9 differential testing
//! (TESTING.md / Agent 32). Nothing here is linked into the game;
//! `#![forbid(unsafe_code)]` keeps the harness honest.
//!
//! - [`sha256`] — streaming SHA-256 (8 KiB chunks) with NIST-vector
//!   tests, `sha256_file(path) -> [u8; 32]`, hex helpers, and
//!   [`sha256_domain`] for domain-separated digests that fence
//!   semantic vs storage chunk hashes per abstraction.
//! - [`golden`] — [`ChunkGolden`] record types plus parser/writer for
//!   one-golden-file-per-seed+dimension: `seed`/`dim`/`generator`
//!   header, per-chunk `presence_mask` + terrain/chunk/storage/biome/
//!   heightmap/features/structures hashes, and per-section lines.
//! - [`seeds`] — `tests/golden/seeds.txt` registry parser for
//!   `seed slug=.. value=.. kind=..` lines (user seeds + synthetic
//!   i64/precision edges, parsed as exact `i64`, never `f64`).
//! - [`temp`] — [`TempDirGuard`]: a unique directory under
//!   `std::env::temp_dir()`, recursively removed on drop. Put copies
//!   of originals here; never mutate originals.

#![forbid(unsafe_code)]

pub mod golden;
pub mod seeds;
pub mod sha256;
pub mod temp;

pub use golden::{
    parse_golden, ChunkGolden, ChunkGoldenEntry, GoldenError, GoldenParseError, SectionGolden,
    GOLDEN_FORMAT_VERSION, GOLDEN_HEADER_LINE,
};
pub use seeds::{parse_seeds, SeedEntry, SeedRegistry, SeedsError, SeedsParseError};
pub use sha256::{
    hex, parse_hex32, sha256_bytes, sha256_domain, sha256_file, sha256_read, to_hex, ParseHexError,
    StreamingSha256, STREAMING_BUFFER_SIZE,
};
pub use temp::{TempDir, TempDirGuard};
