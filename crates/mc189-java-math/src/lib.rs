//! Java-exact numeric primitives for Minecraft 1.8.9 compatibility.
//!
//! Everything in here must reproduce the *original game's* numbers bit-for-bit
//! where they affect generation, loot, or gameplay. Rust's own RNGs and
//! float behaviors are never substitutes inside this crate's consumers.

pub mod random;

pub use random::JavaRandom;

/// Java `int`/`long` arithmetic wraps on overflow; Rust debug builds panic.
/// Generation code must use these (or explicit `wrapping_*`) so overflow
/// behavior — which 1.8.9 seed mixing depends on — matches the original.
pub fn jadd(a: i32, b: i32) -> i32 {
    a.wrapping_add(b)
}
pub fn jsub(a: i32, b: i32) -> i32 {
    a.wrapping_sub(b)
}
pub fn jmul(a: i32, b: i32) -> i32 {
    a.wrapping_mul(b)
}
pub fn ladd(a: i64, b: i64) -> i64 {
    a.wrapping_add(b)
}
pub fn lsub(a: i64, b: i64) -> i64 {
    a.wrapping_sub(b)
}
pub fn lmul(a: i64, b: i64) -> i64 {
    a.wrapping_mul(b)
}
