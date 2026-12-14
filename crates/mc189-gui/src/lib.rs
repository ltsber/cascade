#![forbid(unsafe_code)]

//! GUI text foundation for the Minecraft 1.8.9 reimplementation.
//!
//! This crate currently provides the render-agnostic bitmap-font layer
//! (see [`font`]): loading vanilla `ascii.png` advances by alpha-ink
//! scan, lazy `unicode_page_XX.png` pages driven by `glyph_sizes.bin`,
//! and pure text-layout logic (`string_width`, `trim_to_width`,
//! `wrap_text`, `layout`) with full section-sign (`§`) style tracking.
//! Actual quad rasterisation is deferred to the render implementation,
//! which consumes [`font::GlyphQuad`]s and [`font::Font::glyph_rect`].

pub mod font;
pub mod screens;
pub mod splash;

pub use font::{
    glyph_size_advance, glyph_size_range, Font, FontError, GlyphPage, GlyphQuad, GlyphRect,
    PageImage, Result, Style,
};
