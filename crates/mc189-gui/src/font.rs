//! Vanilla 1.8.9 bitmap font: loading, metrics and pure text layout.
//!
//! Asset layout (all files are the user's own prepared assets at
//! runtime; nothing Mojang-derived is shipped by this crate):
//!
//! * `textures/font/ascii.png` — 128x128 sheet, 16x16 grid of 8x8 cells
//!   for codepoints 0..256. Advances are computed by scanning alpha ink
//!   per cell: `advance = (rightmost - leftmost + 1) + 1`, empty cell
//!   `= 1`, with space (32) special-cased to 4 (vanilla quirk).
//!   Measured spot checks: `i`=2, `l`=3, `t`=4, `f`=5, `I`=4, space=4.
//! * `font/glyph_sizes.bin` — exactly 65536 bytes, one per UTF-16 code
//!   unit. HIGH nibble = first ink column, LOW nibble = last ink column
//!   within the 16px cell of the unicode page. A zero byte is the
//!   "no glyph" sentinel (advance 0, no source rect); otherwise
//!   `advance = (lo - hi + 1) + 1`, same `inkWidth + 1` rule as ascii.
//!   (Full-width CJK bytes such as 0x0F/0x0E therefore yield advances
//!   17/16; the 16-vs-17 CJK question is an open differential item,
//!   preserved here deliberately.)
//! * `textures/font/unicode_page_%02x.png` — 256x256 sheets, 16x16 grid
//!   of 16px cells, loaded lazily on first use and cached (including
//!   failures: the 34 absent pages such as 0x08 and 0xD8..=0xF8 yield
//!   blank glyphs advancing by their `glyph_sizes` width, never a
//!   fallback substitute glyph).
//!
//! `Font::load` takes the prepared-assets *domain root* — the directory
//! that directly contains `textures/` (i.e. the `minecraft` folder of
//! a prepared tree). For robustness it also accepts the `assets/`
//! parent or the prepared-tree root, probing
//! `<dir>/textures/font/ascii.png`, `<dir>/minecraft/textures/font/…`
//! and `<dir>/assets/minecraft/textures/font/…` in that order.
//!
//! Section codes (`§x`, case-insensitive): `0-9a-f` set a colour and
//! clear all style flags; `k` obfuscated, `l` bold, `m` strikethrough,
//! `n` underline, `o` italic set flags; `r` resets everything. Invalid
//! code characters are consumed silently (zero width, no state change).
//! Bold (in effect) adds +1 to every glyph advance including space
//! (vanilla quirk) and sets `GlyphQuad::bold` for the double-draw pass;
//! shadow offsetting is the caller's job.
//!
//! Astral characters (> U+FFFF) cannot index the 65536-entry table and
//! vanilla renders their surrogate halves as zero-width blanks, so they
//! advance 0 (plus the bold +1 if bold) and produce no quad here.

use std::collections::HashMap;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Result alias for font loading failures.
pub type Result<T> = std::result::Result<T, FontError>;

/// Font loading failures. Paths point at the runtime user files that
/// were expected, so diagnostics name the missing asset directly.
#[derive(Debug)]
pub enum FontError {
    /// An asset file could not be read (missing, permissions, …).
    Io { path: PathBuf, source: io::Error },
    /// `glyph_sizes.bin` was not exactly 65536 bytes.
    InvalidGlyphSizes { path: PathBuf, len: usize },
    /// `ascii.png` was not the expected 128x128 sheet.
    InvalidAsciiDimensions {
        path: PathBuf,
        width: u32,
        height: u32,
    },
    /// An asset PNG could not be decoded.
    Decode {
        path: PathBuf,
        source: image::ImageError,
    },
}

impl fmt::Display for FontError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FontError::Io { path, source } => {
                write!(f, "cannot read font asset {}: {source}", path.display())
            }
            FontError::InvalidGlyphSizes { path, len } => write!(
                f,
                "glyph_sizes at {} has {len} bytes, expected 65536",
                path.display()
            ),
            FontError::InvalidAsciiDimensions {
                path,
                width,
                height,
            } => write!(
                f,
                "ascii font sheet {} is {width}x{height}, expected 128x128",
                path.display()
            ),
            FontError::Decode { path, source } => {
                write!(f, "cannot decode font asset {}: {source}", path.display())
            }
        }
    }
}

impl std::error::Error for FontError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            FontError::Io { source, .. } => Some(source),
            FontError::Decode { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// Source sheet a glyph is sampled from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GlyphPage {
    /// `textures/font/ascii.png` (codepoints < 256).
    Ascii,
    /// `textures/font/unicode_page_%02x.png` for page `codepoint >> 8`.
    Unicode(u8),
}

impl GlyphPage {
    /// Unicode page number, or `None` for the ascii sheet.
    #[must_use]
    pub const fn unicode_page_number(self) -> Option<u8> {
        match self {
            GlyphPage::Ascii => None,
            GlyphPage::Unicode(page) => Some(page),
        }
    }
}

/// Rectangle of a glyph inside its source sheet, in sheet pixels.
/// For unicode glyphs this is the `glyph_sizes` sub-rectangle
/// (first..=last ink column) inside the 16px cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GlyphRect {
    pub page: GlyphPage,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// A decoded unicode font page (256x256 RGBA in vanilla assets).
/// Retained so the render layer can upload it as a texture later.
#[derive(Debug, Clone)]
pub struct PageImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// One laid-out glyph, ready for the render layer to draw.
/// `x_offset` is the pen position before the glyph; `width` is the
/// full advance (including the bold +1 when `bold` is set). Space and
/// astral characters produce no quad (space advances the pen only).
/// Shadow is the caller's responsibility: draw the quad twice, the
/// shadow pass offset by (+1, +1) in the shadow colour.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlyphQuad {
    pub page: GlyphPage,
    /// The scalar drawn (identifies cell/range via [`Font::glyph_rect`]).
    pub codepoint: char,
    pub x_offset: f32,
    pub width: f32,
    /// Bold style flag: render layer double-draws offset by +1px.
    pub bold: bool,
    /// Full style in effect for this glyph.
    pub style: Style,
}

/// Formatting state carried by section codes. Colour codes (`0-9a-f`)
/// clear every flag; `r` clears colour and flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Style {
    pub color: Option<u8>,
    pub bold: bool,
    pub obfuscated: bool,
    pub strikethrough: bool,
    pub underline: bool,
    pub italic: bool,
}

impl Style {
    /// Apply one section-code character (the char after `§`).
    /// Invalid codes are consumed with no state change.
    pub fn apply(&mut self, code: char) {
        match code.to_ascii_lowercase() {
            '0'..='9' => self.set_color(code as u8 - b'0'),
            'a'..='f' => self.set_color(code.to_ascii_lowercase() as u8 - b'a' + 10),
            'k' => self.obfuscated = true,
            'l' => self.bold = true,
            'm' => self.strikethrough = true,
            'n' => self.underline = true,
            'o' => self.italic = true,
            'r' => *self = Style::default(),
            _ => {}
        }
    }

    fn set_color(&mut self, color: u8) {
        self.color = Some(color);
        self.obfuscated = false;
        self.bold = false;
        self.strikethrough = false;
        self.underline = false;
        self.italic = false;
    }

    /// Canonical section-code prefix reproducing this style, e.g.
    /// `§c§l§n`. Used as the carry-over prefix on wrapped lines.
    #[must_use]
    pub fn codes_prefix(&self) -> String {
        let mut out = String::new();
        if let Some(color) = self.color {
            out.push('§');
            out.push(hex_digit(color));
        }
        for (flag, code) in [
            (self.obfuscated, 'k'),
            (self.bold, 'l'),
            (self.strikethrough, 'm'),
            (self.underline, 'n'),
            (self.italic, 'o'),
        ] {
            if flag {
                out.push('§');
                out.push(code);
            }
        }
        out
    }
}

/// Vanilla `§` colour palette (index 0..=15), as RGB triples.
pub const SECTION_COLORS: [(u8, u8, u8); 16] = [
    (0x00, 0x00, 0x00),
    (0x00, 0x00, 0xAA),
    (0x00, 0xAA, 0x00),
    (0x00, 0xAA, 0xAA),
    (0xAA, 0x00, 0x00),
    (0xAA, 0x00, 0xAA),
    (0xFF, 0xAA, 0x00),
    (0xAA, 0xAA, 0xAA),
    (0x55, 0x55, 0x55),
    (0x55, 0x55, 0xFF),
    (0x55, 0xFF, 0x55),
    (0x55, 0xFF, 0xFF),
    (0xFF, 0x55, 0x55),
    (0xFF, 0x55, 0xFF),
    (0xFF, 0xFF, 0x55),
    (0xFF, 0xFF, 0xFF),
];

/// Palette colour for a section-code colour digit (masked to 0..=15).
#[must_use]
pub const fn section_color(code: u8) -> (u8, u8, u8) {
    SECTION_COLORS[(code & 0xF) as usize]
}

/// Shadow pass offset in GUI pixels: one pixel right and down.
pub const SHADOW_OFFSET_PX: (f32, f32) = (1.0, 1.0);

/// Vanilla shadow shading: `(c & 0xFCFCFC) >> 2` per channel.
#[must_use]
pub const fn shadow_rgb(rgb: (u8, u8, u8)) -> (u8, u8, u8) {
    (
        (rgb.0 & 0xFC) >> 2,
        (rgb.1 & 0xFC) >> 2,
        (rgb.2 & 0xFC) >> 2,
    )
}

/// Destination height of one glyph line in GUI pixels (the ascii
/// cell height; unicode cells draw at half scale to the same height).
pub const GLYPH_HEIGHT_PX: f32 = 8.0;

/// Destination scale (relative to sheet texels) for glyphs of a
/// page: ascii cells draw 1:1, unicode 16px cells draw at 0.5 so
/// every glyph lands 8 GUI px tall.
#[must_use]
pub const fn glyph_dest_scale(page: GlyphPage) -> f32 {
    match page {
        GlyphPage::Ascii => 1.0,
        GlyphPage::Unicode(_) => 0.5,
    }
}

/// Ink left trim of `rect` inside its cell, in sheet texels: how far
/// right of the pen the visible ink starts. Callers add
/// `trim * glyph_dest_scale(page)` to the pen position.
#[must_use]
pub fn glyph_left_trim(codepoint: char, rect: &GlyphRect) -> f32 {
    let cp = codepoint as u32;
    match rect.page {
        GlyphPage::Ascii => rect.x as f32 - (cp % 16) as f32 * 8.0,
        GlyphPage::Unicode(_) => rect.x as f32 - ((cp & 0xFF) % 16) as f32 * 16.0,
    }
}

fn hex_digit(value: u8) -> char {
    match value & 0xF {
        0..=9 => (b'0' + (value & 0xF)) as char,
        v => (b'a' + v - 10) as char,
    }
}

/// `(first ink column, last ink column)` nibbles of one
/// `glyph_sizes.bin` byte, within the 16px unicode cell.
#[must_use]
pub const fn glyph_size_range(byte: u8) -> (u8, u8) {
    ((byte >> 4) & 0xF, byte & 0xF)
}

/// Advance for a unicode codepoint from its `glyph_sizes` byte:
/// zero byte (no-glyph sentinel) advances 0, otherwise
/// `(lo - hi + 1) + 1` — ink width plus one spacing pixel.
#[must_use]
pub const fn glyph_size_advance(byte: u8) -> f32 {
    if byte == 0 {
        return 0.0;
    }
    let (hi, lo) = glyph_size_range(byte);
    let ink_width = lo as f32 - hi as f32 + 1.0;
    if ink_width < 1.0 {
        1.0 + 1.0
    } else {
        ink_width + 1.0
    }
}

/// Vanilla 1.8.9 bitmap font. Thread-safe: lazy page loads are cached
/// behind a mutex (failures cached too).
#[derive(Debug)]
pub struct Font {
    /// Resolved `textures/font` directory holding ascii + unicode pages.
    font_dir: PathBuf,
    ascii_advance: [f32; 256],
    ascii_ink: [Option<(u8, u8)>; 256],
    glyph_sizes: Box<[u8; 65536]>,
    pages: Mutex<HashMap<u8, Option<Arc<PageImage>>>>,
}

impl Font {
    /// Load the font from prepared assets. `assets_dir` should be the
    /// domain root containing `textures/` (the prepared tree's
    /// `assets/minecraft` directory); parent layouts are probed as a
    /// fallback (see module docs).
    pub fn load(assets_dir: &Path) -> Result<Font> {
        let font_dir = resolve_font_dir(assets_dir)?;
        let ascii_path = font_dir.join("ascii.png");
        let glyph_path = resolve_glyph_sizes(&font_dir, assets_dir);
        let glyph_bytes = std::fs::read(&glyph_path).map_err(|source| FontError::Io {
            path: glyph_path.clone(),
            source,
        })?;
        if glyph_bytes.len() != 65536 {
            return Err(FontError::InvalidGlyphSizes {
                path: glyph_path,
                len: glyph_bytes.len(),
            });
        }
        let mut glyph_sizes = Box::new([0u8; 65536]);
        glyph_sizes.copy_from_slice(&glyph_bytes);

        let sheet = decode_png(&ascii_path)?;
        if sheet.width() != 128 || sheet.height() != 128 {
            return Err(FontError::InvalidAsciiDimensions {
                path: ascii_path,
                width: sheet.width(),
                height: sheet.height(),
            });
        }
        let (ascii_advance, ascii_ink) = scan_ascii(&sheet);

        Ok(Font {
            font_dir,
            ascii_advance,
            ascii_ink,
            glyph_sizes,
            pages: Mutex::new(HashMap::new()),
        })
    }

    /// Base advance of one character, without the bold bonus:
    /// space 4; `< 256` from the ascii ink scan; `< 65536` from
    /// `glyph_sizes`; astral characters 0 (vanilla surrogate halves
    /// are zero-width blanks).
    #[must_use]
    pub fn glyph_advance(&self, ch: char) -> f32 {
        let cp = ch as u32;
        match cp {
            32 => 4.0,
            0..=255 => self.ascii_advance[cp as usize],
            256..=0xFFFF => glyph_size_advance(self.glyph_sizes[cp as usize]),
            _ => 0.0,
        }
    }

    /// Source rectangle for a glyph, if it has ink and (for unicode
    /// codepoints) its page exists. Missing pages and empty glyphs
    /// return `None` — a blank advancing by [`Self::glyph_advance`],
    /// with no fallback substitute.
    ///
    /// Loading a unicode page here is lazy and cached.
    #[must_use]
    pub fn glyph_rect(&self, ch: char) -> Option<GlyphRect> {
        let cp = ch as u32;
        match cp {
            0..=255 => {
                let (left, right) = self.ascii_ink[cp as usize]?;
                Some(GlyphRect {
                    page: GlyphPage::Ascii,
                    x: (cp % 16) * 8 + u32::from(left),
                    y: (cp / 16) * 8,
                    width: u32::from(right - left) + 1,
                    height: 8,
                })
            }
            256..=0xFFFF => {
                let page = (cp >> 8) as u8;
                self.unicode_page(page)?;
                let byte = self.glyph_sizes[cp as usize];
                if byte == 0 {
                    return None;
                }
                let (hi, lo) = glyph_size_range(byte);
                let cell_x = ((cp & 0xFF) % 16) * 16;
                let cell_y = ((cp & 0xFF) / 16) * 16;
                Some(GlyphRect {
                    page: GlyphPage::Unicode(page),
                    x: cell_x + u32::from(hi),
                    y: cell_y,
                    width: u32::from(lo.saturating_sub(hi)) + 1,
                    height: 16,
                })
            }
            _ => None,
        }
    }

    /// Lazily load (and cache, failures included) a unicode page.
    /// `None` means the page file is absent/undecodable: its glyphs
    /// are blank. The returned image is retained for texture upload.
    #[must_use]
    pub fn unicode_page(&self, page: u8) -> Option<Arc<PageImage>> {
        let cache = self.pages.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(cached) = cache.get(&page) {
            return cached.clone();
        }
        drop(cache);

        let path = self.font_dir.join(format!("unicode_page_{page:02x}.png"));
        let loaded = decode_png(&path).ok().map(|sheet| {
            let rgba = sheet.to_rgba8();
            Arc::new(PageImage {
                width: rgba.width(),
                height: rgba.height(),
                rgba: rgba.into_raw(),
            })
        });

        let mut cache = self.pages.lock().unwrap_or_else(|e| e.into_inner());
        // Another thread may have won the race; either copy is fine.
        cache.entry(page).or_insert_with(|| loaded.clone()).clone()
    }

    /// Total advance width of `text`, honouring section codes
    /// (codes are zero-width; colour codes clear flags, `r` resets,
    /// bold adds +1 per glyph including spaces).
    #[must_use]
    pub fn string_width(&self, text: &str) -> f32 {
        self.tokenize(text).iter().map(|t| t.width).sum()
    }

    /// Longest prefix of `text` fitting `max_width`. Section-code
    /// pairs are atomic (never split; a trailing lone `§` is dropped)
    /// and zero-width tokens at the cut point are kept.
    #[must_use]
    pub fn trim_to_width(&self, text: &str, max_width: f32) -> String {
        if !is_positive(max_width) {
            return String::new();
        }
        let mut width = 0.0f32;
        let mut out = String::new();
        for token in self.tokenize(text) {
            if token.width > 0.0 && width + token.width > max_width {
                break;
            }
            push_codes(&mut out, &token.codes);
            if let Some(ch) = token.ch {
                out.push(ch);
            }
            width += token.width;
        }
        out
    }

    /// Greedy word wrap at `max_width`: breaks at spaces when a word
    /// does not fit, hard-breaks words longer than a line (never
    /// inside a section-code pair, at least one glyph per piece), and
    /// carries the active style onto each continuation line as a
    /// section-code prefix (colour first, then `k l m n o` flags).
    /// Explicit `\n` forces a break with the same carry-over.
    /// Degenerate `max_width <= 0`/NaN returns the text unwrapped.
    #[must_use]
    pub fn wrap_text(&self, text: &str, max_width: f32) -> Vec<String> {
        if !is_positive(max_width) {
            return if text.is_empty() {
                vec![String::new()]
            } else {
                vec![text.to_string()]
            };
        }
        let toks = self.tokenize(text);
        if toks.is_empty() {
            return vec![String::new()];
        }

        let mut lines: Vec<String> = Vec::new();
        let mut cur: Vec<usize> = Vec::new();
        let mut cur_width = 0.0f32;
        let mut cur_prefix_pending = false;
        let mut last_space_pos: Option<usize> = None;

        let mut i = 0usize;
        while i < toks.len() {
            let token = &toks[i];

            if token.ch == Some('\n') {
                lines.push(render_line(&toks, &cur, cur_prefix_pending));
                cur.clear();
                cur_width = 0.0;
                cur_prefix_pending = true;
                last_space_pos = None;
                i += 1;
                continue;
            }

            // A space that itself overflows is the natural break point:
            // finish the line here and drop the space.
            if token.ch == Some(' ') && !cur.is_empty() && cur_width + token.width > max_width {
                lines.push(render_line(&toks, &cur, cur_prefix_pending));
                cur.clear();
                cur_width = 0.0;
                cur_prefix_pending = true;
                last_space_pos = None;
                i += 1;
                continue;
            }

            if token.width > 0.0 && !cur.is_empty() && cur_width + token.width > max_width {
                match last_space_pos {
                    Some(pos) => {
                        let head: Vec<usize> = cur[..pos].to_vec();
                        let tail: Vec<usize> = cur[pos + 1..].to_vec();
                        if !head.is_empty() {
                            lines.push(render_line(&toks, &head, cur_prefix_pending));
                        }
                        cur = tail;
                        cur_width = cur.iter().map(|&j| toks[j].width).sum::<f32>();
                        last_space_pos = None;
                        cur_prefix_pending = true;
                        if !cur.is_empty() && cur_width + token.width > max_width {
                            // Partial word alone overflows: hard-break it.
                            lines.push(render_line(&toks, &cur, cur_prefix_pending));
                            cur.clear();
                            cur_width = 0.0;
                        }
                    }
                    None => {
                        // No break opportunity: hard-break before this token.
                        lines.push(render_line(&toks, &cur, cur_prefix_pending));
                        cur.clear();
                        cur_width = 0.0;
                        cur_prefix_pending = true;
                    }
                }
                // Fall through and place the token on the (fresh) line,
                // even if a single glyph is wider than max_width.
            }

            cur.push(i);
            cur_width += token.width;
            if token.ch == Some(' ') {
                last_space_pos = Some(cur.len() - 1);
            }
            i += 1;
        }

        if !cur.is_empty() || lines.is_empty() {
            lines.push(render_line(&toks, &cur, cur_prefix_pending));
        }
        lines
    }

    /// Lay out `text` into glyph quads (pen-relative `x_offset`,
    /// advance `width`, bold double-draw flag, full style).
    /// Spaces advance the pen without a quad; shadow drawing is the
    /// caller's job. Missing unicode pages still produce quads whose
    /// [`Self::glyph_rect`] is `None` (blank, advancing by glyph width).
    #[must_use]
    pub fn layout(&self, text: &str) -> Vec<GlyphQuad> {
        let mut pen = 0.0f32;
        let mut out = Vec::new();
        for token in self.tokenize(text) {
            let Some(ch) = token.ch else { continue };
            if ch == '\n' {
                continue;
            }
            let cp = ch as u32;
            if ch != ' ' && cp <= 0xFFFF {
                out.push(GlyphQuad {
                    page: if cp < 256 {
                        GlyphPage::Ascii
                    } else {
                        GlyphPage::Unicode((cp >> 8) as u8)
                    },
                    codepoint: ch,
                    x_offset: pen,
                    width: token.width,
                    bold: token.style_after.bold,
                    style: token.style_after,
                });
            }
            pen += token.width;
        }
        out
    }

    fn tokenize(&self, text: &str) -> Vec<Token> {
        let mut toks = Vec::new();
        let mut pending: Vec<char> = Vec::new();
        let mut style = Style::default();
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            if c == '§' {
                // Atomically consume the code char; a lone trailing
                // '§' is dropped entirely.
                if let Some(code) = chars.next() {
                    pending.push(code);
                }
            } else {
                for &code in &pending {
                    style.apply(code);
                }
                let width = if c == '\n' {
                    0.0
                } else {
                    self.glyph_advance(c) + if style.bold { 1.0 } else { 0.0 }
                };
                toks.push(Token {
                    codes: std::mem::take(&mut pending),
                    ch: Some(c),
                    style_after: style,
                    width,
                });
            }
        }
        if !pending.is_empty() {
            for &code in &pending {
                style.apply(code);
            }
            toks.push(Token {
                codes: pending,
                ch: None,
                style_after: style,
                width: 0.0,
            });
        }
        toks
    }
}

/// One visible character (or trailing codes) with its leading section
/// codes, the style in effect for it, and its advance width.
struct Token {
    codes: Vec<char>,
    ch: Option<char>,
    style_after: Style,
    width: f32,
}

/// `max_width` usable as a limit: strictly positive (NaN rejected).
fn is_positive(value: f32) -> bool {
    value.partial_cmp(&0.0) == Some(std::cmp::Ordering::Greater)
}

fn push_codes(out: &mut String, codes: &[char]) {
    for &code in codes {
        out.push('§');
        out.push(code);
    }
}

/// Build one output line from token indices. When `prefix_pending`
/// (a wrapped/hard-broken/newline continuation), the style in effect
/// for the line's first token is emitted as a canonical prefix and
/// that token's own codes are skipped (the prefix already encodes
/// them); later tokens keep their original codes verbatim.
fn render_line(toks: &[Token], cur: &[usize], prefix_pending: bool) -> String {
    let mut out = String::new();
    for (n, &idx) in cur.iter().enumerate() {
        let token = &toks[idx];
        if n == 0 && prefix_pending {
            out.push_str(&token.style_after.codes_prefix());
        } else {
            push_codes(&mut out, &token.codes);
        }
        if let Some(ch) = token.ch {
            out.push(ch);
        }
    }
    out
}

fn resolve_font_dir(assets_dir: &Path) -> Result<PathBuf> {
    let candidates = [
        assets_dir.join("textures/font"),
        assets_dir.join("minecraft/textures/font"),
        assets_dir.join("assets/minecraft/textures/font"),
    ];
    for candidate in &candidates {
        if candidate.join("ascii.png").is_file() {
            return Ok(candidate.clone());
        }
    }
    let path = candidates[0].join("ascii.png");
    Err(FontError::Io {
        source: io::Error::new(
            io::ErrorKind::NotFound,
            "font assets not found under the given assets directory",
        ),
        path,
    })
}

fn resolve_glyph_sizes(font_dir: &Path, assets_dir: &Path) -> PathBuf {
    // Real vanilla layout: <domain>/font/glyph_sizes.bin, where the
    // domain root is two levels above textures/font. Some layouts put
    // it inside textures/font instead; probe both, domain first.
    let mut candidates = Vec::new();
    if let Some(domain) = font_dir.parent().and_then(|p| p.parent()) {
        candidates.push(domain.join("font/glyph_sizes.bin"));
    }
    candidates.push(font_dir.join("glyph_sizes.bin"));
    candidates.push(assets_dir.join("font/glyph_sizes.bin"));
    for candidate in &candidates {
        if candidate.is_file() {
            return candidate.clone();
        }
    }
    candidates
        .into_iter()
        .next()
        .unwrap_or_else(|| font_dir.join("glyph_sizes.bin"))
}

fn decode_png(path: &Path) -> Result<image::DynamicImage> {
    image::ImageReader::open(path)
        .map_err(|source| FontError::Io {
            path: path.to_path_buf(),
            source,
        })?
        .decode()
        .map_err(|source| FontError::Decode {
            path: path.to_path_buf(),
            source,
        })
}

/// Scan the 128x128 ascii sheet: per codepoint, leftmost/rightmost
/// columns with any alpha ink inside its 8x8 cell.
fn scan_ascii(sheet: &image::DynamicImage) -> ([f32; 256], [Option<(u8, u8)>; 256]) {
    let rgba = sheet.to_rgba8();
    let mut advances = [1.0f32; 256];
    let mut ink = [None; 256];
    for cp in 0..256u32 {
        let cell_x = (cp % 16) * 8;
        let cell_y = (cp / 16) * 8;
        let cp = cp as usize;
        let mut left: Option<u32> = None;
        let mut right: Option<u32> = None;
        for col in 0..8u32 {
            let has_ink = (0..8u32).any(|row| rgba.get_pixel(cell_x + col, cell_y + row).0[3] > 0);
            if has_ink {
                left.get_or_insert(col);
                right = Some(col);
            }
        }
        if cp == 32 {
            advances[cp] = 4.0; // space: vanilla special case
        } else if let (Some(l), Some(r)) = (left, right) {
            advances[cp] = (r - l + 1 + 1) as f32;
            ink[cp] = Some((l as u8, r as u8));
        }
        // Empty non-space cells keep advance 1, ink None.
    }
    (advances, ink)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    struct TestAssets {
        dir: PathBuf,
    }

    impl Drop for TestAssets {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn paint_ink(img: &mut image::RgbaImage, ch: char, ink_cols: u32) {
        let cp = ch as u32;
        let cell_x = (cp % 16) * 8;
        let cell_y = (cp / 16) * 8;
        for x in 0..ink_cols {
            for y in 0..8 {
                img.put_pixel(cell_x + x, cell_y + y, image::Rgba([255, 255, 255, 255]));
            }
        }
    }

    /// Build a synthetic prepared-assets tree in a temp dir:
    /// ascii.png with known ink widths (`i`=1col, `l`=2, `t`=3, `f`=4,
    /// `I`=3, most letters 5 => advances 2/3/4/5/4/6), a synthetic
    /// unicode_page_01.png, and glyph_sizes.bin with spot entries.
    fn make_font() -> (TestAssets, Font) {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("mc189-gui-test-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let font_tex = dir.join("textures/font");
        std::fs::create_dir_all(&font_tex).unwrap();
        std::fs::create_dir_all(dir.join("font")).unwrap();

        let mut ascii = image::RgbaImage::new(128, 128);
        for (ch, cols) in [
            ('i', 1),
            ('l', 2),
            ('t', 3),
            ('f', 4),
            ('I', 3),
            ('a', 5),
            ('b', 5),
            ('c', 5),
            ('d', 5),
            ('e', 5),
            ('o', 5),
            ('x', 5),
            ('y', 5),
            ('A', 5),
        ] {
            paint_ink(&mut ascii, ch, cols);
        }
        ascii.save(font_tex.join("ascii.png")).unwrap();

        // Page 0x01 exists (for U+0100 etc.); page 0x4E deliberately absent.
        let mut page = image::RgbaImage::new(256, 256);
        for x in 1..7 {
            for y in 0..16 {
                page.put_pixel(x, y, image::Rgba([255, 255, 255, 255]));
            }
        }
        page.save(font_tex.join("unicode_page_01.png")).unwrap();

        let mut sizes = vec![0u8; 65536];
        sizes[0x0100] = 0x16; // hi=1 lo=6 -> advance 7
        sizes[0x0391] = 0x25; // hi=2 lo=5 -> advance 5
        sizes[0x4E2D] = 0x0F; // full-width -> advance 17
        sizes[0xAC00] = 0x0E; // advance 16
        std::fs::write(dir.join("font/glyph_sizes.bin"), &sizes).unwrap();

        let font = Font::load(&dir).unwrap();
        (TestAssets { dir }, font)
    }

    #[test]
    fn ascii_width_spot_checks() {
        let (_assets, font) = make_font();
        // Measured table against the real sheet.
        assert_eq!(font.glyph_advance('i'), 2.0);
        assert_eq!(font.glyph_advance('l'), 3.0);
        assert_eq!(font.glyph_advance('t'), 4.0);
        assert_eq!(font.glyph_advance('f'), 5.0);
        assert_eq!(font.glyph_advance('I'), 4.0);
        assert_eq!(font.glyph_advance(' '), 4.0);
        assert_eq!(font.glyph_advance('a'), 6.0);
        // Empty cell (control char, nothing painted): advance 1.
        assert_eq!(font.glyph_advance('\u{1}'), 1.0);
        assert_eq!(font.string_width("iltfI"), 2.0 + 3.0 + 4.0 + 5.0 + 4.0);
        assert_eq!(font.string_width("i i"), 2.0 + 4.0 + 2.0);
    }

    #[test]
    fn section_codes_are_zero_width_and_style_aware() {
        let (_assets, font) = make_font();
        assert_eq!(font.string_width("§c"), 0.0);
        assert_eq!(font.string_width("§"), 0.0);
        assert_eq!(font.string_width("§ca"), 6.0);
        assert_eq!(font.string_width("§la"), 7.0); // bold +1
        assert_eq!(font.string_width("§l§ra"), 6.0); // reset clears bold
        assert_eq!(font.string_width("§c§la"), 7.0); // colour, then bold
        assert_eq!(font.string_width("§l§ca"), 6.0); // colour clears bold
        assert_eq!(font.string_width("a§lb"), 6.0 + 7.0); // bold b: 5+1 ink, +1 bold
        assert_eq!(font.string_width("§l "), 5.0); // bold space quirk
        assert_eq!(font.string_width("§xa"), 6.0); // invalid consumed
        assert_eq!(font.string_width("a§"), 6.0); // trailing lone § dropped
        assert_eq!(font.string_width("§La"), 7.0); // case-insensitive
                                                   // Non-bold style flags do not change width.
        assert_eq!(font.string_width("§k§m§n§oa"), 6.0);
    }

    #[test]
    fn trim_never_splits_section_codes() {
        let (_assets, font) = make_font();
        assert_eq!(font.trim_to_width("aa", 12.0), "aa");
        assert_eq!(font.trim_to_width("aa", 13.0), "aa");
        assert_eq!(font.trim_to_width("aaaa", 12.0), "aa");
        assert_eq!(font.trim_to_width("§caa", 6.0), "§ca");
        assert_eq!(font.trim_to_width("aaaa", 0.0), "");
        // 'b' under §l costs 7 (5 ink +1 spacing +1 bold): the whole
        // token incl. its code is excluded when it does not fit, never split.
        assert_eq!(font.trim_to_width("a§lbb", 6.0), "a");
        assert_eq!(font.trim_to_width("a§lbb", 12.0), "a");
        assert_eq!(font.trim_to_width("a§lbb", 13.0), "a§lb");
        // Trailing lone § dropped even when everything fits.
        assert_eq!(font.trim_to_width("ab§", 100.0), "ab");
        // Trailing valid code pair is atomic and kept.
        assert_eq!(font.trim_to_width("ab§c", 100.0), "ab§c");
    }

    #[test]
    fn wrap_greedy_space_break() {
        let (_assets, font) = make_font();
        // "aa"=12, space=4, "bb"=12: two words fit exactly in 28.
        assert_eq!(font.wrap_text("aa bb cc", 28.0), vec!["aa bb", "cc"]);
        assert_eq!(font.wrap_text("aa bb cc", 12.0), vec!["aa", "bb", "cc"]);
        assert_eq!(font.wrap_text("aa bb", 100.0), vec!["aa bb"]);
        assert_eq!(font.wrap_text("", 100.0), vec![""]);
        assert_eq!(font.wrap_text("aa\nbb", 100.0), vec!["aa", "bb"]);
    }

    #[test]
    fn wrap_hard_breaks_long_words() {
        let (_assets, font) = make_font();
        assert_eq!(font.wrap_text("aaaaaa", 12.0), vec!["aa", "aa", "aa"]);
        // Long word after a short one: wrap first, then hard-break.
        assert_eq!(
            font.wrap_text("a aaaaaa", 12.0),
            vec!["a", "aa", "aa", "aa"]
        );
    }

    #[test]
    fn wrap_carries_section_style() {
        let (_assets, font) = make_font();
        // Colour carry-over onto the wrapped line.
        assert_eq!(font.wrap_text("§caa bb", 12.0), vec!["§caa", "§cbb"]);
        // Bold carry-over.
        assert_eq!(font.wrap_text("§laa bb", 14.0), vec!["§laa", "§lbb"]);
        // Colour + bold: prefix is colour first, then flags.
        assert_eq!(font.wrap_text("§c§laa bb", 14.0), vec!["§c§laa", "§c§lbb"]);
        // Colour clears earlier bold: only colour carried.
        assert_eq!(font.wrap_text("§l§caa bb", 12.0), vec!["§l§caa", "§cbb"]);
        // Style carries across an explicit newline too.
        assert_eq!(font.wrap_text("§caa\nbb", 100.0), vec!["§caa", "§cbb"]);
        // Mid-word code: hard-break piece boundary carries bold.
        // Widths: a=6, bold b=7. Max 26 fits "aa§lbb" (6+6+7+7) exactly.
        assert_eq!(font.wrap_text("aa§lbbbb", 26.0), vec!["aa§lbb", "§lbb"]);
    }

    #[test]
    fn glyph_sizes_nibbles_drive_advance_and_rect() {
        assert_eq!(glyph_size_range(0x16), (1, 6));
        assert_eq!(glyph_size_range(0x0F), (0, 15));
        assert_eq!(glyph_size_advance(0x16), 7.0);
        assert_eq!(glyph_size_advance(0x0F), 17.0);
        assert_eq!(glyph_size_advance(0x0E), 16.0);
        assert_eq!(glyph_size_advance(0x00), 0.0);

        let (_assets, font) = make_font();
        assert_eq!(font.glyph_advance('\u{100}'), 7.0); // Ā
        assert_eq!(font.glyph_advance('\u{391}'), 5.0); // Α
        assert_eq!(font.glyph_advance('\u{4E2D}'), 17.0); // 中, page absent
        assert_eq!(font.glyph_advance('\u{800}'), 0.0); // zero byte sentinel
        assert_eq!(font.string_width("a\u{100}"), 6.0 + 7.0);

        // Sub-rect inside the 16px cell of page 0x01 at (0,0): hi=1.
        let rect = font.glyph_rect('\u{100}').unwrap();
        assert_eq!(rect.page, GlyphPage::Unicode(1));
        assert_eq!((rect.x, rect.y, rect.width, rect.height), (1, 0, 6, 16));

        // U+0391: page 0x03 absent in synthetic assets -> no rect,
        // but the glyph_sizes advance is still used (blank glyph).
        assert_eq!(font.glyph_rect('\u{391}'), None);
        // Missing page 0x4E: blank, advance 17, no fallback substitute.
        assert_eq!(font.glyph_rect('\u{4E2D}'), None);

        // Ascii rect: 'a' painted cols 0..5 in its 8x8 cell.
        let rect_a = font.glyph_rect('a').unwrap();
        assert_eq!(rect_a.page, GlyphPage::Ascii);
        assert_eq!(
            (rect_a.x, rect_a.y, rect_a.width, rect_a.height),
            (8, 48, 5, 8)
        );
        assert_eq!(font.glyph_rect(' '), None);
    }

    #[test]
    fn unicode_pages_lazy_load_and_cache_failures() {
        let (_assets, font) = make_font();
        let page1 = font.unicode_page(1).expect("page 01 exists");
        assert_eq!((page1.width, page1.height), (256, 256));
        assert_eq!(page1.rgba.len(), 256 * 256 * 4);
        // Absent pages (0x08 is absent in vanilla too) cache as None.
        assert!(font.unicode_page(0x08).is_none());
        assert!(font.unicode_page(0x08).is_none());
        assert!(font.unicode_page(0x4E).is_none());
    }

    #[test]
    fn layout_emits_quads_with_bold_and_pen() {
        let (_assets, font) = make_font();
        let quads = font.layout("§la b");
        assert_eq!(quads.len(), 2); // space advances pen, draws nothing
        assert_eq!(quads[0].codepoint, 'a');
        assert_eq!(quads[0].page, GlyphPage::Ascii);
        assert_eq!(quads[0].x_offset, 0.0);
        assert_eq!(quads[0].width, 7.0); // 6 + bold 1
        assert!(quads[0].bold);
        assert_eq!(quads[1].codepoint, 'b');
        assert_eq!(quads[1].x_offset, 7.0 + 5.0); // a(7) + bold space(5)
        assert_eq!(quads[1].width, 7.0); // b under bold: 6 + 1

        let quads = font.layout("§r\u{100}\u{4E2D}");
        assert_eq!(quads.len(), 2);
        assert_eq!(quads[0].page, GlyphPage::Unicode(1));
        assert_eq!(quads[0].width, 7.0);
        assert!(!quads[0].bold);
        assert_eq!(quads[1].page, GlyphPage::Unicode(0x4E));
        assert_eq!(quads[1].x_offset, 7.0);
        assert_eq!(quads[1].width, 17.0);
    }

    #[test]
    fn section_palette_shadow_and_trim_helpers() {
        assert_eq!(section_color(0), (0, 0, 0));
        assert_eq!(section_color(7), (0xAA, 0xAA, 0xAA));
        assert_eq!(section_color(12), (0xFF, 0x55, 0x55));
        assert_eq!(section_color(15), (255, 255, 255));
        // Out-of-range digits mask to the low nibble.
        assert_eq!(section_color(0x1C), section_color(12));
        assert_eq!(SHADOW_OFFSET_PX, (1.0, 1.0));
        assert_eq!(shadow_rgb((255, 255, 255)), (63, 63, 63));
        assert_eq!(shadow_rgb((224, 224, 224)), (56, 56, 56));
        assert_eq!(shadow_rgb((255, 255, 160)), (63, 63, 40));
        assert_eq!(shadow_rgb((0, 0, 0)), (0, 0, 0));
        assert_eq!(glyph_dest_scale(GlyphPage::Ascii), 1.0);
        assert_eq!(glyph_dest_scale(GlyphPage::Unicode(0x4E)), 0.5);
        assert_eq!(GLYPH_HEIGHT_PX, 8.0);

        let (_assets, font) = make_font();
        let rect_a = font.glyph_rect('a').unwrap();
        // 'a' ink starts at column 0 of its cell (trim 0).
        assert_eq!(glyph_left_trim('a', &rect_a), 0.0);
        let rect_u = font.glyph_rect('\u{100}').unwrap();
        // U+0100 ink starts at column 1 of its 16px cell.
        assert_eq!(glyph_left_trim('\u{100}', &rect_u), 1.0);
    }

    #[test]
    fn load_rejects_bad_assets() {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("mc189-gui-test-err-{}-{n}", std::process::id()));
        let _assets = TestAssets { dir: dir.clone() };
        let font_tex = dir.join("textures/font");
        std::fs::create_dir_all(&font_tex).unwrap();
        std::fs::create_dir_all(dir.join("font")).unwrap();

        // Missing everything: error names the primary ascii path.
        let err = Font::load(&dir).unwrap_err();
        assert!(matches!(err, FontError::Io { .. }), "{err:?}");

        // Wrong-sized glyph_sizes.bin.
        let mut ascii = image::RgbaImage::new(128, 128);
        paint_ink(&mut ascii, 'a', 5);
        ascii.save(font_tex.join("ascii.png")).unwrap();
        std::fs::write(dir.join("font/glyph_sizes.bin"), vec![0u8; 10]).unwrap();
        let err = Font::load(&dir).unwrap_err();
        assert!(
            matches!(err, FontError::InvalidGlyphSizes { len: 10, .. }),
            "{err:?}"
        );
    }

    /// Optional differential check against real prepared assets:
    /// `MC189_FONT_ASSETS_DIR=<prepared>/assets/minecraft cargo test -- --ignored`
    #[test]
    #[ignore]
    fn real_assets_spot_widths() {
        let dir = std::env::var("MC189_FONT_ASSETS_DIR").expect("set MC189_FONT_ASSETS_DIR");
        let font = Font::load(Path::new(&dir)).unwrap();
        assert_eq!(font.glyph_advance('i'), 2.0);
        assert_eq!(font.glyph_advance('l'), 3.0);
        assert_eq!(font.glyph_advance('t'), 4.0);
        assert_eq!(font.glyph_advance('f'), 5.0);
        assert_eq!(font.glyph_advance('I'), 4.0);
        assert_eq!(font.glyph_advance(' '), 4.0);
    }
}
