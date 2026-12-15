//! Texture-atlas stitching from a prepared local-assets tree.
//!
//! The prepared tree is the user's own files, read at runtime (see
//! `mc189-assets::prepare_assets`: JAR entries land at
//! `<dest>/assets/<jar-entry>`). This module never embeds assets.
//!
//! # Discovery
//!
//! [`build_atlas`] / [`AtlasBuilder::build`] accept any of:
//!
//! * `<dir>/assets/minecraft/textures` (the prepared-tree root),
//! * `<dir>/assets/<namespace>/textures` (first, sorted),
//! * `<dir>/minecraft/textures`, `<dir>/textures`,
//! * `<dir>` itself when it directly holds `blocks/` / `items/`.
//!
//! The first existing candidate wins. Under the textures root, every
//! `*.png` below `blocks/` and `items/` (recursively) becomes one
//! sprite named `"blocks/<relative path without .png>"` or
//! `"items/<…>"`. `.png.mcmeta` sidecars are excluded by extension;
//! animation metadata parsing is **v1-skipped** (an animated strip is
//! just a tall PNG, see the oversize policy). Other texture areas
//! (`entity/`, `gui/`, `particle/`, …) are not collected by the block/item atlas in v1 (see Entity atlas below).
//!
//! # Entity atlas (Wave 4, extended Wave 5)
//!
//! [`build_entity_atlas`] stitches a **separate** entity atlas canvas
//! (never the block/item canvas: entity textures are 64x32 and up to
//! 128x128 for the Wave-5 horse family, and cannot share the
//! production block pitch of 16 without breaking every block
//! UV/layout invariant). It accepts the same prepared-dir
//! layouts as [`build_atlas`], collects `entity/**/*.png` recursively,
//! and filters to the frozen allowlist
//! ([`ENTITY_ATLAS_ALLOWLIST`]: the 5 Wave-4 sprites plus the 37
//! Wave-5 sprites -- rabbit skins, horse family + markings/armor,
//! wolf + collar, cat morphs, squid, bat, pig saddle -- plus the
//! Wave-6 mooshroom -- 43 total),
//! naming sprites `"entity/<relative path without .png>"` exactly.
//! Oversize sprites are `Skip`ped + recorded (never `Error` /
//! `FirstFrame`); a missing allowlisted file -- including a wholly
//! missing entity/textures/prepared dir -- is recorded in
//! [`AtlasIndex::skipped`] and never errors, so partial prepared
//! trees still boot (lookups fall back to the synthesized
//! `missingno` via [`uv_rect`]). Production callers pass
//! `tile_size = 128` (Wave 5): 43 sprites + `missingno` = 44 cells,
//! `ceil_sqrt(44) = 7`, a 7x7 grid, raw 896x896, pow2 canvas
//! 1024x1024 (unchanged by the Wave-6 mooshroom addition). Sprites smaller
//! than the pitch keep their native rect dims (e.g. 64x32, bat
//! 64x64); the 128x128 horse sprites fit the pitch exactly, and
//! anything larger is `Skip`+recorded.
//!
//! Sampling policy (documented deviation from the block atlas):
//! entity textures are sampled **NEAREST with no mip chain**. This
//! module only produces the base-level RGBA [`crate::AtlasImage`]
//! (which has no mip-chain field); the renderer must upload the
//! entity atlas with NEAREST min/mag filtering and must not call
//! `generate_mipmap` for it (block-atlas mipmaps are unaffected).
//!
//! # Packing
//!
//! Sprites are sorted by name (deterministic output), then shelf/
//! grid-packed at a fixed pitch: cell `(col, row)` starts at
//! `(col * pitch, row * pitch)` with `pitch = tile_size + 2 * gutter`
//! (`gutter` defaults to 0; production block/item builds pass
//! [`BLOCK_GUTTER`]), `cols = ceil(sqrt(cells))`. A sprite is copied
//! at cell-origin + gutter and keeps its real `w`/`h` in the rect
//! (only positions shift); the gutter ring around it is filled by
//! edge extrusion (edges replicate the nearest edge texel, corners
//! the corner texel), and any cell remainder beyond the ring stays
//! transparent. The canvas is the grid size rounded up to a power of
//! two in each axis. A procedural magenta/black checkerboard
//! `missingno` tile (16×16 at production tile sizes, scaled down to
//! `min(tile_size, 16)` for tiny test tiles) is synthesized — no file
//! is read for it — and packed last. Unknown sprite lookups fall back
//! to it via [`uv_rect`].
//!
//! A sprite larger than `tile_size` in either axis hits
//! [`TooLargePolicy`] (default [`TooLargePolicy::Error`], returned as
//! [`AtlasError::TileTooLarge`]): vanilla 1.8.9 has 11 animated
//! strips taller than 16 px (fire, portal, water/lava, sea lantern,
//! clock, compass), so a production caller that wants a 16 px atlas
//! should pick `Skip` (the sprite is omitted, recorded in
//! [`AtlasIndex::skipped`], and lookups fall back to `missingno`) or
//! `FirstFrame` (top-left `tile_size × tile_size` clipped in).
//!
//! # PNG subset
//!
//! [`decode_png`] implements just enough PNG for MC 1.8.9 block/item
//! textures, with no `image` crate: colour types 2 (RGB) and 6
//! (RGBA), bit depth 8, non-interlaced (Adam7 →
//! [`AtlasError::Unsupported`]; vanilla textures are non-interlaced),
//! all five scanline filters (None/Sub/Up/Average/Paeth), multiple
//! `IDAT` chunks, CRC checked. Output is always RGBA8, row-major,
//! top-left origin. Needs the `flate2` crate for zlib (`IDAT` data);
//! see the crate-level dependency note in the stitching report.
//!
//! # Contract from the crate root (Agent N18, landed)
//!
//! `crate::AtlasImage { width: u32, height: u32, pixels: Vec<u8> }`
//! with `pixels` RGBA8, row-major, first row = top. The `mipmaps`
//! parameter is carried on [`AtlasBuilder`] for API compatibility
//! but is **not** baked into `AtlasImage` (it has no mip-chain
//! field); the renderer is expected to build the mip chain from the
//! base level. [`AtlasIndex::uv_rect`] returns image-space
//! `[u0, v0, u1, v1]` with `v0` at the sprite's top edge; the mesher
//! converts to GL `v = 1 - v_pixel` (see `mesher::sprite_uv`).

use std::collections::BTreeMap;
use std::fmt;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Largest single PNG dimension accepted by [`decode_png`].
const MAX_PNG_DIMENSION: u32 = 2048;
/// Classic missing-no checkerboard size at production tile sizes.
const MISSINGNO_SIZE: u32 = 16;

/// Frozen block/item atlas gutter in texels per side (Wave 7 decision
/// D-d): the block atlas is always mipmapped, so each sprite carries a
/// 4-texel edge-extruded ring inside its pitch cell to stop neighbour
/// bleed at mip levels. The entity atlas stays at gutter 0 (NEAREST,
/// no mip chain -- no bleed mechanism, frozen).
pub const BLOCK_GUTTER: u32 = 4;

/// Sprite name → texel rect `[x, y, w, h]`, plus atlas dimensions
/// (for UV normalisation) and the names skipped by the oversize
/// policy. `rects` is the contract field; the rest are additive.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AtlasIndex {
    pub rects: BTreeMap<String, [u16; 4]>,
    /// Atlas width in texels (0 for a hand-built index).
    pub width: u32,
    /// Atlas height in texels (0 for a hand-built index).
    pub height: u32,
    /// Sprites omitted by [`TooLargePolicy::Skip`], sorted.
    pub skipped: Vec<String>,
}

impl AtlasIndex {
    /// Texel rect for `name`, if present.
    pub fn get(&self, name: &str) -> Option<[u16; 4]> {
        self.rects.get(name).copied()
    }

    /// Normalised UVs for `name` using this index's own dimensions.
    /// See [`uv_rect`].
    pub fn uv_rect(&self, name: &str) -> [f32; 4] {
        uv_rect_with_size(self, name, self.width, self.height)
    }

    /// Like [`AtlasIndex::uv_rect`], but `None` for unknown names
    /// instead of falling back to `missingno`.
    pub fn try_uv_rect(&self, name: &str) -> Option<[f32; 4]> {
        try_uv_rect_with_size(self, name, self.width, self.height)
    }
}

/// What to do with a sprite larger than the tile in either axis.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum TooLargePolicy {
    /// Fail the whole build with [`AtlasError::TileTooLarge`].
    #[default]
    Error,
    /// Omit the sprite (recorded in [`AtlasIndex::skipped`]).
    Skip,
    /// Clip to the top-left `tile_size × tile_size` region.
    FirstFrame,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AtlasError {
    /// Prepared dir / textures root does not exist.
    NotFound(String),
    /// Filesystem failure, with context.
    Io(String),
    /// Malformed PNG / atlas input.
    Corrupt(String),
    /// Valid PNG feature outside the supported subset
    /// (interlace, bit depth ≠ 8, colour type ≠ 2/6, huge dimension).
    Unsupported(String),
    /// Bad caller argument (e.g. `tile_size == 0`).
    InvalidArgument(String),
    /// A sprite exceeds the tile under [`TooLargePolicy::Error`].
    TileTooLarge {
        name: String,
        width: u32,
        height: u32,
        tile_size: u32,
    },
    /// Dimensions/sizes overflow `u16` rects or `usize`.
    Overflow(String),
}

impl fmt::Display for AtlasError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AtlasError::NotFound(m) => write!(f, "not found: {m}"),
            AtlasError::Io(m) => write!(f, "io error: {m}"),
            AtlasError::Corrupt(m) => write!(f, "corrupt: {m}"),
            AtlasError::Unsupported(m) => write!(f, "unsupported: {m}"),
            AtlasError::InvalidArgument(m) => write!(f, "invalid argument: {m}"),
            AtlasError::TileTooLarge {
                name,
                width,
                height,
                tile_size,
            } => write!(
                f,
                "sprite {name} is {width}x{height}, larger than tile_size {tile_size}"
            ),
            AtlasError::Overflow(m) => write!(f, "overflow: {m}"),
        }
    }
}
impl std::error::Error for AtlasError {}

/// Builder form of [`build_atlas`]; the free function is a thin
/// wrapper with the default (strict) oversize policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AtlasBuilder {
    /// Cell pitch in texels. Sprites are padded/clipped to this.
    pub tile_size: u32,
    /// Requested mip levels. Stored for the caller/renderer; not
    /// baked into `AtlasImage` (see module docs).
    pub mipmaps: u32,
    /// Behaviour for sprites larger than `tile_size`.
    pub on_too_large: TooLargePolicy,
    /// Gutter texels per side inside each pitch cell (0 = legacy
    /// gutterless packing, the default). See [`BLOCK_GUTTER`].
    pub gutter: u32,
}

impl Default for AtlasBuilder {
    fn default() -> Self {
        AtlasBuilder {
            tile_size: 16,
            mipmaps: 4,
            on_too_large: TooLargePolicy::Error,
            gutter: 0,
        }
    }
}

impl AtlasBuilder {
    pub fn new(tile_size: u32, mipmaps: u32) -> Self {
        AtlasBuilder {
            tile_size,
            mipmaps,
            on_too_large: TooLargePolicy::Error,
            gutter: 0,
        }
    }

    pub fn with_too_large_policy(mut self, policy: TooLargePolicy) -> Self {
        self.on_too_large = policy;
        self
    }

    /// Set the per-side gutter ([`BLOCK_GUTTER`] for the production
    /// block/item atlas). Pitch becomes `tile_size + 2 * gutter` and
    /// the gutter ring is filled by edge extrusion; rects keep native
    /// sprite dims (only positions shift).
    pub fn with_gutter(mut self, gutter: u32) -> Self {
        self.gutter = gutter;
        self
    }

    /// Stitch the prepared tree at `prepared_assets_dir` (see module
    /// docs for the accepted layouts). Returns the atlas image and
    /// the sprite index (including the synthesized `missingno`).
    pub fn build(
        &self,
        prepared_assets_dir: &Path,
    ) -> Result<(crate::AtlasImage, AtlasIndex), AtlasError> {
        build_atlas_inner(
            prepared_assets_dir,
            self.tile_size,
            self.on_too_large,
            self.gutter,
        )
    }
}

/// Stitch an atlas from a prepared local-assets tree with the strict
/// ([`TooLargePolicy::Error`]) oversize policy. See module docs.
pub fn build_atlas(
    prepared_assets_dir: &Path,
    tile_size: u32,
    mipmaps: u32,
) -> Result<(crate::AtlasImage, AtlasIndex), AtlasError> {
    let _ = mipmaps; // carried by AtlasBuilder; not baked into AtlasImage.
    AtlasBuilder::new(tile_size, mipmaps).build(prepared_assets_dir)
}

/// Frozen entity sprite allowlist (spec wave-05 §1.3/§4: the 5
/// Wave-4 sprites plus 37 Wave-5 sprites, plus the Wave-6
/// `entity/cow/mooshroom` = 43), sorted. Sprite
/// names are `"entity/<relative path without .png>"` under the
/// textures root; on disk they are e.g. `entity/pig/pig.png` (64x32,
/// IHDR-verified), `entity/bat.png` (64x64) and
/// `entity/horse/horse_brown.png` (128x128). `pig_saddle` is
/// included in Wave 5; `entity/cow/mooshroom` (64x32, IHDR-verified
/// on disk) is included in Wave 6 (spec wave-06 §4, sorted after
/// `entity/cow/cow`); every other entity texture is deliberately
/// excluded.
pub const ENTITY_ATLAS_ALLOWLIST: &[&str] = &[
    "entity/bat",
    "entity/cat/black",
    "entity/cat/ocelot",
    "entity/cat/red",
    "entity/cat/siamese",
    "entity/chicken",
    "entity/cow/cow",
    "entity/cow/mooshroom",
    "entity/horse/armor/horse_armor_diamond",
    "entity/horse/armor/horse_armor_gold",
    "entity/horse/armor/horse_armor_iron",
    "entity/horse/donkey",
    "entity/horse/horse_black",
    "entity/horse/horse_brown",
    "entity/horse/horse_chestnut",
    "entity/horse/horse_creamy",
    "entity/horse/horse_darkbrown",
    "entity/horse/horse_gray",
    "entity/horse/horse_markings_blackdots",
    "entity/horse/horse_markings_white",
    "entity/horse/horse_markings_whitedots",
    "entity/horse/horse_markings_whitefield",
    "entity/horse/horse_skeleton",
    "entity/horse/horse_white",
    "entity/horse/horse_zombie",
    "entity/horse/mule",
    "entity/pig/pig",
    "entity/pig/pig_saddle",
    "entity/rabbit/black",
    "entity/rabbit/brown",
    "entity/rabbit/caerbannog",
    "entity/rabbit/gold",
    "entity/rabbit/salt",
    "entity/rabbit/toast",
    "entity/rabbit/white",
    "entity/rabbit/white_splotched",
    "entity/sheep/sheep",
    "entity/sheep/sheep_fur",
    "entity/squid",
    "entity/wolf/wolf",
    "entity/wolf/wolf_angry",
    "entity/wolf/wolf_collar",
    "entity/wolf/wolf_tame",
];

/// Stitch the separate entity atlas from a prepared local-assets
/// tree (same accepted layouts as [`build_atlas`]; see module docs).
///
/// Collects `entity/**/*.png` recursively under the textures root and
/// filters to [`ENTITY_ATLAS_ALLOWLIST`] (43 sprites in the vanilla
/// 1.8.9 tree: 64x32, bat 64x64, horse family 128x128). Oversize
/// policy is [`TooLargePolicy::Skip`] with recording --
/// never `Error`/`FirstFrame`, since a clipped entity texture is
/// silently wrong while a missing one falls back to the synthesized
/// `missingno` via [`uv_rect`]. A missing allowlisted file, missing
/// `entity/` dir, or missing textures/prepared dir is soft-skipped
/// the same way (recorded in [`AtlasIndex::skipped`], sorted) and
/// never errors, so partial prepared trees still boot; only a bad
/// `tile_size` argument or a corrupt/unreadable PNG that *is*
/// present errors. Production callers pass `tile_size = 128`
/// (Wave 5), so the 128x128 horse sprites fit exactly and anything
/// larger is skipped+recorded. Rects keep native sprite dims, so a
/// per-mesh `tex_w`/`tex_h` in the model builder (one species per
/// mesh) needs no atlas-side change.
///
/// Sampling: NEAREST, no mip chain (see module docs) -- the renderer
/// uploads this base level accordingly; the block/item atlas path
/// ([`AtlasBuilder`]) is untouched by this function.
pub fn build_entity_atlas(
    dir: &Path,
    tile_size: u32,
) -> Result<(crate::AtlasImage, AtlasIndex), AtlasError> {
    if tile_size == 0 {
        return Err(AtlasError::InvalidArgument(
            "tile_size must be at least 1".into(),
        ));
    }
    if tile_size > u16::MAX as u32 {
        return Err(AtlasError::InvalidArgument(format!(
            "tile_size {tile_size} exceeds u16 atlas rect range"
        )));
    }
    // Soft-skip: no textures root (or no entity dir under it) still
    // yields a bootable missingno-only atlas with every allowlisted
    // sprite recorded as skipped.
    let Some(textures_root) = find_entity_textures_root(dir)? else {
        let mut skipped: Vec<String> = ENTITY_ATLAS_ALLOWLIST
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        skipped.sort();
        // Frozen (Wave 7 D-d): entity gutter 0 -- NEAREST/no-mip
        // sampling has no bleed mechanism, so entity rects/canvas
        // stay byte-identical to the pre-gutter packing.
        return pack_tiles(Vec::new(), tile_size, skipped, 0);
    };
    // Collect recursively under `entity/`, filtered to the allowlist.
    let mut sources = collect_category(&textures_root, "entity")?;
    sources.retain(|s| ENTITY_ATLAS_ALLOWLIST.contains(&s.name.as_str()));
    let mut skipped: Vec<String> = ENTITY_ATLAS_ALLOWLIST
        .iter()
        .filter(|name| !sources.iter().any(|s| s.name == **name))
        .map(|s| (*s).to_string())
        .collect();
    let (tiles, oversize_skipped) = decode_sources(&sources, tile_size, TooLargePolicy::Skip)?;
    skipped.extend(oversize_skipped);
    skipped.sort();
    skipped.dedup();
    // Frozen (Wave 7 D-d): entity gutter 0, see the soft-skip path above.
    pack_tiles(tiles, tile_size, skipped, 0)
}

// ---------------------------------------------------------------------
// UV helpers
// ---------------------------------------------------------------------

/// Normalised `[u0, v0, u1, v1]` for `name`, inset by half a texel on
/// every side so bilinear sampling never bleeds into neighbours.
/// Unknown names fall back to `missingno`; if there is no
/// `missingno`, returns `[0.0; 4]`.
pub fn uv_rect(index: &AtlasIndex, name: &str) -> [f32; 4] {
    uv_rect_with_size(index, name, index.width, index.height)
}

/// [`uv_rect`] with explicit atlas dimensions (for indexes that only
/// carry `rects`).
pub fn uv_rect_with_size(
    index: &AtlasIndex,
    name: &str,
    atlas_width: u32,
    atlas_height: u32,
) -> [f32; 4] {
    try_uv_rect_with_size(index, name, atlas_width, atlas_height)
        .or_else(|| try_uv_rect_with_size(index, "missingno", atlas_width, atlas_height))
        .unwrap_or([0.0; 4])
}

/// Strict [`uv_rect_with_size`]: `None` for unknown names (no
/// `missingno` fallback), or when a dimension is zero.
pub fn try_uv_rect_with_size(
    index: &AtlasIndex,
    name: &str,
    atlas_width: u32,
    atlas_height: u32,
) -> Option<[f32; 4]> {
    if atlas_width == 0 || atlas_height == 0 {
        return None;
    }
    let [x, y, w, h] = index.rects.get(name).copied()?;
    let aw = atlas_width as f32;
    let ah = atlas_height as f32;
    Some([
        (x as f32 + 0.5) / aw,
        (y as f32 + 0.5) / ah,
        (x as f32 + w as f32 - 0.5) / aw,
        (y as f32 + h as f32 - 0.5) / ah,
    ])
}

// ---------------------------------------------------------------------
// Minimal PNG decoder (subset documented at the top of the module)
// ---------------------------------------------------------------------

/// A decoded PNG, always RGBA8.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedPng {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

const fn make_crc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
            k += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
}

const CRC_TABLE: [u32; 256] = make_crc_table();

fn crc32(bytes: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in bytes {
        c = CRC_TABLE[((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8);
    }
    c ^ 0xFFFF_FFFF
}

fn paeth(a: i32, b: i32, c: i32) -> u8 {
    let p = a + b - c;
    let pa = (p - a).abs();
    let pb = (p - b).abs();
    let pc = (p - c).abs();
    if pa <= pb && pa <= pc {
        a as u8
    } else if pb <= pc {
        b as u8
    } else {
        c as u8
    }
}

/// Decode a PNG from the supported subset (see module docs) to RGBA8.
pub fn decode_png(bytes: &[u8]) -> Result<DecodedPng, AtlasError> {
    let corrupt = |m: String| AtlasError::Corrupt(m);
    if bytes.len() < PNG_SIGNATURE.len() || &bytes[..8] != PNG_SIGNATURE {
        return Err(corrupt("not a PNG (bad signature)".into()));
    }

    let (mut width, mut height, mut colour_type) = (0u32, 0u32, 0u8);
    let mut seen_ihdr = false;
    let mut idat: Vec<u8> = Vec::new();
    let mut pos = 8usize;
    while pos < bytes.len() {
        if bytes.len() - pos < 12 {
            return Err(corrupt(format!("truncated chunk at offset {pos}")));
        }
        let len = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]]);
        let len = len as usize;
        let ctype = &bytes[pos + 4..pos + 8];
        let data_start = pos + 8;
        let data_end = data_start
            .checked_add(len)
            .ok_or_else(|| corrupt(format!("chunk length overflow at offset {pos}")))?;
        if data_end
            .checked_add(4)
            .map_or(true, |end| end > bytes.len())
        {
            return Err(corrupt(format!(
                "chunk {} at offset {pos} runs past end of file",
                String::from_utf8_lossy(ctype)
            )));
        }
        let data = &bytes[data_start..data_end];
        let stored_crc = u32::from_be_bytes([
            bytes[data_end],
            bytes[data_end + 1],
            bytes[data_end + 2],
            bytes[data_end + 3],
        ]);
        if crc32(&bytes[pos + 4..data_end]) != stored_crc {
            return Err(corrupt(format!(
                "CRC mismatch in chunk {}",
                String::from_utf8_lossy(ctype)
            )));
        }
        match ctype {
            b"IHDR" => {
                if seen_ihdr || data.len() != 13 {
                    return Err(corrupt("duplicate or malformed IHDR".into()));
                }
                seen_ihdr = true;
                width = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
                height = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);
                let bit_depth = data[8];
                colour_type = data[9];
                let (compression, filter_method, interlace) = (data[10], data[11], data[12]);
                if width == 0 || height == 0 {
                    return Err(corrupt(format!("zero dimension {width}x{height}")));
                }
                if width > MAX_PNG_DIMENSION || height > MAX_PNG_DIMENSION {
                    return Err(AtlasError::Unsupported(format!(
                        "dimension {width}x{height} exceeds {MAX_PNG_DIMENSION}px cap"
                    )));
                }
                if bit_depth != 8 {
                    return Err(AtlasError::Unsupported(format!(
                        "bit depth {bit_depth} (only 8 is supported)"
                    )));
                }
                if colour_type != 2 && colour_type != 6 {
                    return Err(AtlasError::Unsupported(format!(
                        "colour type {colour_type} (only 2=RGB and 6=RGBA are supported)"
                    )));
                }
                if compression != 0 || filter_method != 0 {
                    return Err(corrupt(format!(
                        "unknown compression/filter method {compression}/{filter_method}"
                    )));
                }
                if interlace == 1 {
                    return Err(AtlasError::Unsupported(
                        "Adam7 interlacing is not supported (vanilla textures are \
                         non-interlaced)"
                            .into(),
                    ));
                } else if interlace != 0 {
                    return Err(corrupt(format!("unknown interlace method {interlace}")));
                }
            }
            b"IDAT" => {
                if !seen_ihdr {
                    return Err(corrupt("IDAT before IHDR".into()));
                }
                idat.extend_from_slice(data);
            }
            b"IEND" => break,
            _ => {} // PLTE/tRNS/ancillary chunks: not needed for types 2/6.
        }
        pos = data_end + 4;
    }
    if !seen_ihdr {
        return Err(corrupt("missing IHDR".into()));
    }
    if idat.is_empty() {
        return Err(corrupt("missing IDAT".into()));
    }

    let bpp: usize = if colour_type == 6 { 4 } else { 3 };
    let row_bytes = (width as usize)
        .checked_mul(bpp)
        .ok_or_else(|| AtlasError::Overflow("row size overflow".into()))?;
    let expected = (height as usize)
        .checked_mul(row_bytes + 1)
        .ok_or_else(|| AtlasError::Overflow("image size overflow".into()))?;

    let mut raw = Vec::with_capacity(expected);
    let decoder = flate2::read::ZlibDecoder::new(&idat[..]);
    decoder
        .take((expected + 1) as u64)
        .read_to_end(&mut raw)
        .map_err(|e| corrupt(format!("zlib inflate failed: {e}")))?;
    if raw.len() != expected {
        return Err(corrupt(format!(
            "inflated {len} bytes, expected {expected}",
            len = raw.len()
        )));
    }

    // Undo per-scanline filters (0=none 1=sub 2=up 3=average 4=paeth).
    let mut unfiltered = vec![0u8; (height as usize) * row_bytes];
    for row in 0..height as usize {
        let filter = raw[row * (row_bytes + 1)];
        let src = &raw[row * (row_bytes + 1) + 1..(row + 1) * (row_bytes + 1)];
        let dst_start = row * row_bytes;
        for i in 0..row_bytes {
            let left = if i >= bpp {
                unfiltered[dst_start + i - bpp]
            } else {
                0
            };
            let up = if row > 0 {
                unfiltered[dst_start - row_bytes + i]
            } else {
                0
            };
            let up_left = if row > 0 && i >= bpp {
                unfiltered[dst_start - row_bytes + i - bpp]
            } else {
                0
            };
            let pred = match filter {
                0 => 0,
                1 => left,
                2 => up,
                3 => ((left as u16 + up as u16) / 2) as u8,
                4 => paeth(left as i32, up as i32, up_left as i32),
                other => {
                    return Err(corrupt(format!(
                        "unknown scanline filter {other} on row {row}"
                    )))
                }
            };
            unfiltered[dst_start + i] = src[i].wrapping_add(pred);
        }
    }

    let pixels = if bpp == 4 {
        unfiltered
    } else {
        let mut rgba = Vec::with_capacity(unfiltered.len() / 3 * 4);
        for px in unfiltered.chunks_exact(3) {
            rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
        }
        rgba
    };
    Ok(DecodedPng {
        width,
        height,
        pixels,
    })
}

// ---------------------------------------------------------------------
// Discovery + stitching
// ---------------------------------------------------------------------

fn io_context(context: String, error: std::io::Error) -> AtlasError {
    AtlasError::Io(format!("{context}: {error}"))
}

fn with_path_context(error: AtlasError, path: &Path) -> AtlasError {
    let label = path.display().to_string();
    match error {
        AtlasError::Io(m) => AtlasError::Io(format!("{label}: {m}")),
        AtlasError::Corrupt(m) => AtlasError::Corrupt(format!("{label}: {m}")),
        AtlasError::Unsupported(m) => AtlasError::Unsupported(format!("{label}: {m}")),
        other => other,
    }
}

/// First existing textures root under `prepared` (see module docs).
fn find_textures_root(prepared: &Path) -> Result<PathBuf, AtlasError> {
    if !prepared.exists() {
        return Err(AtlasError::NotFound(format!(
            "prepared assets dir not found: {}",
            prepared.display()
        )));
    }
    if !prepared.is_dir() {
        return Err(AtlasError::InvalidArgument(format!(
            "prepared assets dir is not a directory: {}",
            prepared.display()
        )));
    }
    let candidates = [
        prepared.join("assets/minecraft/textures"),
        prepared.join("minecraft/textures"),
        prepared.join("textures"),
    ];
    for candidate in &candidates {
        if candidate.is_dir() {
            return Ok(candidate.clone());
        }
    }
    // Prepared root (or its `assets/` dir) holding `<ns>/textures`.
    for base in [prepared.to_path_buf(), prepared.join("assets")] {
        if let Ok(entries) = std::fs::read_dir(&base) {
            let mut namespaces: Vec<PathBuf> = entries
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect();
            namespaces.sort();
            for ns in namespaces {
                let textures = ns.join("textures");
                if textures.is_dir() {
                    // Only accept a namespace dir that really looks
                    // like a textures root, not e.g. `assets/indexes`.
                    if textures.join("blocks").is_dir() || textures.join("items").is_dir() {
                        return Ok(textures);
                    }
                }
            }
        }
    }
    if prepared.join("blocks").is_dir() || prepared.join("items").is_dir() {
        return Ok(prepared.to_path_buf());
    }
    Err(AtlasError::NotFound(format!(
        "no textures directory under {} (looked for assets/minecraft/textures, \
         minecraft/textures, textures, <namespace>/textures)",
        prepared.display()
    )))
}

struct TileSource {
    name: String,
    path: PathBuf,
}

/// Textures root for the entity atlas, or `None` for the soft-skip
/// path (prepared/textures/entity dir absent). Reuses
/// [`find_textures_root`]; additionally accepts `dir` itself (or its
/// `entity/` parent) holding `entity/`, since an entity-only tree
/// has no `blocks/`/`items/` for the block root-finder to recognise.
/// A non-directory `dir` that exists is a caller error, not a skip.
fn find_entity_textures_root(prepared: &Path) -> Result<Option<PathBuf>, AtlasError> {
    if prepared.exists() && !prepared.is_dir() {
        return Err(AtlasError::InvalidArgument(format!(
            "prepared assets dir is not a directory: {}",
            prepared.display()
        )));
    }
    if let Ok(root) = find_textures_root(prepared) {
        return Ok(Some(root));
    }
    if prepared.join("entity").is_dir() {
        return Ok(Some(prepared.to_path_buf()));
    }
    // `dir` is the entity dir itself: its parent is the root.
    if prepared.is_dir() && prepared.file_name().is_some_and(|n| n == "entity") {
        if let Some(parent) = prepared.parent() {
            if parent.is_dir() {
                return Ok(Some(parent.to_path_buf()));
            }
        }
    }
    Ok(None)
}

/// Collect `blocks/**/*.png` + `items/**/*.png` under `textures_root`,
/// sorted by sprite name. Non-PNG files (incl. `.png.mcmeta`) skipped.
fn collect_tiles(textures_root: &Path) -> Result<Vec<TileSource>, AtlasError> {
    let mut out = collect_category(textures_root, "blocks")?;
    out.extend(collect_category(textures_root, "items")?);
    out.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.path.cmp(&b.path)));
    out.dedup_by(|a, b| a.name == b.name);
    Ok(out)
}

/// Collect `<category>/**/*.png` under `textures_root`, sorted by
/// sprite name. Empty when the category dir is absent (soft-skip,
/// used by the entity atlas); non-PNG files skipped.
fn collect_category(textures_root: &Path, category: &str) -> Result<Vec<TileSource>, AtlasError> {
    let mut out: Vec<TileSource> = Vec::new();
    {
        let dir = textures_root.join(category);
        if !dir.is_dir() {
            return Ok(out);
        }
        let mut stack = vec![dir.clone()];
        while let Some(current) = stack.pop() {
            let entries = std::fs::read_dir(&current)
                .map_err(|e| io_context(format!("failed to read {}", current.display()), e))?;
            for entry in entries {
                let entry = entry
                    .map_err(|e| io_context(format!("failed to read {}", current.display()), e))?;
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else if path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
                {
                    let Ok(relative) = path.strip_prefix(&dir) else {
                        continue;
                    };
                    let stem = relative.with_extension("");
                    let rel_name = stem
                        .components()
                        .map(|c| c.as_os_str().to_string_lossy().into_owned())
                        .collect::<Vec<_>>()
                        .join("/");
                    out.push(TileSource {
                        name: format!("{category}/{rel_name}"),
                        path,
                    });
                }
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.path.cmp(&b.path)));
    out.dedup_by(|a, b| a.name == b.name);
    Ok(out)
}

fn next_pow2(value: u32) -> Result<u32, AtlasError> {
    if value == 0 {
        return Err(AtlasError::Overflow("zero canvas dimension".into()));
    }
    value
        .checked_next_power_of_two()
        .ok_or_else(|| AtlasError::Overflow(format!("canvas dimension {value} too large")))
}

fn ceil_sqrt(n: usize) -> u32 {
    if n == 0 {
        return 0;
    }
    let mut r = (n as f64).sqrt() as u32;
    while (r as usize)
        .checked_mul(r as usize)
        .map_or(true, |sq| sq < n)
    {
        r += 1;
    }
    while r > 0
        && ((r - 1) as usize)
            .checked_mul((r - 1) as usize)
            .is_some_and(|sq| sq >= n)
    {
        r -= 1;
    }
    r
}

fn to_u16_rect_part(value: u32, what: &str) -> Result<u16, AtlasError> {
    u16::try_from(value)
        .map_err(|_| AtlasError::Overflow(format!("{what} {value} does not fit u16 atlas rect")))
}

fn build_atlas_inner(
    prepared_assets_dir: &Path,
    tile_size: u32,
    on_too_large: TooLargePolicy,
    gutter: u32,
) -> Result<(crate::AtlasImage, AtlasIndex), AtlasError> {
    if tile_size == 0 {
        return Err(AtlasError::InvalidArgument(
            "tile_size must be at least 1".into(),
        ));
    }
    if tile_size > u16::MAX as u32 {
        return Err(AtlasError::InvalidArgument(format!(
            "tile_size {tile_size} exceeds u16 atlas rect range"
        )));
    }
    let textures_root = find_textures_root(prepared_assets_dir)?;
    let sources = collect_tiles(&textures_root)?;
    let (tiles, skipped) = decode_sources(&sources, tile_size, on_too_large)?;
    pack_tiles(tiles, tile_size, skipped, gutter)
}

/// A decoded sprite awaiting packing (shared by block/item and
/// entity atlases so both pack bit-identically).
struct PackTile {
    name: String,
    /// Copied width (clipped under `FirstFrame`).
    width: u32,
    /// Copied height (clipped under `FirstFrame`).
    height: u32,
    /// Width of the decoded sprite; row stride in `pixels`.
    full_width: u32,
    pixels: Vec<u8>,
}

/// Decode every source up front, in source (sorted) order, applying
/// the oversize policy. Returns (tiles, skipped names in source order).
fn decode_sources(
    sources: &[TileSource],
    tile_size: u32,
    on_too_large: TooLargePolicy,
) -> Result<(Vec<PackTile>, Vec<String>), AtlasError> {
    let mut tiles: Vec<PackTile> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();
    for source in sources {
        let bytes = std::fs::read(&source.path)
            .map_err(|e| io_context(format!("failed to read {}", source.path.display()), e))?;
        let decoded = decode_png(&bytes).map_err(|e| with_path_context(e, &source.path))?;
        if decoded.width > tile_size || decoded.height > tile_size {
            match on_too_large {
                TooLargePolicy::Error => {
                    return Err(AtlasError::TileTooLarge {
                        name: source.name.clone(),
                        width: decoded.width,
                        height: decoded.height,
                        tile_size,
                    })
                }
                TooLargePolicy::Skip => {
                    skipped.push(source.name.clone());
                    continue;
                }
                TooLargePolicy::FirstFrame => tiles.push(PackTile {
                    name: source.name.clone(),
                    width: decoded.width.min(tile_size),
                    height: decoded.height.min(tile_size),
                    full_width: decoded.width,
                    pixels: decoded.pixels,
                }),
            }
        } else {
            tiles.push(PackTile {
                name: source.name.clone(),
                width: decoded.width,
                height: decoded.height,
                full_width: decoded.width,
                pixels: decoded.pixels,
            });
        }
    }

    Ok((tiles, skipped))
}

/// Fill the `gutter`-texel ring around the sprite rect at
/// `(x, y, w, h)` by edge extrusion: left/right gutter texels
/// replicate the nearest edge column, top/bottom replicate the
/// nearest edge row, and corner blocks replicate the corner texel.
/// The sprite texels themselves are upstream of every write, so the
/// source edges read here are never overwritten. Rings are bounded
/// to `gutter` steps -- by construction they stay inside the pitch
/// cell and the (pow2 >= raw) canvas; the writes still clip to the
/// canvas defensively.
#[allow(clippy::too_many_arguments)]
fn extrude_edge_gutter(
    pixels: &mut [u8],
    canvas_w: u32,
    canvas_h: u32,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    gutter: u32,
) {
    if gutter == 0 || w == 0 || h == 0 {
        return;
    }
    let cw = canvas_w as usize;
    let get = |pixels: &[u8], gx: u32, gy: u32| -> [u8; 4] {
        let at = ((gy as usize) * cw + gx as usize) * 4;
        pixels[at..at + 4].try_into().unwrap()
    };
    let put = |pixels: &mut [u8], gx: u32, gy: u32, rgba: [u8; 4]| {
        if gx < canvas_w && gy < canvas_h {
            let at = ((gy as usize) * cw + gx as usize) * 4;
            pixels[at..at + 4].copy_from_slice(&rgba);
        }
    };
    let right = x + w - 1;
    let bottom = y + h - 1;
    // Top/bottom strips replicate the nearest edge row.
    for d in 1..=gutter {
        for cx in 0..w {
            put(pixels, x + cx, y - d, get(pixels, x + cx, y));
            put(pixels, x + cx, bottom + d, get(pixels, x + cx, bottom));
        }
    }
    // Left/right strips replicate the nearest edge column.
    for d in 1..=gutter {
        for cy in 0..h {
            put(pixels, x - d, y + cy, get(pixels, x, y + cy));
            put(pixels, right + d, y + cy, get(pixels, right, y + cy));
        }
    }
    // Corner blocks replicate the corner texel.
    let corners = [
        (x, y, x - gutter, y - gutter, gutter, gutter),
        (right, y, right + 1, y - gutter, gutter, gutter),
        (x, bottom, x - gutter, bottom + 1, gutter, gutter),
        (right, bottom, right + 1, bottom + 1, gutter, gutter),
    ];
    for (sx, sy, bx, by, bw, bh) in corners {
        let colour = get(pixels, sx, sy);
        for dy in 0..bh {
            for dx in 0..bw {
                put(pixels, bx + dx, by + dy, colour);
            }
        }
    }
}

/// Grid-pack decoded tiles at fixed pitch plus the synthesized
/// `missingno` last (pow2 canvas; see module docs). Pitch is
/// `tile_size + 2 * gutter` (checked); each sprite is copied at
/// cell-origin + gutter (`FirstFrame` clipping as before) and its
/// rect is `[x + gutter, y + gutter, copy_w, copy_h]` -- native dims,
/// unchanged semantics for consumers, only positions shift. With
/// `gutter == 0` this is byte-identical to the legacy packing.
/// Missingno is padded the same way.
fn pack_tiles(
    tiles: Vec<PackTile>,
    tile_size: u32,
    skipped: Vec<String>,
    gutter: u32,
) -> Result<(crate::AtlasImage, AtlasIndex), AtlasError> {
    let pitch = gutter
        .checked_mul(2)
        .and_then(|pad| tile_size.checked_add(pad))
        .ok_or_else(|| AtlasError::Overflow("gutter pitch overflow".into()))?;
    // +1 cell for the synthesized missingno tile, packed last.
    let cells = tiles.len() + 1;
    let cols = ceil_sqrt(cells).max(1);
    let rows = (cells as u32).div_ceil(cols);
    let raw_w = cols
        .checked_mul(pitch)
        .ok_or_else(|| AtlasError::Overflow("canvas width overflow".into()))?;
    let raw_h = rows
        .checked_mul(pitch)
        .ok_or_else(|| AtlasError::Overflow("canvas height overflow".into()))?;
    let canvas_w = next_pow2(raw_w)?;
    let canvas_h = next_pow2(raw_h)?;
    let pixel_len = (canvas_w as usize)
        .checked_mul(canvas_h as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| AtlasError::Overflow("canvas pixel size overflow".into()))?;
    let mut pixels = vec![0u8; pixel_len];

    let mut rects: BTreeMap<String, [u16; 4]> = BTreeMap::new();
    for (i, tile) in tiles.iter().enumerate() {
        let i = i as u32;
        let x = (i % cols) * pitch + gutter;
        let y = (i / cols) * pitch + gutter;
        // FirstFrame tiles are clipped: copy only the rect region,
        // striding by the decoded sprite's full width.
        let copy_w = tile.width.min(tile_size);
        let copy_h = tile.height.min(tile_size);
        for row in 0..copy_h {
            let src_start = ((row * tile.full_width) * 4) as usize;
            let dst_start = (((y + row) * canvas_w + x) * 4) as usize;
            let nbytes = (copy_w * 4) as usize;
            pixels[dst_start..dst_start + nbytes]
                .copy_from_slice(&tile.pixels[src_start..src_start + nbytes]);
        }
        extrude_edge_gutter(
            &mut pixels,
            canvas_w,
            canvas_h,
            x,
            y,
            copy_w,
            copy_h,
            gutter,
        );
        rects.insert(
            tile.name.clone(),
            [
                to_u16_rect_part(x, "x")?,
                to_u16_rect_part(y, "y")?,
                to_u16_rect_part(copy_w, "w")?,
                to_u16_rect_part(copy_h, "h")?,
            ],
        );
    }

    // missingno: procedural checkerboard, no source file.
    let put = |pixels: &mut Vec<u8>, x: u32, y: u32, rgba: [u8; 4]| {
        let at = (((y * canvas_w) + x) * 4) as usize;
        pixels[at..at + 4].copy_from_slice(&rgba);
    };
    {
        let i = tiles.len() as u32;
        let x = (i % cols) * pitch + gutter;
        let y = (i / cols) * pitch + gutter;
        let size = tile_size.min(MISSINGNO_SIZE);
        let cell = (size / 2).max(1);
        let magenta = [255u8, 0, 255, 255];
        let black = [0u8, 0, 0, 255];
        for ty in 0..size {
            for tx in 0..size {
                let colour = if ((tx / cell) + (ty / cell)) % 2 == 0 {
                    magenta
                } else {
                    black
                };
                put(&mut pixels, x + tx, y + ty, colour);
            }
        }
        extrude_edge_gutter(&mut pixels, canvas_w, canvas_h, x, y, size, size, gutter);
        rects.insert(
            "missingno".to_string(),
            [
                to_u16_rect_part(x, "x")?,
                to_u16_rect_part(y, "y")?,
                to_u16_rect_part(size, "w")?,
                to_u16_rect_part(size, "h")?,
            ],
        );
    }

    Ok((
        crate::AtlasImage {
            width: canvas_w,
            height: canvas_h,
            pixels,
        },
        AtlasIndex {
            rects,
            width: canvas_w,
            height: canvas_h,
            skipped,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::atomic::{AtomicUsize, Ordering};

    // --- Minimal PNG encoder (test-only) -------------------------------

    fn chunk(ctype: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(12 + data.len());
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(ctype);
        out.extend_from_slice(data);
        let mut crc_input = Vec::with_capacity(4 + data.len());
        crc_input.extend_from_slice(ctype);
        crc_input.extend_from_slice(data);
        out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
        out
    }

    /// Forward-filter `rows` (each: filter byte + unfiltered scanline)
    /// exactly as a PNG encoder would, then wrap in a zlib stream.
    fn filter_rows(rows: &[(u8, Vec<u8>)], bpp: usize) -> Vec<u8> {
        let mut filtered_all = Vec::new();
        let mut prev: Vec<u8> = Vec::new();
        for (filter, raw) in rows {
            if prev.is_empty() {
                prev = vec![0u8; raw.len()];
            }
            filtered_all.push(*filter);
            for i in 0..raw.len() {
                let left = if i >= bpp { raw[i - bpp] } else { 0 };
                let up = prev[i];
                let up_left = if i >= bpp { prev[i - bpp] } else { 0 };
                let pred = match filter {
                    0 => 0,
                    1 => left,
                    2 => up,
                    3 => ((left as u16 + up as u16) / 2) as u8,
                    4 => paeth(left as i32, up as i32, up_left as i32),
                    _ => unreachable!("test filters are 0..=4"),
                };
                filtered_all.push(raw[i].wrapping_sub(pred));
            }
            prev = raw.clone();
        }
        filtered_all
    }

    fn encode_png_ex(
        width: u32,
        height: u32,
        bit_depth: u8,
        colour_type: u8,
        interlace: u8,
        rows: &[(u8, Vec<u8>)],
        split_idat: bool,
    ) -> Vec<u8> {
        let bpp = if colour_type == 6 { 4 } else { 3 };
        let filtered = filter_rows(rows, bpp);
        let mut encoder =
            flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(&filtered).unwrap();
        let compressed = encoder.finish().unwrap();

        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&width.to_be_bytes());
        ihdr.extend_from_slice(&height.to_be_bytes());
        ihdr.extend_from_slice(&[bit_depth, colour_type, 0, 0, interlace]);

        let mut out = Vec::new();
        out.extend_from_slice(PNG_SIGNATURE);
        out.extend_from_slice(&chunk(b"IHDR", &ihdr));
        if split_idat && compressed.len() > 2 {
            let mid = compressed.len() / 2;
            out.extend_from_slice(&chunk(b"IDAT", &compressed[..mid]));
            out.extend_from_slice(&chunk(b"IDAT", &compressed[mid..]));
        } else {
            out.extend_from_slice(&chunk(b"IDAT", &compressed));
        }
        out.extend_from_slice(&chunk(b"IEND", &[]));
        out
    }

    fn encode_png(width: u32, height: u32, colour_type: u8, rows: &[(u8, Vec<u8>)]) -> Vec<u8> {
        encode_png_ex(width, height, 8, colour_type, 0, rows, false)
    }

    /// Solid-colour RGBA PNG bytes (filter 0 on every row).
    fn solid_rgba_png(width: u32, height: u32, px: [u8; 4]) -> Vec<u8> {
        let row: Vec<u8> = px.repeat(width as usize);
        let rows: Vec<(u8, Vec<u8>)> = (0..height).map(|_| (0u8, row.clone())).collect();
        encode_png(width, height, 6, &rows)
    }

    // --- Temp tree helper ------------------------------------------------

    struct TempTree {
        base: PathBuf,
    }

    impl TempTree {
        fn new(label: &str) -> TempTree {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let n = COUNTER.fetch_add(1, Ordering::SeqCst);
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let base = std::env::temp_dir().join(format!(
                "mc189-atlas-test-{label}-{}-{nanos}-{n}",
                std::process::id()
            ));
            std::fs::create_dir_all(&base).unwrap();
            TempTree { base }
        }

        fn write_png(&self, rel: &str, bytes: &[u8]) {
            let path = self.base.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, bytes).unwrap();
        }

        fn texture_rel(&self, segments: &str) -> String {
            format!("assets/minecraft/textures/{segments}")
        }
    }

    impl Drop for TempTree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.base);
        }
    }

    // --- PNG decoder tests ----------------------------------------------

    #[test]
    fn png_all_filters_roundtrip() {
        // 3x5 RGBA, one row per filter (0..=4), deterministic pixels.
        let width = 3u32;
        let height = 5u32;
        let mut pixels: Vec<u8> = Vec::new();
        let mut rows: Vec<(u8, Vec<u8>)> = Vec::new();
        for row in 0..height {
            let mut scanline = Vec::new();
            for col in 0..width {
                let px = [
                    (row * 37 + col * 11 + 5) as u8,
                    (row * 13 + col * 53 + 200) as u8,
                    (row * 91 + col * 7 + 40) as u8,
                    (row * 7 + col * 101) as u8,
                ];
                scanline.extend_from_slice(&px);
                pixels.extend_from_slice(&px);
            }
            rows.push((row as u8, scanline)); // filters 0,1,2,3,4
        }
        let bytes = encode_png(width, height, 6, &rows);
        let decoded = decode_png(&bytes).unwrap();
        assert_eq!(decoded.width, width);
        assert_eq!(decoded.height, height);
        assert_eq!(decoded.pixels, pixels);
    }

    #[test]
    fn png_rgb_expands_alpha_and_split_idat() {
        let rows = vec![(4u8, vec![255u8, 0, 0, 0, 255, 0])]; // Paeth row
        let bytes = encode_png_ex(2, 1, 8, 2, 0, &rows, true);
        let decoded = decode_png(&bytes).unwrap();
        assert_eq!(decoded.pixels, vec![255, 0, 0, 255, 0, 255, 0, 255]);
    }

    #[test]
    fn png_rejects_interlace_bitdepth_and_nonsense() {
        let rows = vec![(0u8, vec![1u8, 2, 3, 4])];
        let interlaced = encode_png_ex(1, 1, 8, 6, 1, &rows, false);
        assert!(matches!(
            decode_png(&interlaced),
            Err(AtlasError::Unsupported(_))
        ));

        let deep = encode_png_ex(1, 1, 16, 6, 0, &rows, false);
        assert!(matches!(decode_png(&deep), Err(AtlasError::Unsupported(_))));

        let palette = encode_png_ex(1, 1, 8, 3, 0, &rows, false);
        assert!(matches!(
            decode_png(&palette),
            Err(AtlasError::Unsupported(_))
        ));

        assert!(matches!(
            decode_png(b"not a png at all........"),
            Err(AtlasError::Corrupt(_))
        ));

        let good = encode_png(1, 1, 6, &rows);
        let mut truncated = good.clone();
        truncated.truncate(good.len() - 20);
        assert!(matches!(
            decode_png(&truncated),
            Err(AtlasError::Corrupt(_))
        ));
    }

    #[test]
    fn crc32_matches_ieee_check_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    // --- Stitching tests --------------------------------------------------

    #[test]
    fn stitch_three_tiny_tiles_plus_missingno() {
        let tree = TempTree::new("stitch");
        let red = [255u8, 0, 0, 255];
        let green = [0u8, 255, 0, 255];
        let blue = [0u8, 0, 255, 128];
        tree.write_png(
            &tree.texture_rel("blocks/a.png"),
            &solid_rgba_png(4, 4, red),
        );
        tree.write_png(
            &tree.texture_rel("blocks/b.png"),
            &solid_rgba_png(4, 4, green),
        );
        // 2x4: narrower than the tile, padding must stay transparent.
        tree.write_png(
            &tree.texture_rel("items/c.png"),
            &solid_rgba_png(2, 4, blue),
        );
        // Sidecar must be ignored (animation metadata is skipped in v1).
        tree.write_png(&tree.texture_rel("blocks/a.png.mcmeta"), b"{}");

        let (atlas, index) = build_atlas(&tree.base, 4, 4).unwrap();

        // 3 sprites + missingno = 4 cells, 2x2 grid, 8x8 pow2 canvas.
        assert_eq!(atlas.width, 8);
        assert_eq!(atlas.height, 8);
        assert_eq!(atlas.pixels.len(), 8 * 8 * 4);
        assert_eq!(atlas.width.count_ones(), 1);
        assert_eq!(index.rects.len(), 4);
        assert!(index.rects.contains_key("blocks/a"));
        assert!(index.rects.contains_key("blocks/b"));
        assert!(index.rects.contains_key("items/c"));
        assert!(index.rects.contains_key("missingno"));
        assert_eq!(index.get("items/c").unwrap()[2], 2); // real width kept

        // No two rects overlap.
        let rects: Vec<[u16; 4]> = index.rects.values().copied().collect();
        for i in 0..rects.len() {
            for j in i + 1..rects.len() {
                let (a, b) = (rects[i], rects[j]);
                let overlap = a[0] < b[0] + b[2]
                    && b[0] < a[0] + a[2]
                    && a[1] < b[1] + b[3]
                    && b[1] < a[1] + a[3];
                assert!(!overlap, "rects {a:?} and {b:?} overlap");
            }
        }

        let px = |x: u32, y: u32| -> [u8; 4] {
            let at = (((y * atlas.width) + x) * 4) as usize;
            atlas.pixels[at..at + 4].try_into().unwrap()
        };
        let [ax, ay, ..] = index.get("blocks/a").unwrap();
        assert_eq!(px(ax as u32, ay as u32), red);
        assert_eq!(px(ax as u32 + 3, ay as u32 + 3), red);
        let [bx, by, ..] = index.get("blocks/b").unwrap();
        assert_eq!(px(bx as u32, by as u32), green);
        let [cx, cy, cw, _] = index.get("items/c").unwrap();
        assert_eq!(px(cx as u32, cy as u32), blue);
        // Padding right of the 2-wide sprite stays transparent.
        assert_eq!(px(cx as u32 + cw as u32, cy as u32), [0, 0, 0, 0]);

        // missingno: magenta at its origin, black in the next check.
        let [mx, my, mw, mh] = index.get("missingno").unwrap();
        assert_eq!(px(mx as u32, my as u32), [255, 0, 255, 255]);
        let half = (mw / 2).max(1) as u32;
        assert_eq!(px(mx as u32 + half, my as u32), [0, 0, 0, 255]);
        assert!(mw > 0 && mh > 0);

        // UV: half-texel inset inside the rect, missingno fallback.
        let uv = uv_rect(&index, "blocks/a");
        let aw = atlas.width as f32;
        let (w, h) = (
            index.get("blocks/a").unwrap()[2],
            index.get("blocks/a").unwrap()[3],
        );
        assert!((uv[0] - (ax as f32 + 0.5) / aw).abs() < 1e-6);
        assert!((uv[2] - (ax as f32 + w as f32 - 0.5) / aw).abs() < 1e-6);
        assert!((uv[3] - (ay as f32 + h as f32 - 0.5) / aw).abs() < 1e-6);
        assert_eq!(
            uv_rect(&index, "nope/nothing"),
            uv_rect(&index, "missingno")
        );
        assert_eq!(index.try_uv_rect("nope"), None);
    }

    #[test]
    fn oversize_tile_errors_by_default_and_skip_policy_records_it() {
        let tree = TempTree::new("oversize");
        tree.write_png(
            &tree.texture_rel("blocks/big.png"),
            &solid_rgba_png(8, 8, [9, 9, 9, 255]),
        );
        let err = build_atlas(&tree.base, 4, 0).unwrap_err();
        assert_eq!(
            err,
            AtlasError::TileTooLarge {
                name: "blocks/big".to_string(),
                width: 8,
                height: 8,
                tile_size: 4,
            }
        );

        let builder = AtlasBuilder::new(4, 0).with_too_large_policy(TooLargePolicy::Skip);
        let (_atlas, index) = builder.build(&tree.base).unwrap();
        assert_eq!(index.skipped, vec!["blocks/big".to_string()]);
        assert!(!index.rects.contains_key("blocks/big"));
        assert!(index.rects.contains_key("missingno"));
        // Omitted sprite lookups fall back to missingno.
        assert_eq!(uv_rect(&index, "blocks/big"), uv_rect(&index, "missingno"));
    }

    #[test]
    fn first_frame_policy_clips_oversize_tile() {
        let tree = TempTree::new("firstframe");
        // 8x12 sprite, pixel (x, y) = [x*10 + y, 0, 0, 255]: wide and
        // tall, so clipping must also stride by the full width (8).
        let mut rows: Vec<(u8, Vec<u8>)> = Vec::new();
        for y in 0..12u8 {
            let mut scanline = Vec::new();
            for x in 0..8u8 {
                scanline.extend_from_slice(&[x * 10 + y, 0, 0, 255]);
            }
            rows.push((0, scanline));
        }
        tree.write_png(
            &tree.texture_rel("blocks/strip.png"),
            &encode_png(8, 12, 6, &rows),
        );
        let builder = AtlasBuilder::new(4, 0).with_too_large_policy(TooLargePolicy::FirstFrame);
        let (atlas, index) = builder.build(&tree.base).unwrap();
        assert_eq!(index.get("blocks/strip"), Some([0, 0, 4, 4]));
        let px = |x: u32, y: u32| -> [u8; 4] {
            let at = (((y * atlas.width) + x) * 4) as usize;
            atlas.pixels[at..at + 4].try_into().unwrap()
        };
        assert_eq!(px(0, 0), [0, 0, 0, 255]);
        assert_eq!(px(3, 3), [33, 0, 0, 255]);
        assert_eq!(px(0, 1), [1, 0, 0, 255]);
    }

    #[test]
    fn discovery_accepts_textures_dir_layouts() {
        // `<dir>/textures/blocks/...` (no assets/minecraft prefix).
        let tree = TempTree::new("layout-textures");
        tree.write_png(
            "textures/blocks/x.png",
            &solid_rgba_png(4, 4, [7, 7, 7, 255]),
        );
        let (_atlas, index) = build_atlas(&tree.base, 4, 0).unwrap();
        assert!(index.rects.contains_key("blocks/x"));

        // `<dir>` itself is the textures root.
        let tree2 = TempTree::new("layout-direct");
        tree2.write_png("blocks/y.png", &solid_rgba_png(4, 4, [8, 8, 8, 255]));
        let (_atlas, index) = build_atlas(&tree2.base.join("."), 4, 0).unwrap();
        assert!(index.rects.contains_key("blocks/y"));
    }

    #[test]
    fn empty_textures_dir_yields_missingno_only_and_bad_args_error() {
        let tree = TempTree::new("empty");
        std::fs::create_dir_all(tree.base.join("assets/minecraft/textures")).unwrap();
        let (atlas, index) = build_atlas(&tree.base, 16, 4).unwrap();
        assert_eq!(atlas.width, 16);
        assert_eq!(index.rects.len(), 1);
        assert_eq!(index.get("missingno"), Some([0, 0, 16, 16]));

        assert!(matches!(
            build_atlas(&tree.base, 0, 0),
            Err(AtlasError::InvalidArgument(_))
        ));
        assert!(matches!(
            build_atlas(&tree.base.join("does-not-exist"), 16, 0),
            Err(AtlasError::NotFound(_))
        ));
    }

    // --- Entity atlas tests (Wave 4, extended Wave 5 spec section 4) -----

    fn write_entity_sprite(tree: &TempTree, rel_no_ext: &str, w: u32, h: u32, px: [u8; 4]) {
        tree.write_png(
            &tree.texture_rel(&format!("entity/{rel_no_ext}.png")),
            &solid_rgba_png(w, h, px),
        );
    }

    /// Native (w, h) of an allowlisted sprite in the vanilla tree:
    /// horse family (coats, donkey/mule, skeleton/zombie, markings,
    /// armor) 128x128, bat 64x64, everything else 64x32.
    fn expected_entity_dims(name: &str) -> [u16; 2] {
        if name.starts_with("entity/horse/") {
            [128, 128]
        } else if name == "entity/bat" {
            [64, 64]
        } else {
            [64, 32]
        }
    }

    #[test]
    fn entity_atlas_collects_allowlist_only_at_pitch_128() {
        let tree = TempTree::new("entity-allowlist");
        // Exactly the frozen 43-sprite allowlist, on disk at native
        // dims as entity/<name>.png, each with a distinct colour.
        let colour = |i: usize| -> [u8; 4] {
            [
                (i as u8).wrapping_mul(13).wrapping_add(7),
                (i as u8).wrapping_mul(29).wrapping_add(3),
                (i as u8).wrapping_mul(47).wrapping_add(11),
                255,
            ]
        };
        for (i, name) in ENTITY_ATLAS_ALLOWLIST.iter().enumerate() {
            let rel = name.strip_prefix("entity/").unwrap();
            let [w, h] = expected_entity_dims(name);
            write_entity_sprite(&tree, rel, w as u32, h as u32, colour(i));
        }
        // Non-allowlisted entity textures must be filtered out:
        // creeper stands for any other texture. (Mooshroom is now
        // allowlisted -- written by the loop above at native 64x32.)
        write_entity_sprite(&tree, "creeper/creeper", 64, 32, [4, 5, 6, 255]);
        // A block sprite proves the two atlases stay separate.
        tree.write_png(
            &tree.texture_rel("blocks/a.png"),
            &solid_rgba_png(16, 16, [9, 9, 9, 255]),
        );

        // Frozen Wave-5 list plus Wave-6 mooshroom (spec wave-06
        // section 4), sorted, 43 entries.
        assert_eq!(
            ENTITY_ATLAS_ALLOWLIST,
            &[
                "entity/bat",
                "entity/cat/black",
                "entity/cat/ocelot",
                "entity/cat/red",
                "entity/cat/siamese",
                "entity/chicken",
                "entity/cow/cow",
                "entity/cow/mooshroom",
                "entity/horse/armor/horse_armor_diamond",
                "entity/horse/armor/horse_armor_gold",
                "entity/horse/armor/horse_armor_iron",
                "entity/horse/donkey",
                "entity/horse/horse_black",
                "entity/horse/horse_brown",
                "entity/horse/horse_chestnut",
                "entity/horse/horse_creamy",
                "entity/horse/horse_darkbrown",
                "entity/horse/horse_gray",
                "entity/horse/horse_markings_blackdots",
                "entity/horse/horse_markings_white",
                "entity/horse/horse_markings_whitedots",
                "entity/horse/horse_markings_whitefield",
                "entity/horse/horse_skeleton",
                "entity/horse/horse_white",
                "entity/horse/horse_zombie",
                "entity/horse/mule",
                "entity/pig/pig",
                "entity/pig/pig_saddle",
                "entity/rabbit/black",
                "entity/rabbit/brown",
                "entity/rabbit/caerbannog",
                "entity/rabbit/gold",
                "entity/rabbit/salt",
                "entity/rabbit/toast",
                "entity/rabbit/white",
                "entity/rabbit/white_splotched",
                "entity/sheep/sheep",
                "entity/sheep/sheep_fur",
                "entity/squid",
                "entity/wolf/wolf",
                "entity/wolf/wolf_angry",
                "entity/wolf/wolf_collar",
                "entity/wolf/wolf_tame",
            ][..]
        );
        assert_eq!(ENTITY_ATLAS_ALLOWLIST.len(), 43);
        assert!(ENTITY_ATLAS_ALLOWLIST.windows(2).all(|w| w[0] < w[1]));

        let (atlas, index) = build_entity_atlas(&tree.base, 128).unwrap();
        assert!(index.skipped.is_empty(), "skipped={:?}", index.skipped);
        assert_eq!(index.rects.len(), 44, "43 allowlisted + missingno");
        // 44 cells (43 + missingno) at pitch 128: ceil_sqrt(44) = 7,
        // 7x7 grid, raw 896x896, pow2 1024x1024 -- unchanged canvas.
        assert_eq!(ENTITY_ATLAS_ALLOWLIST.len() + 1, 44);
        assert_eq!(ceil_sqrt(44), 7);
        assert_eq!(next_pow2(7 * 128).unwrap(), 1024);
        assert_eq!((atlas.width, atlas.height), (1024, 1024));
        assert_eq!(atlas.pixels.len(), 1024 * 1024 * 4);
        for name in ENTITY_ATLAS_ALLOWLIST {
            let rect = index
                .get(name)
                .unwrap_or_else(|| panic!("missing entity sprite {name}"));
            assert_eq!(
                &rect[2..],
                &expected_entity_dims(name)[..],
                "native rect dims for {name}"
            );
        }
        // Exact rects: tiles pack in sorted order, 7 columns.
        // entity/bat is first; entity/cow/mooshroom is index 7
        // (col 0, row 1); entity/horse/horse_brown is index 13
        // (col 6, row 1); missingno is last (index 43: col 1, row 6).
        assert_eq!(index.get("entity/bat"), Some([0, 0, 64, 64]));
        assert_eq!(index.get("entity/cow/mooshroom"), Some([0, 128, 64, 32]));
        assert_eq!(
            index.get("entity/horse/horse_brown"),
            Some([768, 128, 128, 128])
        );
        assert_eq!(index.get("missingno"), Some([128, 768, 16, 16]));
        for absent in ["entity/creeper/creeper", "blocks/a"] {
            assert!(!index.rects.contains_key(absent), "{absent} leaked in");
        }
        assert!(ENTITY_ATLAS_ALLOWLIST.contains(&"entity/cow/mooshroom"));
        // No two rects overlap.
        let rects: Vec<[u16; 4]> = index.rects.values().copied().collect();
        for i in 0..rects.len() {
            for j in i + 1..rects.len() {
                let (a, b) = (rects[i], rects[j]);
                let overlap = a[0] < b[0] + b[2]
                    && b[0] < a[0] + a[2]
                    && a[1] < b[1] + b[3]
                    && b[1] < a[1] + a[3];
                assert!(!overlap, "rects {a:?} and {b:?} overlap");
            }
        }
        let px = |x: u32, y: u32| -> [u8; 4] {
            let at = (((y * atlas.width) + x) * 4) as usize;
            atlas.pixels[at..at + 4].try_into().unwrap()
        };
        // The 128x128 horse sprite fills its pitch cell exactly.
        let horse_i = ENTITY_ATLAS_ALLOWLIST
            .iter()
            .position(|n| *n == "entity/horse/horse_brown")
            .unwrap();
        assert_eq!(px(768, 128), colour(horse_i));
        assert_eq!(px(768 + 127, 128 + 127), colour(horse_i));
        // A 64x32 sprite keeps native dims; padding in its 128 cell
        // stays transparent.
        let pig_i = ENTITY_ATLAS_ALLOWLIST
            .iter()
            .position(|n| *n == "entity/pig/pig")
            .unwrap();
        let [px0, py0, _, _] = index.get("entity/pig/pig").unwrap();
        assert_eq!(px(px0 as u32, py0 as u32), colour(pig_i));
        assert_eq!(px(px0 as u32 + 63, py0 as u32 + 31), colour(pig_i));
        assert_eq!(px(px0 as u32, py0 as u32 + 32), [0, 0, 0, 0]);
        assert_eq!(px(px0 as u32 + 63, py0 as u32 + 127), [0, 0, 0, 0]);

        // Blocks/items path unchanged on the same tree: only blocks/a.
        let (_block_atlas, block_index) = build_atlas(&tree.base, 16, 0).unwrap();
        assert_eq!(block_index.rects.len(), 2, "blocks/a + missingno");
        assert!(block_index.rects.contains_key("blocks/a"));
        assert!(block_index.skipped.is_empty());
    }

    #[test]
    fn entity_atlas_missing_files_and_missing_dir_soft_skip() {
        let tree = TempTree::new("entity-missing");
        write_entity_sprite(&tree, "chicken", 64, 32, [1, 1, 1, 255]);
        write_entity_sprite(&tree, "pig/pig", 64, 32, [2, 2, 2, 255]);
        let (_atlas, index) = build_entity_atlas(&tree.base, 128).unwrap();
        // Every allowlisted sprite except the 2 present is recorded.
        let expected_skipped: Vec<String> = ENTITY_ATLAS_ALLOWLIST
            .iter()
            .filter(|name| !["entity/chicken", "entity/pig/pig"].contains(name))
            .map(|s| s.to_string())
            .collect();
        assert_eq!(index.skipped, expected_skipped);
        assert_eq!(index.skipped.len(), 41);
        assert!(index.skipped.contains(&"entity/cow/cow".to_string()));
        assert!(index.skipped.contains(&"entity/cow/mooshroom".to_string()));
        assert!(index.skipped.contains(&"entity/pig/pig_saddle".to_string()));
        assert!(index
            .skipped
            .contains(&"entity/horse/horse_brown".to_string()));
        assert_eq!(index.rects.len(), 3, "2 present + missingno");
        // Missing sprite falls back to missingno; strict lookup is None.
        assert_eq!(
            uv_rect(&index, "entity/cow/cow"),
            uv_rect(&index, "missingno")
        );
        assert_eq!(index.try_uv_rect("entity/cow/cow"), None);
        assert!(index.try_uv_rect("entity/pig/pig").is_some());

        // Wholly missing prepared dir: soft-skip, missingno only.
        let missing = tree.base.join("no-such-dir");
        let (atlas, index) = build_entity_atlas(&missing, 128).unwrap();
        assert_eq!(atlas.width, 128);
        assert_eq!(atlas.height, 128);
        assert_eq!(index.rects.len(), 1);
        assert_eq!(index.get("missingno"), Some([0, 0, 16, 16]));
        assert_eq!(index.skipped.len(), ENTITY_ATLAS_ALLOWLIST.len());

        // Empty tree (exists, but no textures/entity at all): same.
        let empty = TempTree::new("entity-empty");
        let (_atlas, index) = build_entity_atlas(&empty.base, 128).unwrap();
        assert_eq!(index.rects.len(), 1);
        assert_eq!(index.skipped.len(), ENTITY_ATLAS_ALLOWLIST.len());

        assert!(matches!(
            build_entity_atlas(&tree.base, 0),
            Err(AtlasError::InvalidArgument(_))
        ));
    }

    #[test]
    fn entity_atlas_oversize_is_skipped_never_an_error() {
        let tree = TempTree::new("entity-oversize");
        // 128 wide > tile 64: Skip+record, not Error/FirstFrame.
        write_entity_sprite(&tree, "pig/pig", 128, 32, [3, 3, 3, 255]);
        // Smaller-than-tile sprite keeps its real dims.
        write_entity_sprite(&tree, "sheep/sheep", 32, 16, [4, 4, 4, 255]);
        write_entity_sprite(&tree, "chicken", 64, 32, [5, 5, 5, 255]);
        let (_atlas, index) = build_entity_atlas(&tree.base, 64).unwrap();
        assert!(!index.rects.contains_key("entity/pig/pig"));
        // Oversize pig + every other absent allowlisted sprite.
        let expected_skipped: Vec<String> = ENTITY_ATLAS_ALLOWLIST
            .iter()
            .filter(|name| !["entity/chicken", "entity/sheep/sheep"].contains(name))
            .map(|s| s.to_string())
            .collect();
        assert_eq!(index.skipped, expected_skipped);
        assert_eq!(index.skipped.len(), 41);
        assert_eq!(
            index.get("entity/sheep/sheep").unwrap()[2..],
            [32u16, 16][..]
        );
        assert_eq!(
            uv_rect(&index, "entity/pig/pig"),
            uv_rect(&index, "missingno")
        );
    }

    #[test]
    fn entity_atlas_pitch128_horse_fits_and_bigger_is_skipped() {
        let tree = TempTree::new("entity-pitch128");
        // 128x128 fits pitch 128 exactly.
        write_entity_sprite(&tree, "horse/horse_brown", 128, 128, [6, 6, 6, 255]);
        // One texel wider than the pitch: Skip+record, never clipped.
        write_entity_sprite(&tree, "horse/horse_black", 129, 128, [7, 7, 7, 255]);
        write_entity_sprite(&tree, "chicken", 64, 32, [8, 8, 8, 255]);
        let (_atlas, index) = build_entity_atlas(&tree.base, 128).unwrap();
        // Tiles in sorted order: chicken (0), horse_brown (1);
        // 3 cells -> 2 columns, so horse_brown sits at (128, 0).
        assert_eq!(
            index.get("entity/horse/horse_brown"),
            Some([128, 0, 128, 128])
        );
        assert!(!index.rects.contains_key("entity/horse/horse_black"));
        assert!(index
            .skipped
            .contains(&"entity/horse/horse_black".to_string()));
        // 43 allowlisted - 2 packed = 41 recorded (40 absent + 1 oversize).
        assert_eq!(index.skipped.len(), 41);
        assert_eq!(
            uv_rect(&index, "entity/horse/horse_black"),
            uv_rect(&index, "missingno")
        );
        assert_eq!(index.try_uv_rect("entity/horse/horse_black"), None);
    }

    #[test]
    fn entity_atlas_real_tree_soft_skips_when_absent() {
        // CASCADE_ASSETS overrides the prepared root (same env the
        // game reads); default is the in-repo vanilla 1.8.9 tree
        // relative to this crate's manifest dir.
        let root: PathBuf = match std::env::var_os("CASCADE_ASSETS") {
            Some(v) if !v.is_empty() => PathBuf::from(v),
            _ => Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local-assets/vanilla-1.8.9"),
        };
        // Probe every layout the builders accept (prepared root,
        // textures root, ...), mirroring `find_textures_root`.
        let entity_present = [
            "assets/minecraft/textures/entity",
            "minecraft/textures/entity",
            "textures/entity",
            "entity",
        ]
        .iter()
        .any(|rel| root.join(rel).is_dir())
            || (root.is_dir() && root.file_name().is_some_and(|n| n == "entity"));
        if !entity_present {
            // Soft-skip: no runtime assets on this machine. The
            // builder itself must still boot (missingno-only, every
            // allowlisted sprite recorded as skipped).
            let (_atlas, index) = build_entity_atlas(&root, 128).unwrap();
            assert_eq!(index.rects.len(), 1);
            assert!(index.rects.contains_key("missingno"));
            assert_eq!(
                index.skipped,
                ENTITY_ATLAS_ALLOWLIST
                    .iter()
                    .map(|s| s.to_string())
                    .collect::<Vec<_>>()
            );
            assert_eq!(index.skipped.len(), 43);
            return;
        }
        let (atlas, index) = build_entity_atlas(&root, 128).unwrap();
        assert!(
            index.skipped.is_empty(),
            "real tree should carry all 43 allowlisted sprites, skipped={:?}",
            index.skipped
        );
        // 44 cells (43 + missingno) at pitch 128: ceil_sqrt(44) = 7,
        // pow2 canvas 1024x1024 (unchanged).
        assert_eq!(ceil_sqrt(44), 7);
        assert_eq!((atlas.width, atlas.height), (1024, 1024));
        assert_eq!(index.rects.len(), 44, "43 allowlisted + missingno");
        for name in ENTITY_ATLAS_ALLOWLIST {
            let rect = index
                .get(name)
                .unwrap_or_else(|| panic!("missing real entity sprite {name}"));
            assert_eq!(
                &rect[2..],
                &expected_entity_dims(name)[..],
                "real rect for {name}"
            );
        }
    }

    // --- Gutter tests (Wave 7 I1, tile 16 / gutter 4) --------------------

    #[test]
    fn gutter4_extrudes_edges_corners_and_missingno_tile16() {
        assert_eq!(BLOCK_GUTTER, 4, "frozen Wave-7 block gutter (D-d)");
        // Coordinate-encoded sprite: every texel distinct, so edge /
        // corner replication is fully observable.
        let coord_px = |x: u32, y: u32| -> [u8; 4] {
            [(x * 16) as u8, (y * 16) as u8, (((x << 4) | y) as u8), 255]
        };
        let mut rows: Vec<(u8, Vec<u8>)> = Vec::new();
        for y in 0..16u32 {
            let mut scanline = Vec::new();
            for x in 0..16u32 {
                scanline.extend_from_slice(&coord_px(x, y));
            }
            rows.push((0, scanline));
        }
        let tree = TempTree::new("gutter-coord");
        tree.write_png(
            &tree.texture_rel("blocks/coord.png"),
            &encode_png(16, 16, 6, &rows),
        );

        let builder = AtlasBuilder::new(16, 4).with_gutter(BLOCK_GUTTER);
        let (atlas, index) = builder.build(&tree.base).unwrap();

        // 2 cells (coord + missingno), pitch 24: 2 cols x 1 row,
        // raw 48x24 -> pow2 canvas 64x32.
        assert_eq!((atlas.width, atlas.height), (64, 32));
        assert_eq!(atlas.width.count_ones(), 1);
        assert_eq!(atlas.height.count_ones(), 1);
        // Rects shifted +gutter, native dims unchanged.
        assert_eq!(index.get("blocks/coord"), Some([4, 4, 16, 16]));
        assert_eq!(index.get("missingno"), Some([28, 4, 16, 16]));
        // No two rects overlap.
        let rects: Vec<[u16; 4]> = index.rects.values().copied().collect();
        for i in 0..rects.len() {
            for j in i + 1..rects.len() {
                let (a, b) = (rects[i], rects[j]);
                let overlap = a[0] < b[0] + b[2]
                    && b[0] < a[0] + a[2]
                    && a[1] < b[1] + b[3]
                    && b[1] < a[1] + a[3];
                assert!(!overlap, "rects {a:?} and {b:?} overlap");
            }
        }

        let px = |x: u32, y: u32| -> [u8; 4] {
            let at = (((y * atlas.width) + x) * 4) as usize;
            atlas.pixels[at..at + 4].try_into().unwrap()
        };
        // Sprite interior copied intact at cell-origin + gutter.
        for y in 0..16u32 {
            for x in 0..16u32 {
                assert_eq!(px(4 + x, 4 + y), coord_px(x, y));
            }
        }
        // Edge extrusion: L<-col0, R<-last col, T<-row0, B<-last row.
        for d in 1..=4u32 {
            for t in 0..16u32 {
                assert_eq!(px(4 - d, 4 + t), coord_px(0, t), "left gutter d={d} t={t}");
                assert_eq!(
                    px(19 + d, 4 + t),
                    coord_px(15, t),
                    "right gutter d={d} t={t}"
                );
                assert_eq!(px(4 + t, 4 - d), coord_px(t, 0), "top gutter d={d} t={t}");
                assert_eq!(
                    px(4 + t, 19 + d),
                    coord_px(t, 15),
                    "bottom gutter d={d} t={t}"
                );
            }
        }
        // Corner blocks replicate the corner texel.
        for dy in 1..=4u32 {
            for dx in 1..=4u32 {
                assert_eq!(px(4 - dx, 4 - dy), coord_px(0, 0), "NW corner");
                assert_eq!(px(19 + dx, 4 - dy), coord_px(15, 0), "NE corner");
                assert_eq!(px(4 - dx, 19 + dy), coord_px(0, 15), "SW corner");
                assert_eq!(px(19 + dx, 19 + dy), coord_px(15, 15), "SE corner");
            }
        }

        // Missingno is padded the same way (16x16 checker, cell 8).
        let missingno_px = |tx: u32, ty: u32| -> [u8; 4] {
            if ((tx / 8) + (ty / 8)) % 2 == 0 {
                [255, 0, 255, 255]
            } else {
                [0, 0, 0, 255]
            }
        };
        for d in 1..=4u32 {
            for t in 0..16u32 {
                assert_eq!(px(28 - d, 4 + t), missingno_px(0, t));
                assert_eq!(px(43 + d, 4 + t), missingno_px(15, t));
                assert_eq!(px(28 + t, 4 - d), missingno_px(t, 0));
                assert_eq!(px(28 + t, 19 + d), missingno_px(t, 15));
            }
            for e in 1..=4u32 {
                assert_eq!(px(28 - d, 4 - e), missingno_px(0, 0));
                assert_eq!(px(43 + d, 4 - e), missingno_px(15, 0));
                assert_eq!(px(28 - d, 19 + e), missingno_px(0, 15));
                assert_eq!(px(43 + d, 19 + e), missingno_px(15, 15));
            }
        }

        // Half-texel UV inset is intact over the shifted rect.
        let uv = index.uv_rect("blocks/coord");
        let expected = [4.5f32 / 64.0, 4.5 / 32.0, 19.5 / 64.0, 19.5 / 32.0];
        for i in 0..4 {
            assert!(
                (uv[i] - expected[i]).abs() < 1e-6,
                "uv[{i}]={} want {}",
                uv[i],
                expected[i]
            );
        }
    }

    #[test]
    fn gutter4_two_color_ring_is_edge_replication_and_dims_match_gutter0() {
        let red = [255u8, 0, 0, 255];
        let blue = [0u8, 0, 255, 255];
        let two_px = |x: u32| -> [u8; 4] {
            if x < 8 {
                red
            } else {
                blue
            }
        };
        let mut rows: Vec<(u8, Vec<u8>)> = Vec::new();
        for _y in 0..16u32 {
            let mut scanline = Vec::new();
            for x in 0..16u32 {
                scanline.extend_from_slice(&two_px(x));
            }
            rows.push((0, scanline));
        }
        let tree = TempTree::new("gutter-twocolor");
        tree.write_png(
            &tree.texture_rel("blocks/two.png"),
            &encode_png(16, 16, 6, &rows),
        );

        let (atlas4, index4) = AtlasBuilder::new(16, 4)
            .with_gutter(BLOCK_GUTTER)
            .build(&tree.base)
            .unwrap();
        let (atlas0, index0) = build_atlas(&tree.base, 16, 4).unwrap();

        // Same tile set, same order: positions shift to pitch 24,
        // rect w/h stay native -- identical to the gutter-0 packing.
        assert_eq!(index0.get("blocks/two"), Some([0, 0, 16, 16]));
        assert_eq!(index0.get("missingno"), Some([16, 0, 16, 16]));
        assert_eq!(index4.get("blocks/two"), Some([4, 4, 16, 16]));
        assert_eq!(index4.get("missingno"), Some([28, 4, 16, 16]));
        assert_eq!(
            index4.rects.keys().collect::<Vec<_>>(),
            index0.rects.keys().collect::<Vec<_>>()
        );
        for name in index0.rects.keys() {
            assert_eq!(
                index4.get(name).unwrap()[2..],
                index0.get(name).unwrap()[2..],
                "native dims changed for {name}"
            );
        }
        // Pitch 16 -> 24 grows this canvas 32x16 -> 64x32.
        assert_eq!((atlas0.width, atlas0.height), (32, 16));
        assert_eq!((atlas4.width, atlas4.height), (64, 32));

        // Every gutter texel in the 24x24 cell equals the nearest-edge
        // 2-colour texel (clamp into the sprite rect).
        let px = |x: u32, y: u32| -> [u8; 4] {
            let at = (((y * atlas4.width) + x) * 4) as usize;
            atlas4.pixels[at..at + 4].try_into().unwrap()
        };
        for gy in 0..24u32 {
            for gx in 0..24u32 {
                if !(4..20).contains(&gx) || !(4..20).contains(&gy) {
                    let cx = gx.clamp(4, 19) - 4;
                    assert_eq!(px(gx, gy), two_px(cx), "gutter texel ({gx},{gy})");
                }
            }
        }
    }

    #[test]
    fn gutter_canvas_grows_512_to_1024_and_gutter0_is_bit_identical() {
        // Gutter defaults to 0 on every construction path.
        assert_eq!(AtlasBuilder::default().gutter, 0);
        assert_eq!(AtlasBuilder::new(16, 4).gutter, 0);
        assert_eq!(AtlasBuilder::new(16, 4).with_gutter(7).gutter, 7);

        // Pitch arithmetic is checked.
        assert!(matches!(
            pack_tiles(Vec::new(), 16, Vec::new(), u32::MAX),
            Err(AtlasError::Overflow(_))
        ));

        // 482 sprites + missingno = 483 cells -> 22x22 grid.
        // Gutter 0: raw 352 -> canvas 512. Gutter 4 (pitch 24):
        // raw 528 -> canvas 1024 (the spec risk-note growth).
        let make_tiles = || -> Vec<PackTile> {
            (0..482)
                .map(|i| PackTile {
                    name: format!("blocks/t{i:03}"),
                    width: 16,
                    height: 16,
                    full_width: 16,
                    pixels: vec![3u8; 16 * 16 * 4],
                })
                .collect()
        };
        let (atlas0, index0) = pack_tiles(make_tiles(), 16, Vec::new(), 0).unwrap();
        let (atlas4, index4) = pack_tiles(make_tiles(), 16, Vec::new(), BLOCK_GUTTER).unwrap();
        assert_eq!((atlas0.width, atlas0.height), (512, 512));
        assert_eq!((atlas4.width, atlas4.height), (1024, 1024));
        assert_eq!(index0.rects.len(), 483);
        assert_eq!(index4.rects.len(), 483);
        for name in index0.rects.keys() {
            assert_eq!(index0.get(name).unwrap()[2..], [16u16, 16][..], "{name}");
            assert_eq!(index4.get(name).unwrap()[2..], [16u16, 16][..], "{name}");
        }
        // Tile 100: col 12, row 4 in the 22-col grid.
        assert_eq!(index0.get("blocks/t100"), Some([192, 64, 16, 16]));
        assert_eq!(index4.get("blocks/t100"), Some([292, 100, 16, 16]));
        // Missingno is cell 482: col 20, row 21 in the 22-col grid.
        assert_eq!(index0.get("missingno"), Some([320, 336, 16, 16]));
        assert_eq!(index4.get("missingno"), Some([484, 508, 16, 16]));
        // No two gutter-4 rects overlap.
        let rects: Vec<[u16; 4]> = index4.rects.values().copied().collect();
        for i in 0..rects.len() {
            for j in i + 1..rects.len() {
                let (a, b) = (rects[i], rects[j]);
                let overlap = a[0] < b[0] + b[2]
                    && b[0] < a[0] + a[2]
                    && a[1] < b[1] + b[3]
                    && b[1] < a[1] + a[3];
                assert!(!overlap, "rects {a:?} and {b:?} overlap");
            }
        }

        // Gutter-0 builds are bit-identical across the free fn, the
        // builder default, explicit with_gutter(0), and Default.
        let tree = TempTree::new("gutter-zero");
        tree.write_png(
            &tree.texture_rel("blocks/a.png"),
            &solid_rgba_png(16, 16, [9, 9, 9, 255]),
        );
        let (img_free, idx_free) = build_atlas(&tree.base, 16, 4).unwrap();
        let (img_new, idx_new) = AtlasBuilder::new(16, 4).build(&tree.base).unwrap();
        let (img_g0, idx_g0) = AtlasBuilder::new(16, 4)
            .with_gutter(0)
            .build(&tree.base)
            .unwrap();
        let (img_def, idx_def) = AtlasBuilder::default().build(&tree.base).unwrap();
        assert_eq!(img_free, img_new);
        assert_eq!(img_free, img_g0);
        assert_eq!(img_free, img_def);
        assert_eq!(idx_free, idx_new);
        assert_eq!(idx_free, idx_g0);
        assert_eq!(idx_free, idx_def);
    }
}
