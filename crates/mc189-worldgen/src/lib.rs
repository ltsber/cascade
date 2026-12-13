//! Exact 1.8.9 world generation.
//!
//! Status: candidate noise primitives only. The permutation-shuffle variant
//! and octave seeding are UNVERIFIED against 1.8.9 goldens (Agent 10 P0,
//! WORLDGEN.md) — no terrain claim is made from this crate yet.

pub mod noise;

pub use noise::{ImprovedNoise, NoiseOctaves, ShuffleVariant};
