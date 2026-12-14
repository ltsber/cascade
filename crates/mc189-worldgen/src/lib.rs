//! Exact 1.8.9 world generation.
//!
//! Status: candidate noise primitives only. The permutation-shuffle variant
//! and octave seeding are UNVERIFIED against 1.8.9 goldens (Agent 10 P0,
//! WORLDGEN.md) — no terrain claim is made from this crate yet.

pub mod biome;
pub mod carve;
pub mod decorate;
pub mod loot;
pub mod noise;
pub mod structures;
pub mod terrain;

pub use noise::{ImprovedNoise, NoiseOctaves, ShuffleVariant};
